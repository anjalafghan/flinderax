//! The week as the plan says it (`Plan.week`): this week and last, day by day, the good-week run,
//! the food nudges, the eating-out line, last week's end-of-week words, and the weeks now due to be
//! frozen. Pure; worked out once per plan, on the final pass (F-M22).

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use time::{Date, Duration};

use super::food::{cap_line, is_eating_out, nudges, FoodNudge};
use super::message::end_of_week;
use super::{best_run, cards, check_refusal, run, verdict, week_spent, Habit, SpendRowIn, Verdict, WeekResultIn};
use crate::rules::dates::week_start_of;
use crate::rules::money::budget::{budget as budget_of, period_money_month, Budget};
use crate::rules::money::input::{PlanInput, Role, TakeBackReason};
use crate::rules::money::period::Period;
use crate::rules::money::spending::{spend_seen, spend_seen_rows};

/// A week can no longer change (and is frozen) once today is this many days after its start (S4-8).
pub const FREEZE_DAYS: i64 = 14;

/// One day of a week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DayView {
    #[ts(type = "string")]
    pub day: Date,
    /// `None`: not answered.
    pub gym: Option<bool>,
    pub healthy: Option<bool>,
    /// This week or last, and not in the future.
    pub can_change: bool,
    /// An eating-out debit that day.
    pub eating_out: bool,
}

/// One week: its days, its three ticks and its verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct WeekView {
    #[ts(type = "string")]
    pub start: Date,
    #[ts(type = "string")]
    pub end: Date,
    pub days: Vec<DayView>,
    pub gym_days: i64,
    pub healthy_days: i64,
    pub spent_paise: i64,
    pub share_paise: i64,
    /// False with no income and no spending account (S4-R14): within means then reads "not
    /// tracked" and is not met, so the week can't be good.
    pub money_tracked: bool,
    pub within_means: bool,
    pub met: i64,
    pub good: bool,
    /// The week has ended (its verdict can still change until it is frozen, 14 days after it starts).
    pub decided: bool,
}

impl Default for WeekView {
    fn default() -> Self {
        WeekView {
            start: Date::MIN,
            end: Date::MIN,
            days: Vec::new(),
            gym_days: 0,
            healthy_days: 0,
            spent_paise: 0,
            share_paise: 0,
            money_tracked: true,
            within_means: true,
            met: 0,
            good: false,
            decided: false,
        }
    }
}

/// The weekly check today.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct WeekOut {
    pub this: WeekView,
    pub last: WeekView,
    /// Good weeks in a row, ending with the latest good week (this week counts once it is good).
    pub run: i64,
    pub best_run: i64,
    pub food: Vec<FoodNudge>,
    /// "Eating out ₹2,500 of your ₹4,000 this month", with a cap set.
    pub cap: Option<String>,
    /// Last week's end-of-week words; `None` when last week was never ticked.
    pub ended: Option<String>,
    pub gym_target: i64,
    pub healthy_target: i64,
    /// The weeks settling freezes now (`week_results`), oldest first.
    #[serde(skip)]
    #[ts(skip)]
    pub to_freeze: Vec<WeekResultIn>,
}

/// The personal figure the week's share comes from: the plan's personal money, less what comes
/// from the treat jar (F-I2: a moved treat is already left out of the week's spend).
pub fn personal_for_share(budget: &Budget) -> i64 {
    budget.personal.paise.saturating_sub(budget.treat_back_paise)
}

/// Treat take backs moved to the spending account, by the day they moved.
fn treats_moved(input: &PlanInput) -> Vec<(Date, i64)> {
    input.take_backs.iter().filter(|t| t.reason == TakeBackReason::Treat).filter_map(|t| Some((t.moved_on?, t.amount))).collect()
}

/// The week's rows with the month's own matches (S4-R9): each pay period's rows take `matched` and
/// `spread_covered` from that period's `spend_seen` (the current one exactly as the month reads it,
/// its CRED pairs included); card rows never take either (the month never matches them).
pub fn flagged(input: &PlanInput, period: &Period) -> Vec<SpendRowIn> {
    let w = &input.week;
    let from = w.rows.iter().map(|s| s.row.on).chain(w.ledger.iter().map(|r| r.on)).fold(input.today, Date::min);
    let mut matched: HashSet<String> = HashSet::new();
    let mut covered: HashMap<String, i64> = HashMap::new();
    for (start, last) in cards::periods(input.today, &input.incomes, from) {
        let seen = if start >= period.start { spend_seen(input, period.start, input.today) } else { spend_seen_rows(input, &w.ledger, start, last) };
        matched.extend(seen.matched);
        // A wallet's top-up is never spending either (S7-T1).
        matched.extend(seen.top_ups);
        covered.extend(seen.covered);
    }
    let pass: HashMap<&str, bool> = input.bank_rows.iter().map(|r| (r.txn_id.as_str(), r.pass_through)).collect();
    w.rows
        .iter()
        .cloned()
        .map(|mut s| {
            if !s.from_card {
                s.matched = matched.contains(&s.row.txn_id);
                s.spread_covered = covered.get(&s.row.txn_id).copied().unwrap_or(0);
                if s.row.on >= period.start
                    && let Some(p) = pass.get(s.row.txn_id.as_str())
                {
                    s.row.pass_through = *p;
                }
            }
            s
        })
        .collect()
}

/// The share of the week starting `start` (S4-R13) from `input`'s plan (`budget`, its own
/// period's): each day takes the daily share of its own pay period, `personal / period days`, the
/// plan's own personal for its period and `budget(input, that period's month)` for another. A week
/// in one period is `share(personal, period days)`.
pub fn week_share(input: &PlanInput, budget: &Budget, start: Date) -> i64 {
    let own = Period::of(input.today, &input.incomes).start;
    let mut parts: Vec<(Period, i64)> = Vec::new();
    for i in 0..7 {
        let p = Period::of(start + Duration::days(i), &input.incomes);
        match parts.last_mut() {
            Some((last, n)) if last.start == p.start => *n += 1,
            _ => parts.push((p, 1)),
        }
    }
    parts
        .iter()
        .map(|(p, n)| {
            let personal = if p.start == own { personal_for_share(budget) } else { personal_for_share(&budget_of(input, period_money_month(p, input))) };
            if p.days_total <= 0 { 0 } else { i64::try_from(i128::from(personal.max(0)) * i128::from(*n) / i128::from(p.days_total)).unwrap_or(i64::MAX) }
        })
        .fold(0i64, i64::saturating_add)
}

/// What the week needs to work out any one week.
struct Weeks<'a> {
    input: &'a PlanInput,
    rows: Vec<SpendRowIn>,
    treats: Vec<(Date, i64)>,
    /// Today's budget (this week's share, and an ended week's when the loader gave none).
    budget: &'a Budget,
}

impl Weeks<'_> {
    /// The week's share: an ended week's as planned on its last day (the loader's), this week's
    /// from today's plan.
    fn share(&self, start: Date) -> i64 {
        match self.input.week.shares.iter().find(|(s, _)| *s == start) {
            Some((_, share)) => *share,
            None => week_share(self.input, self.budget, start),
        }
    }

    fn ticked(&self, habit: Habit, day: Date) -> Option<bool> {
        self.input.week.ticks.iter().find(|t| t.habit == habit && t.day == day).map(|t| t.done)
    }

    fn done(&self, habit: Habit, start: Date) -> i64 {
        (0..7).filter(|i| self.ticked(habit, start + Duration::days(*i)) == Some(true)).count() as i64
    }

    fn spent(&self, start: Date) -> i64 {
        week_spent(&self.rows, &self.input.week.card_days, &self.treats, start, start + Duration::days(6))
    }

    /// Whether there is money to judge the week by (S4-R14): an income or a spending account.
    fn tracked(&self) -> bool {
        !self.input.incomes.is_empty() || self.input.accounts.iter().any(|a| a.role == Role::Spending)
    }

    fn verdict(&self, start: Date) -> Verdict {
        let w = &self.input.week;
        let (gym, healthy) = (self.done(Habit::Gym, start), self.done(Habit::Healthy, start));
        if !self.tracked() {
            // Not tracked: within means is not met (spent above a share of -1).
            return verdict(gym, healthy, 0, -1, w.gym_target, w.healthy_target);
        }
        verdict(gym, healthy, self.spent(start), self.share(start), w.gym_target, w.healthy_target)
    }

    fn view(&self, start: Date) -> WeekView {
        let (today, wsd) = (self.input.today, self.input.week.week_start_day);
        let days = (0..7)
            .map(|i| start + Duration::days(i))
            .map(|day| DayView {
                day,
                gym: self.ticked(Habit::Gym, day),
                healthy: self.ticked(Habit::Healthy, day),
                can_change: check_refusal(day, today, wsd).is_none(),
                eating_out: self.rows.iter().any(|s| s.row.on == day && s.row.debit && !s.row.pass_through && is_eating_out(&s.row.category, &s.merchant)),
            })
            .collect();
        let v = self.verdict(start);
        WeekView {
            start,
            end: start + Duration::days(6),
            days,
            gym_days: self.done(Habit::Gym, start),
            healthy_days: self.done(Habit::Healthy, start),
            spent_paise: self.spent(start),
            share_paise: self.share(start),
            money_tracked: self.tracked(),
            within_means: v.within_means,
            met: v.met,
            good: v.good,
            decided: today > start + Duration::days(6),
        }
    }

    // Twenty units fill the period. An automatic spending pass alone with no
    // positive habit entries earns nothing. Don't rescore earlier weeks.
    fn reward_units(&self, start: Date, v: Verdict) -> i64 {
        if v.good { return 5; }
        if start + Duration::days(6) < time::macros::date!(2026-12-25)
            || self.done(Habit::Gym, start) + self.done(Habit::Healthy, start) == 0 {
            return 0;
        }
        match v.met { 2 => 3, 1 => 1, _ => 0 }
    }

    /// A week as it would be frozen today.
    fn result(&self, start: Date) -> WeekResultIn {
        let v = self.verdict(start);
        WeekResultIn { reward_units: self.reward_units(start, v), week_start: start, gym: self.done(Habit::Gym, start), healthy: self.done(Habit::Healthy, start), spent: self.spent(start), share: self.share(start), good: v.good }
    }
}

/// Every decided week as the treat jar reads it (Stage 4): each frozen week's verdict, then each
/// ended week not frozen yet (from the first unfrozen week to last week), worked out as `week_out`
/// does. Week-only rewards work without a savings jar.
pub fn decided(input: &PlanInput) -> Vec<(Date, i64)> {
    if input.treat.since.is_none() && input.treat.treats.is_empty() {
        return Vec::new();
    }
    let w = &input.week;
    let mut out: Vec<(Date, i64)> = w.results.iter().map(|r| (r.week_start, r.reward_units)).collect();
    let last_start = week_start_of(input.today, w.week_start_day) - Duration::days(7);
    let Some(mut start) = w.unfrozen_from.or_else(|| w.ticks.iter().map(|t| week_start_of(t.day, w.week_start_day)).min()) else { return out };
    let period = Period::of(input.today, &input.incomes);
    let budget = budget_of(input, period_money_month(&period, input));
    let weeks = Weeks { input, rows: flagged(input, &period), treats: treats_moved(input), budget: &budget };
    while start <= last_start {
        if !out.iter().any(|(s, _)| *s == start) {
            out.push((start, weeks.reward_units(start, weeks.verdict(start))));
        }
        start += Duration::days(7);
    }
    out.sort_by_key(|x| x.0);
    out
}

/// The weekly check today, from the plan's `budget` and pay `period` (each week's share is its own,
/// S4-R13: an ended week's as planned on its last day, `WeekIn.shares`; this week's from today's).
pub fn week_out(input: &PlanInput, budget: &Budget, period: &Period, jar_unlocked: Option<i64>) -> WeekOut {
    let w = &input.week;
    let today = input.today;
    let this_start = week_start_of(today, w.week_start_day);
    let last_start = this_start - Duration::days(7);
    let weeks = Weeks { input, rows: flagged(input, period), treats: treats_moved(input), budget };

    let frozen: HashSet<Date> = w.results.iter().map(|r| r.week_start).collect();
    let mut to_freeze = Vec::new();
    if let Some(mut start) = w.unfrozen_from {
        while start + Duration::days(FREEZE_DAYS) <= today && start < last_start {
            if !frozen.contains(&start) {
                to_freeze.push(weeks.result(start));
            }
            start += Duration::days(7);
        }
    }

    let (this, last) = (weeks.view(this_start), weeks.view(last_start));
    let mut list: Vec<(Date, bool, bool)> = w.results.iter().filter(|r| r.week_start < last_start).map(|r| (r.week_start, r.good, true)).collect();
    list.extend(to_freeze.iter().map(|r| (r.week_start, r.good, true)));
    list.sort_by_key(|x| x.0);
    list.push((last.start, last.good, true));
    let run_to_last = run(&list);
    list.push((this.start, this.good, false));

    let last_ticked = w.ticks.iter().any(|t| t.day >= last.start && t.day <= last.end);
    // The jar's unlocked money once it has started (S4-R8: no "Treat jar ₹0." before).
    let ended = last_ticked.then(|| end_of_week(&weeks.verdict(last_start), run_to_last, jar_unlocked, this_start));
    WeekOut {
        run: run(&list),
        best_run: best_run(&list),
        food: nudges(&weeks.rows, &w.ticks, today, w.week_start_day),
        cap: cap_line(&weeks.rows, w.eating_out_cap, period, period.payday1),
        ended,
        gym_target: w.gym_target,
        healthy_target: w.healthy_target,
        this,
        last,
        to_freeze,
    }
}

#[cfg(test)]
#[path = "out_tests.rs"]
mod tests;

//! The week as the plan says it (`Plan.week`): this week and last, day by day, the good-week run,
//! the food nudges, the eating-out line, last week's end-of-week words, and the weeks now due to be
//! frozen. Pure; worked out once per plan, on the final pass (F-M22).

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use time::{Date, Duration};

use super::food::{cap_line, is_eating_out, nudges, FoodNudge};
use super::message::end_of_week;
use super::{best_run, cards, check_refusal, run, share, verdict, week_spent, Habit, SpendRowIn, Verdict, WeekResultIn};
use crate::rules::dates::week_start_of;
use crate::rules::money::budget::Budget;
use crate::rules::money::input::{PlanInput, TakeBackReason};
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
/// from the treat jar (F-I2: a moved treat is already left out of the week's spend). The jar has no
/// term in personal yet (Task 4), so this is the plan's personal.
pub fn personal_for_share(budget: &Budget) -> i64 {
    budget.personal.paise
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

/// What the week needs to work out any one week.
struct Weeks<'a> {
    input: &'a PlanInput,
    rows: Vec<SpendRowIn>,
    treats: Vec<(Date, i64)>,
    share: i64,
}

impl Weeks<'_> {
    fn ticked(&self, habit: Habit, day: Date) -> Option<bool> {
        self.input.week.ticks.iter().find(|t| t.habit == habit && t.day == day).map(|t| t.done)
    }

    fn done(&self, habit: Habit, start: Date) -> i64 {
        (0..7).filter(|i| self.ticked(habit, start + Duration::days(*i)) == Some(true)).count() as i64
    }

    fn spent(&self, start: Date) -> i64 {
        week_spent(&self.rows, &self.input.week.card_days, &self.treats, start, start + Duration::days(6))
    }

    fn verdict(&self, start: Date) -> Verdict {
        let w = &self.input.week;
        verdict(self.done(Habit::Gym, start), self.done(Habit::Healthy, start), self.spent(start), self.share, w.gym_target, w.healthy_target)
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
            share_paise: self.share,
            within_means: v.within_means,
            met: v.met,
            good: v.good,
            decided: today > start + Duration::days(6),
        }
    }

    /// A week as it would be frozen today.
    fn result(&self, start: Date) -> WeekResultIn {
        let v = self.verdict(start);
        WeekResultIn { week_start: start, gym: self.done(Habit::Gym, start), healthy: self.done(Habit::Healthy, start), spent: self.spent(start), share: self.share, good: v.good }
    }
}

/// The weekly check today, from the plan's `budget` and pay `period` (the week's share is
/// `share(personal, period days)` of this plan, for every week not yet frozen).
pub fn week_out(input: &PlanInput, budget: &Budget, period: &Period) -> WeekOut {
    let w = &input.week;
    let today = input.today;
    let this_start = week_start_of(today, w.week_start_day);
    let last_start = this_start - Duration::days(7);
    let weeks = Weeks { input, rows: flagged(input, period), treats: treats_moved(input), share: share(personal_for_share(budget), period.days_total) };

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
    let ended = last_ticked.then(|| end_of_week(&weeks.verdict(last_start), run_to_last, None, this_start));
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

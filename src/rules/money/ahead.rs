//! The month walk: 12 pay periods for purchases, up to 24 for EMIs, after the current one, on the engine's own `budget()`
//! (S2-R49: month k's goal shares follow months 0..k-1).
//!
//! Each step starts the next pay period from the last:
//! * goals hold what they held (the plan's figure, net of draws) plus the share the last period
//!   still had to put in, capped at their targets; scheduled pauses are respected, no new draws or take-backs,
//!   and a funded repeating goal past its date starts over (S3-R22);
//! * bank rows, questions, answers, taps and take backs are emptied, and nothing is moved yet;
//! * its `budget()` is that of the period's money month (the month `money_label` names, F-I4), and
//!   card EMIs still running that month come off its personal money.
//!
//! Half of what is left is the room a month has to save up for something. Month 0 is the current
//! period as the live plan has it ([`now`]): the walk never re-derives it.
//! Pure: the input and its plan in, the months out.

use time::{Date, Duration};

use super::budget::{budget, Budget};
use super::calendar::{add_months, clamped, first_of_month, month_index};
use super::cards::emi_effective;
use super::goals::GoalPlan;
use super::input::{GoalBucket, PlanInput};
use super::period::Period;
use super::Plan;

/// How many pay periods afford looks ahead.
pub const AHEAD_MONTHS: usize = 12;
/// The share of a month's personal money (after EMIs) that may go to saving up for something.
pub const SAVE_UP_SHARE_BPS: i64 = 5_000;

/// One pay period: its personal money, the card EMIs it pays, the room left to save up, and what
/// each envelope takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthAhead {
    /// The payday that starts it.
    pub start: Date,
    /// Its money month (a month index): the month `label` names.
    pub month: i32,
    /// "January money".
    pub label: String,
    pub personal_paise: i64,
    pub emis_paise: i64,
    /// `max(0, personal − EMIs) × SAVE_UP_SHARE_BPS / 10_000`.
    pub room_paise: i64,
    pub stressed_paise: i64,
    pub balance_paise: i64,
    /// Every envelope: (id, name, priority, what it takes this month), in the budget's order.
    pub envelopes: Vec<(String, String, i64, i64)>,
}

/// The current pay period, from the live plan's own figures. Its card EMIs are every running EMI's
/// instalment for the period ([`held_now`], S3-R25): held back always, as the bank may not have
/// billed it into card spending yet.
pub fn now(input: &PlanInput, plan: &Plan) -> MonthAhead {
    let month = super::budget::money_month_for(input, plan.period.start);
    month_ahead(input, &plan.budget, plan.period.start, month, held_now(input, month))
}

/// This pay period's (money month `month`'s) EMI instalments: held back from money free now for
/// the whole period (S3-R25). No card snapshot is read to guess whether one is billed yet: that
/// signal moves with ordinary card spending, and a false release would overstate money free now.
pub fn held_now(input: &PlanInput, month: i32) -> i64 {
    input
        .emis
        .iter()
        .map(|e| emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, month).0.max(0))
        .fold(0i64, i64::saturating_add)
}

/// The `n` pay periods after the current one.
pub fn walk(input: &PlanInput, plan: &Plan, n: usize) -> Vec<MonthAhead> {
    steps(input, plan, n).iter().map(|s| month_ahead(&s.input, &s.budget, s.start, s.month, emis_in(&s.input, s.month))).collect()
}

/// The budgets of the `n` pay periods after the current one (tests).
#[cfg(test)]
pub(crate) fn walk_budgets(input: &PlanInput, plan: &Plan, n: usize) -> Vec<Budget> {
    steps(input, plan, n).into_iter().map(|s| s.budget).collect()
}

/// One walked pay period: the input it is planned from, and its budget.
struct Step {
    input: PlanInput,
    start: Date,
    month: i32,
    budget: Budget,
}

fn steps(input: &PlanInput, plan: &Plan, n: usize) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::with_capacity(n);
    for _ in 0..n {
        let (prev, goals) = out.last().map_or((input, &plan.budget.goals), |s| (&s.input, &s.budget.goals));
        let (next, start) = next_input(prev, goals, None);
        let month = super::budget::money_month_for(&next, start);
        let budget = budget(&next, month);
        out.push(Step { input: next, start, month, budget });
    }
    out
}

/// The current pay period's budget (`first`, money month `month0`) and the `n` periods after it,
/// each with its money month: the funding forecast's walk (`funding_ahead.rs`). `first` may be
/// worked out on a changed `input` (a scenario); the walk then follows that input.
pub(super) fn periods(input: &PlanInput, first: Budget, month0: i32, n: usize) -> Vec<(i32, Budget)> {
    let mut out = Vec::with_capacity(n + 1);
    out.push((month0, funded_shares(input, first, month0)));
    let mut prev: Option<PlanInput> = None;
    for _ in 0..n {
        let (last_month, last) = out.last().expect("pushed above");
        let (next, start) = next_input(prev.as_ref().unwrap_or(input), &last.goals, Some(*last_month));
        let month = super::budget::money_month_for(&next, start);
        let b = budget(&next, month);
        out.push((month, funded_shares(&next, b, month)));
        prev = Some(next);
    }
    out
}

/// The funding walk advances only by affordable envelope contributions. A configured
/// monthly amount can exceed both the allowance and income. Keep the live budget's
/// instructions intact and protect the amounts already moved this period.
fn funded_shares(input: &PlanInput, mut b: Budget, month: i32) -> Budget {
    if b.wants_goals_paise <= 0 {
        return b;
    }
    let available = b.income_paise
        .saturating_sub(super::planning::essentials(&b, &input.planning))
        .saturating_sub(b.sip_paise)
        .saturating_sub(b.needs_goals_paise)
        .saturating_sub(b.treat_paise)
        .saturating_sub(b.plain_savings_paise.max(0));
    let mut room = b.spending_paise.min(available)
        .saturating_sub(b.wants_listed_paise)
        .saturating_sub(super::budget::dates_part(input))
        .saturating_sub(input.partner.fronted())
        .saturating_sub(emis_in(input, month))
        .max(0);
    if room < b.wants_goals_paise {
        let moved = |id: &str| input.goals.iter().find(|g| g.id == id).map_or(0, |g| g.moved_this_period().max(0));
        for g in b.goals.iter().filter(|g| g.bucket == GoalBucket::Wants) {
            room = room.saturating_sub(moved(&g.id)).max(0);
        }
        for g in b.goals.iter_mut().filter(|g| g.bucket == GoalBucket::Wants) {
            let already = moved(&g.id).min(g.this_month_paise);
            let add = (g.this_month_paise - already).min(room);
            g.this_month_paise = already + add;
            room -= add;
        }
    }
    b
}

/// The input of the pay period after `prev`'s, whose goals came to `goals`. Its day is inside the
/// new period and in its money month (the payday itself when the money month starts later, so a
/// goal's months to its date count the periods left), and the payday that starts it is returned
/// beside it.
fn next_input(prev: &PlanInput, goals: &[GoalPlan], after_month: Option<i32>) -> (PlanInput, Date) {
    let p = Period::of(prev.today, &prev.incomes);
    let mut start = if p.payday1 > prev.today { p.payday1 } else { prev.today + Duration::days(30) };
    // The funding forecast budgets all income sources together. Advance the goals
    // once per money month, even when several paydays fall in that same month.
    if let Some(last) = after_month {
        if prev.incomes.is_empty() {
            start = first_of_month(last + 1);
        }
        while super::budget::money_month_for(prev, start) <= last {
            start = Period::of(start, &prev.incomes).payday1;
        }
    }
    let after = Period::of(start, &prev.incomes).payday1;
    let money_starts = first_of_month(super::budget::money_month_for(prev, start));
    let today = if money_starts > start && money_starts < after { money_starts } else { start };
    let month = super::budget::money_month_for(prev, start);
    (advance(prev, goals, today, month), start)
}

pub(super) fn advance(prev: &PlanInput, goals: &[GoalPlan], today: Date, month: i32) -> PlanInput {
    let mut next = prev.clone();
    next.today = today;
    if let Some(dates) = &mut next.dates {
        next.partner.contribution = super::input::Contribution::Received; // forecast assumes scheduled income
        dates.carry = 0;
        dates.spent = 0;
    }
    next.groceries = Default::default();
    next.rollover = Default::default();
    next.allocation = Default::default();
    next.bank_rows.clear();
    next.questions.clear();
    next.answers.clear();
    next.before_answers.clear();
    next.answered_bills.clear();
    next.balance_checks.clear();
    next.tapped.clear();
    next.take_backs.clear();
    // What the jar gave out was made good in the period it was owed from (`treat_jar::committed`).
    next.treat.sweeps.clear();
    next.treat.draws.clear();
    next.dated = Default::default();
    for g in &mut next.goals {
        let held = match goals.iter().find(|p| p.id == g.id) {
            // What it holds (net of draws), plus what the period still had to put in: the share
            // less what its move already brought.
            Some(p) => {
                g.by = p.effective_deadline;
                let still = p.this_month_paise.saturating_sub(g.moved_this_period().max(0)).max(0);
                p.saved_paise.saturating_add(still).min(g.target.max(p.saved_paise))
            }
            None => g.saved,
        };
        // S3-R22: a repeating envelope full and past its date is bought, as "Bought" does: it holds
        // nothing again and its date moves on by its repeat (from today when that is still behind).
        let held = match (g.repeat_months, g.by) {
            (Some(r), Some(by)) if (g.bucket == GoalBucket::Wants || (g.to_buy && !g.safety_net)) && r > 0 && held >= g.target && month_index(by) < month => {
                let on = |d: Date| {
                    let (y, m) = add_months(d.year(), d.month(), r as i32);
                    clamped(y, m, d.day())
                };
                let moved = on(by);
                g.by = Some(if month_index(moved) < month { on(today) } else { moved });
                0
            }
            _ => held,
        };
        (g.saved, g.saved_before, g.taken_back) = (held, held, 0);
        g.draws.clear();
        g.skipped = next.future_goal_skips.iter().any(|(id, m)| *m == month && *id == g.id);
        g.bought = false;
    }
    next
}

/// What card EMIs still running in money month `month` take.
pub fn emis_in(input: &PlanInput, month: i32) -> i64 {
    input.emis.iter().map(|e| emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, month).0.max(0)).fold(0i64, i64::saturating_add)
}

fn month_ahead(input: &PlanInput, budget: &Budget, start: Date, month: i32, emis: i64) -> MonthAhead {
    let personal = budget.personal.paise;
    let room = i128::from(personal.saturating_sub(emis).max(0)) * i128::from(SAVE_UP_SHARE_BPS) / 10_000;
    let priority = |id: &str| input.goals.iter().find(|g| g.id == id).map_or(0, |g| g.priority);
    MonthAhead {
        start,
        month,
        label: super::calendar::month_money_label(month),
        personal_paise: personal,
        emis_paise: emis,
        room_paise: (room as i64).min(super::planning::capacity(budget,&input.planning,0).saturating_sub(emis).max(0)),
        balance_paise: super::planning::budget_balance(budget),
        stressed_paise: super::planning::capacity(budget,&input.planning,2000).saturating_sub(emis),
        envelopes: budget
            .goals
            .iter()
            .filter(|g| g.bucket == GoalBucket::Wants)
            .map(|g| (g.id.clone(), g.name.clone(), priority(&g.id), g.this_month_paise))
            .collect(),
    }
}

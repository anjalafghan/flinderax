//! The month review (Stage 5, Task 6): one finished pay period said in money in and money out,
//! built from a plan as at the period's last day. Pure: the plan, its input and the period's days
//! come in, the figures and their sentences go out. Balances are never shown (a past-day replay
//! starts from today's base, P20); only flows are read. Good news comes first.

use std::collections::HashMap;

use serde::Serialize;
use time::Date;

use crate::rules::ingest::format_inr;
use crate::rules::money::{
    calendar::month_name,
    input::PlanInput,
    spending::{spend_amount, spend_seen},
    Plan,
};

/// What one goal took in the period and where it stands as at the period's last day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GoalStep {
    pub name: String,
    pub added_paise: i64,
    pub saved_paise: i64,
    pub target_paise: i64,
}

/// One spending category and what went on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CategoryAmount {
    pub category: String,
    pub paise: i64,
}

/// The same figures for the period before, to say what changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct ReviewBefore {
    pub income_paise: i64,
    pub spent_paise: i64,
    pub dates_spent_paise: Option<i64>,
    pub moved_to_savings_paise: i64,
}

/// One finished pay period, `start` to `end` (both days included).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct MonthReview {
    #[ts(type = "string")]
    pub start: Date,
    #[ts(type = "string")]
    pub end: Date,
    /// What actually came in: the period's own-account credits filed as income.
    pub income_paise: i64,
    /// What the plan expected to come in (`Planned`).
    pub planned_income_paise: i64,
    pub spent_paise: i64,
    pub allowance_paise: i64,
    pub dates_spent_paise: Option<i64>,
    pub dates_allowance_paise: Option<i64>,
    pub moved_to_savings_paise: i64,
    pub planned_move_paise: i64,
    pub goals: Vec<GoalStep>,
    pub good_weeks: i64,
    pub weeks: i64,
    /// The five categories most was spent on, biggest first.
    pub top: Vec<CategoryAmount>,
    pub sentences: Vec<String>,
    /// `None` when nothing was recorded before it.
    pub before: Option<ReviewBefore>,
    #[ts(type = "string | null")]
    pub previous: Option<Date>,
    #[ts(type = "string | null")]
    pub next: Option<Date>,
}

/// "30 Nov".
fn day_month(d: Date) -> String {
    format!("{} {}", d.day(), &month_name(d.month())[..3])
}

/// The sentences, good news first (stable within each kind).
pub fn sentences(r: &MonthReview) -> Vec<String> {
    let mut good = Vec::new();
    let mut rest = Vec::new();
    if r.allowance_paise > 0 || r.spent_paise > 0 {
        if r.spent_paise <= r.allowance_paise {
            good.push(format!("You spent {} of your {}: {} to spare.", format_inr(r.spent_paise), format_inr(r.allowance_paise), format_inr(r.allowance_paise - r.spent_paise)));
        } else {
            let again = r.end.next_day().map_or_else(|| day_month(r.end), day_month);
            rest.push(format!("You spent {}, {} over your {}; the new allowance started on {again}.", format_inr(r.spent_paise), format_inr(r.spent_paise - r.allowance_paise), format_inr(r.allowance_paise)));
        }
    }
    if r.planned_move_paise > 0 || r.moved_to_savings_paise > 0 {
        if r.moved_to_savings_paise >= r.planned_move_paise {
            good.push(format!("{} went to savings, all of the plan.", format_inr(r.moved_to_savings_paise)));
        } else {
            rest.push(format!("{} of {} went to savings; the rest is in this period's move.", format_inr(r.moved_to_savings_paise), format_inr(r.planned_move_paise)));
        }
    }
    if r.weeks > 0 {
        let line = format!("{} good {} of {}.", r.good_weeks, if r.good_weeks == 1 { "week" } else { "weeks" }, r.weeks);
        if r.good_weeks > 0 { good.push(line) } else { rest.push(line) }
    }
    good.extend(rest);
    good
}

/// What actually came in during `from..=to`: the own-account credits the bank rows file as income
/// (the category every credit gets unless it is a refund, a transfer or other own money; a CRED
/// pass-through pair is never income, `income::is_card_payment_credit`). Late, short or extra pay
/// is what it was.
pub fn income_received(input: &PlanInput, from: Date, to: Date) -> i64 {
    input
        .bank_rows
        .iter()
        .filter(|r| !r.debit && !r.pass_through && r.category == "income" && r.on >= from && r.on <= to)
        .map(|r| r.amount)
        .fold(0i64, i64::saturating_add)
}

/// "eating_out" -> "Eating out"; nothing -> "Uncategorized".
fn label(category: &str) -> String {
    let text = category.trim().replace('_', " ");
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => "Uncategorized".into(),
    }
}

/// What most of the period's spending went on: the rows `spend_seen` counts against the allowance
/// (a fixed payment's own debit, a spread payment's part and pass-through rows are not spending),
/// grouped by category, the biggest five. A category a refund brought to nothing is left out.
pub fn top_categories(input: &PlanInput, from: Date, to: Date) -> Vec<CategoryAmount> {
    let seen = spend_seen(input, from, to);
    let covered: HashMap<&str, i64> = seen.covered.iter().map(|(t, c)| (t.as_str(), *c)).collect();
    let answered: Vec<&str> = input.answered_bills.iter().map(|a| a.txn_id.as_str()).collect();
    let mut by: HashMap<String, i64> = HashMap::new();
    for r in &input.bank_rows {
        let spend = r.spends && (r.debit || r.category == "refund");
        if r.pass_through || !spend || r.on < from || r.on > to || answered.contains(&r.txn_id.as_str()) || seen.matched.contains(&r.txn_id) {
            continue;
        }
        let amount = spend_amount(r, covered.get(r.txn_id.as_str()).copied().unwrap_or(0));
        let e = by.entry(label(&r.category)).or_default();
        *e = e.saturating_add(amount);
    }
    let mut out: Vec<CategoryAmount> = by.into_iter().filter(|(_, p)| *p > 0).map(|(category, paise)| CategoryAmount { category, paise }).collect();
    out.sort_by(|a, b| b.paise.cmp(&a.paise).then_with(|| a.category.cmp(&b.category)));
    out.truncate(5);
    out
}

/// The period `start..=end` in the four figures a later one is set against.
pub fn before(input: &PlanInput, plan: &Plan, start: Date, end: Date) -> ReviewBefore {
    ReviewBefore {
        income_paise: income_received(input, start, end),
        spent_paise: plan.spending.spent_paise,
        dates_spent_paise: plan.spending.dates.map(|d| d.spent_paise),
        moved_to_savings_paise: input.allocation.moved,
    }
}

/// The review of the period `start..=end` from `plan`, the plan of `input` as at `end`. `goals`
/// are the period's goal steps (read from the contributions), `previous`/`next` the neighbouring
/// periods' starts.
pub fn review(input: &PlanInput, plan: &Plan, start: Date, end: Date, goals: Vec<GoalStep>, previous: Option<Date>, next: Option<Date>) -> MonthReview {
    let results: Vec<_> = input.week.results.iter().filter(|w| w.week_start >= start && w.week_start <= end).collect();
    let mut r = MonthReview {
        start,
        end,
        income_paise: income_received(input, start, end),
        planned_income_paise: plan.budget.income_paise,
        spent_paise: plan.spending.spent_paise,
        allowance_paise: plan.spending.allowance_paise,
        dates_spent_paise: plan.spending.dates.map(|d| d.spent_paise),
        dates_allowance_paise: plan.spending.dates.map(|d| d.allowance_paise),
        moved_to_savings_paise: input.allocation.moved,
        planned_move_paise: plan.budget.allocation_paise,
        goals,
        good_weeks: results.iter().filter(|w| w.good).count() as i64,
        weeks: results.len() as i64,
        top: top_categories(input, start, end),
        sentences: Vec::new(),
        before: None,
        previous,
        next,
    };
    r.sentences = sentences(&r);
    r
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;

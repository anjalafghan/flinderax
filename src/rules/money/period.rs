//! The current pay period and what is said about it: days left, the money labels, the heads-up for
//! the next period, planned dates, the status colour and paying a shortfall back. Ported from the
//! old `planner/mod.rs` (`Period`, `next_period_of`, `planned_of`, `status_of`, `recovery_of`).

use serde::Serialize;
use time::Date;

use super::calendar::{commitment_dates, day_in_month_offset, money_label, next_after, occurrences, pay_period};
use super::input::{IncomeIn, PlanInput};

/// The current pay period in days: how much is left of it, for prorating a monthly figure.
#[derive(Debug, Clone, Copy)]
pub struct Period {
    pub start: Date,
    pub payday1: Date,
    pub payday2: Date,
    pub days_left: i64,
    pub days_total: i64,
}

impl Period {
    pub fn of(today: Date, incomes: &[IncomeIn]) -> Self {
        let p = pay_period(today, incomes);
        Period {
            start: p.start,
            payday1: p.payday1,
            payday2: p.payday2,
            days_total: (p.payday1 - p.start).whole_days().max(1),
            days_left: (p.payday1 - today).whole_days().max(1),
        }
    }

    /// The part of a monthly figure for the days left.
    pub fn prorate(&self, monthly: i64) -> i64 {
        scale(monthly, self.days_left, self.days_total)
    }
}

/// `amount * num / den` without overflow, clamped into i64 (`den > 0`).
pub fn scale(amount: i64, num: i64, den: i64) -> i64 {
    (i128::from(amount) * i128::from(num) / i128::from(den.max(1))).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Green,
    Yellow,
    Red,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NextIncome {
    pub label: String,
    #[ts(type = "string")]
    pub arrives: Date,
}

/// The pay period as the plan says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PeriodOut {
    /// The last payday (the key for this period's allocation in the ledger).
    #[ts(type = "string")]
    pub start: Date,
    /// The next payday: the safe number covers today up to this date.
    #[ts(type = "string")]
    pub until: Date,
    pub days_left: i64,
    /// "October money".
    pub label: Option<String>,
    pub next_income: Option<NextIncome>,
}

/// How to pay back a shortfall in small monthly chunks instead of breaking an FD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Recovery {
    pub owed_paise: i64,
    pub months: i64,
    pub per_month_paise: i64,
}

/// What the next pay period already has to cover, shown as a heads-up only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NextPeriod {
    pub label: String,
    #[ts(type = "string")]
    pub arrives: Date,
    pub income_paise: i64,
    pub committed_paise: i64,
    pub left_paise: i64,
}

/// Money already earmarked out of Safe to Spend: planned dates. It is not taken off the number;
/// it is said beside it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct Planned {
    pub total_paise: i64,
    pub items: Vec<PlannedItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct PlannedItem {
    /// `date`
    pub kind: &'static str,
    pub label: String,
    pub amount_paise: i64,
    #[ts(type = "string | null")]
    pub on: Option<Date>,
}

/// Planned dates still to come, soonest first.
pub fn planned_of(input: &PlanInput) -> Planned {
    let today = input.today;
    let mut items: Vec<PlannedItem> = input
        .planned_dates
        .iter()
        .filter(|d| d.date >= today && d.amount > 0)
        .map(|d| PlannedItem { kind: "date", label: d.label.clone(), amount_paise: d.amount, on: Some(d.date) })
        .collect();
    items.sort_by_key(|i| (i.on.is_none(), i.on));
    let total_paise = items.iter().map(|i| i.amount_paise).fold(0i64, i64::saturating_add);
    Planned { total_paise, items }
}

/// Green only when you are on plan: money left for the week and not over your own allowance.
pub fn status_of(per_week: i64, safe: i64, overspend: i64, green_per_week: i64) -> Status {
    if per_week >= green_per_week && overspend == 0 {
        Status::Green
    } else if safe > 0 {
        Status::Yellow
    } else {
        Status::Red
    }
}

/// What is missing this month: cash that can't cover the fixed payments and card money, plus
/// savings that can't be funded or were skipped, paid back over a few months.
pub fn recovery_of(input: &PlanInput, free_before_top_up: i64, alloc_unfunded: i64) -> Option<Recovery> {
    let short_by = free_before_top_up.saturating_neg().max(0);
    let owed = short_by.saturating_add(alloc_unfunded).saturating_add(input.allocation.skipped);
    let months = input.settings.recovery_months.max(1);
    (owed > 0).then(|| Recovery { owed_paise: owed, months, per_month_paise: owed.saturating_add(months - 1) / months })
}

/// The labels and the heads-up for the next period, from the next payday.
pub fn next_period_of(input: &PlanInput, period: &Period) -> (Option<NextIncome>, Option<String>, Option<NextPeriod>) {
    let next_pay = input.incomes.iter().map(|i| (next_after(i.day, input.today), i)).min_by_key(|(d, _)| *d);
    let Some((p1, src)) = next_pay else { return (None, None, None) };
    let from = input.settings.household.pays_next_month_from_day;
    let label = |d: Date| money_label(d, from);
    if super::calendar::cutover(&input.incomes).is_some_and(|c| input.today >= c.bridge_start) {
        let current = super::budget::money_month_for(input, period.start);
        let income = input.incomes.iter().map(|i| i.amount).fold(0i64, i64::saturating_add);
        let committed = input.commitments.iter().flat_map(|c| {
            commitment_dates(c, period.payday1, period.payday2).into_iter().map(move |day| input.still_due(c, day))
        }).fold(0i64, i64::saturating_add);
        return (
            Some(NextIncome { label: label(p1), arrives: p1 }),
            Some(super::calendar::month_money_label(current)),
            Some(NextPeriod { label: super::calendar::month_money_label(current + 1), arrives: period.payday1, income_paise: income,
                committed_paise: committed, left_paise: income.saturating_sub(committed) }),
        );
    }
    let income_in = input
        .incomes
        .iter()
        .map(|i| (occurrences(i.day, p1, period.payday2).len() as i64).saturating_mul(i.amount))
        .fold(0i64, i64::saturating_add);
    let committed = input
        .commitments
        .iter()
        .map(|c| commitment_dates(c, p1, period.payday2).into_iter().map(|d| input.still_due(c, d)).fold(0i64, i64::saturating_add))
        .fold(0i64, i64::saturating_add);
    (
        Some(NextIncome { label: label(p1), arrives: p1 }),
        Some(label(day_in_month_offset(p1, -1, src.day))),
        Some(NextPeriod {
            label: label(p1),
            arrives: p1,
            income_paise: income_in,
            committed_paise: committed,
            left_paise: income_in.saturating_sub(committed),
        }),
    )
}

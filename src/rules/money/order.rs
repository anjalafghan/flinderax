//! The month in order: where every rupee of the pay goes, step by step, and whether each step has
//! happened yet. Cards, bills, fixed investments, Dates, personal spending, then the reserve.
//! Each step says its amount and its state, so the order is something you can check
//! off rather than remember.
//!
//! Pure: the engine's own figures in, the steps out. Ported from the old `planner/order.rs`.

use serde::Serialize;
use time::Date;

use super::budget::Budget;
use super::calendar::{commitment_dates, short_date};
use super::cash::Cash;
use super::how::format_inr;
use super::input::{Accounts, Bucket, CommitmentIn, PlanInput};
use super::period::Period;
use super::spending::{dates_allowance, SpendSeen};

/// One step of the month.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct Step {
    /// `save` | `invest` | `needs` | `wants` | `dates` | `cards` | `spend`
    pub key: &'static str,
    pub title: &'static str,
    pub amount_paise: i64,
    /// `done` (it has happened), `todo` (still to do, not late), `late` (its day has passed and the
    /// bank has not shown it), `ok` (a pot with money left), `over` (a pot spent past its budget).
    pub status: &'static str,
    pub detail: String,
}

/// The Dates part this month: your share of the Dates budget plus the partner's spending money,
/// what has gone on dates, and what is left. Planned dates are said, not taken off.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct DatesPot {
    pub budget_paise: i64,
    pub partner_paise: i64,
    pub your_budget_paise: i64,
    pub spent_paise: i64,
    pub planned_paise: i64,
    pub left_paise: i64,
}

pub fn dates_pot(input: &PlanInput) -> Option<DatesPot> {
    let d = input.dates?;
    let (yours, all) = dates_allowance(input)?;
    let planned = input.planned_dates.iter().filter(|p| p.date >= input.today).map(|p| p.amount.max(0)).fold(0i64, i64::saturating_add);
    Some(DatesPot {
        budget_paise: all,
        partner_paise: all.saturating_sub(d.carry.max(0)).saturating_sub(yours).saturating_sub(input.partner.fronted()).max(0),
        your_budget_paise: yours.saturating_add(input.partner.fronted()),
        spent_paise: d.spent,
        planned_paise: planned,
        left_paise: all.saturating_sub(d.spent),
    })
}

/// The fixed payments of one bucket that leave the spending account this period, with whether each
/// has been seen paid and, for one paid in bits through the month, what is paid so far.
type Row<'a> = (&'a CommitmentIn, Date, bool, Option<i64>);

fn from_spending<'a>(input: &'a PlanInput, accts: &Accounts, period: &Period, seen: &SpendSeen, bucket: Bucket) -> Vec<Row<'a>> {
    input
        .commitments
        .iter()
        .filter(|c| c.bucket == bucket && !accts.paid_from_reserve(c) && c.account_id.is_some())
        .flat_map(|c| {
            let paid = seen.paid.contains(&c.id);
            let spread = seen.spread_of(c);
            // A due date answered as paid from the reserve is not to pay again (S2-R16).
            commitment_dates(c, period.start, period.payday1).into_iter().filter(|d| input.still_due(c, *d) > 0).map(move |d| (c, d, paid, spread))
        })
        .collect()
}

fn bills_step(key: &'static str, title: &'static str, rows: &[Row], today: Date, extra: Option<String>) -> Option<Step> {
    if rows.is_empty() && extra.is_none() {
        return None;
    }
    let amount = rows.iter().map(|(c, ..)| c.amount).fold(0i64, i64::saturating_add);
    // One paid in bits through the month is never late: it is under way until the period ends.
    let status = if rows.iter().all(|(_, _, paid, _)| *paid) {
        "done"
    } else if rows.iter().any(|(_, d, paid, spread)| !paid && spread.is_none() && *d < today) {
        "late"
    } else {
        "todo"
    };
    let mut parts: Vec<String> = rows
        .iter()
        .map(|(c, d, paid, spread)| match (paid, spread) {
            (true, _) => format!("{} {} paid", c.label, format_inr(c.amount)),
            (false, Some(so_far)) => format!("{} {} of {} so far", c.label, format_inr(*so_far), format_inr(c.amount)),
            (false, None) => format!("{} {} due {}", c.label, format_inr(c.amount), short_date(*d)),
        })
        .collect();
    parts.extend(extra);
    Some(Step { key, title, amount_paise: amount, status: if rows.is_empty() { "done" } else { status }, detail: parts.join(" · ") })
}

/// The card bills: what the cards owe (the bill due and the one building up), what is already in
/// the reserve for them, and what to move. Card spends lower Safe to Spend the day the bank's SMS
/// arrives; this step is the other half, moving that money to where the bill is paid from.
fn cards_step(input: &PlanInput, accts: &Accounts) -> Option<Step> {
    if !accts.have_reserve() || input.cards.is_empty() {
        return None;
    }
    let bills = super::cash::CardBills::of(&input.cards);
    let (owed, covered, to_move) = (bills.total, bills.covered, bills.uncovered);
    let late = input.cards.iter().any(|c| c.due_now > c.due_covered && c.due_date.is_some_and(|d| d <= input.today));
    let rn = accts.reserve.first().map_or("the reserve", |a| a.name.as_str());
    let spent = input.cards.iter().filter_map(|c| c.spent_this_period).fold(0i64, i64::saturating_add);
    let spent_note = if spent > 0 { format!(" ({} spent on them this pay period)", format_inr(spent)) } else { String::new() };
    Some(Step {
        key: "cards",
        title: "Card bills",
        amount_paise: owed,
        status: if to_move == 0 { "done" } else if late { "late" } else { "todo" },
        detail: if to_move == 0 {
            format!("{} owed on the cards{spent_note}, all of it already in {rn}", format_inr(owed))
        } else {
            format!("{} owed on the cards{spent_note}; {} already in {rn}, move {} more", format_inr(owed), format_inr(covered), format_inr(to_move))
        },
    })
}

/// What the steps are worked out from.
pub struct StepsIn<'a> {
    pub input: &'a PlanInput,
    pub period: &'a Period,
    pub accts: &'a Accounts<'a>,
    pub budget: &'a Budget,
    pub cash: &'a Cash,
    pub seen: &'a SpendSeen,
    pub pot: Option<&'a DatesPot>,
}

pub fn steps(s: &StepsIn) -> Vec<Step> {
    let StepsIn { input, period, accts, budget, cash, seen, pot } = *s;
    let today = input.today;
    let mut out = Vec::new();
    out.extend(cards_step(input, accts));
    out.extend(bills_step("needs", "Needs", &from_spending(input, accts, period, seen, Bucket::Needs), today, None));

    // The move also puts back what "Just spending" took from the reserve (S5-R1).
    let to_move = budget.allocation_paise.saturating_add(cash.myself_back);
    let mut reserve_step = None;
    if accts.have_reserve() && to_move > 0 {
        let moved = input.allocation.moved.saturating_add(input.allocation.skipped);
        let left = to_move.saturating_sub(moved).max(0);
        let rn = accts.reserve.first().map_or("the reserve", |a| a.name.as_str());
        let parts = match cash.myself_back {
            0 => allocation_parts(budget),
            back => format!("{} + your own spending paid from {rn} {}", allocation_parts(budget), format_inr(back)),
        };
        reserve_step = Some(Step {
            key: "save",
            title: "Save",
            amount_paise: to_move,
            status: if left > 0 {
                "todo"
            } else if input.allocation.skipped > 0 {
                "late"
            } else {
                "done"
            },
            detail: if left == 0 && input.allocation.skipped > 0 {
                format!(
                    "{} moved to {rn}, {} skipped: Joy plans to make it up over the next months",
                    format_inr(input.allocation.moved),
                    format_inr(input.allocation.skipped)
                )
            } else if left == 0 {
                format!("Moved to {rn}: {parts}")
            } else {
                format!("{} still to move to {rn} ({parts})", format_inr(left))
            },
        });
    }
    out.extend(bills_step("invest", "Invest", &from_spending(input, accts, period, seen, Bucket::Savings), today, None));
    out.extend(bills_step("dates_saved", "Saved for dates", &from_spending(input, accts, period, seen, Bucket::Dates), today, None));
    let set_aside = (budget.wants_set_aside_paise > 0).then(|| format!("{} set aside for yearly wants with the move", format_inr(budget.wants_set_aside_paise)));
    out.extend(bills_step("wants", "Wants", &from_spending(input, accts, period, seen, Bucket::Wants), today, set_aside));
    if let Some(p) = pot {
        out.push(Step {
            key: "dates",
            title: "Dates",
            amount_paise: p.budget_paise,
            status: if p.left_paise >= 0 { "ok" } else { "over" },
            detail: if p.planned_paise > p.left_paise && p.left_paise >= 0 {
                // Plans are said, never taken off: say plainly when they won't fit.
                format!(
                    "{} left of {}, but {} is planned: {} more than is left",
                    format_inr(p.left_paise),
                    format_inr(p.budget_paise),
                    format_inr(p.planned_paise),
                    format_inr(p.planned_paise - p.left_paise)
                )
            } else if p.left_paise >= 0 {
                format!("{} left of {} ({} spent, {} of it planned)", format_inr(p.left_paise), format_inr(p.budget_paise), format_inr(p.spent_paise), format_inr(p.planned_paise))
            } else {
                format!("{} over {} ({} spent, {} planned)", format_inr(-p.left_paise), format_inr(p.budget_paise), format_inr(p.spent_paise), format_inr(p.planned_paise))
            },
        });
    }
    out.push(Step {
        key: "spend",
        title: "Spend",
        amount_paise: cash.safe,
        status: if cash.safe > 0 { "ok" } else { "over" },
        detail: format!("Safe to spend until {}", short_date(period.payday1)),
    });
    out.extend(reserve_step);
    out
}


/// The move, itemised: plain savings, the bills' shares, then each goal by name ("savings ₹17,901
/// + yearly bills ₹3,758 + Shoes ₹1,000"). Parts that are zero are left out.
pub fn allocation_parts(b: &Budget) -> String {
    let fixed = [("card EMIs", b.card_emis_paise), ("savings", b.plain_savings_paise), ("yearly bills", b.reserve_needs_paise), ("wants set aside", b.wants_set_aside_paise)]
        .into_iter()
        .map(|(l, v)| (l.to_string(), v));
    let goals = b.goals.iter().filter(|g| !g.keep).map(|g| (g.name.clone(), g.this_month_paise));
    let parts: Vec<String> = fixed.chain(goals).filter(|(_, v)| *v > 0).map(|(l, v)| format!("{l} {}", format_inr(v))).collect();
    if parts.is_empty() { "savings".into() } else { parts.join(" + ") }
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;

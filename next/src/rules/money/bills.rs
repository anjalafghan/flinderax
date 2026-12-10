//! The bills calendar: every fixed payment and card bill due in a window, the upcoming list up to
//! the payday after next, and how far each yearly (or every-few-months) bill's set-aside has got.
//! Ported from the old `planner/bills.rs` and `upcoming_list`.

use serde::Serialize;
use time::Date;

use super::budget::Budget;
use super::calendar::{add_months, commitment_dates, month_index, Freq};
use super::input::{PlanInput, Role};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum BillKind {
    Monthly,
    Yearly,
    /// Every few months (2-11): a perfume every four, a service every six.
    Periodic,
    CardBill,
    /// A date planned in Dates.
    Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Bill {
    #[ts(type = "string")]
    pub date: Date,
    pub label: String,
    pub amount_paise: i64,
    pub kind: BillKind,
    /// Account it's paid from (card bills: the card's pay-from account).
    pub account_id: Option<String>,
    /// Already covered: for a card bill, what was moved to the reserve for it; for a fixed payment,
    /// what answered reserve withdrawals paid toward this due date (S2-R16). A paid due stays listed
    /// with `covered_paise == amount_paise`: what is still to pay is `amount_paise - covered_paise`.
    pub covered_paise: i64,
    /// The fixed payment this is (None for card bills and dates), so it can be put off.
    pub commitment_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SinkingFund {
    pub label: String,
    pub amount_paise: i64,
    #[ts(type = "string")]
    pub due: Date,
    /// What its monthly share has put aside by today since it was last paid, plus money put
    /// toward this due date ahead of the calendar (never past the bill).
    pub saved_paise: i64,
    #[serde(skip)]
    pub account_id: Option<String>,
    #[serde(skip)]
    pub commitment_id: String,
}

/// One thing due before the payday after next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Upcoming {
    #[ts(type = "string")]
    pub date: Date,
    pub label: String,
    pub amount_paise: i64,
    pub kind: &'static str,
}

/// Bills dated in `[from, to)`, soonest first.
pub fn calendar(input: &PlanInput, from: Date, to: Date) -> Vec<Bill> {
    let mut out = Vec::new();
    for c in &input.commitments {
        for date in commitment_dates(c, from, to) {
            out.push(Bill {
                date,
                label: c.label.clone(),
                amount_paise: c.amount,
                // What answered reserve withdrawals already paid toward it (S2-R16).
                covered_paise: input.paid_toward(&c.id, date).min(c.amount),
                kind: match c.freq {
                    Freq::Monthly => BillKind::Monthly,
                    Freq::Yearly => BillKind::Yearly,
                    Freq::Every { .. } => BillKind::Periodic,
                },
                account_id: c.account_id.clone(),
                commitment_id: Some(c.id.clone()),
            });
        }
    }
    for card in &input.cards {
        let bills = [(card.due_date, card.due_now, card.due_covered), (card.next_due_date, card.next_bill_est, card.next_covered)];
        for (date, amount, covered) in bills {
            if let Some(date) = date.filter(|d| *d >= from && *d < to && amount > 0) {
                out.push(Bill {
                    date,
                    label: format!("{} bill", card.name),
                    amount_paise: amount,
                    kind: BillKind::CardBill,
                    account_id: card.pay_from.clone(),
                    covered_paise: covered.clamp(0, amount),
                    commitment_id: None,
                });
            }
        }
    }
    for d in input.planned_dates.iter().filter(|d| d.date >= from && d.date < to && d.amount > 0) {
        out.push(Bill {
            date: d.date,
            label: d.label.clone(),
            amount_paise: d.amount,
            kind: BillKind::Date,
            account_id: None,
            covered_paise: 0,
            commitment_id: None,
        });
    }
    out.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| b.amount_paise.cmp(&a.amount_paise)));
    out
}

/// Everything due from today up to `payday2`, soonest first.
pub fn upcoming(input: &PlanInput, payday2: Date) -> Vec<Upcoming> {
    let today = input.today;
    let mut out: Vec<Upcoming> = Vec::new();
    for c in &input.commitments {
        // A due date answered as paid is not coming up; one partly paid shows what is left (S2-R16).
        for d in commitment_dates(c, today, payday2) {
            let left = input.still_due(c, d);
            if left > 0 {
                out.push(Upcoming { date: d, label: c.label.clone(), amount_paise: left, kind: "commitment" });
            }
        }
    }
    for d in input.planned_dates.iter().filter(|d| d.date >= today && d.date < payday2 && d.amount > 0) {
        out.push(Upcoming { date: d.date, label: d.label.clone(), amount_paise: d.amount, kind: "planned_date" });
    }
    for card in &input.cards {
        if card.due_now > 0 {
            out.push(Upcoming {
                date: card.due_date.map_or(today, |d| d.max(today)),
                label: format!("{} bill", card.name),
                amount_paise: card.due_now,
                kind: "card_due",
            });
        }
        if let (true, Some(d)) = (card.next_bill_est > 0, card.next_due_date)
            && d >= today
            && d < payday2
        {
            out.push(Upcoming { date: d, label: format!("{} next bill (est.)", card.name), amount_paise: card.next_bill_est, kind: "card_bill" });
        }
    }
    out.sort_by_key(|u| u.date);
    out
}

/// Each active yearly or every-few-months bill with a date to come: its next due date and the
/// set-aside so far. A month's share counts once the month is over, or sooner for a bill the
/// reserve pays once this pay period's move has carried the set-asides there.
pub fn sinking_funds(input: &PlanInput, budget: &Budget) -> Vec<SinkingFund> {
    let today = input.today;
    let set_asides = budget.reserve_needs_paise.saturating_add(budget.wants_set_aside_paise);
    let moved_this_month = set_asides > 0 && input.allocation.moved >= set_asides;
    let reserve_ids: Vec<&str> = input.accounts.iter().filter(|a| !a.locked && a.role == Role::Reserve).map(|a| a.id.as_str()).collect();
    let today_mi = month_index(today);
    let mut out: Vec<SinkingFund> = input
        .commitments
        .iter()
        .filter(|c| c.active && c.freq != Freq::Monthly)
        .filter_map(|c| {
            // The next due date not yet paid by answered reserve withdrawals (S2-R16), so a cycle
            // further than the soonest one is looked at.
            let horizon = {
                let (y, m) = add_months(today.year(), today.month(), 13 + i32::try_from(c.freq.period_months()).unwrap_or(12));
                Date::from_calendar_date(y, m, 1).ok()?
            };
            let due = commitment_dates(c, today, horizon).into_iter().find(|d| input.still_due(c, *d) > 0)?;
            let paid = input.paid_toward(&c.id, due);
            // Put off: the saving still runs to the month it was first due.
            let saved_by = match (c.freq, c.waiting_from) {
                (Freq::Every { first, .. }, Some(from)) if today_mi < first => from,
                _ => month_index(due),
            };
            let period = c.freq.period_months();
            // Saving runs for the `period` months before it is due, never from before its start.
            let round_start = saved_by - period as i32;
            let from = c.start_month.map_or(round_start, |s| s.max(round_start));
            let in_reserve = c.account_id.as_deref().is_some_and(|id| reserve_ids.contains(&id));
            let this_month = i64::from(moved_this_month && in_reserve && today_mi >= from);
            let months_saved = (i64::from(today_mi - from).max(0) + this_month).min(period);
            // Money put toward this due date, and (negative) what answered withdrawals drew on it.
            let toward = |drawn: bool| {
                input
                    .bill_set_asides
                    .iter()
                    .filter(|s| s.commitment_id == c.id && s.due == due && (s.amount < 0) == drawn)
                    .map(|s| s.amount)
                    .fold(0i64, i64::saturating_add)
            };
            let calendar = (i128::from(c.amount) * i128::from(months_saved) / i128::from(period)) as i64;
            // Draws come off what it holds, after the cap, so a draw lowers it by exactly its amount.
            // What answers already paid toward this due date lowers what it still needs (S2-R16):
            // the saving keeps its pace and stops at what is left.
            let saved = calendar.saturating_add(toward(false)).min(c.amount).saturating_add(toward(true)).saturating_sub(paid).max(0);
            Some(SinkingFund {
                label: c.label.clone(),
                amount_paise: c.amount.saturating_sub(paid),
                due,
                saved_paise: saved,
                account_id: c.account_id.clone(),
                commitment_id: c.id.clone(),
            })
        })
        .collect();
    out.sort_by_key(|f| f.due);
    out
}

#[cfg(test)]
#[path = "bills_tests.rs"]
mod tests;

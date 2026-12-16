//! Card EMIs as card money (S6-R1). A card EMI is a savings payment paid by a card: its money moves
//! to the card's pay-from account with the savings at payday and is held there as card money until
//! the bill that carries it is paid. Each statement splits into its EMI part (already held) and the
//! card spending (already spent out of wants, to move from the spending account). Pure.

use serde::Serialize;
use time::Date;

use super::calendar::{month_index, monthly_equivalent};
use super::input::{CardIn, CommitmentIn, PlanInput};
use super::period::Period;

/// One statement of a card, split (`CardOut.bill_split`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BillSplit {
    pub total_due_paise: i64,
    /// The EMI instalments on it: held in the pay-from account since payday.
    pub emi_paise: i64,
    /// Everything else: spent out of wants already, to move to the pay-from account.
    pub card_spending_paise: i64,
    /// Already moved for this bill.
    pub already_moved_paise: i64,
    /// Card spending still to move before the due date, never below nothing.
    pub to_move_paise: i64,
    #[ts(type = "string")]
    pub due_date: Date,
}

/// Fills each card's `emi_held` and `bill_emi` from the payments list (the loader calls it once
/// the input is read). Held: this pay period's instalments (its money month's, nothing in a paused
/// month: that month the bill's EMI part comes out of savings), and, while the bill due now is
/// unpaid, the instalments of the month it was billed in (that money came with its own payday).
/// On the bill: every instalment running in the statement's month, paused or not (the bank bills
/// it anyway); one bill carries one month's instalment.
pub fn fill(input: &mut PlanInput) {
    let now = super::budget::period_money_month(&Period::of(input.today, &input.incomes), input);
    let today = input.today;
    let figures: Vec<(i64, i64)> = input
        .cards
        .iter()
        .map(|c| {
            let emis: Vec<&CommitmentIn> = input.commitments.iter().filter(|x| x.active && x.is_card_emi() && x.card_id.as_deref() == Some(c.card_id.as_str())).collect();
            let held_in = |m: i32| emis.iter().map(|x| monthly_equivalent(x, m)).fold(0i64, i64::saturating_add);
            let billed = c.statement_date.map(month_index);
            let on_bill = billed.map_or(0, |m| emis.iter().filter(|x| x.in_range(m)).map(|x| x.amount).fold(0i64, i64::saturating_add));
            let unpaid_bill = billed.filter(|m| *m != now && c.due_now > 0 && c.due_date.is_some_and(|d| d >= today));
            (held_in(now).saturating_add(unpaid_bill.map_or(0, held_in)), on_bill)
        })
        .collect();
    for (c, (held, on_bill)) in input.cards.iter_mut().zip(figures) {
        c.emi_held = held;
        c.bill_emi = on_bill;
    }
}

/// The split of the bill due now. `None` without the card's days (no due date): the screen then
/// asks for them.
pub fn bill_split(c: &CardIn) -> Option<BillSplit> {
    let due_date = c.due_date?;
    let total = c.due_now.max(0);
    let emi = c.bill_emi.clamp(0, total);
    let card_spending = total.saturating_sub(emi);
    let moved = c.due_covered.clamp(0, total);
    Some(BillSplit {
        total_due_paise: total,
        emi_paise: emi,
        card_spending_paise: card_spending,
        already_moved_paise: moved,
        to_move_paise: card_spending.saturating_sub(moved).max(0),
        due_date,
    })
}

#[cfg(test)]
#[path = "card_emis_tests.rs"]
mod tests;

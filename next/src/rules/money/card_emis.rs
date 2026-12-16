//! Card money (S6-R1). Anything a card pays (an EMI, a want, a need, an envelope bought on it) has
//! its money moved to the card's pay-from account at payday (or left there) and held as that card's
//! money until the bill that carries it is paid. Each statement splits into what is held for it (its
//! EMI part, from savings in a paused month, and the payments the card paid) and the card spending
//! (already spent out of wants, to move from the spending account). Pure.

use serde::Serialize;
use time::Date;

use super::calendar::{day_in_month_offset, month_index, monthly_equivalent};
use super::input::{CardIn, CommitmentIn, PlanInput};
use super::period::Period;

/// One statement of a card, split (`CardOut.bill_split`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BillSplit {
    pub total_due_paise: i64,
    /// The EMI instalments on it held in the pay-from account since payday.
    pub emi_paise: i64,
    /// The EMI instalments on it in a paused month: savings in the pay-from account pays them.
    pub emi_from_savings_paise: i64,
    /// The wants, needs and envelopes the card paid on it, held in the pay-from account.
    pub payments_held_paise: i64,
    /// Everything else: spent out of wants already, to move to the pay-from account.
    pub card_spending_paise: i64,
    /// Already moved for this bill.
    pub already_moved_paise: i64,
    /// Card spending still to move before the due date, never below nothing. The card's move asks
    /// exactly this for the bill due now ([`CardFigures::to_move_due`]).
    pub to_move_paise: i64,
    #[ts(type = "string")]
    pub due_date: Date,
}

/// How long an envelope bought on a card without its days is held: a statement cycle and the days
/// to its due date, at most.
pub const BOUGHT_HELD_DAYS: i64 = 50;

/// Fills each card's held card money from the payments list and its envelopes bought on it (the
/// loader calls it once the input is read). The bill due now (while unpaid) is covered by its
/// statement month's money: its EMI instalments (from savings when paused), the wants and needs the
/// card pays that month, and the envelopes bought on it in that statement's cycle. The next bill is
/// covered by this money month's when no statement has carried it yet, and by envelopes bought
/// since the last statement. One bill carries one month's instalment.
pub fn fill(input: &mut PlanInput) {
    let now = super::budget::period_money_month(&Period::of(input.today, &input.incomes), input);
    let today = input.today;
    let figures: Vec<[i64; 4]> = input
        .cards
        .iter()
        .map(|c| {
            let mine: Vec<&CommitmentIn> = input.commitments.iter().filter(|x| x.active && x.card_id.as_deref() == Some(c.card_id.as_str())).collect();
            // Card money of month `m`: what moved for it (EMIs not paused, card-paid wants and needs).
            let emis_held = |m: i32| mine.iter().filter(|x| x.is_card_emi()).map(|x| monthly_equivalent(x, m)).fold(0i64, i64::saturating_add);
            let emis_paused = |m: i32| mine.iter().filter(|x| x.is_card_emi() && x.in_range(m) && x.is_paused(m)).map(|x| x.amount).fold(0i64, i64::saturating_add);
            let payments = |m: i32| mine.iter().filter(|x| !x.is_card_emi()).map(|x| monthly_equivalent(x, m)).fold(0i64, i64::saturating_add);
            let billed = c.statement_date.map(month_index);
            let unpaid = c.due_now > 0 && c.due_date.is_some_and(|d| d >= today);
            let due_month = billed.filter(|_| unpaid);
            let (bought_due, bought_next) = match c.statement_date {
                Some(s) => {
                    let before = day_in_month_offset(s, -1, s.day());
                    let due: i64 = c.bought.iter().filter(|(d, _)| *d > before && *d <= s).map(|(_, a)| *a).sum();
                    let next: i64 = c.bought.iter().filter(|(d, _)| *d > s).map(|(_, a)| *a).sum();
                    (if unpaid { due } else { 0 }, next)
                }
                None => (0, c.bought.iter().filter(|(d, _)| *d <= today && (today - *d).whole_days() <= BOUGHT_HELD_DAYS).map(|(_, a)| *a).sum()),
            };
            let next_month = (billed != Some(now)).then_some(now);
            [
                due_month.map_or(0, emis_held),
                due_month.map_or(0, emis_paused),
                due_month.map_or(0, payments).saturating_add(bought_due),
                next_month.map_or(0, |m| emis_held(m).saturating_add(payments(m))).saturating_add(bought_next),
            ]
        })
        .collect();
    for (c, [emi, paused, payments, next]) in input.cards.iter_mut().zip(figures) {
        c.emi_held_due = emi;
        c.emi_from_savings_due = paused;
        c.payments_held_due = payments;
        c.held_next = next;
    }
}

/// One card's bills as the plan reads them: what is covered, what is held and what is still to move.
/// The bill sheet ([`bill_split`]), the card's move (`actions`), its "to move" (`CardOut`) and the
/// card money earmark (`cash::card_parts`) all read this one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardFigures {
    /// The bill due now: moved for it, held for it (capped at what is left of it), to move.
    pub moved_due: i64,
    pub held_due: i64,
    pub to_move_due: i64,
    /// The bill building up: moved for it, to move beyond what is held for it.
    pub moved_next: i64,
    pub to_move_next: i64,
    /// Card money in the pay-from account: moved, and held (the next bill's in full, whatever the
    /// snapshots show of it yet).
    pub card_money: i64,
}

pub fn figures(c: &CardIn) -> CardFigures {
    let (due, next) = (c.due_now.max(0), c.next_bill_est.max(0));
    let moved_due = c.due_covered.clamp(0, due);
    let moved_next = c.next_covered.clamp(0, next);
    let open_due = due - moved_due;
    let held_due = c.emi_held_due.saturating_add(c.emi_from_savings_due).saturating_add(c.payments_held_due).clamp(0, open_due);
    let held_next = c.held_next.max(0);
    CardFigures {
        moved_due,
        held_due,
        to_move_due: open_due - held_due,
        moved_next,
        to_move_next: (next - moved_next).saturating_sub(held_next).max(0),
        card_money: moved_due.saturating_add(moved_next).saturating_add(held_due).saturating_add(held_next),
    }
}

/// The split of the bill due now. `None` without the card's days (no due date): the screen then
/// asks for them.
pub fn bill_split(c: &CardIn) -> Option<BillSplit> {
    let due_date = c.due_date?;
    let f = figures(c);
    let total = c.due_now.max(0);
    let emi = c.emi_held_due.clamp(0, total);
    let from_savings = c.emi_from_savings_due.clamp(0, total - emi);
    let payments = c.payments_held_due.clamp(0, total - emi - from_savings);
    Some(BillSplit {
        total_due_paise: total,
        emi_paise: emi,
        emi_from_savings_paise: from_savings,
        payments_held_paise: payments,
        card_spending_paise: total - emi - from_savings - payments,
        already_moved_paise: f.moved_due,
        to_move_paise: f.to_move_due,
        due_date,
    })
}

#[cfg(test)]
#[path = "card_emis_tests.rs"]
mod tests;

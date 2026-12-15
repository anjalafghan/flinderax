//! The week's card spending (S4-R10, S4-R12) and the pay periods a week's rows fall in (S4-R9).
//! Pure.
//!
//! A week's card spending is the card charges dated in that week, each counted the month's way
//! (`spend_amount`: a debit that counts against the allowance; a refund takes off; a payment to the
//! card never counts). The month itself counts a card from its bank-app snapshots
//! (`card_spend::spent_for_card`), so whatever the charges miss (a purchase with no text, a
//! cashback) is the residual between the two: when a snapshot (only a snapshot's day, S4-R17)
//! shows more than the charges so far,
//! the difference goes to the week of that snapshot; when it shows less (a bill paid before its due
//! day, a cashback with no row, a charge shown before its row) nothing is ever taken off a week
//! (S4-R16). No week's card spending is below 0: a refund row's excess is dropped at the end of its
//! own week, never carried into the next (S4-R18). So over a whole pay period the weeks add up to at
//! least the month's card spend, read on its last day (S4-R10, S4-R16): never more optimistic.

use std::collections::BTreeMap;

use time::{Date, Duration};

use crate::rules::dates::week_start_of;
use crate::rules::money::card_spend::CardSnaps;
use crate::rules::money::input::IncomeIn;
use crate::rules::money::period::Period;

/// Pay periods as `(first day, last day)`, oldest first, from the one holding `from` to the
/// current one (whose last day is `today`), each as `Period::of` gives it on its own days.
pub fn periods(today: Date, incomes: &[IncomeIn], from: Date) -> Vec<(Date, Date)> {
    let mut out = vec![(Period::of(today, incomes).start.min(today), today)];
    // A person with no income has a period a day; a few years of days is the most a window holds.
    for _ in 0..2_000 {
        let (start, _) = out[out.len() - 1];
        if start <= from {
            break;
        }
        let before = start - Duration::days(1);
        out.push((Period::of(before, incomes).start.min(before), before));
    }
    out.reverse();
    out
}

/// One card for the week: its snapshots and its charges (day, amount counted the month's way).
#[derive(Debug, Clone, Default)]
pub struct CardWeekIn {
    pub snaps: CardSnaps,
    pub charges: Vec<(Date, i64)>,
}

/// The cards' spending over `periods` ([`periods`]), as
/// `(day, amount)` with one entry per week of a period (keyed by the later of the week's start and
/// the period's start; weeks start on `week_start_day`), none below 0. See the module docs.
/// A card with no snapshot by the end of a period counts nothing in it, as in the month.
pub fn card_days(cards: &[CardWeekIn], periods: &[(Date, Date)], week_start_day: i64) -> Vec<(Date, i64)> {
    let mut out = Vec::new();
    for &(start, last) in periods {
        let mut raw: BTreeMap<Date, i64> = BTreeMap::new();
        for card in cards.iter().filter(|c| c.snaps.snaps.first().is_some_and(|s| s.date <= last)) {
            let (mut charged, mut shown) = (0i64, 0i64);
            let mut d = start;
            while d <= last {
                let today_charged = card.charges.iter().filter(|(on, _)| *on == d).map(|(_, a)| *a).fold(0i64, i64::saturating_add);
                charged = charged.saturating_add(today_charged);
                // Only a snapshot's day reveals anything (S4-R17): a refund row the snapshots haven't
                // shown yet is not a residual, nor a bill added back on its due day before a
                // snapshot shows it paid. And the period's last day, so the weeks never add up to
                // less than the month.
                let snapped = card.snaps.snaps.iter().any(|s| s.date == d);
                let residual = card.snaps.spent_on(start, d).saturating_sub(charged);
                let mut add = today_charged;
                if (snapped || d == last) && residual > shown {
                    add = add.saturating_add(residual - shown);
                    shown = residual;
                }
                *raw.entry(d).or_default() += add;
                d += Duration::days(1);
            }
        }
        let mut weeks: BTreeMap<Date, i64> = BTreeMap::new();
        for (d, a) in raw {
            *weeks.entry(week_start_of(d, week_start_day).max(start)).or_default() += a;
        }
        // S4-R18: a week below 0 (a refund bigger than its charges) reads 0; the excess is dropped
        // there, so a refund never lowers a later week.
        out.extend(weeks.into_iter().filter(|(_, a)| *a > 0));
    }
    out
}

/// The cards' spending in `[from, to]` (from [`card_days`]).
pub fn card_spent(card_days: &[(Date, i64)], from: Date, to: Date) -> i64 {
    card_days.iter().filter(|(d, _)| *d >= from && *d <= to).map(|(_, a)| *a).fold(0i64, i64::saturating_add)
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;

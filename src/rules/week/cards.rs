//! The week's card spending (S4-R10, S4-R12) and the pay periods a week's rows fall in (S4-R9).
//! Pure.
//!
//! Within a period, use the dated purchases and refunds for each card with a purchase in it.
//! A card without one (no rows, or a refund alone) falls back to snapshot movements, which hold
//! the refund already: the same choice as the month's (`CardEvidence::net`). A refund cannot
//! create a negative week.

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
/// A dated purchase counts even when the card has no snapshot.
pub fn card_days(cards: &[CardWeekIn], periods: &[(Date, Date)], week_start_day: i64) -> Vec<(Date, i64)> {
    let mut out = Vec::new();
    for &(start, last) in periods {
        let mut raw: BTreeMap<Date, i64> = BTreeMap::new();
        for card in cards {
            let rows = || card.charges.iter().filter(|(day, _)| (start..=last).contains(day));
            let bought = rows().any(|&(_, amount)| amount > 0);
            if bought {
                for &(day, amount) in rows() {
                    let value = raw.entry(day).or_default();
                    *value = value.saturating_add(amount);
                }
            }
            if bought || card.snaps.snaps.first().is_none_or(|s| s.date > last) { continue; }
            let mut shown = 0;
            for day in card.snaps.snaps.iter().map(|s|s.date).filter(|d| (start..=last).contains(d)).chain([last]) {
                let estimate = card.snaps.spent_on(start, day);
                if estimate > shown {
                    *raw.entry(day).or_default() += estimate - shown;
                    shown = estimate;
                }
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

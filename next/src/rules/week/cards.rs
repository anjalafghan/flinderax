//! The week's card spending, read the month's way (S4-R10), and the pay periods a week's rows fall
//! in (S4-R9). Pure.
//!
//! The month counts a card's spending from its bank-app snapshots (`card_spend::spent_for_card`:
//! exposure since the period's baseline plus the bills paid in between), never from card rows. So
//! the week takes the same figure as it read day by day: on each day, how much the month's card
//! figure for that day's pay period moved since the day before (0 before the period starts). Over a
//! whole pay period these add up to the month's card spend, so the weeks of a period never read
//! more optimistic than the month (a week can read a cashback, or a bill assumed paid on its due
//! day, as the month does).

use time::{Date, Duration};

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

/// The change in the cards' spend of each day's pay period, by day (days with no change left out),
/// over `periods` ([`periods`]): `C(d) − C(d − 1)`, where `C(d)` is the month's card figure for
/// `d`'s period as it read on `d` ([`CardSnaps::spent_on`]) and `C` is 0 the day before a period
/// starts. Cards with no snapshot count nothing, as in the month.
pub fn card_days(cards: &[CardSnaps], periods: &[(Date, Date)]) -> Vec<(Date, i64)> {
    let mut out = Vec::new();
    for &(start, last) in periods {
        let mut before = 0i64;
        let mut d = start;
        while d <= last {
            let now = cards.iter().map(|c| c.spent_on(start, d)).fold(0i64, i64::saturating_add);
            if now != before {
                out.push((d, now.saturating_sub(before)));
            }
            before = now;
            d += Duration::days(1);
        }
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

//! "Was this one date?" (money-first cutover, D5/D6): the caller's unlinked Dates payments of the
//! last [`LOOKBACK_DAYS`] are grouped into runs of one or two consecutive days, each offered as one
//! date. Pure: no clock, no IO; days are passed in.

use time::{Date, Duration};

/// How far back unlinked Dates payments are offered as a group.
pub const LOOKBACK_DAYS: i64 = 60;
/// The most payments one confirm or skip names.
pub const MAX_TXNS: usize = 50;
/// A payment may come this many days before the date's day (an advance, a booking)…
pub const DAYS_BEFORE: i64 = 30;
/// …and this many after it (the window `txn_candidates` uses).
pub const DAYS_AFTER: i64 = 3;

/// The days of a group, from sorted, deduplicated `days`: each run of consecutive days is cut into
/// windows of at most two days, from its earliest (three days in a row make a two-day group and a
/// one-day group).
pub fn windows(days: &[Date]) -> Vec<(Date, Date)> {
    let mut out: Vec<(Date, Date)> = Vec::new();
    for &d in days {
        match out.last_mut() {
            Some((first, last)) if *first == *last && d == *last + Duration::days(1) => *last = d,
            _ => out.push((d, d)),
        }
    }
    out
}

/// Whether a payment made on `txn_day` can be part of a date on `date_day`.
pub fn within_reach(date_day: Date, txn_day: Date) -> bool {
    txn_day >= date_day - Duration::days(DAYS_BEFORE) && txn_day <= date_day + Duration::days(DAYS_AFTER)
}

fn short_month(d: Date) -> &'static str {
    const NAMES: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    NAMES[usize::from(u8::from(d.month())) - 1]
}

/// The name a new date from a group gets unless the person types one: "A date on 12 Dec",
/// "A date on 12–13 Dec", "A date on 31 Dec – 1 Jan".
pub fn default_title(first: Date, last: Date) -> String {
    if first == last {
        format!("A date on {} {}", first.day(), short_month(first))
    } else if first.month() == last.month() {
        format!("A date on {}–{} {}", first.day(), last.day(), short_month(last))
    } else {
        format!("A date on {} {} – {} {}", first.day(), short_month(first), last.day(), short_month(last))
    }
}

/// Why a confirm's body is refused before anything is read (422).
#[derive(Debug, PartialEq, Eq)]
pub enum BodyRefusal {
    /// Neither or both of `history_id` and `title`.
    OneOfDateOrTitle,
    /// A payment named twice.
    Repeated,
    /// More than [`MAX_TXNS`] payments.
    TooMany,
    /// No payment named where one is needed.
    Empty,
}

impl BodyRefusal {
    pub fn message(&self) -> &'static str {
        match self {
            Self::OneOfDateOrTitle => "Pick a date we kept, or name a new one, not both.",
            Self::Repeated => "A payment is listed twice.",
            Self::TooMany => "That's too many payments for one date.",
            Self::Empty => "Pick at least one payment.",
        }
    }
}

/// The payments named: unique, at most [`MAX_TXNS`], and at least one.
pub fn check_ids(ids: &[String]) -> Result<(), BodyRefusal> {
    if ids.len() > MAX_TXNS {
        return Err(BodyRefusal::TooMany);
    }
    if ids.is_empty() {
        return Err(BodyRefusal::Empty);
    }
    let mut seen = std::collections::HashSet::new();
    if !ids.iter().all(|id| seen.insert(id.as_str())) {
        return Err(BodyRefusal::Repeated);
    }
    Ok(())
}

/// A hand-typed card payment and a bank text of the same card and amount at most this many days
/// apart are taken for one payment typed twice (final review M-1).
pub const TWIN_DAYS: i64 = 3;

/// What [`twins`] compares of one payment.
#[derive(Debug, Clone, Copy)]
pub struct TwinKey<'a> {
    pub card_id: Option<&'a str>,
    pub amount_paise: i64,
    pub day: Date,
    /// Typed by hand (`source = 'manual'`).
    pub manual: bool,
}

/// Pairs of payments that are one payment recorded twice: a hand-typed card row and a row from
/// the bank of the same card and amount, at most [`TWIN_DAYS`] apart. Each hand row takes the
/// nearest bank row not yet taken (the earlier on a tie); a row is in at most one pair. Pairs are
/// `(hand row, bank row)` indexes into `items`, in the hand rows' order. Two hand rows, or two bank
/// rows, are never twins: those are two payments.
pub fn twins(items: &[TwinKey<'_>]) -> Vec<(usize, usize)> {
    let mut taken = vec![false; items.len()];
    let mut out = Vec::new();
    for (h, hand) in items.iter().enumerate() {
        let Some(card) = hand.card_id.filter(|_| hand.manual) else { continue };
        let best = items
            .iter()
            .enumerate()
            .filter(|(b, bank)| {
                !taken[*b] && !bank.manual && bank.card_id == Some(card) && bank.amount_paise == hand.amount_paise && (bank.day - hand.day).whole_days().abs() <= TWIN_DAYS
            })
            .min_by_key(|(b, bank)| ((bank.day - hand.day).whole_days().abs(), bank.day, *b));
        if let Some((b, _)) = best {
            taken[b] = true;
            out.push((h, b));
        }
    }
    out
}

/// Dates payments no date has yet (final fix, the Dates pot): the money is date spending from the
/// day it leaves, not only once "Was this one date?" puts it on a date. `payments` are the
/// caller's own unlinked Dates debits, as (day, paise); they are grouped as that question groups
/// them ([`windows`]). A cost typed by hand on a group's days (a kept date with no payment linked,
/// other date spending, a night out) is already counted and is the same money, so a group adds only
/// what its payments come to beyond it.
pub fn waiting_paise(payments: &[(Date, i64)], typed: &[(Date, i64)]) -> i64 {
    let mut days: Vec<Date> = payments.iter().map(|(d, _)| *d).collect();
    days.sort();
    days.dedup();
    let within = |list: &[(Date, i64)], (first, last): (Date, Date)| {
        list.iter().filter(|(d, _)| *d >= first && *d <= last).map(|(_, p)| (*p).max(0)).fold(0i64, i64::saturating_add)
    };
    windows(&days).into_iter().map(|w| within(payments, w).saturating_sub(within(typed, w)).max(0)).fold(0i64, i64::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    /// The shape of the owner's December, in made-up figures: a kept date with its payments linked
    /// (not here: it is in the Jar), then payments on two days in a row no date has yet.
    #[test]
    fn waiting_payments_count_beyond_what_was_typed_on_their_days() {
        let (d12, d13, d20) = (date!(2026 - 12 - 12), date!(2026 - 12 - 13), date!(2026 - 12 - 20));
        let pay = [(d12, 600), (d12, 350), (d13, 1_200), (d13, 33_841), (d20, 5_000)];
        assert_eq!(waiting_paise(&pay, &[]), 40_991);
        // A cost typed for a date on the 13th is the same money as that group's payments.
        assert_eq!(waiting_paise(&pay, &[(d13, 30_000)]), 40_991 - 30_000);
        // Typed beyond what the group paid: the group adds nothing, and never takes away.
        assert_eq!(waiting_paise(&pay, &[(d20, 9_000)]), 35_991);
        // A typed cost on a day with no waiting payment changes nothing.
        assert_eq!(waiting_paise(&pay, &[(date!(2026 - 12 - 03), 9_000)]), 40_991);
        assert_eq!(waiting_paise(&[], &[(d12, 9_000)]), 0);
    }

    #[test]
    fn days_are_windowed_two_at_a_time() {
        let (d1, d2, d3) = (date!(2026 - 12 - 10), date!(2026 - 12 - 11), date!(2026 - 12 - 12));
        assert_eq!(windows(&[]), vec![]);
        assert_eq!(windows(&[d1]), vec![(d1, d1)]);
        assert_eq!(windows(&[d1, d2]), vec![(d1, d2)]);
        assert_eq!(windows(&[d1, d2, d3]), vec![(d1, d2), (d3, d3)]);
        assert_eq!(windows(&[d1, d3]), vec![(d1, d1), (d3, d3)]);
        // Across a month's end.
        assert_eq!(windows(&[date!(2026 - 11 - 30), date!(2026 - 12 - 01)]), vec![(date!(2026 - 11 - 30), date!(2026 - 12 - 01))]);
    }

    #[test]
    fn reach_is_thirty_days_before_to_three_after() {
        let d = date!(2026 - 12 - 10);
        assert!(within_reach(d, d));
        assert!(within_reach(d, d - Duration::days(30)));
        assert!(within_reach(d, d + Duration::days(3)));
        assert!(!within_reach(d, d - Duration::days(31)));
        assert!(!within_reach(d, d + Duration::days(4)));
    }

    #[test]
    fn titles_name_the_days() {
        assert_eq!(default_title(date!(2026 - 12 - 12), date!(2026 - 12 - 12)), "A date on 12 Dec");
        assert_eq!(default_title(date!(2026 - 12 - 12), date!(2026 - 12 - 13)), "A date on 12–13 Dec");
        assert_eq!(default_title(date!(2026 - 12 - 31), date!(2027 - 01 - 01)), "A date on 31 Dec – 1 Jan");
    }

    #[test]
    fn a_hand_card_row_and_its_bank_text_are_twins() {
        let d = date!(2026 - 12 - 10);
        let key = |card: Option<&'static str>, amount: i64, day: Date, manual: bool| TwinKey { card_id: card, amount_paise: amount, day, manual };
        let c = Some("card-1");
        // Same card and amount, 3 days apart: twins; 4 days: not.
        assert_eq!(twins(&[key(c, 500, d, true), key(c, 500, d + Duration::days(3), false)]), vec![(0, 1)]);
        assert_eq!(twins(&[key(c, 500, d, true), key(c, 500, d + Duration::days(4), false)]), vec![]);
        // Another amount, another card, no card, two hand rows, two bank rows: never twins.
        assert_eq!(twins(&[key(c, 500, d, true), key(c, 501, d, false)]), vec![]);
        assert_eq!(twins(&[key(c, 500, d, true), key(Some("card-2"), 500, d, false)]), vec![]);
        assert_eq!(twins(&[key(None, 500, d, true), key(None, 500, d, false)]), vec![]);
        assert_eq!(twins(&[key(c, 500, d, true), key(c, 500, d, true)]), vec![]);
        assert_eq!(twins(&[key(c, 500, d, false), key(c, 500, d, false)]), vec![]);
        // The nearest bank row is taken, and each row pairs once.
        let items = [key(c, 500, d + Duration::days(2), false), key(c, 500, d, true), key(c, 500, d, false), key(c, 500, d, true)];
        assert_eq!(twins(&items), vec![(1, 2), (3, 0)]);
    }

    #[test]
    fn ids_are_unique_bounded_and_present() {
        let ids = |n: usize| (0..n).map(|i| format!("t{i}")).collect::<Vec<_>>();
        assert_eq!(check_ids(&ids(1)), Ok(()));
        assert_eq!(check_ids(&[]), Err(BodyRefusal::Empty));
        assert_eq!(check_ids(&ids(MAX_TXNS)), Ok(()));
        assert_eq!(check_ids(&ids(MAX_TXNS + 1)), Err(BodyRefusal::TooMany));
        assert_eq!(check_ids(&["a".into(), "a".into()]), Err(BodyRefusal::Repeated));
    }
}

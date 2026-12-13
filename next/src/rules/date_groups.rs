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

/// The payments named: unique, at most [`MAX_TXNS`], and at least one when `need_one`.
pub fn check_ids(ids: &[String], need_one: bool) -> Result<(), BodyRefusal> {
    if ids.len() > MAX_TXNS {
        return Err(BodyRefusal::TooMany);
    }
    if need_one && ids.is_empty() {
        return Err(BodyRefusal::Empty);
    }
    let mut seen = std::collections::HashSet::new();
    if !ids.iter().all(|id| seen.insert(id.as_str())) {
        return Err(BodyRefusal::Repeated);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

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
    fn ids_are_unique_bounded_and_present_when_needed() {
        let ids = |n: usize| (0..n).map(|i| format!("t{i}")).collect::<Vec<_>>();
        assert_eq!(check_ids(&ids(1), true), Ok(()));
        assert_eq!(check_ids(&[], false), Ok(()));
        assert_eq!(check_ids(&[], true), Err(BodyRefusal::Empty));
        assert_eq!(check_ids(&ids(MAX_TXNS), true), Ok(()));
        assert_eq!(check_ids(&ids(MAX_TXNS + 1), true), Err(BodyRefusal::TooMany));
        assert_eq!(check_ids(&["a".into(), "a".into()], true), Err(BodyRefusal::Repeated));
    }
}

//! What leaves next, for the top of Spending: the bills calendar over the next days, less what has
//! gone already, and the fixed payments whose day passed without the bank showing them leave. Pure.
//! It never says "missed": a payment joy has not seen may still have gone (ruling 2026-12-23-bank-says).

use serde::Serialize;
use time::{Date, Duration};

use super::bills::{calendar, Bill, BillKind};
use super::cash::FixedOut;
use super::input::PlanInput;

/// How many days ahead are listed.
pub const DAYS: i64 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum SoonState {
    /// Its day has passed and the bank has not shown it leaving.
    Unseen,
    /// A card bill still owed after its due date.
    Overdue,
    Today,
    Upcoming,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Soon {
    #[ts(type = "string")]
    pub date: Date,
    pub label: String,
    /// What is still to pay (a card bill: the whole bill, money moved for it has not paid it).
    pub amount_paise: i64,
    pub kind: BillKind,
    pub state: SoonState,
}

/// What of `b` is still to pay, and how it stands; `None` once it has gone.
fn standing(b: &Bill, input: &PlanInput, fixed: &[FixedOut], until: Date) -> Option<(i64, SoonState)> {
    let today = input.today;
    let ahead = if b.date == today { SoonState::Today } else { SoonState::Upcoming };
    let Some(id) = b.commitment_id.as_deref() else {
        return match b.kind {
            BillKind::CardBill if b.date < today => Some((b.amount_paise, SoonState::Overdue)),
            _ if b.date < today => None,
            _ => Some((b.amount_paise, ahead)),
        };
    };
    // Paid in bits through the month: it has no day of its own.
    if input.commitments.iter().any(|c| c.id == id && c.spread) {
        return None;
    }
    let left = b.amount_paise.saturating_sub(b.covered_paise);
    let f = fixed.iter().find(|f| f.commitment_id == id);
    if b.date < today {
        // Still held for it after its day: the bank has not shown it.
        return f.filter(|f| left > 0 && !f.day_passed && f.left_paise > 0).map(|_| (left, SoonState::Unseen));
    }
    // Nothing held for a payment of this pay period: the bank showed it leave already.
    let gone = b.date < until && f.is_some_and(|f| f.left_paise == 0);
    (left > 0 && !gone).then_some((left, ahead))
}

/// The bills from `start` (this pay period's first day) that are not seen paid, and those of the
/// next [`DAYS`] days, soonest first. `fixed` and `until` are the plan's own.
pub fn soon(input: &PlanInput, fixed: &[FixedOut], start: Date, until: Date) -> Vec<Soon> {
    calendar(input, start.min(input.today), input.today + Duration::days(DAYS))
        .into_iter()
        .filter_map(|b| standing(&b, input, fixed, until).map(|(amount_paise, state)| Soon { date: b.date, label: b.label, amount_paise, kind: b.kind, state }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::money::{input::Bucket, plan, test_fixtures::{commitment, fixture}};
    use time::macros::date;

    fn fixed(id: &str, left: i64, day_passed: bool) -> FixedOut {
        FixedOut { commitment_id: id.into(), label: id.into(), category: "bills".into(), bucket: "needs".into(), spread: false, amount_paise: 100_000, paid_paise: 0, left_paise: left, day_passed }
    }

    /// One bill of ₹1,000 on the 10th, seen from `today`.
    fn at(today: Date, f: &[FixedOut]) -> Vec<(Date, SoonState)> {
        let mut input = fixture();
        input.cards.clear();
        input.planned_dates.clear();
        let mut c = commitment("Net", 1_000, 10, Some("hdfc"), Bucket::Needs);
        c.id = "net".into();
        input.commitments = vec![c];
        input.today = today;
        soon(&input, f, date!(2026 - 12 - 01), date!(2027 - 01 - 01)).into_iter().map(|s| (s.date, s.state)).collect()
    }

    #[test]
    fn a_bill_is_upcoming_then_today_then_unseen_until_the_bank_shows_it() {
        let due = date!(2026 - 12 - 10);
        assert_eq!(at(date!(2026 - 12 - 05), &[fixed("net", 100_000, false)]), [(due, SoonState::Upcoming)]);
        assert_eq!(at(due, &[fixed("net", 100_000, false)]), [(due, SoonState::Today)]);
        assert_eq!(at(date!(2026 - 12 - 12), &[fixed("net", 100_000, false)]), [(due, SoonState::Unseen)]);
        // Seen leaving, on its day or after: gone.
        assert_eq!(at(due, &[fixed("net", 0, false)]), []);
        assert_eq!(at(date!(2026 - 12 - 12), &[fixed("net", 0, false)]), []);
        // An account the bank does not report: its day passing is taken as paid, never "unseen".
        assert_eq!(at(date!(2026 - 12 - 12), &[fixed("net", 0, true)]), []);
    }

    #[test]
    fn next_months_bill_shows_even_when_this_months_has_gone() {
        assert_eq!(at(date!(2026 - 12 - 28), &[fixed("net", 0, true)]), [(date!(2027 - 01 - 10), SoonState::Upcoming)]);
    }

    #[test]
    fn a_payment_in_bits_has_no_day() {
        let mut input = fixture();
        for c in &mut input.commitments { c.spread = true; }
        let p = plan(&input);
        assert!(soon(&input, &p.fixed, p.period.start, p.period.until).iter().all(|s| matches!(s.kind, BillKind::CardBill | BillKind::Date)));
    }
}

//! Money moved from the spending account into the reserve is for one of two things: the savings
//! top-up, or the card spending the reserve will pay off. A credit seen in the reserve is split into
//! ledger pieces: savings first (until this period's top-up is met), then the card bills, oldest first.
//!
//! Pure: what is still open goes in, the pieces come out. Ported from the old `planner/transfers.rs`;
//! `cover_taps` is the pure half of the old handler's rule for one tap paid as several credits.

use time::Date;

/// How far apart (in days) a tap, the debit and the credit of one transfer may be.
pub const MATCH_DAYS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Savings,
    Card,
}

impl Purpose {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "savings" => Some(Self::Savings),
            "card" => Some(Self::Card),
            _ => None,
        }
    }
}

/// A card bill the reserve still has to be topped up for: its ledger key and the amount not yet moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenBill {
    pub key: String,
    pub open: i64,
}

/// One row for the move ledger: `allocation` or `card_bill`, its key and amount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub kind: &'static str,
    pub key: String,
    pub amount: i64,
}

/// What is still open, consumed as credits are split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    /// The pay period's allocation key (its start date) and what of the top-up is not yet moved.
    pub alloc_key: String,
    pub alloc_left: i64,
    /// Oldest due first.
    pub bills: Vec<OpenBill>,
}

impl Open {
    /// Splits `amount`. `None` means "work it out": savings first, then the bills. `Card` puts it all
    /// on the bills (anything past them on the newest one); `Savings` all on the top-up. With no card
    /// bill at all, card money has nowhere to go and becomes savings.
    pub fn split(&mut self, amount: i64, purpose: Option<Purpose>) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut add = |kind: &'static str, key: &str, amount: i64| {
            if amount <= 0 {
                return;
            }
            match pieces.iter_mut().find(|p| p.kind == kind && p.key == key) {
                Some(p) => p.amount += amount,
                None => pieces.push(Piece { kind, key: key.to_string(), amount }),
            }
        };
        let mut rest = amount.max(0);
        if purpose == Some(Purpose::Savings) || self.bills.is_empty() {
            self.alloc_left = (self.alloc_left - rest).max(0);
            add("allocation", &self.alloc_key, rest);
            return pieces;
        }
        if purpose.is_none() {
            let to_savings = rest.min(self.alloc_left.max(0));
            self.alloc_left -= to_savings;
            add("allocation", &self.alloc_key, to_savings);
            rest -= to_savings;
        }
        for bill in &mut self.bills {
            let take = rest.min(bill.open.max(0));
            bill.open -= take;
            rest -= take;
            add("card_bill", &bill.key, take);
        }
        if rest > 0 {
            let last = self.bills.last().map(|b| b.key.clone()).unwrap_or_default();
            add("card_bill", &last, rest);
        }
        pieces
    }
}

/// Whether a credit into the reserve could be money the person moved there themselves: not a
/// refund, and not interest.
pub fn could_be_own_money(category: &str, text: Option<&str>) -> bool {
    category != "refund" && !text.unwrap_or_default().to_ascii_uppercase().contains("INTEREST")
}


/// One "I moved" tap of `tap` paise seen in the bank as several credits `(txn_id, on, amount)`:
/// the smallest run of credits, oldest first (sorted here), whose sum reaches the tap. `None` when
/// all of them together are less than the tap (or the tap is nothing).
pub fn cover_taps(tap: i64, credits: &[(String, Date, i64)]) -> Option<Vec<String>> {
    if tap <= 0 {
        return None;
    }
    let mut sorted: Vec<&(String, Date, i64)> = credits.iter().filter(|(_, _, a)| *a > 0).collect();
    sorted.sort_by_key(|(_, on, _)| *on);
    let mut sum = 0i64;
    let mut taken = Vec::new();
    for (id, _, amount) in sorted {
        sum = sum.saturating_add(*amount);
        taken.push(id.clone());
        if sum >= tap {
            return Some(taken);
        }
    }
    None
}

/// One rows' part of what a tap took (S3-R4, S3-R5): the tap's own share of the row, and what of it
/// is split on its own as untapped money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portion {
    pub share: i64,
    pub split: i64,
}

/// How the rows a tap took (each credit's amount and whether its debit is seen, in the order
/// taken) share what the tap still had to see, `open`. What they bring beyond it is the excess:
/// it comes off the last rows with a debit first and is split on its own (S3-R3); only what those
/// can't hold comes off rows with no debit, and stays an unclaimed credit until its debit arrives
/// (S3-R5). Each row's share is what is left of it.
pub fn portions(rows: &[(i64, bool)], open: i64) -> Vec<Portion> {
    let total = rows.iter().map(|r| r.0.max(0)).fold(0i64, i64::saturating_add);
    let mut left = total.saturating_sub(open.max(0)).max(0);
    let mut out: Vec<Portion> = rows.iter().map(|r| Portion { share: r.0.max(0), split: 0 }).collect();
    for with_debit in [true, false] {
        for (i, r) in rows.iter().enumerate().rev() {
            if r.1 != with_debit || left <= 0 {
                continue;
            }
            let part = left.min(out[i].share);
            left -= part;
            out[i].share -= part;
            if with_debit {
                out[i].split = part;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(alloc_left: i64, bills: &[(&str, i64)]) -> Open {
        Open {
            alloc_key: "2026-12-01".into(),
            alloc_left,
            bills: bills.iter().map(|(k, o)| OpenBill { key: (*k).into(), open: *o }).collect(),
        }
    }

    fn piece(kind: &'static str, key: &str, amount: i64) -> Piece {
        Piece { kind, key: key.into(), amount }
    }

    #[test]
    fn savings_come_first_then_the_oldest_bill() {
        let mut o = open(15_000, &[("c:2026-12-14", 4_000), ("c:2027-01-14", 3_000)]);
        assert_eq!(
            o.split(20_000, None),
            vec![piece("allocation", "2026-12-01", 15_000), piece("card_bill", "c:2026-12-14", 4_000), piece("card_bill", "c:2027-01-14", 1_000)]
        );
        // What is left open carries on to the next credit.
        assert_eq!(o.split(500, None), vec![piece("card_bill", "c:2027-01-14", 500)]);
        assert_eq!(o.alloc_left, 0);
    }

    #[test]
    fn once_the_top_up_is_met_small_credits_are_card_money() {
        let mut o = open(0, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(300, None), vec![piece("card_bill", "c:2027-01-14", 300)]);
    }

    #[test]
    fn more_than_is_open_goes_on_the_newest_bill() {
        let mut o = open(0, &[("c:2026-12-14", 100), ("c:2027-01-14", 200)]);
        assert_eq!(o.split(1_000, None), vec![piece("card_bill", "c:2026-12-14", 100), piece("card_bill", "c:2027-01-14", 900)]);
    }

    #[test]
    fn a_chosen_purpose_wins() {
        let mut o = open(15_000, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(2_000, Some(Purpose::Card)), vec![piece("card_bill", "c:2027-01-14", 2_000)]);
        assert_eq!(o.alloc_left, 15_000);
        let mut o = open(0, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(2_000, Some(Purpose::Savings)), vec![piece("allocation", "2026-12-01", 2_000)]);
    }

    #[test]
    fn with_no_card_everything_is_savings() {
        let mut o = open(100, &[]);
        assert_eq!(o.split(500, Some(Purpose::Card)), vec![piece("allocation", "2026-12-01", 500)]);
    }

    fn credits(list: &[(&str, i64)]) -> Vec<(String, time::Date, i64)> {
        let day = time::macros::date!(2026 - 12 - 01);
        list.iter().enumerate().map(|(n, (id, a))| ((*id).to_string(), day + time::Duration::days(n as i64), *a)).collect()
    }

    #[test]
    fn one_tap_is_covered_by_the_oldest_credits_that_reach_it() {
        let c = credits(&[("a", 600_000), ("b", 400_000), ("c", 100_000)]);
        assert_eq!(cover_taps(1_000_000, &c), Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(cover_taps(500_000, &c), Some(vec!["a".to_string()]), "more than the tap is fine");
        assert_eq!(cover_taps(2_000_000, &c), None, "not enough yet");
        assert_eq!(cover_taps(0, &c), None);
        assert_eq!(cover_taps(100, &credits(&[("z", 0), ("y", 100)])), Some(vec!["y".to_string()]));
        // Given newest first, the oldest are still taken first.
        let mut c = credits(&[("a", 600_000), ("b", 400_000), ("c", 100_000)]);
        c.reverse();
        assert_eq!(cover_taps(1_000_000, &c), Some(vec!["a".to_string(), "b".to_string()]));
    }

    #[test]
    fn a_taps_excess_comes_off_rows_with_a_debit_first() {
        let p = |share, split| Portion { share, split };
        // I-1: ₹6,000 credit alone, then a ₹7,000 pair, for ₹10,000 still to see.
        assert_eq!(portions(&[(700_000, true), (600_000, false)], 1_000_000), [p(400_000, 300_000), p(600_000, 0)]);
        assert_eq!(portions(&[(600_000, false), (700_000, true)], 1_000_000), [p(600_000, 0), p(400_000, 300_000)]);
        // A ₹12,000 credit alone: ₹10,000 the tap's, ₹2,000 waits for its debit.
        assert_eq!(portions(&[(1_200_000, false)], 1_000_000), [p(1_000_000, 0)]);
        assert_eq!(portions(&[(1_200_000, true)], 1_000_000), [p(1_000_000, 200_000)]);
        // 6+6 pairs: the last one's ₹2,000 is split; nothing beyond: everything is the tap's.
        assert_eq!(portions(&[(600_000, true), (600_000, true)], 1_000_000), [p(600_000, 0), p(400_000, 200_000)]);
        assert_eq!(portions(&[(400_000, true), (600_000, false)], 1_000_000), [p(400_000, 0), p(600_000, 0)]);
        // An excess bigger than the rows with a debit hold.
        assert_eq!(portions(&[(500_000, false), (300_000, true), (900_000, false)], 1_000_000), [p(500_000, 0), p(0, 300_000), p(500_000, 0)]);
    }

    #[test]
    fn refunds_and_interest_are_not_own_money() {
        assert!(could_be_own_money("income", Some("Rs 5000 credited to a/c XX12")));
        assert!(!could_be_own_money("refund", None));
        assert!(!could_be_own_money("income", Some("Interest credited to a/c XX12")));
    }
}

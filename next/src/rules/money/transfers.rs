//! Money moved from the spending account into the reserve is for one of two things: the savings
//! top-up, or the card spending the reserve will pay off. A credit seen in the reserve is split into
//! ledger pieces: savings first (until this period's top-up is met), then the card bills, oldest first,
//! then what is left is extra savings moved (S3-R11).
//!
//! Pure: what is still open goes in, the pieces come out. Ported from the old `planner/transfers.rs`.
//! Which rows show which "I moved" taps is `tap_cover`.

use std::collections::HashMap;

use crate::rules::classify::Rail;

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
    /// Splits `amount` as of the instant the pieces stand for. `None` means "work it out": savings
    /// first, then the bills, then the rest is extra savings (S3-R11). `Card` puts it all on the
    /// bills (anything past them on the newest one); `Savings` all on the top-up. With no card bill
    /// at all, card money has nowhere to go and becomes savings.
    ///
    /// `then` is each bill's open amount at that instant (a bill not in it was not open): a bill
    /// takes no more than was open then, so a card spend read after a pair came in never takes part
    /// of it (S2-R51). What a bill takes still comes off its open amount now. A pair's instant is
    /// when its later half came in (now only on its first working, C15-R1).
    pub fn split(&mut self, amount: i64, purpose: Option<Purpose>, then: &HashMap<String, i64>) -> Vec<Piece> {
        let now: Vec<i64> = self.bills.iter().map(|b| b.open).collect();
        for b in &mut self.bills {
            b.open = b.open.min(then.get(&b.key).copied().unwrap_or(0).max(0));
        }
        let capped: Vec<i64> = self.bills.iter().map(|b| b.open).collect();
        let pieces = self.take(amount, purpose);
        for ((b, now), capped) in self.bills.iter_mut().zip(now).zip(capped) {
            b.open = now.saturating_sub(capped.saturating_sub(b.open));
        }
        pieces
    }

    /// Each bill's open amount as it stands now: the `then` of a split as of now.
    pub fn open_now(&self) -> HashMap<String, i64> {
        self.bills.iter().map(|b| (b.key.clone(), b.open)).collect()
    }

    /// [`Open::split`] against what is open in `self`.
    fn take(&mut self, amount: i64, purpose: Option<Purpose>) -> Vec<Piece> {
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
        if rest > 0 && purpose == Some(Purpose::Card) {
            let last = self.bills.last().map(|b| b.key.clone()).unwrap_or_default();
            add("card_bill", &last, rest);
        } else if rest > 0 {
            // S3-R11: past the savings and the bills it is extra savings moved (spare money), never
            // card money no bill asked for.
            add("allocation", &self.alloc_key, rest);
        }
        pieces
    }
}

/// Whether a credit into the reserve could be money the person moved there themselves: not a
/// refund, and not interest.
pub fn could_be_own_money(category: &str, rail: Option<Rail>) -> bool {
    category != "refund" && rail != Some(Rail::Interest)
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
            o.split(20_000, None, &o.open_now()),
            vec![piece("allocation", "2026-12-01", 15_000), piece("card_bill", "c:2026-12-14", 4_000), piece("card_bill", "c:2027-01-14", 1_000)]
        );
        // What is left open carries on to the next credit.
        assert_eq!(o.split(500, None, &o.open_now()), vec![piece("card_bill", "c:2027-01-14", 500)]);
        assert_eq!(o.alloc_left, 0);
    }

    #[test]
    fn once_the_top_up_is_met_small_credits_are_card_money() {
        let mut o = open(0, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(300, None, &o.open_now()), vec![piece("card_bill", "c:2027-01-14", 300)]);
    }

    #[test]
    fn more_than_is_open_is_extra_savings() {
        // S3-R11: worked out, what is past the savings and the bills is extra savings moved, never
        // card money no bill asked for.
        let mut o = open(0, &[("c:2026-12-14", 100), ("c:2027-01-14", 200)]);
        assert_eq!(o.split(1_000, None, &o.open_now()), vec![piece("card_bill", "c:2026-12-14", 100), piece("card_bill", "c:2027-01-14", 200), piece("allocation", "2026-12-01", 700)]);
        let mut o = open(0, &[("c:none", 0)]);
        assert_eq!(o.split(2_700_000, None, &o.open_now()), vec![piece("allocation", "2026-12-01", 2_700_000)]);
    }

    #[test]
    fn a_bill_takes_no_more_than_was_open_then() {
        // S2-R51: a ₹49 card spend read after the transfer came in is not paid by it.
        let then: HashMap<String, i64> = [("c:2027-01-12".to_string(), 0), ("c:2026-12-12".to_string(), 300)].into_iter().collect();
        let mut o = open(0, &[("c:2026-12-12", 500), ("c:2027-01-12", 4_900), ("c:2027-02-12", 700)]);
        assert_eq!(o.split(2_700_000, None, &then), vec![piece("card_bill", "c:2026-12-12", 300), piece("allocation", "2026-12-01", 2_699_700)]);
        // What was open now stays open, less what was taken.
        assert_eq!(o.bills.iter().map(|b| b.open).collect::<Vec<_>>(), [200, 4_900, 700]);
        // Savings still come first.
        let mut o = open(1_000, &[("c:2026-12-12", 500)]);
        assert_eq!(o.split(1_200, None, &then), vec![piece("allocation", "2026-12-01", 1_000), piece("card_bill", "c:2026-12-12", 200)]);
    }

    #[test]
    fn card_money_past_the_bills_goes_on_the_newest_bill() {
        // The person said it was card money.
        let mut o = open(0, &[("c:2026-12-14", 100), ("c:2027-01-14", 200)]);
        assert_eq!(o.split(1_000, Some(Purpose::Card), &o.open_now()), vec![piece("card_bill", "c:2026-12-14", 100), piece("card_bill", "c:2027-01-14", 900)]);
    }

    #[test]
    fn a_chosen_purpose_wins() {
        let mut o = open(15_000, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(2_000, Some(Purpose::Card), &o.open_now()), vec![piece("card_bill", "c:2027-01-14", 2_000)]);
        assert_eq!(o.alloc_left, 15_000);
        let mut o = open(0, &[("c:2027-01-14", 3_000)]);
        assert_eq!(o.split(2_000, Some(Purpose::Savings), &o.open_now()), vec![piece("allocation", "2026-12-01", 2_000)]);
    }

    #[test]
    fn with_no_card_everything_is_savings() {
        let mut o = open(100, &[]);
        assert_eq!(o.split(500, Some(Purpose::Card), &o.open_now()), vec![piece("allocation", "2026-12-01", 500)]);
    }

    #[test]
    fn refunds_and_interest_are_not_own_money() {
        assert!(could_be_own_money("income", None));
        assert!(could_be_own_money("income", Some(Rail::SelfTransfer)));
        assert!(!could_be_own_money("refund", None));
        assert!(!could_be_own_money("income", Some(Rail::Interest)));
    }
}

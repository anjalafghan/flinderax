//! A bank SMS about a credit card moves the card's latest snapshot forward, so the card's dues
//! and this month's card spending follow the alerts between the figures typed in by hand.
//!
//! Pure: the previous snapshot and the alert go in, the next snapshot comes out. Ported unchanged
//! from the old `planner/card_alert.rs`.

/// The four numbers of a card snapshot (`card_snapshots`), in paise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardFigures {
    pub total_due: i64,
    pub outstanding: i64,
    /// `None` when the snapshot was entered without the bank's unbilled numbers; then only
    /// `outstanding` is moved, which is what the spend calculation reads for such a snapshot.
    pub unbilled_spent: Option<i64>,
    pub unbilled_credit: Option<i64>,
}

/// What the alert did to the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardEvent {
    /// A purchase on the card.
    Spend(i64),
    /// Money back onto the card: a refund, reversal or cashback.
    Credit(i64),
    /// A payment towards the card's bill.
    Payment(i64),
}

/// What the bank says is owed, from the alert's available limit: `credit limit - available`.
/// `None` unless both are known and make sense.
pub fn owed_from_limit(credit_limit: Option<i64>, available: Option<i64>) -> Option<i64> {
    match (credit_limit, available) {
        (Some(limit), Some(avl)) if limit > 0 && (0..=limit).contains(&avl) => Some(limit - avl),
        _ => None,
    }
}

/// The snapshot after `event`. When the bank's own figure for what is owed is known, it wins:
/// `outstanding` is set to it and the gap goes into the unbilled numbers, so the card's spend
/// for the month stays in step with the bank.
pub fn apply(prev: CardFigures, event: CardEvent, bank_owed: Option<i64>) -> CardFigures {
    let mut next = prev;
    let tracks_unbilled = prev.unbilled_spent.is_some();
    let add_credit = |c: Option<i64>, amount: i64| Some(c.unwrap_or(0) + amount);
    match event {
        CardEvent::Spend(amount) => {
            next.outstanding += amount;
            next.unbilled_spent = prev.unbilled_spent.map(|s| s + amount);
        }
        CardEvent::Credit(amount) => {
            next.outstanding = (prev.outstanding - amount).max(0);
            if tracks_unbilled {
                next.unbilled_credit = add_credit(prev.unbilled_credit, amount);
            }
        }
        CardEvent::Payment(amount) => {
            let from_bill = amount.min(prev.total_due.max(0));
            next.total_due = prev.total_due - from_bill;
            next.outstanding = (prev.outstanding - amount).max(0);
            // Paid more than the bill: the rest comes off what is not billed yet.
            if tracks_unbilled && amount > from_bill {
                next.unbilled_credit = add_credit(prev.unbilled_credit, amount - from_bill);
            }
        }
    }
    if let Some(owed) = bank_owed {
        let gap = owed - next.outstanding;
        next.outstanding = owed;
        if tracks_unbilled {
            if gap > 0 {
                next.unbilled_spent = next.unbilled_spent.map(|s| s + gap);
            } else if gap < 0 {
                next.unbilled_credit = add_credit(next.unbilled_credit, -gap);
            }
        }
    }
    next
}

/// The card's statement closed since `prev` was read: what was unbilled is now the bill. Without
/// the bank's unbilled numbers, everything owed but the EMI principal not yet due is billed.
pub fn close_statement(prev: CardFigures, loan_not_due: i64) -> CardFigures {
    let mut next = prev;
    match prev.unbilled_spent {
        Some(spent) => {
            let credit = prev.unbilled_credit.unwrap_or(0);
            next.total_due += (spent - credit).max(0);
            next.unbilled_spent = Some(0);
            next.unbilled_credit = Some((credit - spent).max(0));
        }
        None => next.total_due = (prev.outstanding - loan_not_due).max(prev.total_due),
    }
    next
}

/// `event` happened before the statement that has already closed (a text forwarded late): a buy
/// goes on the closed bill, not the next one. Credits and payments move the card as usual.
pub fn apply_to_closed_bill(prev: CardFigures, event: CardEvent, bank_owed: Option<i64>) -> CardFigures {
    let mut next = apply(prev, event, bank_owed);
    if let CardEvent::Spend(amount) = event {
        next.total_due += amount;
        next.unbilled_spent = next.unbilled_spent.map(|s| (s - amount).max(0));
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_statement_moves_unbilled_into_the_bill() {
        let rolled = close_statement(figures(0, 2_000_000, Some(2_000_000), Some(0)), 0);
        assert_eq!(rolled, figures(2_000_000, 2_000_000, Some(0), Some(0)));
        // A buy after the statement then goes to the next bill, and the closed bill stays due.
        let next = apply(rolled, CardEvent::Spend(50_000), None);
        assert_eq!((next.total_due, next.unbilled_spent), (2_000_000, Some(50_000)));
        // Without unbilled numbers, EMI principal not yet due is left out of the bill.
        assert_eq!(close_statement(figures(100, 900_000, None, None), 300_000).total_due, 600_000);
    }

    #[test]
    fn a_buy_from_before_the_statement_goes_on_the_closed_bill() {
        let next = apply_to_closed_bill(figures(1_000, 3_000, Some(2_000), Some(0)), CardEvent::Spend(500), None);
        assert_eq!(next, figures(1_500, 3_500, Some(2_000), Some(0)));
        let untracked = apply_to_closed_bill(figures(1_000, 3_000, None, None), CardEvent::Spend(500), None);
        assert_eq!((untracked.total_due, untracked.outstanding), (1_500, 3_500));
    }

    fn figures(total_due: i64, outstanding: i64, spent: Option<i64>, credit: Option<i64>) -> CardFigures {
        CardFigures { total_due, outstanding, unbilled_spent: spent, unbilled_credit: credit }
    }

    /// What the month's spend calculation reads: `total due + unbilled spent - unbilled credit`.
    fn exposure(f: CardFigures) -> i64 {
        match f.unbilled_spent {
            Some(s) => f.total_due + s - f.unbilled_credit.unwrap_or(0),
            None => f.outstanding,
        }
    }

    #[test]
    fn a_purchase_adds_to_unbilled_and_outstanding() {
        let next = apply(figures(10_000, 15_000, Some(5_000), Some(0)), CardEvent::Spend(1_200), None);
        assert_eq!(next, figures(10_000, 16_200, Some(6_200), Some(0)));
        assert_eq!(exposure(next), 16_200);
    }

    #[test]
    fn a_refund_comes_off_unbilled() {
        let next = apply(figures(10_000, 15_000, Some(5_000), None), CardEvent::Credit(300), None);
        assert_eq!(next, figures(10_000, 14_700, Some(5_000), Some(300)));
    }

    #[test]
    fn a_bill_payment_lowers_the_amount_due() {
        let next = apply(figures(10_000, 15_000, Some(5_000), Some(0)), CardEvent::Payment(10_000), None);
        assert_eq!(next, figures(0, 5_000, Some(5_000), Some(0)));
    }

    #[test]
    fn paying_more_than_the_bill_comes_off_unbilled() {
        let next = apply(figures(10_000, 15_000, Some(5_000), Some(0)), CardEvent::Payment(12_000), None);
        assert_eq!(next, figures(0, 3_000, Some(5_000), Some(2_000)));
        assert_eq!(exposure(next), 3_000);
    }

    #[test]
    fn without_unbilled_numbers_only_outstanding_moves() {
        let spend = apply(figures(0, 8_000, None, None), CardEvent::Spend(500), None);
        assert_eq!(spend, figures(0, 8_500, None, None));
        let refund = apply(spend, CardEvent::Credit(9_000), None);
        assert_eq!(refund.outstanding, 0);
        assert_eq!(refund.unbilled_credit, None);
    }

    #[test]
    fn the_banks_figure_wins_and_the_gap_goes_into_unbilled() {
        // Joy thought 16,200 was owed after the purchase; the bank's limit says 17,000.
        let more = apply(figures(10_000, 15_000, Some(5_000), Some(0)), CardEvent::Spend(1_200), Some(17_000));
        assert_eq!(more, figures(10_000, 17_000, Some(7_000), Some(0)));
        assert_eq!(exposure(more), 17_000);
        // The bank says less is owed: the difference is unbilled credit.
        let less = apply(figures(10_000, 15_000, Some(5_000), Some(0)), CardEvent::Spend(1_200), Some(16_000));
        assert_eq!(less, figures(10_000, 16_000, Some(6_200), Some(200)));
        assert_eq!(exposure(less), 16_000);
    }

    #[test]
    fn owed_needs_a_limit_and_a_sensible_available_amount() {
        assert_eq!(owed_from_limit(Some(100_000), Some(80_000)), Some(20_000));
        assert_eq!(owed_from_limit(None, Some(80_000)), None);
        assert_eq!(owed_from_limit(Some(100_000), None), None);
        assert_eq!(owed_from_limit(Some(100_000), Some(120_000)), None);
        assert_eq!(owed_from_limit(Some(0), Some(0)), None);
    }
}

//! Card figures: what the bank app shows for a card, turned into the bill due now, the next bill
//! and EMI principal not yet due; a statement closed since the snapshot; EMIs ageing with the
//! calendar. Pure; ported from the old `planner/mod.rs` card breakdown with the same results.

use serde::Serialize;

#[path = "card_alert.rs"]
pub mod card_alert;

/// What the bank app shows for a card, plus EMIs and not-yet-posted charges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardNumbers {
    pub total_due: i64,
    pub outstanding: i64,
    /// Bank-reported "unbilled spent - unbilled credit", when entered. Preferred for the next
    /// bill because EMI conversions make `outstanding` include loan principal that is not billed.
    pub unbilled_net: Option<i64>,
    pub emi_monthly: i64,
    pub emi_remaining: i64,
    pub pending_charges: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardAmounts {
    pub due_now_paise: i64,
    pub next_bill_est_paise: i64,
    pub loan_not_due_paise: i64,
}

pub fn card_amounts(n: CardNumbers) -> CardAmounts {
    // Some banks include last statement payments in credited-so-far. When that would
    // erase a positive non-loan balance, project from outstanding and the EMI schedule.
    let non_loan = n.outstanding.saturating_sub(n.total_due).saturating_sub(n.emi_remaining);
    match n.unbilled_net.filter(|&net| !(net < 0 && non_loan > 0)) {
        Some(unbilled) => {
            let unbilled = unbilled.max(0);
            CardAmounts {
                due_now_paise: n.total_due,
                next_bill_est_paise: unbilled.saturating_add(n.pending_charges),
                loan_not_due_paise: n.outstanding.saturating_sub(n.total_due).saturating_sub(unbilled).max(0),
            }
        }
        None => CardAmounts {
            due_now_paise: n.total_due,
            next_bill_est_paise: n
                .outstanding
                .saturating_sub(n.total_due)
                .saturating_sub(n.emi_remaining)
                .saturating_add(n.emi_monthly)
                .saturating_add(n.pending_charges)
                .max(0),
            loan_not_due_paise: n.emi_remaining.saturating_sub(n.emi_monthly).max(0),
        },
    }
}

/// The figures were read before a statement that has since closed: the bank billed what was
/// unbilled then, so it is due now rather than "next bill". Charges not yet posted stay for the next.
pub fn after_statement(a: CardAmounts, pending_charges: i64) -> CardAmounts {
    let billed = a.next_bill_est_paise.saturating_sub(pending_charges).max(0);
    CardAmounts {
        due_now_paise: a.due_now_paise.saturating_add(billed),
        next_bill_est_paise: a.next_bill_est_paise.saturating_sub(billed),
        loan_not_due_paise: a.loan_not_due_paise,
    }
}

/// Apply activity in chronological order only to the forecast. A merchant
/// refund can lower unbilled spending. Only a payment seen on the card can
/// reduce a statement balance. No credit carries over to erase a later buy.
impl CardAmounts {
    pub fn activity(&mut self, debit: bool, category: &str, amount: i64, closed: bool) {
        if !debit && category == "transfer" {
            let paid = amount.min(self.due_now_paise);
            self.due_now_paise -= paid;
            self.next_bill_est_paise = self.next_bill_est_paise.saturating_sub(amount - paid).max(0);
        } else if let Some(delta) = super::card_spend::transaction_amount(debit, category, amount) {
            let part = if closed { &mut self.due_now_paise } else { &mut self.next_bill_est_paise };
            *part = part.saturating_add(delta).max(0);
        }
    }

    pub fn estimate_change(&self, before: Self) -> Option<i64> {
        let delta = self.due_now_paise.saturating_sub(before.due_now_paise)
            .saturating_add(self.next_bill_est_paise.saturating_sub(before.next_bill_est_paise));
        (delta != 0).then_some(delta)
    }
}

/// An EMI's monthly amount and remaining balance in `month` (a month index), given that
/// `months_left` / `remaining` were true in month `as_of_month`. The balance is assumed to fall
/// linearly. Returns `(monthly, remaining, months_left)`; a finished EMI is all zeros so it stops
/// counting toward the next bill.
pub fn emi_effective(monthly: i64, remaining: i64, months_left: i64, as_of_month: i32, month: i32) -> (i64, i64, i64) {
    let elapsed = i64::from(month.saturating_sub(as_of_month).max(0));
    let left = months_left.saturating_sub(elapsed).max(0);
    if left == 0 || months_left == 0 {
        return (0, 0, 0);
    }
    (monthly, (i128::from(remaining) * i128::from(left) / i128::from(months_left)) as i64, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_bill_comes_from_the_banks_unbilled_numbers() {
        let a = card_amounts(CardNumbers {
            total_due: 0,
            outstanding: 8_548_700,
            unbilled_net: Some(7_979_000 - 5_672_300),
            ..Default::default()
        });
        assert_eq!(a.next_bill_est_paise, 2_306_700);
        assert_eq!(a.loan_not_due_paise, 8_548_700 - 2_306_700);
        assert_eq!(a.due_now_paise, 0);
    }

    #[test]
    fn pending_charges_add_to_the_unbilled_based_bill() {
        let a = card_amounts(CardNumbers { unbilled_net: Some(100_000), pending_charges: 25_000, ..Default::default() });
        assert_eq!(a.next_bill_est_paise, 125_000);
    }

    #[test]
    fn without_unbilled_numbers_the_emi_formula_is_used() {
        let n = CardNumbers {
            total_due: 0,
            outstanding: 6_000_000,
            emi_monthly: 400_000,
            emi_remaining: 1_600_000,
            pending_charges: 100_000,
            unbilled_net: None,
        };
        let a = card_amounts(n);
        assert_eq!(a.next_bill_est_paise, 4_900_000);
        assert_eq!(a.loan_not_due_paise, 1_600_000 - 400_000);
        assert_eq!(card_amounts(CardNumbers { pending_charges: 0, ..n }).next_bill_est_paise, 4_800_000);
    }

    #[test]
    fn a_closed_statement_bills_what_was_unbilled() {
        let n = CardNumbers {
            total_due: 0,
            outstanding: 2_000_000,
            unbilled_net: Some(2_000_000),
            pending_charges: 5_000,
            ..Default::default()
        };
        let rolled = after_statement(card_amounts(n), n.pending_charges);
        assert_eq!((rolled.due_now_paise, rolled.next_bill_est_paise), (2_000_000, 5_000));
        let n = CardNumbers { total_due: 300_000, outstanding: 800_000, ..Default::default() };
        assert_eq!(after_statement(card_amounts(n), 0).due_now_paise, 800_000);
    }

    #[test]
    fn card_with_credit_balance_never_goes_negative() {
        assert_eq!(card_amounts(CardNumbers { outstanding: -50_000, ..Default::default() }).next_bill_est_paise, 0);
        assert_eq!(card_amounts(CardNumbers { unbilled_net: Some(-9_000), ..Default::default() }).next_bill_est_paise, 0);
    }

    #[test]
    fn extreme_figures_saturate_instead_of_wrapping() {
        let max = CardNumbers { total_due: i64::MIN, outstanding: i64::MAX, unbilled_net: Some(i64::MAX), pending_charges: i64::MAX, ..Default::default() };
        let a = card_amounts(max);
        assert_eq!((a.next_bill_est_paise, a.loan_not_due_paise), (i64::MAX, 0));
        let a = card_amounts(CardNumbers { outstanding: i64::MAX, emi_monthly: i64::MAX, total_due: i64::MIN, ..Default::default() });
        assert_eq!(a.next_bill_est_paise, i64::MAX);
        let rolled = after_statement(CardAmounts { due_now_paise: i64::MAX, next_bill_est_paise: i64::MAX, loan_not_due_paise: 0 }, i64::MIN);
        assert_eq!((rolled.due_now_paise, rolled.next_bill_est_paise), (i64::MAX, 0));
        assert_eq!(emi_effective(1, 1, 1, i32::MIN, i32::MAX), (0, 0, 0));
    }

    #[test]
    fn emis_age_with_the_calendar() {
        let oct = 2026 * 12 + 9;
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct, oct), (400_000, 1_600_000, 4));
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct, oct + 1), (400_000, 1_200_000, 3));
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct, oct + 3), (400_000, 400_000, 1));
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct, oct + 4), (0, 0, 0));
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct, oct + 20), (0, 0, 0));
        assert_eq!(emi_effective(100, 100, 0, oct, oct), (0, 0, 0));
        assert_eq!(emi_effective(400_000, 1_600_000, 4, oct + 2, oct), (400_000, 1_600_000, 4));
        assert_eq!(emi_effective(0, i64::MAX, 2, oct, oct + 1), (0, i64::MAX / 2, 1));
    }
}

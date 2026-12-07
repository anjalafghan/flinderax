//! What counts as spending from the spending account: its debits, less refunds, less the payments
//! the plan already holds. A fixed payment from that account (house money on the 1st) is in the
//! plan on its own date, so the bank line that pays it is matched to it and not counted twice,
//! whatever category it carries.
//!
//! Pure: rows and commitments in, a total out.

use std::collections::HashSet;

use time::{Date, Duration};

use super::{commitment_dates, CommitmentIn};

/// How far from its due day a payment may land and still be that bill.
pub const MATCH_DAYS: i64 = 3;

/// Categories of spending the plan already holds on their own lines (bills, rent, EMIs, fees, the
/// donation commitment), so a debit filed under one never counts against the allowance.
pub const PLAN_HELD: [&str; 5] = ["bills", "rent", "emi", "fees", "donation"];

/// Whether a debit of this category is spending out of the allowance: spending at all
/// ([`crate::alerts::is_spending`]) and not held by the plan. The one rule for Safe to Spend and
/// the reward fund alike.
pub fn against_allowance(category: &str) -> bool {
    crate::alerts::is_spending(category) && !PLAN_HELD.contains(&category)
}

/// A medical bill this big is an emergency, met from the emergency fund (the reserve), not out of
/// the month's spending money; counting it there would claw it back from months of fun money.
pub const EMERGENCY_PAISE: i64 = 1_000_000;

/// Whether a debit is an emergency rather than spending: a large medical bill.
pub fn is_emergency(category: &str, amount: i64) -> bool {
    category == "health" && amount >= EMERGENCY_PAISE
}

/// One spending-account row: any debit, or a refund coming back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankRow {
    pub on: Date,
    pub amount: i64,
    /// A debit (money out); otherwise a refund coming back.
    pub debit: bool,
    pub account_id: String,
    pub category: String,
}

/// Whether a debit with this category can be the payment of a fixed payment: one the plan holds
/// anyway (bills, rent, a donation...) or one nobody tagged yet. A tagged everyday spend (shoes for
/// ₹1,000 on the 1st) is never taken for the ₹1,000 donation due that day.
fn can_pay_commitment(category: &str) -> bool {
    !against_allowance(category) || matches!(category, "uncategorized" | "other" | "people")
}

/// Which debits pay a fixed payment of one of `spend_accounts`: for each due date in the window, the
/// nearest unused debit of exactly that amount within [`MATCH_DAYS`]. Returns (row, commitment) index pairs.
pub fn matched_payments(rows: &[BankRow], commitments: &[CommitmentIn], spend_accounts: &[String], from: Date, to: Date) -> Vec<(usize, usize)> {
    let mut used = HashSet::new();
    let mut pairs = Vec::new();
    let window = (from - Duration::days(MATCH_DAYS), to + Duration::days(MATCH_DAYS + 1));
    for (ci, c) in commitments.iter().enumerate().filter(|(_, c)| c.active && c.account_id.as_ref().is_some_and(|a| spend_accounts.contains(a))) {
        for due in commitment_dates(c, window.0, window.1) {
            let best = rows
                .iter()
                .enumerate()
                .filter(|(i, r)| r.debit && can_pay_commitment(&r.category) && r.amount == c.amount && !used.contains(i) && c.account_id.as_deref() == Some(r.account_id.as_str()))
                .map(|(i, r)| (i, (r.on - due).whole_days().abs()))
                .filter(|(_, gap)| *gap <= MATCH_DAYS)
                .min_by_key(|(_, gap)| *gap);
            if let Some((i, _)) = best {
                used.insert(i);
                pairs.push((i, ci));
            }
        }
    }
    pairs
}

/// The spend left over and the ids of the fixed payments seen paid, in one pass.
pub fn spend_and_paid(rows: &[BankRow], commitments: &[CommitmentIn], spend_accounts: &[String], from: Date, to: Date) -> (i64, Vec<String>) {
    let pairs = matched_payments(rows, commitments, spend_accounts, from, to);
    let matched: HashSet<usize> = pairs.iter().map(|(r, _)| *r).collect();
    let spent = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| !matched.contains(i) && (!r.debit || (against_allowance(&r.category) && !is_emergency(&r.category, r.amount))))
        .map(|(_, r)| if r.debit { r.amount } else { -r.amount })
        .sum::<i64>()
        .max(0);
    let mut paid: Vec<String> = pairs.into_iter().map(|(_, c)| commitments[c].id.clone()).collect();
    paid.sort();
    paid.dedup();
    (spent, paid)
}

/// Debits less refunds, leaving out the ones that pay a fixed payment. Never negative.
pub fn unplanned_spend(rows: &[BankRow], commitments: &[CommitmentIn], spend_accounts: &[String], from: Date, to: Date) -> i64 {
    spend_and_paid(rows, commitments, spend_accounts, from, to).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::{Bucket, Freq};
    use time::macros::date;

    fn bill(label: &str, paise: i64, day: u8, account: &str) -> CommitmentIn {
        CommitmentIn {
            id: String::new(),
            waiting_from: None,
            label: label.into(),
            amount: paise,
            day,
            account_id: Some(account.into()),
            active: true,
            bucket: Bucket::Needs,
            freq: Freq::Monthly,
            due_month: None,
            to_account_id: None,
            start_month: None,
            end_month: None,
        }
    }

    fn row(on: Date, amount: i64) -> BankRow {
        BankRow { on, amount, debit: true, account_id: "hdfc".into(), category: "uncategorized".into() }
    }

    fn tagged(on: Date, amount: i64, category: &str) -> BankRow {
        BankRow { category: category.into(), ..row(on, amount) }
    }

    #[test]
    fn a_tagged_purchase_is_never_taken_for_a_fixed_payment() {
        // Shoes for ₹1,000 on the 1st are spending, not the ₹1,000 donation due that day.
        let rows = [tagged(date!(2026 - 12 - 01), 100_000, "shopping"), tagged(date!(2026 - 12 - 02), 5_000, "donation")];
        let donation = [bill("donation", 100_000, 1, "hdfc")];
        let (spent, paid) = spend_and_paid(&rows, &donation, &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
        assert_eq!(spent, 100_000);
        assert!(paid.is_empty());
    }

    #[test]
    fn a_hospital_bill_is_an_emergency_not_this_months_spending() {
        // ₹40,000 at the hospital is met from the emergency fund; ₹202 at the chemist is spending.
        let rows = [tagged(date!(2026 - 12 - 07), 4_000_000, "health"), tagged(date!(2026 - 12 - 02), 20_200, "health")];
        let (spent, _) = spend_and_paid(&rows, &[], &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 07));
        assert_eq!(spent, 20_200);
    }

    #[test]
    fn a_debit_tagged_bills_still_marks_its_fixed_payment_paid() {
        let rows = [tagged(date!(2026 - 12 - 01), 400_000, "bills"), tagged(date!(2026 - 12 - 01), 72_800, "food")];
        let mut house = bill("house", 400_000, 1, "hdfc");
        house.id = "house".into();
        let (spent, paid) = spend_and_paid(&rows, &[house], &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
        assert_eq!(spent, 72_800);
        assert_eq!(paid, vec!["house".to_string()]);
    }

    #[test]
    fn a_bill_paid_on_its_day_is_not_spending() {
        let rows = [row(date!(2026 - 12 - 01), 400_000), row(date!(2026 - 12 - 01), 72_800), row(date!(2026 - 12 - 03), 63_000)];
        let house = [bill("house", 400_000, 1, "hdfc")];
        let spent = unplanned_spend(&rows, &house, &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
        assert_eq!(spent, 72_800 + 63_000);
    }

    #[test]
    fn only_one_payment_per_due_date_and_only_near_it() {
        // Two ₹4,000 debits: one pays the bill, the other is spending. One 10 days late is spending too.
        let rows = [row(date!(2026 - 12 - 02), 400_000), row(date!(2026 - 12 - 02), 400_000), row(date!(2026 - 12 - 15), 200_000)];
        let bills = [bill("house", 400_000, 1, "hdfc"), bill("office", 200_000, 1, "hdfc")];
        let spent = unplanned_spend(&rows, &bills, &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 20));
        assert_eq!(spent, 400_000 + 200_000);
    }

    #[test]
    fn a_bill_paid_from_the_reserve_is_never_matched_here() {
        let rows = [row(date!(2026 - 12 - 01), 400_000)];
        let house = [bill("house", 400_000, 1, "kotak")];
        assert_eq!(unplanned_spend(&rows, &house, &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 06)), 400_000);
    }

    #[test]
    fn refunds_come_off_and_the_total_never_goes_negative() {
        let rows = [row(date!(2026 - 12 - 02), 10_000), BankRow { on: date!(2026 - 12 - 03), amount: 25_000, debit: false, account_id: "hdfc".into(), category: "refund".into() }];
        assert_eq!(unplanned_spend(&rows, &[], &["hdfc".into()], date!(2026 - 11 - 30), date!(2026 - 12 - 06)), 0);
    }
}

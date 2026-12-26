//! The old `planner/spend.rs` tests (values unchanged), then spread payments across accounts (D3)
//! and the PF9 rule that an answered withdrawal counts once.

use super::*;
use crate::rules::money::input::{AnsweredBill, Bucket, DatesIn};
use crate::rules::money::test_fixtures::{commitment, fixture, HDFC, KOTAK};
use time::macros::date;

fn bill(id: &str, paise: i64, day: u8, account: &str) -> CommitmentIn {
    CommitmentIn { id: id.into(), amount: paise, ..commitment(id, 0, day, Some(account), Bucket::Needs) }
}

fn row(on: Date, amount: i64) -> BankRow {
    tagged(on, amount, "uncategorized")
}

fn tagged(on: Date, amount: i64, category: &str) -> BankRow {
    BankRow {
        txn_id: format!("{on}-{amount}-{category}"),
        on,
        amount,
        debit: true,
        account_id: HDFC.into(),
        role: Role::Spending, spends: true,
        category: category.into(),
        personal_extra: false, pass_through: false,
        moved: false,
    }
}

fn in_kotak(r: BankRow) -> BankRow {
    BankRow { account_id: KOTAK.into(), role: Role::Reserve, spends: false, txn_id: format!("k-{}", r.txn_id), ..r }
}

fn seen(rows: Vec<BankRow>, commitments: Vec<CommitmentIn>, from: Date, to: Date) -> SpendSeen {
    let mut i = fixture();
    i.bank_rows = rows;
    i.commitments = commitments;
    spend_seen(&i, from, to)
}

fn spread(id: &str, paise: i64, category: &str) -> CommitmentIn {
    CommitmentIn { spread: true, category: category.into(), ..bill(id, paise, 1, HDFC) }
}

#[test]
fn a_tagged_purchase_is_never_taken_for_a_fixed_payment() {
    let rows = vec![tagged(date!(2026 - 12 - 01), 100_000, "shopping"), tagged(date!(2026 - 12 - 02), 5_000, "donation")];
    let s = seen(rows, vec![bill("donation", 100_000, 1, HDFC)], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spent, 100_000);
    assert!(s.paid.is_empty());
}

#[test]
fn a_spread_payment_is_paid_down_by_its_category_and_only_the_excess_is_spending() {
    let rows = vec![
        tagged(date!(2026 - 12 - 01), 150_000, "transport"),
        tagged(date!(2026 - 12 - 03), 80_000, "transport"),
        tagged(date!(2026 - 12 - 02), 5_000, "donation"),
        tagged(date!(2026 - 12 - 03), 10_000, "donation"),
        tagged(date!(2026 - 12 - 04), 30_000, "food"),
    ];
    let s = seen(rows, vec![spread("travel", 200_000, "transport"), spread("donation", 100_000, "donation")], date!(2026 - 11 - 30), date!(2026 - 12 - 07));
    assert_eq!(s.spent, 60_000);
    assert_eq!(s.spread_paid, vec![("travel".into(), 200_000), ("donation".into(), 15_000)]);
    assert_eq!(s.paid, vec!["travel".to_string()], "the donation is ₹150 of ₹1,000 so far");
    // What of each row paid a spread payment (S4-R7: the week leaves out the same money).
    let cover = |id: &str| s.covered.iter().find(|(t, _)| t == id).map_or(0, |(_, c)| *c);
    assert_eq!(cover("2026-12-01-150000-transport"), 150_000);
    assert_eq!(cover("2026-12-03-80000-transport"), 50_000);
    assert_eq!(cover("2026-12-04-30000-food"), 0);
}

#[test]
fn hospital_bills_count_until_explicitly_funded() {
    let rows = vec![tagged(date!(2026 - 12 - 07), 4_000_000, "health"), tagged(date!(2026 - 12 - 02), 20_200, "health")];
    assert_eq!(seen(rows, vec![], date!(2026 - 11 - 30), date!(2026 - 12 - 07)).spent, 4_020_200);
}

#[test]
fn a_debit_tagged_bills_still_marks_its_fixed_payment_paid() {
    let rows = vec![tagged(date!(2026 - 12 - 01), 400_000, "bills"), tagged(date!(2026 - 12 - 01), 72_800, "food")];
    let s = seen(rows, vec![bill("house", 400_000, 1, HDFC)], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spent, 72_800);
    assert_eq!(s.paid, vec!["house".to_string()]);
}

#[test]
fn a_bill_paid_on_its_day_is_not_spending() {
    let rows = vec![row(date!(2026 - 12 - 01), 400_000), row(date!(2026 - 12 - 01), 72_800), row(date!(2026 - 12 - 03), 63_000)];
    let s = seen(rows, vec![bill("house", 400_000, 1, HDFC)], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spent, 72_800 + 63_000);
}

#[test]
fn only_one_payment_per_due_date_and_only_near_it() {
    let rows = vec![
        BankRow { txn_id: "a".into(), ..row(date!(2026 - 12 - 02), 400_000) },
        BankRow { txn_id: "b".into(), ..row(date!(2026 - 12 - 02), 400_000) },
        row(date!(2026 - 12 - 15), 200_000),
    ];
    let s = seen(rows, vec![bill("house", 400_000, 1, HDFC), bill("office", 200_000, 1, HDFC)], date!(2026 - 11 - 30), date!(2026 - 12 - 20));
    assert_eq!(s.spent, 400_000 + 200_000);
}

#[test]
fn a_bill_paid_from_the_reserve_is_never_matched_here() {
    let s = seen(vec![row(date!(2026 - 12 - 01), 400_000)], vec![bill("house", 400_000, 1, KOTAK)], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spent, 400_000);
}

#[test]
fn bank_spending_and_refunds_still_count_with_an_untracked_card() {
    let mut i = fixture();
    i.commitments.clear();
    i.settings.spending = Some(50_000);
    i.cards[0].spent_this_period = None;
    i.bank_rows = vec![row(i.today, 65_000)];
    let p = crate::rules::money::plan(&i);
    assert!(!p.spending.tracked);
    assert_eq!(p.daily.unwrap().personal_over_paise, 15_000);
    assert_eq!(p.safe_to_spend.paise, 0);
    i.bank_rows.push(BankRow { debit: false, ..tagged(i.today, 25_000, "refund") });
    let p = crate::rules::money::plan(&i);
    assert!(p.daily.is_none());
    assert_eq!(p.spending.personal_left_paise, 10_000);
    let amounts = spent_by_category(&i, &p.spending, p.period.start, i.today);
    assert_eq!(amounts.iter().map(|r| r.1).sum::<i64>(), 40_000);
}

#[test]
fn refunds_come_off_and_the_total_never_goes_negative() {
    let refund = BankRow { debit: false, category: "refund".into(), ..row(date!(2026 - 12 - 03), 25_000) };
    assert_eq!(seen(vec![row(date!(2026 - 12 - 02), 10_000), refund], vec![], date!(2026 - 11 - 30), date!(2026 - 12 - 06)).spent, 0);
}

#[test]
fn reserve_debits_and_other_credits_are_never_spending() {
    let salary = BankRow { debit: false, category: "income".into(), ..row(date!(2026 - 12 - 01), 9_000_000) };
    let rows = vec![in_kotak(tagged(date!(2026 - 12 - 02), 50_000, "food")), salary, tagged(date!(2026 - 12 - 03), 10_000, "food")];
    assert_eq!(seen(rows, vec![], date!(2026 - 11 - 30), date!(2026 - 12 - 06)).spent, 10_000);
}

fn office() -> CommitmentIn {
    spread("office", 200_000, "transport")
}

fn answered(txn: &str, on: Date, amount: i64) -> AnsweredBill {
    AnsweredBill { txn_id: txn.into(), commitment_id: "office".into(), on, amount, due: None }
}

#[test]
fn a_spread_counts_debits_from_every_own_account_and_answered_withdrawals() {
    let mut i = fixture();
    i.commitments = vec![office()];
    i.bank_rows = vec![
        tagged(date!(2026 - 12 - 02), 30_000, "transport"),
        in_kotak(tagged(date!(2026 - 12 - 03), 45_000, "transport")),
        // The withdrawal answered as office travel, filed under "other" by the bank.
        BankRow { txn_id: "answered".into(), ..in_kotak(tagged(date!(2026 - 12 - 04), 20_000, "other")) },
    ];
    i.answered_bills = vec![answered("answered", date!(2026 - 12 - 04), 20_000)];
    let s = spend_seen(&i, date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spread_paid, vec![("office".to_string(), 95_000)]);
    assert_eq!(s.spent, 0, "the HDFC fare pays the spread; it is not spending");
}

#[test]
fn an_answered_withdrawal_counts_once_even_in_the_spreads_category() {
    let mut i = fixture();
    i.commitments = vec![office()];
    let kotak = BankRow { txn_id: "k450".into(), ..in_kotak(tagged(date!(2026 - 12 - 03), 45_000, "transport")) };
    i.bank_rows = vec![kotak];
    i.answered_bills = vec![answered("k450", date!(2026 - 12 - 03), 45_000)];
    let s = spend_seen(&i, date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spread_paid, vec![("office".to_string(), 45_000)], "not ₹900: the debit and its answer are one payment");
}

#[test]
fn pass_through_rows_pay_nothing_and_are_never_spending() {
    let mut i = fixture();
    i.commitments = vec![office()];
    i.bank_rows = vec![
        BankRow { pass_through: true, ..in_kotak(tagged(date!(2026 - 12 - 03), 45_000, "transport")) },
        BankRow { pass_through: true, ..tagged(date!(2026 - 12 - 03), 70_000, "food") },
    ];
    let s = spend_seen(&i, date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!((s.spread_paid, s.spent), (vec![("office".to_string(), 0)], 0));
}

#[test]
fn rows_outside_the_window_are_not_counted() {
    let rows = vec![tagged(date!(2026 - 11 - 29), 10_000, "food"), tagged(date!(2026 - 12 - 07), 20_000, "food")];
    assert_eq!(seen(rows, vec![], date!(2026 - 11 - 30), date!(2026 - 12 - 06)).spent, 0);
}

#[test]
fn a_debit_that_may_pay_a_fixed_payment() {
    let on = date!(2026 - 12 - 05);
    let rent = bill("rent", 45_000, 6, HDFC);
    let cs = [rent.clone()];
    assert!(may_pay_fixed("uncategorized", Some(HDFC), 45_000, on, &cs));
    assert!(may_pay_fixed("other", None, 45_000, on + Duration::days(3) - Duration::days(1), &cs));
    // Whatever it is filed as: a statement may have re-filed the bank text that paid it.
    assert!(may_pay_fixed("food", Some(HDFC), 45_000, on, &cs));
    // Another amount, another account, too far from the day.
    assert!(!may_pay_fixed("uncategorized", Some(HDFC), 45_001, on, &cs));
    assert!(!may_pay_fixed("uncategorized", Some(KOTAK), 45_000, on, &cs));
    assert!(!may_pay_fixed("uncategorized", Some(HDFC), 45_000, on + Duration::days(10), &cs));
    // Inactive: nothing to pay.
    assert!(!may_pay_fixed("uncategorized", Some(HDFC), 45_000, on, &[CommitmentIn { active: false, ..rent }]));
    // A spread payment is paid by any debit of its category, any amount, any day, any account.
    let fares = CommitmentIn { spread: true, category: "transport".into(), ..bill("fares", 300_000, 1, HDFC) };
    assert!(may_pay_fixed("transport", Some(KOTAK), 4_500, on + Duration::days(20), std::slice::from_ref(&fares)));
    assert!(!may_pay_fixed("food", Some(HDFC), 4_500, on, &[fares]));
}

#[test]
fn a_debit_that_may_pay_a_dates_rd() {
    let trips = CommitmentIn { id: "trips".into(), amount: 45_000, ..commitment("trips", 0, 28, Some(HDFC), Bucket::Dates) };
    let cs = [trips.clone()];
    assert!(may_pay_dates_rd(Some(HDFC), 45_000, &cs));
    assert!(may_pay_dates_rd(None, 45_000, &cs));
    assert!(!may_pay_dates_rd(Some(HDFC), 40_000, &cs));
    assert!(!may_pay_dates_rd(Some(KOTAK), 45_000, &cs));
    assert!(!may_pay_dates_rd(Some(HDFC), 45_000, &[CommitmentIn { bucket: Bucket::Needs, ..trips }]));
}

/// Section 2: a wallet's debits (a railway wallet's fares) are spending like the spending
/// account's, and, from a wallet with no category of its own, a fare filed as a spread payment's
/// category pays it down (a wallet kept for it does not: its top-up paid, S7-T1); the wallet keeps the
/// `Other` role, so it is never half of a transfer.
#[test]
fn a_wallets_debits_are_spending_and_pay_down_a_spread() {
    let in_wallet = |r: BankRow| BankRow { account_id: "rwallet".into(), role: Role::Other, spends: true, txn_id: format!("w-{}", r.txn_id), ..r };
    let rows = vec![
        in_wallet(tagged(date!(2026 - 12 - 01), 3_000, "office_travel")),
        in_wallet(tagged(date!(2026 - 12 - 02), 1_500, "food")),
    ];
    let s = seen(rows, vec![spread("office", 2_000, "office_travel")], date!(2026 - 11 - 30), date!(2026 - 12 - 07));
    assert_eq!(s.spread_paid, vec![("office".into(), 2_000)]);
    // The fare past the spread is a need over-run (S7-T1), never the allowance's: only the food is.
    assert_eq!(s.spent, 1_500, "the wallet's food");
}

#[test]
fn a_cash_wallet_with_role_other_still_counts_its_spending() {
    // Simplify review, "possible money bug": the ATM cash moved into a cash wallet is a transfer,
    // so the wallet's own debits are the spending, whatever role it keeps (`other` by default).
    let cash = crate::rules::money::account::Account::from_columns("cash", "other", false, None);
    let paid_in_cash = BankRow { account_id: "cash".into(), role: cash.side(), spends: cash.counts_spending(), ..tagged(date!(2026 - 12 - 02), 40_000, "food") };
    let s = seen(vec![paid_in_cash], vec![], date!(2026 - 11 - 30), date!(2026 - 12 - 06));
    assert_eq!(s.spent, 40_000);
}

#[test]
fn an_extra_donation_keeps_its_tag_and_does_not_finish_the_scheduled_donation() {
    let mut extra = tagged(date!(2026 - 12 - 02), 50_000, "donation");
    extra.personal_extra = true;
    let scheduled = tagged(date!(2026 - 12 - 03), 77_500, "donation");
    let s = seen(vec![extra, scheduled], vec![spread("donation", 100_000, "donation")], date!(2026 - 12 - 01), date!(2026 - 12 - 20));
    assert_eq!(s.spent, 50_000);
    assert_eq!(s.spread_paid, vec![("donation".into(), 77_500)]);
}

/// A stay paid for before the pay period and linked to one of this month's dates (22 Dec): it uses
/// the Dates budget, and never hands the same amount back as personal money.
#[test]
fn a_date_paid_before_the_period_never_raises_personal_money() {
    let mut i = super::super::test_fixtures::gold();
    i.cards.clear();
    i.bank_rows.push(tagged(i.today, 500_000, "shopping"));
    i.dates = Some(DatesIn { own_paid: 0, carry: 0, budget: 1_600_000, partner_covers: 600_000, spent: 0 });
    let before = super::super::plan(&i).spending;
    i.dates = Some(DatesIn { own_paid: 0, carry: 0, budget: 1_600_000, partner_covers: 600_000, spent: 401_223 });
    let after = super::super::plan(&i).spending;
    assert!(before.personal_left_paise > 0 && before.spent_paise > 401_223, "the case is real: {before:?}");
    assert_eq!(after.personal_left_paise, before.personal_left_paise);
    assert_eq!(after.dates.unwrap().spent_paise, 401_223);
}

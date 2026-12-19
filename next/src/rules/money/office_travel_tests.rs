//! The office travel budget (S7-T1): a need paid in bits, held in HDFC until payday, paid down by
//! office travel debits from bank accounts and by top-ups into the wallet kept for it (the Rail
//! wallet), never by that wallet's own fares; it never touches the wants allowance, an over-run
//! included. The five rows the owner approved, then the edges.

use time::macros::date;
use time::Date;

use super::earmarks::EarmarkKind;
use super::input::*;
use super::spending::{spend_seen, spent_by_category, used_on_budgets};
use super::test_fixtures::{acct, commitment, fixture, HDFC, KOTAK};
use super::{plan, Plan};

const WALLET: &str = "rwallet";
const DAY: Date = date!(2026 - 10 - 02);

/// The fixture with office travel as the owner has it: ₹540 a month, paid in bits from HDFC, and an
/// empty Rail wallet whose fares are office travel.
fn base() -> PlanInput {
    let mut i = fixture();
    i.commitments.retain(|c| c.label != "Office travel");
    i.commitments.push(CommitmentIn { id: "office".into(), spread: true, category: "office_travel".into(), ..commitment("Office travel", 540, 1, Some(HDFC), Bucket::Needs) });
    i.accounts.push(AccountIn { kind: Kind::Wallet, default_category: Some("office_travel".into()), ..acct(WALLET, "Rail wallet", 0, false, Role::Other) });
    i
}

fn row(txn: &str, account: &str, debit: bool, amount: i64, category: &str) -> BankRow {
    let (role, spends) = match account {
        HDFC => (Role::Spending, true),
        KOTAK => (Role::Reserve, false),
        _ => (Role::Other, true),
    };
    BankRow { txn_id: txn.into(), on: DAY, amount, debit, account_id: account.into(), role, spends, category: category.into(), personal_extra: false, pass_through: false, moved: false }
}

fn balance(i: &mut PlanInput, id: &str, by: i64) {
    let a = i.accounts.iter_mut().find(|a| a.id == id).expect("the account");
    a.balance += by;
}

/// What office travel still holds in HDFC.
fn held(p: &Plan) -> i64 {
    p.fixed.iter().find(|f| f.commitment_id == "office").map_or(0, |f| f.left_paise)
}

/// ₹40 by rickshaw from HDFC.
fn rickshaw(i: &mut PlanInput) {
    i.bank_rows.push(row("rick", HDFC, true, 4_000, "office_travel"));
    balance(i, HDFC, -4_000);
}

/// ₹300 from HDFC into the Rail wallet: the bank's debit (filed `transfer` when it paired) and the
/// wallet's credit.
fn top_up(i: &mut PlanInput) {
    i.bank_rows.push(row("top-hdfc", HDFC, true, 30_000, "transfer"));
    i.bank_rows.push(row("top-wallet", WALLET, false, 30_000, "transfer"));
    balance(i, HDFC, -30_000);
    balance(i, WALLET, 30_000);
}

/// A ₹15 train fare from the wallet.
fn fare(i: &mut PlanInput) {
    i.bank_rows.push(row("fare", WALLET, true, 1_500, "office_travel"));
    balance(i, WALLET, -1_500);
}

#[test]
fn row_1_payday_holds_the_month_in_hdfc() {
    let p = plan(&base());
    assert_eq!(held(&p), 54_000);
    assert!(p.in_hand.held.iter().any(|h| h.label == "Office travel" && h.paise == 54_000));
}

#[test]
fn row_2_a_rickshaw_from_hdfc_lowers_the_hold_and_free_money_stays() {
    let before = plan(&base());
    let mut i = base();
    rickshaw(&mut i);
    let p = plan(&i);
    assert_eq!(held(&p), 50_000);
    assert_eq!(p.cash.free, before.cash.free);
    assert_eq!(p.safe_to_spend.paise, before.safe_to_spend.paise);
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise, "never the wants allowance");
}

#[test]
fn row_3_a_top_up_lowers_the_hold_and_the_wallet_shows_it() {
    let mut i = base();
    rickshaw(&mut i);
    let before = plan(&i);
    top_up(&mut i);
    let p = plan(&i);
    assert_eq!(held(&p), 20_000);
    assert_eq!(p.cash.free, before.cash.free);
    assert_eq!(p.safe_to_spend.paise, before.safe_to_spend.paise);
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise);
    let w = p.accounts.iter().find(|a| a.account_id == WALLET).unwrap();
    assert_eq!(w.balance_paise, 30_000);
    // Its money is kept for office travel: not free spending money.
    assert_eq!(w.free.paise, 0);
    assert_eq!(w.earmarks.iter().map(|m| (m.kind, m.label.as_str(), m.paise)).collect::<Vec<_>>(), [(EarmarkKind::FixedPayments, "Office travel", 30_000)]);
}

#[test]
fn row_4_a_fare_from_the_wallet_lowers_the_wallet_only_and_is_office_travel_spending() {
    let mut i = base();
    rickshaw(&mut i);
    top_up(&mut i);
    let before = plan(&i);
    fare(&mut i);
    let p = plan(&i);
    assert_eq!(held(&p), 20_000, "the top-up already paid it");
    assert_eq!(p.cash.free, before.cash.free);
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise);
    assert_eq!(p.accounts.iter().find(|a| a.account_id == WALLET).unwrap().balance_paise, 28_500);
    // What was used: the rickshaw and the fare, never the top-up.
    let (from, to) = (p.period.start, i.today);
    assert_eq!(used_on_budgets(&i, from, to), [("office_travel".to_string(), 5_500, 2)]);
    assert!(spent_by_category(&i, &p.spending, from, to).iter().all(|c| c.0 != "office_travel" && c.0 != "transfer"));
}

#[test]
fn row_5_an_over_run_comes_from_savings_never_the_wants_allowance() {
    let mut i = base();
    // HDFC holds just its spending pot and the savings move, so what goes past the hold shows.
    let p = plan(&i);
    let tight = p.cash.alloc_remaining + p.spending.left_paise - p.cash.free_before_top_up;
    balance(&mut i, HDFC, tight);
    let before = plan(&i);
    assert_eq!(before.cash.alloc_to_move, before.cash.alloc_remaining, "the whole move fits");
    for (n, paise) in [("a", 30_000), ("b", 30_000)] {
        i.bank_rows.push(row(n, HDFC, true, paise, "office_travel"));
        balance(&mut i, HDFC, -paise);
    }
    let p = plan(&i);
    assert_eq!(held(&p), 0);
    assert_eq!(p.spending.spread_paid[0].paid_paise, 54_000);
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise, "the ₹60 past the budget is a need");
    assert_eq!(p.spending.personal_left_paise, before.spending.personal_left_paise);
    assert_eq!(p.safe_to_spend.paise, before.safe_to_spend.paise);
    assert_eq!(p.cash.alloc_to_move, before.cash.alloc_to_move - 6_000, "taken from the savings move");
}

#[test]
fn a_cab_on_my_own_travel_never_pays_office_travel() {
    let before = plan(&base());
    let mut i = base();
    i.bank_rows.push(row("cab", HDFC, true, 4_000, "travel"));
    balance(&mut i, HDFC, -4_000);
    let p = plan(&i);
    assert_eq!(held(&p), 54_000);
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise + 4_000, "my travel is spending");
}

#[test]
fn a_top_up_into_a_wallet_with_no_category_pays_nothing() {
    let mut i = base();
    i.accounts.iter_mut().find(|a| a.id == WALLET).unwrap().default_category = None;
    top_up(&mut i);
    let p = plan(&i);
    assert_eq!(held(&p), 54_000);
    assert_eq!(spend_seen(&i, p.period.start, i.today).spread_paid, [("office".to_string(), 0)]);
}

#[test]
fn a_top_up_pays_only_once_and_only_with_its_wallets_credit() {
    // The bank's debit alone (the wallet's text not read yet) pays nothing: free money never rises
    // on half a story.
    let mut i = base();
    i.bank_rows.push(row("top-hdfc", HDFC, true, 30_000, "transfer"));
    assert_eq!(spend_seen(&i, date!(2026 - 09 - 30), i.today).spread_paid, [("office".to_string(), 0)]);
    // Two credits of the same amount pair with two debits, one each.
    let mut i = base();
    top_up(&mut i);
    i.bank_rows.push(row("top-wallet-2", WALLET, false, 30_000, "transfer"));
    assert_eq!(spend_seen(&i, date!(2026 - 09 - 30), i.today).spread_paid, [("office".to_string(), 30_000)]);
}

/// The review's I2 path: the bank's ₹300 for a top-up arrived first and was filed Office travel by
/// hand (locked, so ingest never re-filed it), then the wallet's credit came.
fn hand_filed_top_up(i: &mut PlanInput) {
    i.bank_rows.push(row("top-hdfc", HDFC, true, 30_000, "office_travel"));
    i.bank_rows.push(row("top-wallet", WALLET, false, 30_000, "transfer"));
    balance(i, HDFC, -30_000);
    balance(i, WALLET, 30_000);
}

#[test]
fn a_hand_filed_top_up_pays_the_hold_once_even_beside_a_same_amount_transfer() {
    let mut i = base();
    hand_filed_top_up(&mut i);
    // An unrelated ₹300 transfer out of HDFC the same week (a card bill): never the top-up as well.
    i.bank_rows.push(row("card-bill", HDFC, true, 30_000, "transfer"));
    balance(&mut i, HDFC, -30_000);
    let p = plan(&i);
    assert_eq!(held(&p), 24_000, "₹300 paid once, not ₹600");
    assert_eq!(spend_seen(&i, p.period.start, i.today).spread_paid, [("office".to_string(), 30_000)]);
}

#[test]
fn a_hand_filed_top_up_is_never_spending_nor_office_travel_used() {
    let mut i = base();
    let before = plan(&i);
    hand_filed_top_up(&mut i);
    fare(&mut i);
    let p = plan(&i);
    let (from, to) = (p.period.start, i.today);
    assert_eq!(used_on_budgets(&i, from, to), [("office_travel".to_string(), 1_500, 1)], "the fare, never the top-up");
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise);
}

#[test]
fn a_my_travel_cab_or_an_unfiled_payment_of_a_top_ups_amount_stays_spending() {
    // Ingest re-files an unlocked my-travel or unfiled top-up debit `transfer`; a ₹300 cab and a
    // ₹300 UPI payment beside the top-up are spending, never taken for it (re-review R1).
    let mut i = base();
    top_up(&mut i);
    let before = plan(&i);
    for (txn, filed) in [("cab", "travel"), ("upi", "uncategorized")] {
        i.bank_rows.push(row(txn, HDFC, true, 30_000, filed));
        balance(&mut i, HDFC, -30_000);
    }
    let p = plan(&i);
    assert_eq!(held(&p), 24_000, "the top-up paid it once, through its own debit");
    assert_eq!(p.spending.spent_paise, before.spending.spent_paise + 60_000);
    // Exactly as if they were any other ₹300 spends (a meal), with no top-up beside them to confuse.
    let mut meals = i.clone();
    for r in meals.bank_rows.iter_mut().filter(|r| r.txn_id == "cab" || r.txn_id == "upi") {
        r.category = "food".into();
    }
    let as_meals = plan(&meals);
    assert_eq!((p.safe_to_spend.paise, p.spending.personal_left_paise), (as_meals.safe_to_spend.paise, as_meals.spending.personal_left_paise));
    let by = spent_by_category(&i, &p.spending, p.period.start, i.today);
    assert!(by.iter().any(|c| c.0 == "travel") && by.iter().any(|c| c.0 == "uncategorized"));
    assert_eq!(spend_seen(&i, p.period.start, i.today).top_ups, ["top-hdfc".to_string()]);
}

#[test]
fn a_top_up_never_pairs_with_a_move_a_tap_or_a_cred_row() {
    for (moved, pass_through) in [(true, false), (false, true)] {
        let mut i = base();
        i.bank_rows.push(BankRow { moved, pass_through, ..row("kotak-move", HDFC, true, 30_000, "transfer") });
        i.bank_rows.push(row("top-wallet", WALLET, false, 30_000, "transfer"));
        assert_eq!(spend_seen(&i, date!(2026 - 09 - 30), i.today).spread_paid, [("office".to_string(), 0)], "moved {moved}, CRED {pass_through}");
    }
}

#[test]
fn a_refunded_fare_is_taken_off_what_was_used() {
    let mut i = base();
    top_up(&mut i);
    fare(&mut i);
    fare(&mut i);
    i.bank_rows.last_mut().unwrap().txn_id = "fare-2".into();
    // The second ticket cancelled: its money back in the wallet, filed office travel.
    i.bank_rows.push(row("fare-back", WALLET, false, 1_500, "office_travel"));
    let (from, to) = (plan(&i).period.start, i.today);
    assert_eq!(used_on_budgets(&i, from, to), [("office_travel".to_string(), 1_500, 2)]);
    // Never below nothing: a budget brought to nothing is not shown.
    i.bank_rows.push(row("more-back", WALLET, false, 9_000, "office_travel"));
    assert_eq!(used_on_budgets(&i, from, to), []);
}

/// December as data (no special code): the usual budget A is paused through this month and a
/// one-month budget B, ending this month, holds what is left. B alone takes the office travel debits
/// and top-ups; A holds nothing. Next period A holds its full amount and B is gone.
fn paused_and_one_month(today: Date) -> PlanInput {
    use super::calendar::month_index;
    let mut i = base();
    i.today = today;
    i.commitments.retain(|c| c.id != "office");
    let oct = month_index(date!(2026 - 10 - 01));
    let a = CommitmentIn { id: "a".into(), spread: true, category: "office_travel".into(), paused_until: Some(oct), ..commitment("office travel", 1_084, 1, Some(HDFC), Bucket::Needs) };
    let b = CommitmentIn { id: "b".into(), spread: true, category: "office_travel".into(), end_month: Some(oct), ..commitment("office travel December", 400, 1, Some(HDFC), Bucket::Needs) };
    // A first, so a paused A taking debits would show.
    i.commitments.extend([a, b]);
    i
}

fn holds(p: &Plan, id: &str) -> Option<i64> {
    p.fixed.iter().find(|f| f.commitment_id == id).map(|f| f.left_paise)
}

#[test]
fn a_paused_budget_takes_nothing_while_a_one_month_budget_takes_it_all() {
    let mut i = paused_and_one_month(date!(2026 - 10 - 05));
    rickshaw(&mut i);
    top_up(&mut i);
    fare(&mut i);
    let seen = spend_seen(&i, date!(2026 - 09 - 30), i.today);
    assert_eq!(seen.spread_paid, [("a".to_string(), 0), ("b".to_string(), 34_000)]);
    let p = plan(&i);
    assert_eq!(holds(&p, "a"), None, "A holds nothing while paused");
    assert_eq!(holds(&p, "b"), Some(6_000), "₹400 less the ₹40 rickshaw and the ₹300 top-up");

    // The next period: A holds its whole ₹1,084 again; B has ended.
    let p = plan(&paused_and_one_month(date!(2026 - 11 - 05)));
    assert_eq!(holds(&p, "a"), Some(108_400));
    assert_eq!(holds(&p, "b"), None);
}

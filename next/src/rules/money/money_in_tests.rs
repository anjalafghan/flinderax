use time::{macros::date, Date};

use super::*;
use crate::rules::money::cash::HeldKind;
use crate::rules::money::input::{BankRow, GoalIn};
use crate::rules::money::move_share::MoveIn;
use crate::rules::money::test_fixtures::{fixture, need, HDFC, KOTAK};
use crate::rules::money::{plan, Plan};

/// The fixture's day (5 Oct 2026; the pay period started on 30 Sep).
const TODAY: Date = date!(2026 - 10 - 05);
const FROM: Date = date!(2026 - 09 - 30);
/// The broker's money back, as in the owner's real text (₹31,797.21).
const BACK: i64 = 3_179_721;

fn row(id: &str, account: &str, role: Role, on: Date, amount: i64, debit: bool, category: &str) -> LedgerRow {
    LedgerRow {
        personal_extra: false,
        txn_id: id.into(),
        account_id: account.into(),
        role,
        spends: role == Role::Spending,
        wallet: false,
        on,
        amount,
        debit,
        category: category.into(),
        merchant: Some("ZERODHA BROKING LIMITED".into()),
        raw: None,
        rail: None,
    }
}

fn hdfc_credit(id: &str, on: Date, amount: i64, category: &str) -> LedgerRow {
    row(id, HDFC, Role::Spending, on, amount, false, category)
}

fn ids(rows: Vec<&LedgerRow>) -> Vec<&str> {
    rows.into_iter().map(|r| r.txn_id.as_str()).collect()
}

/// The fixture with `amount` landed in HDFC on 3 Oct, filed `category` (the balance holds it).
fn landed(category: &str, amount: i64) -> PlanInput {
    let mut i = fixture();
    // A cushion, so the month's own savings move is all free before the money came.
    i.accounts.iter_mut().find(|a| a.id == HDFC).unwrap().balance += amount + 10_000_000;
    i.bank_rows.push(BankRow {
        txn_id: "in".into(),
        on: date!(2026 - 10 - 03),
        amount,
        debit: false,
        account_id: HDFC.into(),
        role: Role::Spending,
        spends: true,
        category: category.into(),
        personal_extra: false, pass_through: false,
        moved: false,
    });
    i
}

fn held(p: &Plan, kind: HeldKind) -> i64 {
    p.in_hand.held.iter().filter(|h| h.kind == kind).map(|h| h.paise).sum()
}

#[test]
fn only_unexplained_spending_credits_ask() {
    let rows = vec![
        // The broker's money: the payee is in the holder's own name, so ingest filed it `transfer`;
        // no own account sent it, so it asks.
        hdfc_credit("broker", date!(2026 - 10 - 03), BACK, "transfer"),
        hdfc_credit("small", date!(2026 - 10 - 03), 99_999, "uncategorized"),
        hdfc_credit("refund", date!(2026 - 10 - 03), 500_000, "refund"),
        hdfc_credit("before", date!(2026 - 09 - 29), 500_000, "uncategorized"),
        row("kotak-in", KOTAK, Role::Reserve, date!(2026 - 10 - 03), 500_000, false, "uncategorized"),
        // Moved from Kotak: an equal debit there two days before.
        row("kotak-out", KOTAK, Role::Reserve, date!(2026 - 10 - 01), 700_000, true, "transfer"),
        hdfc_credit("from-kotak", date!(2026 - 10 - 03), 700_000, "transfer"),
        // Salary (about the pay).
        hdfc_credit("salary", date!(2026 - 09 - 30), 7_549_900, "income"),
        hdfc_credit("tapped", date!(2026 - 10 - 04), 250_000, "uncategorized"),
        hdfc_credit("said", date!(2026 - 10 - 04), 250_000, SAVE),
    ];
    let ex = Explained { txns: ["tapped".to_string()].into(), pay: vec![7_549_900], typed: Vec::new() };
    assert_eq!(ids(asked(&rows, &ex, FROM, TODAY)), ["broker"]);
}

#[test]
fn one_debit_explains_one_credit() {
    let rows = vec![
        row("out", KOTAK, Role::Reserve, date!(2026 - 10 - 02), 500_000, true, "transfer"),
        hdfc_credit("a", date!(2026 - 10 - 02), 500_000, "uncategorized"),
        hdfc_credit("b", date!(2026 - 10 - 04), 500_000, "uncategorized"),
    ];
    assert_eq!(ids(asked(&rows, &Explained::default(), FROM, TODAY)), ["b"]);
}

#[test]
fn save_holds_it_and_makes_the_move() {
    let base = plan(&landed("transfer", BACK));
    let p = plan(&landed(SAVE, BACK));
    assert_eq!(p.budget.allocation_paise, base.budget.allocation_paise + BACK, "it joins this month's savings move");
    assert_eq!(held(&p, HeldKind::MoneyIn), BACK, "{:?}", p.in_hand);
    assert_eq!(p.safe_to_spend.paise, base.safe_to_spend.paise, "never free to spend");
    assert_eq!(p.spending.personal_allowance_paise, base.spending.personal_allowance_paise);
    let a = p.actions.iter().find(|a| a.text.starts_with("Move ₹31,797.21 HDFC → Kotak")).unwrap_or_else(|| panic!("{:#?}", p.actions));
    assert_eq!(a.text, "Move ₹31,797.21 HDFC → Kotak: money that came in, to savings");
    let l = a.ledger.as_ref().unwrap();
    assert_eq!((l.kind, l.key.as_str(), l.amount_paise, l.from_account_id.as_deref(), l.to_account_id.as_deref()), ("allocation", "2026-09-30", BACK, Some(HDFC), Some(KOTAK)));
    // The month's own top-up is still its own button, for what it was before.
    let top_up = base.actions.iter().find(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "allocation")).unwrap().ledger.clone().unwrap();
    let rest = p.actions.iter().filter_map(|a| a.ledger.as_ref()).find(|l| l.kind == "allocation" && l.amount_paise != BACK).unwrap();
    assert_eq!(rest.amount_paise, top_up.amount_paise);
}

#[test]
fn once_moved_it_is_gone_from_the_actions() {
    let mut i = landed(SAVE, BACK);
    i.allocation.moved = BACK;
    i.allocation.moves = vec![MoveIn { move_ref: "tap:m".into(), at: "2026-10-04T06:00:00Z".into(), day: date!(2026 - 10 - 04), amount: BACK }];
    i.accounts.iter_mut().find(|a| a.id == HDFC).unwrap().balance -= BACK;
    i.accounts.iter_mut().find(|a| a.id == KOTAK).unwrap().balance += BACK;
    let p = plan(&i);
    assert_eq!(held(&p, HeldKind::MoneyIn), 0);
    assert!(!p.actions.iter().any(|a| a.text.contains("money that came in")), "{:#?}", p.actions);
    // A move from before the money came was the month's own savings, not this.
    let mut early = landed(SAVE, BACK);
    early.allocation.moved = 100_000;
    early.allocation.moves = vec![MoveIn { move_ref: "tap:e".into(), at: "2026-10-01T06:00:00Z".into(), day: date!(2026 - 10 - 01), amount: 100_000 }];
    assert_eq!(held(&plan(&early), HeldKind::MoneyIn), BACK);
}

#[test]
fn saved_money_refills_a_goal_that_is_behind() {
    let goal = |i: &mut PlanInput| i.goals = vec![need("emergency", 500_000, 100_000, None, 1)];
    let mut base = landed("transfer", BACK);
    goal(&mut base);
    let mut saved = landed(SAVE, BACK);
    goal(&mut saved);
    let share = |p: &Plan| p.budget.goals.iter().find(|g| g.id == "emergency").unwrap().this_month_paise;
    assert_eq!(share(&plan(&saved)), share(&plan(&base)) + BACK, "the need goal takes it, by priority, with the move");
}

#[test]
fn spend_raises_myself_once() {
    let base = plan(&landed("transfer", BACK));
    let p = plan(&landed(SPEND, BACK));
    assert_eq!(p.spending.personal_allowance_paise, base.spending.personal_allowance_paise + BACK);
    assert_eq!(p.pots.myself.of_paise, base.pots.myself.of_paise + BACK);
    assert!(p.safe_to_spend.paise > base.safe_to_spend.paise, "Myself left grows");
    assert_eq!(p.budget.allocation_paise, base.budget.allocation_paise, "not savings");
    assert_eq!(held(&p, HeldKind::MoneyIn), 0);
    assert!(p.budget.personal.how.terms.iter().any(|t| t.label == "Money in" && t.paise == BACK), "{:?}", p.budget.personal.how);
    // Counted once, never also as spending, and not in the next pay period.
    assert_eq!(p.spending.spent_paise, base.spending.spent_paise);
    let next = PlanInput { today: date!(2026 - 10 - 31), ..landed(SPEND, BACK) };
    let after = PlanInput { today: date!(2026 - 10 - 31), ..landed("transfer", BACK) };
    assert_eq!(plan(&next).spending.personal_allowance_paise, plan(&after).spending.personal_allowance_paise);
}

#[test]
fn a_typed_balance_above_what_was_expected_asks_once() {
    let none = Explained::default();
    let check = TypedCheck { account_id: HDFC.into(), on: date!(2026 - 10 - 04), expected: 4_000_000, bank: 4_000_000 + BACK };
    let q = gap(&check, &[], &none, FROM, TODAY).unwrap();
    assert_eq!((q.id.as_str(), q.amount, q.on), ("gap:hdfc", BACK, date!(2026 - 10 - 04)));
    // A credit of that amount near it explains it (the typed one, or the bank's).
    assert_eq!(gap(&check, &[hdfc_credit("t", date!(2026 - 10 - 02), BACK, SAVE)], &none, FROM, TODAY), None);
    assert!(gap(&TypedCheck { bank: 4_099_999, ..check.clone() }, &[], &none, FROM, TODAY).is_none(), "under ₹1,000");
    assert!(gap(&TypedCheck { bank: 3_000_000, ..check.clone() }, &[], &none, FROM, TODAY).is_none(), "less than expected");
    assert!(gap(&TypedCheck { on: date!(2026 - 09 - 29), ..check }, &[], &none, FROM, TODAY).is_none(), "before the pay period");
}

#[test]
fn a_bank_text_after_a_typed_gap_is_not_counted_twice() {
    let typed = hdfc_credit("typed", date!(2026 - 10 - 03), BACK, SPEND);
    let text = hdfc_credit("text", date!(2026 - 10 - 05), BACK, "transfer");
    let ex = Explained { typed: vec![(HDFC.into(), typed.on, BACK)], ..Default::default() };
    assert!(asked(&[typed.clone(), text.clone()], &ex, FROM, TODAY).is_empty());
    // Only the typed row is counted.
    let rows: Vec<BankRow> = [typed, text].iter().map(|r| r.bank_row(false, false)).collect();
    assert_eq!(totals(&rows, FROM, TODAY), (0, BACK));
}

#[test]
fn questions_are_worded_with_the_account() {
    let mut i = fixture();
    i.money_in = vec![MoneyInIn { id: "x".into(), account_id: HDFC.into(), on: date!(2026 - 10 - 03), amount: BACK }];
    assert_eq!(plan(&i).money_in[0].text, "₹31,797.21 came into HDFC on 3 Oct. What was it?");
}


#[test]
fn saved_money_is_held_ahead_of_the_allowance() {
    // Little cushion: the account holds the money in, but not the allowance as well. Saved, the
    // money is still all held to move; it never pays the allowance's shortfall.
    let mut i = landed(SAVE, BACK);
    i.accounts.iter_mut().find(|a| a.id == HDFC).unwrap().balance -= 8_000_000;
    let p = plan(&i);
    assert_eq!(held(&p, HeldKind::MoneyIn), BACK, "{:?}", p.in_hand);
    assert!(p.actions.iter().any(|a| a.text == "Move ₹31,797.21 HDFC → Kotak: money that came in, to savings"), "{:#?}", p.actions);
}

#[test]
fn saved_money_never_leaks_through_a_skipped_goal() {
    // Review C1: a need goal skipped this period hands its share back as personal money; saved money
    // in must not join that handback.
    let goal = |i: &mut PlanInput| i.goals = vec![GoalIn { skipped: true, ..need("fan", 500_000, 0, Some(date!(2027 - 03 - 01)), 1) }];
    let mut base = landed("transfer", BACK);
    goal(&mut base);
    let mut saved = landed(SAVE, BACK);
    goal(&mut saved);
    let (b, p) = (plan(&base), plan(&saved));
    assert_eq!(p.spending.personal_allowance_paise, b.spending.personal_allowance_paise, "Myself never grows");
    assert_eq!(p.budget.skipped_paise, b.budget.skipped_paise);
    assert_eq!(p.budget.allocation_paise, b.budget.allocation_paise + BACK, "all of it moves");
    assert_eq!(held(&p, HeldKind::MoneyIn), BACK);
}

#[test]
fn the_money_in_move_is_never_more_than_the_account_holds() {
    // Review I1: no cushion, and the card money held first: only what is free can move.
    let mut i = landed(SAVE, BACK);
    i.accounts.iter_mut().find(|a| a.id == HDFC).unwrap().balance -= 10_000_000;
    let p = plan(&i);
    let free_before = p.cash.free_before_top_up;
    assert!(free_before > 0 && free_before < BACK, "{free_before}");
    assert_eq!(held(&p, HeldKind::MoneyIn), free_before, "{:?}", p.in_hand);
    assert!(p.cash.free >= 0);
    let moves: i64 = p.actions.iter().filter_map(|a| a.ledger.as_ref()).filter(|l| l.kind == "allocation").map(|l| l.amount_paise).sum();
    assert!(moves <= free_before, "{:#?}", p.actions);
}

#[test]
fn a_typed_gap_covers_a_bank_row_from_earlier_in_the_period() {
    // Review I2: typed on the 4th, the statement's row for it dated the 1st.
    let typed = hdfc_credit("typed", date!(2026 - 10 - 04), BACK, SAVE);
    let stmt = hdfc_credit("stmt", date!(2026 - 10 - 01), BACK, "transfer");
    let ex = Explained { typed: vec![(HDFC.into(), typed.on, BACK)], ..Default::default() };
    assert!(asked(&[typed.clone(), stmt.clone()], &ex, FROM, TODAY).is_empty());
    // And a gap checked on the 4th is explained by a credit from the 1st.
    let check = TypedCheck { account_id: HDFC.into(), on: date!(2026 - 10 - 04), expected: 0, bank: BACK };
    assert_eq!(gap(&check, &[stmt], &Explained::default(), FROM, TODAY), None);
    // A credit after the check's day + 3 is new money.
    let later = hdfc_credit("later", date!(2026 - 10 - 08), BACK, "transfer");
    assert_eq!(ids(asked(&[typed, later], &ex, FROM, date!(2026 - 10 - 10))), ["later"]);
}

#[test]
fn a_typed_gap_about_the_pay_is_salary() {
    // Review I3.
    let check = TypedCheck { account_id: HDFC.into(), on: date!(2026 - 10 - 01), expected: 100_000, bank: 100_000 + 7_500_000 };
    assert_eq!(gap(&check, &[], &Explained { pay: vec![7_549_900], ..Default::default() }, FROM, TODAY), None);
}

#[test]
fn a_move_counts_from_the_local_day() {
    // Review M1: tapped at 01:00 in India on the credit's day (still the day before in UTC).
    let mut i = landed(SAVE, BACK);
    i.allocation.moved = BACK;
    i.allocation.moves = vec![MoveIn { move_ref: "tap:m".into(), at: "2026-10-02T19:30:00Z".into(), day: date!(2026 - 10 - 03), amount: BACK }];
    assert_eq!(to_move(&i, FROM, BACK), 0);
}

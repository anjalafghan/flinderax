//! Card EMIs as card money (S6-R1): held in the card's pay-from account until the bill, and each
//! statement split into its EMI part (already held) and card spending (to move).

use time::macros::date;

use super::*;
use crate::rules::money::calendar::month_index;
use crate::rules::money::earmarks::{AccountEarmarks, EarmarkKind};
use crate::rules::money::input::{Bucket, CommitmentIn, PlanInput};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{card, commitment, fixture, KOTAK};

/// The AC EMI: ₹3,815 a month on card `c1` (paid from Kotak), its last instalment in January 2027.
fn ac_emi() -> CommitmentIn {
    let mut c = commitment("AC EMI", 3_815, 13, Some(KOTAK), Bucket::Savings);
    c.id = "ac-emi".into();
    c.card_id = Some("c1".into());
    c.start_month = Some(month_index(date!(2026 - 11 - 01)));
    c.end_month = Some(month_index(date!(2027 - 01 - 01)));
    c
}

/// 1 Dec 2026, just after the 30 Nov payday (December money): Main Card's last statement was on
/// 23 Nov (due 13 Dec), with the AC EMI on it.
fn dec_input() -> PlanInput {
    let mut i = fixture();
    i.today = date!(2026 - 12 - 01);
    i.commitments.push(ac_emi());
    i.cards = vec![card("c1", "Main Card", 0)];
    let c = &mut i.cards[0];
    c.statement_date = Some(date!(2026 - 11 - 23));
    c.due_date = Some(date!(2026 - 12 - 13));
    c.due_now = 1_000_000;
    c.next_due_date = Some(date!(2027 - 01 - 13));
    fill(&mut i);
    i
}

fn account<'a>(p: &'a crate::rules::money::Plan, id: &str) -> &'a AccountEarmarks {
    p.accounts.iter().find(|a| a.account_id == id).expect("the account")
}

#[test]
fn bill_10000_with_emi_3815_moves_6185() {
    let i = dec_input();
    let s = bill_split(&i.cards[0]).expect("a split");
    assert_eq!((s.total_due_paise, s.emi_paise, s.card_spending_paise), (1_000_000, 381_500, 618_500));
    assert_eq!((s.already_moved_paise, s.to_move_paise), (0, 618_500));
    assert_eq!(s.due_date, date!(2026 - 12 - 13));
    let mut moved = i.cards[0].clone();
    moved.due_covered = 700_000;
    assert_eq!(bill_split(&moved).unwrap().to_move_paise, 0, "never below nothing");
}

#[test]
fn an_emi_past_its_last_month_has_no_part_in_the_bill() {
    let mut i = dec_input();
    i.today = date!(2027 - 03 - 01);
    i.cards[0].statement_date = Some(date!(2027 - 02 - 23));
    i.cards[0].due_date = Some(date!(2027 - 03 - 13));
    fill(&mut i);
    let s = bill_split(&i.cards[0]).unwrap();
    assert_eq!((s.emi_paise, s.card_spending_paise), (0, 1_000_000));
    assert_eq!(i.cards[0].emi_held, 0);
}

#[test]
fn card_without_days_has_no_split() {
    let mut i = dec_input();
    let c = &mut i.cards[0];
    (c.statement_date, c.due_date, c.next_due_date) = (None, None, None);
    fill(&mut i);
    assert_eq!(bill_split(&i.cards[0]), None);
    // EMIs still count first in the plan.
    assert_eq!(plan(&i).budget.card_emis_paise, 381_500);
}

#[test]
fn emi_is_held_in_the_pay_from_account() {
    let i = dec_input();
    // December's instalment (this pay period's) and November's, on the bill due 13 Dec.
    assert_eq!(i.cards[0].emi_held, 2 * 381_500);
    let p = plan(&i);
    let kotak = account(&p, KOTAK);
    let card_money: i64 = kotak.earmarks.iter().filter(|m| m.kind == EarmarkKind::CardMoney).map(|m| m.paise).sum();
    assert!(card_money >= 381_500, "{:?}", kotak.earmarks);
    // The EMI part is not card money to move from HDFC: only the card spending is.
    let out = p.cards.iter().find(|c| c.card_id == "c1").unwrap();
    assert_eq!(out.to_move_paise, 1_000_000 - 2 * 381_500);
    assert_eq!(out.bill_split.as_ref().map(|s| s.to_move_paise), Some(618_500));
}

#[test]
fn a_paused_card_emi_is_not_held_that_month() {
    let mut i = dec_input();
    i.commitments.last_mut().unwrap().paused_until = Some(month_index(date!(2026 - 12 - 01)));
    fill(&mut i);
    assert_eq!(i.cards[0].emi_held, 0, "paused up to December: nothing held, the bills come out of savings");
    assert_eq!(plan(&i).budget.card_emis_paise, 0, "taken from savings that month");
    // The bank bills it anyway: the bill's EMI part is still the instalment.
    i.today = date!(2026 - 12 - 24);
    i.cards[0].statement_date = Some(date!(2026 - 12 - 23));
    i.cards[0].due_date = Some(date!(2027 - 01 - 13));
    fill(&mut i);
    assert_eq!(bill_split(&i.cards[0]).unwrap().emi_paise, 381_500);
}

#[test]
fn a_paid_bill_holds_only_this_months_instalment() {
    let mut i = dec_input();
    i.today = date!(2026 - 12 - 20);
    fill(&mut i);
    assert_eq!(i.cards[0].emi_held, 381_500, "the 13 Dec bill is paid; December's waits for the 23 Dec statement");
}

#[test]
fn the_move_action_moves_only_the_card_spending() {
    let mut i = dec_input();
    // Paid from savings already: only this pay period's instalment is held.
    i.cards[0].due_now = 1_000_000;
    i.cards[0].emi_held = 381_500;
    let p = plan(&i);
    let a = p.actions.iter().find(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "card_bill")).expect("the card's move");
    let l = a.ledger.as_ref().unwrap();
    assert_eq!(l.amount_paise, 618_500, "{}", a.text);
    assert!(a.text.starts_with("Move ₹6,185 "), "{}", a.text);
    assert!(l.key.starts_with("c1:"), "the key names the card, so the bill can be opened from it");
}

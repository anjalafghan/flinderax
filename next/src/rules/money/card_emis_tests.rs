//! Card money (S6-R1, fix round 2): anything a card pays (an EMI, a want, a need, an envelope bought
//! on it) has its money moved to the card's pay-from account at payday, or left there, and held as
//! that card's money until the bill that carries it is paid. The card's move asks only for the
//! bill's card spending not already held; the bill sheet and the move read the same figures.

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

/// Claude, ₹2,444 a month, a want paid by Main Card (`c1`), its money in Kotak.
fn claude() -> CommitmentIn {
    let mut c = commitment("Claude", 2_444, 5, Some(KOTAK), Bucket::Wants);
    c.id = "claude".into();
    c.category = "subscriptions".into();
    c.card_id = Some("c1".into());
    c
}

/// 1 Dec 2026, just after the 30 Nov payday (December money): Main Card's last statement was on
/// 23 Nov (due 13 Dec), ₹10,000 with the AC EMI's November instalment on it; nothing since.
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

fn card_money(p: &crate::rules::money::Plan) -> i64 {
    account(p, KOTAK).earmarks.iter().filter(|m| m.kind == EarmarkKind::CardMoney).map(|m| m.paise).sum()
}

/// The card's move in "Do this", if there is one: (amount, the part for the bill due now).
fn card_move(p: &crate::rules::money::Plan) -> Option<(i64, i64)> {
    let due_key = format!("c1:{}", p.cards[0].due_date.map_or("none".to_string(), |d| d.to_string()));
    p.actions.iter().filter_map(|a| a.ledger.as_ref()).find(|l| l.kind == "card_bill").map(|l| {
        let due = if l.parts.is_empty() { if l.key == due_key { l.amount_paise } else { 0 } } else { l.parts.iter().filter(|x| x.key == due_key).map(|x| x.amount_paise).sum() };
        (l.amount_paise, due)
    })
}

#[test]
fn bill_10000_with_emi_3815_moves_6185() {
    let i = dec_input();
    let s = bill_split(&i.cards[0]).expect("a split");
    assert_eq!((s.total_due_paise, s.emi_paise, s.emi_from_savings_paise, s.payments_held_paise, s.card_spending_paise), (1_000_000, 381_500, 0, 0, 618_500));
    assert_eq!((s.already_moved_paise, s.to_move_paise), (0, 618_500));
    assert_eq!(s.due_date, date!(2026 - 12 - 13));
    let mut moved = i.cards[0].clone();
    moved.due_covered = 700_000;
    assert_eq!(bill_split(&moved).unwrap().to_move_paise, 0, "never below nothing");
}

/// C1: the bill due now is covered by its own month's instalment only; this month's waits, held,
/// for the next bill. The sheet and the move say the same.
#[test]
fn between_payday_and_the_due_date_the_move_asks_the_bills_card_spending() {
    let mut i = dec_input();
    // 2 Jan, January's money: the 23 Dec statement (₹10,000, December's instalment on it) is due
    // 13 Jan, and ₹1,000 is spent since.
    i.today = date!(2027 - 01 - 02);
    let c = &mut i.cards[0];
    c.statement_date = Some(date!(2026 - 12 - 23));
    c.due_date = Some(date!(2027 - 01 - 13));
    c.next_due_date = Some(date!(2027 - 02 - 13));
    c.next_bill_est = 100_000;
    fill(&mut i);
    let c = &i.cards[0];
    assert_eq!((c.emi_held_due, c.held_next), (381_500, 381_500), "December's for this bill, January's for the next");
    let p = plan(&i);
    let split = bill_split(&i.cards[0]).unwrap();
    assert_eq!(split.to_move_paise, 618_500);
    let (total, due_part) = card_move(&p).expect("a move");
    assert_eq!(due_part, split.to_move_paise, "the move and the sheet agree on the bill due");
    assert_eq!(total, 618_500, "the ₹1,000 since is under January's instalment held for the next bill");
    assert_eq!(p.cards[0].to_move_paise, total);
    // Both instalments sit in Kotak as card money, whatever the snapshots show of the next bill (I1).
    assert_eq!(card_money(&p), 2 * 381_500);
}

/// I1: the instalment moved at payday is card money before any statement shows it.
#[test]
fn this_months_instalment_is_card_money_before_a_bill_shows_it() {
    let mut i = dec_input();
    i.today = date!(2026 - 12 - 16);
    i.cards[0].due_now = 0;
    i.cards[0].next_bill_est = 50_000;
    fill(&mut i);
    let p = plan(&i);
    assert_eq!(i.cards[0].emi_held_due, 0, "the 13 Dec bill is paid");
    assert_eq!(i.cards[0].held_next, 381_500);
    assert_eq!(card_money(&p), 381_500, "never capped at the ₹500 the snapshot shows");
    assert_eq!(card_move(&p), None, "the ₹500 is under the instalment held");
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
    assert_eq!((i.cards[0].emi_held_due, i.cards[0].held_next), (0, 0));
}

#[test]
fn card_without_days_has_no_split() {
    let mut i = dec_input();
    let c = &mut i.cards[0];
    (c.statement_date, c.due_date, c.next_due_date) = (None, None, None);
    fill(&mut i);
    assert_eq!(bill_split(&i.cards[0]), None);
    assert_eq!(i.cards[0].held_next, 381_500, "this month's instalment is still held");
    assert_eq!(plan(&i).budget.card_emis_paise, 381_500);
}

/// I2: paused, nothing is held that month; the bank bills it anyway, and savings pays it.
#[test]
fn a_paused_card_emi_is_paid_from_savings() {
    let mut i = dec_input();
    i.commitments.last_mut().unwrap().paused_until = Some(month_index(date!(2026 - 12 - 01)));
    i.today = date!(2026 - 12 - 24);
    let c = &mut i.cards[0];
    c.statement_date = Some(date!(2026 - 12 - 23));
    c.due_date = Some(date!(2027 - 01 - 13));
    c.next_due_date = Some(date!(2027 - 02 - 13));
    fill(&mut i);
    let c = &i.cards[0];
    assert_eq!((c.emi_held_due, c.emi_from_savings_due, c.held_next), (0, 381_500, 0));
    assert_eq!(plan(&i).budget.card_emis_paise, 0, "nothing set aside for it that month");
    let s = bill_split(c).unwrap();
    assert_eq!((s.emi_paise, s.emi_from_savings_paise, s.card_spending_paise, s.to_move_paise), (0, 381_500, 618_500, 618_500));
    let p = plan(&i);
    let (_, due_part) = card_move(&p).expect("a move");
    assert_eq!(due_part, s.to_move_paise, "the spending account moves only the card spending");
    assert_eq!(card_money(&p), 381_500, "savings in Kotak pays the paused instalment");
}

#[test]
fn a_paid_bill_holds_only_this_months_instalment() {
    let mut i = dec_input();
    i.today = date!(2026 - 12 - 20);
    fill(&mut i);
    assert_eq!((i.cards[0].emi_held_due, i.cards[0].held_next), (0, 381_500), "the 13 Dec bill is paid; December's waits for the 23 Dec statement");
}

#[test]
fn the_move_action_moves_only_the_card_spending() {
    let p = plan(&dec_input());
    let a = p.actions.iter().find(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "card_bill")).expect("the card's move");
    let l = a.ledger.as_ref().unwrap();
    assert_eq!(l.amount_paise, 618_500, "{}", a.text);
    assert!(a.text.starts_with("Move ₹6,185 "), "{}", a.text);
    assert!(l.key.starts_with("c1:"), "the key names the card, so the bill can be opened from it");
}

/// C2: a want a card pays moves once: with the savings at payday, then held for its bill.
#[test]
fn a_card_paid_want_moves_once() {
    let mut i = dec_input();
    i.today = date!(2026 - 12 - 24);
    let without = plan(&i).budget.allocation_paise;
    i.commitments.push(claude());
    // 24 Dec: the 23 Dec statement carries Claude (₹2,444, swiped 5 Dec) and December's instalment.
    let c = &mut i.cards[0];
    c.statement_date = Some(date!(2026 - 12 - 23));
    c.due_date = Some(date!(2027 - 01 - 13));
    c.next_due_date = Some(date!(2027 - 02 - 13));
    c.due_now = 244_400 + 381_500;
    fill(&mut i);
    let p = plan(&i);
    assert_eq!(p.budget.allocation_paise - without, 244_400, "moved to Kotak with the savings at payday");
    assert_eq!(i.cards[0].payments_held_due, 244_400);
    let s = bill_split(&i.cards[0]).unwrap();
    assert_eq!((s.emi_paise, s.payments_held_paise, s.card_spending_paise, s.to_move_paise), (381_500, 244_400, 0, 0));
    assert_eq!(card_move(&p), None, "the card move does not ask for it again");
    assert_eq!(card_money(&p), 244_400 + 381_500, "held as card money, not spare");
}

/// I4: an envelope bought on a card keeps its money in Kotak as that card's money until the bill
/// that carries the purchase is paid.
#[test]
fn an_envelope_bought_on_a_card_is_held_until_its_bill() {
    let mut i = dec_input();
    i.today = date!(2026 - 12 - 10);
    i.cards[0].bought = vec![(date!(2026 - 12 - 05), 500_000)];
    i.cards[0].next_bill_est = 500_000;
    i.cards[0].due_now = 0;
    fill(&mut i);
    assert_eq!(i.cards[0].held_next, 381_500 + 500_000, "on the 23 Dec statement, not yet billed");
    let p = plan(&i);
    assert_eq!(card_move(&p), None, "nothing to move from HDFC for it");
    assert_eq!(card_money(&p), 381_500 + 500_000);

    // Billed on 23 Dec: held for the bill due 13 Jan.
    i.today = date!(2026 - 12 - 24);
    let c = &mut i.cards[0];
    c.statement_date = Some(date!(2026 - 12 - 23));
    c.due_date = Some(date!(2027 - 01 - 13));
    c.next_due_date = Some(date!(2027 - 02 - 13));
    c.due_now = 500_000 + 381_500;
    c.next_bill_est = 0;
    fill(&mut i);
    assert_eq!(i.cards[0].payments_held_due, 500_000);
    let s = bill_split(&i.cards[0]).unwrap();
    assert_eq!((s.payments_held_paise, s.to_move_paise), (500_000, 0));

    // Once that bill is paid it is gone.
    i.today = date!(2027 - 01 - 14);
    fill(&mut i);
    assert_eq!(i.cards[0].payments_held_due, 0);
}

#[test]
fn without_card_days_an_envelope_bought_on_it_is_held_for_fifty_days() {
    let mut i = dec_input();
    let c = &mut i.cards[0];
    (c.statement_date, c.due_date, c.next_due_date) = (None, None, None);
    c.bought = vec![(date!(2026 - 11 - 20), 100_000)];
    fill(&mut i);
    assert_eq!(i.cards[0].held_next, 381_500 + 100_000);
    i.today = date!(2027 - 01 - 10);
    fill(&mut i);
    assert_eq!(i.cards[0].held_next, 381_500, "past 50 days the bill that carried it is paid");
}

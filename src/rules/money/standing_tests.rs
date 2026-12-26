//! Where the money is: each rupee once, the shortage said by what it falls on.

use time::macros::date;

use super::*;
use crate::rules::money::input::*;
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{card, fixture, gold, need};

fn part(s: &Standing, kind: StandingKind) -> i64 {
    s.parts.iter().filter(|p| p.kind == kind).map(|p| p.paise).sum()
}

#[test]
fn the_gold_gap_names_its_goal_and_says_bills_are_covered() {
    let p = plan(&gold());
    let s = &p.standing;
    assert_eq!(s.short_paise, 683_900);
    assert!(s.short_text.starts_with("₹6,839 promised to "), "{}", s.short_text);
    assert!(s.short_text.contains(" isn't in the bank yet. Cards and bills are covered."), "{}", s.short_text);
    assert_eq!(part(s, StandingKind::Spend), p.safe_to_spend.paise);
    assert_eq!(s.parts.iter().map(|x| x.paise).sum::<i64>(), s.have_paise);
}

/// One spending account and one reserve with a goal; no commitments, a card owed nothing.
fn two_accounts(spend: i64, reserve: i64) -> PlanInput {
    let mut i = fixture();
    i.commitments.clear();
    i.cards = vec![CardIn { spent_this_period: Some(0), tracked_since: None, ..card("c", "Card", 0) }];
    i.goals = vec![need("ef", 100_000, 20_000, Some(date!(2027 - 09 - 01)), 1)];
    (i.accounts[0].balance, i.accounts[1].balance) = (spend, reserve);
    i
}

#[test]
fn a_card_bill_the_reserve_cannot_pay_is_never_called_covered() {
    let mut i = two_accounts(0, 500_000);
    let c = &mut i.cards[0];
    (c.due_now, c.due_covered, c.next_bill_est, c.next_covered) = (900_000, 900_000, 0, 0);
    let s = plan(&i).standing;
    assert!(s.short_text.contains("cards and bills"), "{}", s.short_text);
    assert!(!s.short_text.contains("are covered"), "{}", s.short_text);
    assert_eq!(part(&s, StandingKind::Bills), 500_000, "all that is there is for the bill");
    assert_eq!(part(&s, StandingKind::Savings), 0);
}

#[test]
fn an_overdrawn_account_counts_as_nothing_and_is_said() {
    let mut i = two_accounts(0, -70_000);
    i.goals.clear();
    i.cards.clear();
    i.accounts.truncate(2);
    let s = plan(&i).standing;
    assert_eq!((s.have_paise, s.short_paise), (0, 70_000));
    // The month's savings, if moved, bring it back: said after what it is, never as bills covered.
    assert!(s.short_text.starts_with("₹700 overdrawn."), "{}", s.short_text);
    assert!(!s.short_text.contains("covered"), "{}", s.short_text);
}

#[test]
fn nothing_short_says_nothing_and_plain_savings_are_savings() {
    let s = plan(&two_accounts(0, 2_500_000)).standing;
    assert_eq!((s.short_paise, s.short_text.as_str()), (0, ""));
    assert_eq!((part(&s, StandingKind::Savings), part(&s, StandingKind::Spend)), (2_500_000, 0));
    assert_eq!(s.parts[0].kind, StandingKind::Spend, "yours is always said, at ₹0 too");
}

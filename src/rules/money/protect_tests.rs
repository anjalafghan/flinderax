//! What is left to spend is yours to spend: this month's savings, the card bills and the bills are
//! protected first (ruling 2026-12-22-left-to-spend.md).

use time::macros::date;

use super::cash::HeldKind;
use super::earmarks::EarmarkKind;
use super::input::*;
use super::test_fixtures::{card, commitment, fixture};
use super::{plan, Plan};
use crate::rules::money::calendar::Freq;

/// ₹50,000 of pay, ₹10,000 of it to spend, the rest saved toward one emergency fund.
fn household(spend: i64, reserve: i64) -> PlanInput {
    let mut i = fixture();
    i.commitments.clear();
    i.cards.clear();
    i.goals.clear();
    (i.incomes[0].amount, i.incomes[0].day) = (5_000_000, 1);
    i.settings.spending = Some(1_000_000);
    i.settings.savings_floor = None;
    (i.accounts[0].balance, i.accounts[1].balance) = (spend, reserve);
    let mut g = GoalIn::new("ef", "Emergency fund", 50_000_000, 1, GoalBucket::Needs);
    (g.safety_net, g.by) = (true, Some(date!(2027 - 06 - 01)));
    i.goals.push(g);
    i.cards.push(CardIn { spent_this_period: Some(0), tracked_since: None, ..card("c", "Card", 0) });
    i
}

fn card_bill(i: &mut PlanInput, paise: i64) {
    let c = &mut i.cards[0];
    (c.due_now, c.due_covered, c.next_bill_est, c.next_covered) = (paise, paise, 0, 0);
}

fn held(p: &Plan, kind: HeldKind) -> i64 {
    p.in_hand.held.iter().filter(|h| h.kind == kind).map(|h| h.paise).sum()
}

/// The plan's figures always add up, whatever is held.
fn adds_up(p: &Plan) {
    let held: i64 = p.in_hand.held.iter().map(|h| h.paise).sum();
    assert_eq!(p.in_hand.in_hand_paise + p.in_hand.short_paise, held + p.in_hand.free_paise, "{:?}", p.in_hand);
    let how: i64 = p.safe_to_spend.how.terms.iter().map(|t| t.paise).sum();
    assert_eq!(how, p.safe_to_spend.paise, "{:?}", p.safe_to_spend.how);
    for a in &p.accounts {
        assert_eq!(a.promised_paise + a.free.paise, a.balance_paise, "{a:?}");
    }
}

/// Moves `paise` from the spending account to the reserve as the monthly move.
fn moved(mut i: PlanInput, paise: i64) -> PlanInput {
    i.accounts[0].balance -= paise;
    i.accounts[1].balance += paise;
    i.allocation.moved += paise;
    i
}

#[test]
fn this_months_savings_come_before_personal_spending() {
    // ₹15,000 in hand, ₹40,000 of savings still to move: nothing is free to spend.
    let p = plan(&household(1_500_000, 0));
    assert_eq!((p.safe_to_spend.paise, p.cash.alloc_to_move, p.cash.alloc_unfunded), (0, 1_500_000, 2_500_000));
    adds_up(&p);
    // Only what is beyond the savings is.
    let p = plan(&household(4_300_000, 0));
    assert_eq!((p.safe_to_spend.paise, p.cash.alloc_unfunded), (300_000, 0));
    adds_up(&p);
}

#[test]
fn making_the_monthly_move_never_changes_what_is_left() {
    for spend in [0, 1_500_000, 3_999_999, 4_300_000, 5_000_000, 9_000_000] {
        for (reserve, bill) in [(0, 0), (100_000, 900_000), (0, 4_600_000), (2_000_000, 900_000)] {
            let mut i = household(spend, reserve);
            card_bill(&mut i, bill);
            let before = plan(&i);
            adds_up(&before);
            let after = plan(&moved(i, before.cash.alloc_to_move));
            adds_up(&after);
            assert_eq!(before.safe_to_spend.paise, after.safe_to_spend.paise, "{spend} {reserve} {bill}");
        }
    }
}

#[test]
fn a_reserve_that_cannot_pay_the_card_holds_spending_money() {
    let mut i = household(1_000_000, 100_000);
    i.allocation.moved = 4_000_000;
    card_bill(&mut i, 900_000);
    let p = plan(&i);
    // ₹9,000 of card money, ₹1,000 there: ₹8,000 of the ₹10,000 is not yours to spend.
    assert_eq!((held(&p, HeldKind::ReserveBills), p.safe_to_spend.paise), (800_000, 200_000));
    assert!(p.accounts[0].earmarks.iter().any(|m| m.kind == EarmarkKind::ReserveBills && m.paise == 800_000));
    assert!(p.actions.iter().any(|a| a.text.starts_with("Move ₹8,000 HDFC → Kotak")), "{:?}", p.actions);
    assert_eq!(p.month_line, "₹2,000 left for you until 1 Nov. ₹8,000 is kept back because Kotak can't cover its card money and bills.");
    adds_up(&p);
    // Moved, it is no longer held and the same is left.
    (i.accounts[0].balance, i.accounts[1].balance) = (200_000, 900_000);
    let p = plan(&i);
    assert_eq!((held(&p, HeldKind::ReserveBills), p.safe_to_spend.paise), (0, 200_000));
}

#[test]
fn a_goal_that_lost_its_money_never_holds_spending_money() {
    // The reserve pays its card money; only the goal's saved money is missing.
    let mut i = household(1_000_000, 1_000_000);
    i.allocation.moved = 4_000_000;
    i.goals[0].saved = 4_000_000;
    card_bill(&mut i, 900_000);
    let p = plan(&i);
    assert_eq!((held(&p, HeldKind::ReserveBills), p.safe_to_spend.paise), (0, 1_000_000));
    assert_eq!(p.funding.goal("ef").unwrap().funded_paise, 100_000);
}

#[test]
fn a_yearly_bills_missing_set_aside_is_protected_too() {
    let mut i = household(1_000_000, 0);
    // Due in April: half of it should be there by October.
    i.commitments.push(CommitmentIn { freq: Freq::Yearly, due_month: Some(4), ..commitment("gym", 6_000, 1, Some("kotak"), Bucket::Needs) });
    i.allocation.moved = 4_000_000;
    let p = plan(&i);
    let set_aside: i64 = p.accounts[1].earmarks.iter().filter(|m| m.kind == EarmarkKind::BillSetAside).map(|m| m.paise).sum();
    assert!(set_aside > 0);
    assert_eq!(p.safe_to_spend.paise, 1_000_000 - set_aside);
    adds_up(&p);
}

#[test]
fn money_owed_comes_before_dates() {
    let mut i = household(1_000_000, 0);
    i.allocation.moved = 4_000_000;
    i.dates = Some(DatesIn { own_paid: 0, carry: 0, budget: 600_000, partner_covers: 0, spent: 0 });
    card_bill(&mut i, 700_000);
    let p = plan(&i);
    assert_eq!((held(&p, HeldKind::ReserveBills), p.cash.for_dates, p.safe_to_spend.paise), (700_000, 300_000, 0));
    adds_up(&p);
}

//! A want or need paid by a card is paid down by that card's spends of its category, like a spread
//! payment by debits of its category: that spending is the planned payment, not Myself spending.

use time::macros::date;

use super::*;
use crate::rules::money::calendar::month_index;
use crate::rules::money::input::{Bucket, CommitmentIn, PlanInput};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{card, commitment, fixture, KOTAK};

/// Claude, ₹2,444 a month, a want paid by Main Card (`c1`).
fn claude() -> CommitmentIn {
    let mut c = commitment("Claude", 2_444, 5, Some(KOTAK), Bucket::Wants);
    c.id = "claude".into();
    c.category = "subscriptions".into();
    c.card_id = Some("c1".into());
    c
}

fn spend(id: &str, on: time::Date, amount: i64, category: &str) -> CardRow {
    CardRow { txn_id: id.into(), card_id: "c1".into(), on, amount, debit: true, category: category.into() }
}

/// 10 Dec 2026, in the pay period from 30 Nov, Claude on the payments list, Main Card tracked.
fn input() -> PlanInput {
    let mut i = fixture();
    i.today = date!(2026 - 12 - 10);
    i.commitments.push(claude());
    i.cards = vec![card("c1", "Main Card", 0)];
    i.cards[0].spent_this_period = Some(0);
    // Snapshots from the period's start to 9 Dec.
    i.cards[0].tracked_since = Some(date!(2026 - 11 - 29));
    i.cards[0].last_updated = Some(date!(2026 - 12 - 09));
    i
}

const TODAY: time::Date = date!(2026 - 12 - 10);

fn period_start(i: &PlanInput) -> time::Date {
    plan(i).period.start
}

#[test]
fn a_card_spend_of_its_category_pays_the_planned_payment_not_myself() {
    let i = input();
    let before = plan(&i).spending.personal_left_paise;
    let from = period_start(&i);

    // The ₹2,444 on the card: the snapshots see it as card spending.
    let mut paid = i.clone();
    paid.cards[0].spent_this_period = Some(244_400);
    fill(&mut paid, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(paid.cards[0].planned_paid, 244_400);
    let p = plan(&paid);
    assert_eq!(p.spending.personal_left_paise, before, "Myself unchanged: the want was planned");
    assert!(p.spending.paid_commitments.contains(&"claude".to_string()), "{:?}", p.spending.paid_commitments);

    // Without it filed under Claude's category it is Myself spending.
    let mut other = i.clone();
    other.cards[0].spent_this_period = Some(244_400);
    fill(&mut other, &[spend("t1", date!(2026 - 12 - 05), 244_400, "food")], from, TODAY);
    assert_eq!(other.cards[0].planned_paid, 0);
    assert_eq!(plan(&other).spending.personal_left_paise, before - 244_400);
}

#[test]
fn only_what_goes_past_the_planned_payment_counts_against_myself() {
    let i = input();
    let before = plan(&i).spending.personal_left_paise;
    let from = period_start(&i);
    let mut more = i.clone();
    more.cards[0].spent_this_period = Some(244_400 + 100_000);
    // Two spends of its category: the first pays it, ₹1,000 of the second goes past it.
    fill(&mut more, &[spend("t1", date!(2026 - 12 - 03), 200_000, "subscriptions"), spend("t2", date!(2026 - 12 - 05), 144_400, "subscriptions")], from, TODAY);
    assert_eq!(more.cards[0].planned_paid, 244_400, "never past its amount");
    assert_eq!(plan(&more).spending.personal_left_paise, before - 100_000);
}

#[test]
fn spends_on_another_card_before_the_period_or_while_paused_pay_nothing() {
    let i = input();
    let from = period_start(&i);
    let mut other_card = spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions");
    other_card.card_id = "c2".into();
    let before_period = spend("t2", from - time::Duration::days(1), 244_400, "subscriptions");
    let mut a = i.clone();
    fill(&mut a, &[other_card, before_period], from, TODAY);
    assert_eq!(a.cards[0].planned_paid, 0);

    let mut paused = i.clone();
    paused.commitments.last_mut().unwrap().paused_until = Some(month_index(date!(2026 - 12 - 01)));
    fill(&mut paused, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(paused.cards[0].planned_paid, 0, "a paused payment costs nothing, so its spend is Myself's");

    // A card EMI (savings) is never paid down by spends: the statement bills it (S6-R1).
    let mut emi = i.clone();
    let c = emi.commitments.last_mut().unwrap();
    c.bucket = Bucket::Savings;
    fill(&mut emi, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(emi.cards[0].planned_paid, 0);
}

/// I3: a swipe counts against Myself only once a snapshot shows it, so it pays a planned payment
/// down only then too: before, neither (no period under-counted).
#[test]
fn a_swipe_after_the_last_snapshot_pays_nothing_down_yet() {
    let mut i = input();
    let from = period_start(&i);
    // The 3 Dec snapshot shows ₹5,000 of other spending; Claude's text arrives on 5 Dec.
    i.cards[0].last_updated = Some(date!(2026 - 12 - 03));
    i.cards[0].spent_this_period = Some(500_000);
    let before = plan(&i).spending.personal_left_paise;
    fill(&mut i, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(i.cards[0].planned_paid, 0);
    assert_eq!(plan(&i).spending.personal_left_paise, before, "the ₹5,000 stays Myself spending");
    // Nor a swipe from before the card's baseline (its spending isn't in this period's figure).
    let mut j = input();
    j.cards[0].tracked_since = Some(date!(2026 - 12 - 06));
    fill(&mut j, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(j.cards[0].planned_paid, 0);
}

/// I4: an envelope bought on a card is paid from the envelope, never Myself: once the snapshots
/// show the purchase it comes off the card's spending.
#[test]
fn an_envelope_bought_on_a_card_is_not_myself_spending() {
    let mut i = input();
    let from = period_start(&i);
    let before = plan(&i).spending.personal_left_paise;
    i.cards[0].bought = vec![(date!(2026 - 12 - 06), 500_000)];
    i.cards[0].spent_this_period = Some(500_000);
    fill(&mut i, &[], from, TODAY);
    assert_eq!(i.cards[0].planned_paid, 500_000);
    assert_eq!(plan(&i).spending.personal_left_paise, before);
}

#[test]
fn a_ledger_purchase_after_the_last_snapshot_pays_a_planned_want_once() {
    let mut i = input();
    let from = period_start(&i);
    i.cards[0].last_updated = Some(date!(2026 - 12 - 03));
    i.cards[0].evidence = Some(crate::rules::money::card_spend::CardEvidence {transaction_count: 1, purchases_paise: 244_400, ..Default::default()});
    i.cards[0].spent_this_period = Some(244_400);
    fill(&mut i, &[spend("t1", date!(2026 - 12 - 05), 244_400, "subscriptions")], from, TODAY);
    assert_eq!(i.cards[0].planned_paid, 244_400);
    assert_eq!(plan(&i).spending.spent_paise, 0);
}

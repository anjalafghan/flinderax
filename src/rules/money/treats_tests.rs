//! Treats: their state, and what enjoying, cancelling and "I moved it" write (Stage 4 Task 4).

use time::macros::date;
use time::Date;

use super::*;
use crate::rules::money::input::{GoalIn, PlanInput};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{gold, need, HDFC, KOTAK};
use crate::rules::money::treat_jar::{JarEntryIn, TreatIn, TreatKind, TreatListIn};
use crate::rules::money::treats_apply::apply;
use crate::rules::week::WeekResultIn;

const NOV30: Date = date!(2026 - 11 - 30);

fn money_treat(id: &str, cost: i64) -> TreatListIn {
    TreatListIn { id: id.into(), name: format!("Treat {id}"), kind: TreatKind::Money, cost: Some(cost), unlock_weeks: None, unlock_jar: None, created_on: date!(2026 - 10 - 01), archived: false }
}

/// `gold()` with a jar since this period, ₹1,000 filled, and the week of 30 Nov good (frozen): ₹250
/// unlocked.
fn input() -> PlanInput {
    let mut i = gold();
    i.questions.clear();
    // The base fixture has only ₹464 beyond Emergency, before the other holds.
    i.accounts.iter_mut().find(|a| a.id == KOTAK).unwrap().balance = 5_000_000;
    i.goals = vec![GoalIn { safety_net: true, ..need("emergency", 100_000, 20_000, None, 1) }];
    i.treat = TreatIn {
        since: Some(NOV30),
        setting_paise: 100_000,
        fills: vec![JarEntryIn { period_key: NOV30, move_ref: "tap:m1".into(), amount: 100_000, on: NOV30, at: "2026-11-30T05:00:00Z".into(), goal_id: None }],
        treats: vec![money_treat("cheap", 25_000), money_treat("dear", 100_000)],
        ..Default::default()
    };
    i.week.results = vec![WeekResultIn { reward_units: 5, week_start: NOV30, gym: 3, healthy: 5, spent: 0, share: 100, good: true }];
    i
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("new{n}")
    }
}

#[test]
fn treat_state_says_what_is_missing() {
    let free = TreatListIn { kind: TreatKind::Free, cost: None, unlock_weeks: Some(4), ..money_treat("f", 1) };
    assert_eq!(treat_state(&free, 3, 0), TreatState::Locked("1 more good week".into()));
    assert_eq!(treat_state(&free, 1, 0), TreatState::Locked("3 more good weeks".into()));
    assert_eq!(treat_state(&free, 4, 0), TreatState::Unlocked);
    assert_eq!(treat_state(&money_treat("m", 100_000), 0, 25_000), TreatState::Locked("₹750 more in the jar".into()));
    assert_eq!(treat_state(&money_treat("m", 25_000), 0, 25_000), TreatState::Unlocked);
    let jar = TreatListIn { kind: TreatKind::Free, cost: None, unlock_jar: Some(50_000), ..money_treat("j", 1) };
    assert_eq!(treat_state(&jar, 0, 25_000), TreatState::Locked("₹250 more in the jar".into()));
}

#[test]
fn enjoying_a_locked_treat_says_why() {
    let i = input();
    let p = plan(&i);
    assert_eq!(p.treat_jar.unlocked_paise, 25_000);
    let enjoy = |id: &str, expect: i64| decide(&i, &p, &TreatAction::Enjoy { treat_id: id.into(), expect_unlocked_paise: expect }, &mut ids());
    assert_eq!(enjoy("dear", 25_000), Err(TreatRefusal::Locked("₹750 more in the jar".into())));
    assert_eq!(enjoy("cheap", 25_001), Err(TreatRefusal::Stale));
    assert_eq!(enjoy("nope", 25_000), Err(TreatRefusal::NotATreat));
}

#[test]
fn enjoying_a_money_treat_is_a_take_back_from_the_jar() {
    let mut i = input();
    let p = plan(&i);
    let writes = decide(&i, &p, &TreatAction::Enjoy { treat_id: "cheap".into(), expect_unlocked_paise: 25_000 }, &mut ids()).unwrap();
    assert!(matches!(&writes[0], TreatWrite::AddTakeBack(t) if t.amount == 25_000 && t.goal_id.is_none() && t.to_spending && t.reason == crate::rules::money::input::TakeBackReason::Treat));
    assert!(matches!(&writes[1], TreatWrite::AddClaim(c) if c.treat_id == "cheap" && c.take_back_id.is_some()));
    apply(&mut i, &writes);
    let p = plan(&i);
    assert_eq!((p.treat_jar.balance_paise, p.treat_jar.unlocked_paise), (75_000, 0));
    // "I moved it": Kotak down, HDFC up, the treat is personal money.
    let tb = i.take_backs[0].id.clone();
    let before: i64 = i.accounts.iter().map(|a| a.balance).sum();
    let (k, h) = (bal(&i, KOTAK), bal(&i, HDFC));
    let writes = decide(&i, &p, &TreatAction::Moved { take_back_id: tb.clone() }, &mut ids()).unwrap();
    assert_eq!(writes, vec![TreatWrite::RecordTap { take_back_id: tb.clone(), amount: 25_000 }]);
    apply(&mut i, &writes);
    assert_eq!((bal(&i, KOTAK), bal(&i, HDFC)), (k - 25_000, h + 25_000));
    assert_eq!(i.accounts.iter().map(|a| a.balance).sum::<i64>(), before);
    let p = plan(&i);
    assert_eq!(p.treat_jar.balance_paise, 75_000);
    // Moved: it can't be cancelled or moved again.
    let claim = i.treat.claims[0].id.clone();
    assert_eq!(decide(&i, &p, &TreatAction::Cancel { claim_id: claim }, &mut ids()), Err(TreatRefusal::AlreadyMoved));
    assert_eq!(decide(&i, &p, &TreatAction::Moved { take_back_id: tb }, &mut ids()), Err(TreatRefusal::AlreadyMoved));
}

fn bal(i: &PlanInput, id: &str) -> i64 {
    i.accounts.iter().find(|a| a.id == id).unwrap().balance
}

#[test]
fn cancelling_gives_the_money_back_to_the_jar() {
    let mut i = input();
    let p = plan(&i);
    let writes = decide(&i, &p, &TreatAction::Enjoy { treat_id: "cheap".into(), expect_unlocked_paise: 25_000 }, &mut ids()).unwrap();
    apply(&mut i, &writes);
    let claim = i.treat.claims[0].id.clone();
    let p = plan(&i);
    let writes = decide(&i, &p, &TreatAction::Cancel { claim_id: claim.clone() }, &mut ids()).unwrap();
    assert_eq!(writes, vec![TreatWrite::RemoveClaim { claim_id: claim }]);
    apply(&mut i, &writes);
    assert!(i.take_backs.is_empty() && i.treat.claims.is_empty());
    assert_eq!(plan(&i).treat_jar.unlocked_paise, 25_000);
    assert_eq!(decide(&i, &p, &TreatAction::Cancel { claim_id: "nope".into() }, &mut ids()), Err(TreatRefusal::NotATreat));
}

/// S4-19: a treat counts good weeks since it was last enjoyed; a free treat spends nothing.
#[test]
fn a_free_treat_counts_weeks_since_it_was_last_enjoyed() {
    let mut i = input();
    i.treat.treats.push(TreatListIn { kind: TreatKind::Free, cost: None, unlock_weeks: Some(1), ..money_treat("walk", 1) });
    let p = plan(&i);
    let writes = decide(&i, &p, &TreatAction::Enjoy { treat_id: "walk".into(), expect_unlocked_paise: 25_000 }, &mut ids()).unwrap();
    assert!(matches!(writes.as_slice(), [TreatWrite::AddClaim(c)] if c.take_back_id.is_none()));
    apply(&mut i, &writes);
    let p = plan(&i);
    assert_eq!(p.treat_jar.unlocked_paise, 25_000, "spends nothing");
    let walk = i.treat.treats.iter().find(|t| t.id == "walk").unwrap();
    assert_eq!(state_of(&i, &p, walk), TreatState::Locked("1 more good week".into()));
}

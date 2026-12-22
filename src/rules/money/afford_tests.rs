//! "Can I afford it?": the owner's shape on 10 Dec 2026 (pay on the 30th, so this is December
//! money): personal ₹5,397, of which ₹3,000 is left and safe to spend; envelopes Want A (priority 1,
//! ₹2,532 a month, ₹5,064 saved) and Want B (priority 2, ₹2,532 a month, ₹7,000 saved); a card EMI
//! of ₹4,000 with 3 months left as of November (November, December, January).

use time::macros::date;

use super::*;
use crate::rules::money::ahead::{now, walk, walk_budgets, AHEAD_MONTHS};
use crate::rules::money::calendar::month_index;
use crate::rules::money::input::{EmiIn, GoalBucket, GoalIn, PlanInput};
use crate::rules::money::test_fixtures::{need, owner_shape};
use crate::rules::money::how::{format_inr, Term};
use crate::rules::money::{plan, Plan};

fn owner() -> PlanInput {
    let mut i = owner_shape();
    i.today = date!(2026 - 12 - 10);
    for (id, saved, priority) in [("Want A", 506_400, 1), ("Want B", 700_000, 2)] {
        let g = i.goals.iter_mut().find(|g| g.id == id).expect("the envelope");
        (g.saved, g.saved_before, g.priority, g.monthly) = (saved, saved, priority, Some(253_200));
    }
    i.emis = vec![EmiIn { card_id: "c1".into(), monthly: HELD, remaining: 1_200_000, months_left: 3, as_of_month: month_index(date!(2026 - 11 - 01)) }];
    // HDFC holds enough for the month's savings move and card money, so a pause frees real money
    // (S3-R23: afford plans again with it made).
    i.accounts.iter_mut().find(|a| a.id == crate::rules::money::test_fixtures::HDFC).expect("HDFC").balance = 20_000_000;
    i
}

/// December's EMI instalment, held back from money free now all period (S3-R25).
const HELD: i64 = 400_000;

/// Personal money free in the shape short of the instalment: ₹2,500 against ₹4,000 held, so
/// ₹1,500 is owed.
const SHORT_FREE: i64 = 250_000;

/// The plan, with ₹3,000 of personal money free once December's instalment is held back: ₹7,000
/// left and safe to spend (what the owner's card spending comes to on the day; afford reads these
/// two figures, and what a pause changes them by).
fn owner_plan(i: &PlanInput) -> Plan {
    let mut p = plan(i);
    assert_eq!(p.budget.personal.paise, 539_700, "the owner's ₹5,397 personal");
    p.spending.personal_left_paise = 300_000 + HELD;
    p.safe_to_spend.paise = 300_000 + HELD;
    p
}

fn ask(price_paise: i64) -> AffordAsk {
    AffordAsk { price_paise, when: When::Now, envelope_id: None, pay: Pay::Now }
}

fn answer(i: &PlanInput, a: &AffordAsk) -> AffordAnswer {
    let v = afford(i, &owner_plan(i), a);
    assert!(v.how.sums(), "{v:?}");
    v
}

fn steps(v: &AffordAnswer) -> Vec<(StepKind, &str, i64)> {
    v.steps.iter().map(|s| (s.kind, s.goal_id.as_str(), s.paise)).collect()
}

#[test]
fn emi_maths_without_floats() {
    assert_eq!(emi_monthly(10_000_000, 1_200, 12), 888_500);
    assert_eq!(emi_monthly(1_500_000, 1_500, 6), 261_100);
    assert_eq!(emi_monthly(1_500_000, 0, 6), 250_000);
    assert_eq!(emi_monthly(4_000_000, 1_600, 12), 363_000);
    assert_eq!(with_gst(19_900), 23_482);
    // M13: a whole-rupee ceiling at 0% as well.
    assert_eq!(emi_monthly(1_000_001, 0, 3), 333_400);
    assert_eq!(emi_monthly(1_500_050, 0, 1), 1_500_100);
}

#[test]
fn a_pending_transfer_loses_its_spending_power_when_the_balance_drops() {
    use crate::rules::money::input::{TakeBackIn, TakeBackReason};
    let mut i = owner();
    i.take_backs.push(TakeBackIn {
        id: "pending".into(), goal_id: Some("Want A".into()), reason: TakeBackReason::TakeBack,
        amount: 200_000, on: i.today, to_spending: true, moved_on: None,
    });
    let transfer = |p: &Plan| p.actions.iter().any(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "take_back"));
    let p = owner_plan(&i);
    assert!(transfer(&p));
    assert_eq!(afford(&i, &p, &ask(400_000)).verdict, Verdict::FitsNow);
    i.accounts[1].balance = 199_999;
    let p = owner_plan(&i);
    assert!(!transfer(&p));
    assert!(!p.wants.take_backs[0].can_move);
    assert_ne!(afford(&i, &p, &ask(400_000)).verdict, Verdict::FitsNow);
}

#[test]
fn small_price_fits_from_personal() {
    let v = answer(&owner(), &ask(250_000));
    assert_eq!((v.verdict, v.headline.as_str()), (Verdict::FitsNow, "Fits from your personal money"));
    assert!(v.steps.is_empty());
    assert_eq!(v.how.result_paise, 50_000);
}

#[test]
fn shoes_fit_if_you_pause_the_last_want() {
    let v = answer(&owner(), &ask(400_000));
    assert_eq!(v.verdict, Verdict::FitsIf);
    assert_eq!(steps(&v), [(StepKind::Pause, "Want B", 253_200)]);
    assert_eq!(v.headline, "Fits if you pause Want B");
    assert_eq!(v.steps[0].effect, "Want B is ready a month later");
}

#[test]
fn a_bag_takes_pauses_then_a_take_back() {
    let v = answer(&owner(), &ask(1_500_000));
    assert_eq!(v.verdict, Verdict::FitsIf);
    assert_eq!(steps(&v), [(StepKind::Pause, "Want B", 253_200), (StepKind::Pause, "Want A", 253_200), (StepKind::TakeBack, "Want B", 693_600)]);
    assert_eq!(v.headline, "Fits if you pause Want B and Want A and take back ₹6,936 from Want B");
    // The take back's effect is the preview's second sentence, on the plan with the pauses made.
    assert!(v.steps[2].effect.starts_with("Want B is ready in "), "{}", v.steps[2].effect);
    assert_eq!(v.how.result_paise, 0);
}

#[test]
fn a_named_envelope_pays_first() {
    let i = owner();
    let named = |price| AffordAsk { envelope_id: Some("Want B".into()), ..ask(price) };
    let v = answer(&i, &named(700_000));
    assert_eq!((v.verdict, v.headline.as_str()), (Verdict::FitsNow, "Fits from Want B"));
    let v = answer(&i, &named(900_000));
    assert_eq!((v.verdict, v.headline.as_str()), (Verdict::FitsNow, "Fits from Want B and your personal money"));
    // Beyond both: the other envelope is paused, never the named one.
    let v = answer(&i, &named(1_200_000));
    assert_eq!(steps(&v), [(StepKind::Pause, "Want A", 253_200)]);
    let mut empty = owner();
    empty.accounts.iter_mut().find(|a| a.id == crate::rules::money::test_fixtures::KOTAK).unwrap().balance = 0;
    assert_eq!(answer(&empty, &named(100_000)).headline, "Fits from your personal money");
    // A need named as the envelope counts for nothing.
    let mut j = owner();
    j.goals.push(GoalIn { name: "Emergency".into(), ..need("emergency", 100_000, 100_000, None, 1) });
    let v = answer(&j, &AffordAsk { envelope_id: Some("emergency".into()), ..ask(250_000) });
    assert_eq!(v.headline, "Fits from your personal money");
}

#[test]
fn never_offers_a_need() {
    let mut i = owner();
    i.goals.push(GoalIn { name: "Emergency".into(), ..need("emergency", 100_000, 100_000, None, 1) });
    // ₹50,000 fits by no plan; ₹15,000 now and ₹30,000 by June both take envelopes, never the need.
    let none = answer(&i, &ask(5_000_000));
    assert_eq!((none.verdict, none.steps.len()), (Verdict::NotWithin12, 0));
    for (when, price) in [(When::Now, 1_500_000), (When::Month(month_index(date!(2027 - 06 - 01))), 3_000_000)] {
        let v = answer(&i, &AffordAsk { when, ..ask(price) });
        assert!(!v.steps.is_empty(), "{v:?}");
        assert!(v.steps.iter().all(|s| s.goal_id != "emergency"), "{v:?}");
    }
}

#[test]
fn the_walk_frees_the_emi_after_january() {
    let i = owner();
    let w = walk(&i, &owner_plan(&i), AHEAD_MONTHS);
    assert_eq!(w.len(), AHEAD_MONTHS);
    assert_eq!((w[0].label.as_str(), w[0].start), ("January money", date!(2026 - 12 - 30)));
    assert_eq!((w[0].emis_paise, w[1].emis_paise), (HELD, 0));
    assert_eq!(w[0].personal_paise, w[1].personal_paise);
    assert_eq!(w[1].room_paise - w[0].room_paise, HELD / 2);
    assert_eq!(w[0].room_paise, (539_700 - HELD) / 2);
}

#[test]
fn month_zero_holds_back_this_periods_instalment() {
    // S3-R25: December's instalment comes off month 0 whatever the card shows; January's off the
    // first month walked.
    let i = owner();
    let p = owner_plan(&i);
    let m = now(&i, &p);
    assert_eq!((m.emis_paise, m.personal_paise, m.room_paise), (HELD, 539_700, (539_700 - HELD) / 2));
    assert_eq!(walk(&i, &p, 1)[0].emis_paise, HELD);
}

#[test]
fn walk_carries_goal_state_forward() {
    // S2-R49: month k's shares follow months 0..k-1. Want A holds ₹5,064 of ₹15,192 and takes
    // ₹2,532 now; Want B holds ₹7,000.
    let i = owner();
    let w = walk(&i, &owner_plan(&i), 5);
    let share = |k: usize, id: &str| w[k].envelopes.iter().find(|e| e.0 == id).map(|e| e.3).expect("the envelope");
    assert_eq!((0..5).map(|k| share(k, "Want A")).collect::<Vec<_>>(), [253_200, 253_200, 253_200, 0, 0]);
    assert_eq!((0..5).map(|k| share(k, "Want B")).collect::<Vec<_>>(), [253_200, 253_200, 59_600, 0, 0]);
    // Once full, an envelope takes nothing and personal money rises by its share.
    assert_eq!(w[3].personal_paise - w[1].personal_paise, 2 * 253_200);
    // A want that follows its date (no monthly set): each month's pace is worked out from what the
    // months before put in, over the pay periods left (May money is the last before 31 May), so it
    // is full exactly by its date.
    let mut j = owner();
    j.goals.push(GoalIn { by: Some(date!(2027 - 05 - 31)), ..GoalIn::new("watch", "Watch", 1_200_000, 3, GoalBucket::Wants) });
    let p = owner_plan_any(&j);
    let now_share = p.budget.goals.iter().find(|g| g.id == "watch").map(|g| g.this_month_paise).unwrap();
    let w = walk(&j, &p, 6);
    let shares: Vec<i64> = w.iter().map(|m| m.envelopes.iter().find(|e| e.0 == "watch").map_or(-1, |e| e.3)).collect();
    assert_eq!((now_share, shares), (200_000, vec![200_000, 200_000, 200_000, 200_000, 200_000, 0]));
    assert_eq!(w[4].label, "May money");
    // A need is never an envelope; it still carries forward in the walk's budgets.
    j.goals.push(GoalIn { name: "Insurance".into(), ..need("insurance", 12_000, 0, None, 1) });
    let p = owner_plan_any(&j);
    assert!(walk(&j, &p, 2).iter().all(|m| m.envelopes.iter().all(|e| e.0 != "insurance")));
    let held: i64 = p.budget.goals.iter().find(|g| g.id == "insurance").map(|g| g.this_month_paise).unwrap();
    let next = walk_budgets(&j, &p, 1);
    assert_eq!(next[0].goals.iter().find(|g| g.id == "insurance").map(|g| g.saved_paise), Some(held));
}

/// The plan with the owner's ₹3,000 left and safe to spend, whatever its personal money.
fn owner_plan_any(i: &PlanInput) -> Plan {
    let mut p = plan(i);
    p.spending.personal_left_paise = 300_000 + HELD;
    p.safe_to_spend.paise = 300_000 + HELD;
    p
}

#[test]
fn a_bag_later_says_when_and_how_much() {
    let i = owner();
    let p = owner_plan(&i);
    let v = answer(&i, &ask(3_000_000));
    let w = walk(&i, &p, AHEAD_MONTHS);
    assert_eq!(v.verdict, Verdict::FitsLater);
    let x = v.monthly_paise;
    let k = (1..=AHEAD_MONTHS).find(|k| v.month == Some(w[k - 1].start)).expect("a walked month");
    assert!(x * k as i64 >= 3_000_000);
    assert_eq!(x, (3_000_000 + k as i64 - 1) / k as i64);
    let e = v.new_envelope.as_ref().expect("the envelope to make");
    assert_eq!((e.target_paise, e.monthly_paise, e.by), (3_000_000, x, w[k - 1].start));
    // Each pause is used once over the whole plan, and every month up to k passes.
    let mut used = std::collections::HashSet::new();
    for (j, m) in w.iter().enumerate().take(k) {
        let paused: i64 = v.steps.iter().filter(|s| s.effect.ends_with(&format!(" in {}", month_name_of(&m.label)))).map(|s| s.paise).sum();
        assert!(x <= m.room_paise + paused, "month {j}: {x} > {} + {paused}", m.room_paise);
    }
    for s in &v.steps {
        assert_eq!(s.kind, StepKind::Pause);
        assert!(used.insert(s.goal_id.clone()), "{} paused twice", s.goal_id);
    }
    // The owner's answer: ₹3,000 a month from January money to October money, pausing Want B in
    // January and Want A in February.
    assert_eq!((k, x), (10, 300_000));
    assert_eq!(v.headline, "Fits in October if you put ₹3,000 a month, and pause Want B and Want A once");
    assert_eq!(v.steps.iter().map(|s| s.effect.as_str()).collect::<Vec<_>>(), ["pause Want B in January", "pause Want A in February"]);
}

/// "January" from "January money".
fn month_name_of(label: &str) -> &str {
    label.strip_suffix(" money").unwrap_or(label)
}

#[test]
fn a_new_envelope_asks_its_monthly_next_period() {
    // F-I8: the envelope FitsLater's one tap makes saves X a month: made with `monthly_paise` = X,
    // it asks X next period (the date pace would count this month and ask less).
    let mut i = owner();
    let v = answer(&i, &ask(3_000_000));
    let e = v.new_envelope.clone().expect("the envelope to make");
    i.goals.push(GoalIn { monthly: Some(e.monthly_paise), by: Some(e.by), ..GoalIn::new("bag", "Bag", e.target_paise, 3, GoalBucket::Wants) });
    let p = plan(&i);
    let w = walk(&i, &p, AHEAD_MONTHS);
    let bag = |k: usize| w[k].envelopes.iter().find(|x| x.0 == "bag").map(|x| x.3).unwrap();
    assert_eq!(bag(0), e.monthly_paise);
    assert_eq!(bag(1), e.monthly_paise);
}

#[test]
fn nothing_fits_says_what_it_would_take() {
    let i = owner();
    let v = answer(&i, &ask(50_000_000));
    assert_eq!((v.verdict, v.headline.as_str(), v.month), (Verdict::NotWithin12, "Not within 12 months", None));
    let room: i64 = walk(&i, &owner_plan(&i), AHEAD_MONTHS).iter().map(|m| m.room_paise).sum();
    // Minor 1: 12 months of room fall short: Price − Room = Short, a positive shortfall.
    assert_eq!(v.how.terms.iter().map(|t| t.paise).collect::<Vec<_>>(), [50_000_000, -room]);
    assert_eq!((v.how.result_paise, v.how.result_label.as_str()), (50_000_000 - room, "Short"));
    assert!(v.say.starts_with("It would take ₹41,666.67 a month for 12 months"), "{}", v.say);
    assert!(v.new_envelope.is_none());
}

#[test]
fn asked_for_a_month_that_is_too_soon() {
    let i = owner();
    let v = answer(&i, &AffordAsk { when: When::Month(month_index(date!(2027 - 01 - 01))), ..ask(3_000_000) });
    assert_eq!(v.verdict, Verdict::FitsLater);
    assert_eq!(v.headline, "Not by January. Fits in October if you put ₹3,000 a month, and pause Want B and Want A once");
    // A month that passes is answered as asked, not with the earliest one.
    let v = answer(&i, &AffordAsk { when: When::Month(month_index(date!(2027 - 12 - 01))), ..ask(3_000_000) });
    assert_eq!(v.headline, "Fits in December 2027 if you put ₹2,500 a month, and pause Want B once");
}

#[test]
fn a_year_ahead_names_its_year() {
    // F-I6: 12 or more months ahead, the month carries its year.
    let i = owner();
    let v = answer(&i, &AffordAsk { pay: Pay::Emi { months: 13, rate_bps: 0, fee_paise: 0 }, ..ask(1_300_000) });
    assert_eq!(v.emi.as_ref().unwrap().kept_text, "Estimated instalments of ₹1,000 a month on your card until January 2028");
}

#[test]
fn emi_shows_its_cost_and_is_kept() {
    let i = owner();
    let v = answer(&i, &AffordAsk { pay: Pay::Emi { months: 6, rate_bps: 1_500, fee_paise: 19_900 }, ..ask(1_500_000) });
    let w = walk(&i, &owner_plan(&i), AHEAD_MONTHS);
    let fits = w.iter().take(6).all(|m| 261_100 <= m.room_paise);
    assert_eq!(v.verdict, if fits { Verdict::EmiRisky } else { Verdict::EmiTooMuch });
    let e = v.emi.as_ref().expect("the EMI");
    assert_eq!((e.monthly_paise, e.months, e.fees_paise), (261_100, 6, 23_482));
    assert_eq!(e.extra_paise, 261_100 * 6 + 23_482 - 1_500_000);
    assert_eq!(e.total_paise, 261_100 * 6 + 23_482);
    assert_eq!(e.until, date!(2027 - 06 - 01));
    assert_eq!(e.kept_text, "Estimated instalments of ₹2,611 a month on your card until June");
    assert!(v.steps.is_empty());
    // The owner's January room is ₹698.50 (the old EMI still runs): this one is too much then.
    assert_eq!(v.verdict, Verdict::EmiTooMuch);
    assert!(v.headline.contains("January"), "{}", v.headline);
    // Small enough for every month: it fits.
    let v = answer(&i, &AffordAsk { pay: Pay::Emi { months: 6, rate_bps: 0, fee_paise: 0 }, ..ask(300_000) });
    assert_eq!(v.verdict, Verdict::EmiRisky);
}

#[test]
fn one_month_emi_is_the_price_plus_fee() {
    let i = owner();
    let v = answer(&i, &AffordAsk { pay: Pay::Emi { months: 1, rate_bps: 0, fee_paise: 19_900 }, ..ask(1_500_000) });
    let e = v.emi.as_ref().expect("the EMI");
    assert_eq!(e.total_paise, 1_500_000 + with_gst(19_900));
}

#[test]
fn the_ask_keeps_the_old_defaults_and_ranges() {
    // M5: rate and fee default to 0, as the old `Pay` did.
    let a: AffordAsk = serde_json::from_str(r#"{"price_paise": 100, "pay": {"mode": "emi", "months": 6}}"#).unwrap();
    assert_eq!(a.pay, Pay::Emi { months: 6, rate_bps: 0, fee_paise: 0 });
    assert_eq!((a.when, a.envelope_id), (When::Now, None));
    let a: AffordAsk = serde_json::from_str(r#"{"price_paise": 100, "when": {"month": 24300}}"#).unwrap();
    assert_eq!((a.when, a.pay), (When::Month(24_300), Pay::Now));
    assert_eq!(check(&ask(100)), Ok(()));
    assert_eq!(check(&ask(0)).map_err(|r| r.field()), Err("price_paise"));
    assert_eq!(check(&ask(-5)).map_err(|r| r.field()), Err("price_paise"));
    let emi = |months, rate_bps, fee_paise| AffordAsk { pay: Pay::Emi { months, rate_bps, fee_paise }, ..ask(100) };
    assert_eq!(check(&emi(24, 6_000, 0)), Ok(()));
    assert_eq!(check(&emi(25, 0, 0)).map_err(|r| r.field()), Err("months"));
    assert_eq!(check(&emi(0, 0, 0)).map_err(|r| r.field()), Err("months"));
    assert_eq!(check(&emi(6, 6_001, 0)).map_err(|r| r.field()), Err("rate_bps"));
    assert_eq!(check(&emi(6, 0, -1)).map_err(|r| r.field()), Err("fee_paise"));
}

#[test]
fn the_instalment_is_always_held_back_now() {
    // S3-R25: month 0 and afford "now" hold back each running EMI's instalment for the whole
    // period, with no card snapshot read (the input carries none to read), and the how line says so.
    let i = owner();
    let mut p = owner_plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (500_000, 500_000);
    let v = afford(&i, &p, &ask(10_000));
    assert!(v.how.sums());
    assert_eq!(v.how.terms[..2], [Term::new("Personal money free", 500_000), Term::new("EMI instalment held back", -HELD)]);
    assert_eq!(v.how.result_paise, 500_000 - HELD - 10_000);
    // ₹1,000 free: ₹1,000 fits from personal money, ₹1,001 does not.
    assert_eq!(afford(&i, &p, &ask(100_000)).verdict, Verdict::FitsNow);
    assert_ne!(afford(&i, &p, &ask(100_100)).headline, "Fits from your personal money");
    // S3-R28: no "Not below ₹0". ₹3,000 left and safe to spend, ₹4,000 held: the ₹1,000 the
    // instalment is short of is owed too, so a pause first covers it.
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (300_000, 300_000);
    let v = afford(&i, &p, &ask(10_000));
    assert!(v.how.sums());
    assert!(v.how.terms.iter().all(|t| t.label != "Not below ₹0"), "{:?}", v.how);
    assert_eq!(v.how.terms[..2], [Term::new("Personal money free", 300_000), Term::new("EMI instalment held back", -HELD)]);
    assert_eq!(steps(&v), [(StepKind::Pause, "Want B", 253_200)]);
    assert_eq!(v.how.result_paise, 300_000 - HELD + 253_200 - 10_000);
    // No EMI running: nothing held, no term.
    let mut j = owner();
    j.emis.clear();
    let v = afford(&j, &p, &ask(10_000));
    assert_eq!(v.how.terms.len(), 2, "{:?}", v.how);
}

#[test]
fn a_lean_month_says_which() {
    // S3-R26: ₹40,000 is less than 12 months of room, but no plan passes: February (after January
    // takes both pauses) has room for ₹2,698.50 against ₹3,333.34 a month. The line is that month's.
    let i = owner();
    let v = answer(&i, &ask(4_000_000));
    assert_eq!((v.verdict, v.headline.as_str()), (Verdict::NotWithin12, "Not within 12 months"));
    let room: i64 = walk(&i, &owner_plan(&i), AHEAD_MONTHS).iter().map(|m| m.room_paise).sum();
    assert!(room >= 4_000_000);
    assert_eq!(
        v.how.terms,
        [Term::new("₹3,333.34 a month", 333_334), Term::new("Room in February", -269_850)]
    );
    assert_eq!((v.how.result_paise, v.how.result_label.as_str()), (333_334 - 269_850, "Short"));
    assert!(v.say.contains("February"), "{}", v.say);
}

#[test]
fn a_pause_frees_nothing_while_the_months_savings_are_short() {
    // The month's savings come first (ruling 2026-12-22-left-to-spend): with HDFC at ₹87,000 they
    // are only partly funded, so nothing is left to spend and a pause (S3-R23: it counts for what
    // it really frees) can't make it fit now.
    let mut i = owner();
    i.emis.clear();
    i.accounts.iter_mut().find(|a| a.id == crate::rules::money::test_fixtures::HDFC).unwrap().balance = 8_700_000;
    let p = plan(&i);
    assert_eq!((p.spending.personal_left_paise, p.safe_to_spend.paise), (539_700, 0));
    let v = afford(&i, &p, &ask(1_000));
    assert!(v.how.sums());
    assert!(steps(&v).iter().all(|s| s.0 != StepKind::Pause), "{:?}", v.steps);
}

#[test]
fn a_repeating_envelope_starts_over_in_the_walk() {
    // S3-R22: Want A starts over every 4 months: once full and past its date it is bought, holds
    // ₹0 again, its date moves 4 months, and it keeps taking its share. Want B does not repeat.
    let mut i = owner();
    i.goals.iter_mut().find(|g| g.id == "Want A").unwrap().repeat_months = Some(4);
    let p = owner_plan(&i);
    let w = walk(&i, &p, AHEAD_MONTHS);
    let share = |k: usize, id: &str| w[k].envelopes.iter().find(|e| e.0 == id).map(|e| e.3).unwrap();
    assert_eq!((0..AHEAD_MONTHS).map(|k| share(k, "Want A")).collect::<Vec<_>>(), [253_200; AHEAD_MONTHS]);
    assert_eq!((3..AHEAD_MONTHS).map(|k| share(k, "Want B")).sum::<i64>(), 0);
    let b = walk_budgets(&i, &p, 4);
    assert_eq!(b[3].goals.iter().find(|g| g.id == "Want A").map(|g| g.saved_paise), Some(0), "started over in April money");
}

#[test]
fn a_pause_that_frees_nothing_is_not_offered() {
    // S3-R23: with HDFC too low to fund the month's savings move, Safe to Spend is ₹0 and pausing
    // an envelope only cuts what can't be moved: free money stays ₹0, so no pause is offered.
    let mut i = owner();
    i.accounts.iter_mut().find(|a| a.id == crate::rules::money::test_fixtures::HDFC).unwrap().balance = 600_000;
    for g in i.goals.iter_mut() {
        (g.saved, g.saved_before) = (0, 0);
    }
    let p = plan(&i);
    assert_eq!(p.safe_to_spend.paise.min(p.spending.personal_left_paise).max(0), 0, "nothing free");
    let v = afford(&i, &p, &ask(200_000));
    assert!(v.how.sums());
    assert_ne!(v.verdict, Verdict::FitsIf, "{v:?}");
    assert!(v.steps.iter().all(|s| !s.effect.ends_with("is ready a month later")), "{v:?}");
    // Money in Want B does not make it fit either: what it brings goes to what the account is
    // already short of (ruling 2026-12-22-left-to-spend), and still no useless pause.
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").expect("Want B");
    (b.saved, b.saved_before) = (700_000, 700_000);
    let p = plan(&i);
    let v = afford(&i, &p, &ask(200_000));
    assert_ne!(v.verdict, Verdict::FitsIf, "{v:?}");
    assert!(v.steps.iter().all(|s| !s.effect.ends_with("is ready a month later")), "{v:?}");
    assert!(v.how.sums());
}

#[test]
fn a_named_envelope_later_takes_x_itself() {
    // S3-R24: FitsLater on a named envelope sets that envelope's monthly to X and its target to the
    // price; done so, it is full by the month promised.
    let mut i = owner();
    let v = answer(&i, &AffordAsk { envelope_id: Some("Want B".into()), ..ask(3_000_000) });
    assert_eq!(v.verdict, Verdict::FitsLater);
    let e = v.new_envelope.clone().expect("the change");
    assert_eq!((e.goal_id.as_deref(), e.target_paise), (Some("Want B"), 3_000_000));
    let p = owner_plan(&i);
    let w = walk(&i, &p, AHEAD_MONTHS);
    let k = w.iter().position(|m| Some(m.start) == v.month).expect("a walked month") + 1;
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.monthly, b.target) = (Some(e.monthly_paise), e.target_paise);
    let p = owner_plan_any(&i);
    let budgets = walk_budgets(&i, &p, k);
    let last = budgets[k - 1].goals.iter().find(|g| g.id == "Want B").unwrap();
    assert!(last.saved_paise + last.this_month_paise >= 3_000_000, "{} + {}", last.saved_paise, last.this_month_paise);
    let ready = p.budget.goals.iter().find(|g| g.id == "Want B").and_then(|g| g.ready_by).unwrap();
    assert!(month_index(ready) <= w[k - 1].month, "ready {ready} after {}", w[k - 1].label);
}

#[test]
fn a_month_past_the_walk_is_not_within_12() {
    // Minor 3: a month beyond the 12 walked is not answered as the 12th.
    let i = owner();
    let v = answer(&i, &AffordAsk { when: When::Month(month_index(date!(2028 - 06 - 01))), ..ask(3_000_000) });
    assert_eq!((v.verdict, v.headline.as_str()), (Verdict::NotWithin12, "Not within 12 months"));
    // It would fit in 12 months: the line says what covers it, never a negative "Short".
    assert_eq!((v.how.result_label.as_str(), v.how.result_paise), ("Left over", 0));
    assert!(v.say.starts_with("June 2028 is more than 12 months ahead"), "{}", v.say);
}

#[test]
fn a_pause_that_refills_the_emi_hold_says_why() {
    // T4 note: ₹2,000 left and safe to spend against ₹4,000 held: pausing Want B (₹2,532) first
    // refills the ₹2,000 the hold is short, so it frees ₹532, and its step says why.
    let i = owner();
    let mut p = owner_plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (200_000, 200_000);
    let v = afford(&i, &p, &ask(50_000));
    assert!(v.how.sums(), "{v:?}");
    assert_eq!(v.verdict, Verdict::FitsIf);
    // S3-R28: the pause counts for its whole share; ₹2,000 of it only pays what is owed.
    assert_eq!(steps(&v), [(StepKind::Pause, "Want B", 253_200)]);
    assert_eq!(v.how.result_paise, 200_000 - HELD + 253_200 - 50_000);
    assert_eq!(v.steps[0].effect, "Want B is ready a month later; ₹2,000 of its ₹2,532 refills the EMI instalment held back");
    // With the hold already covered, a pause says only what it does.
    assert_eq!(answer(&i, &ask(400_000)).steps[0].effect, "Want B is ready a month later");
}

#[test]
fn an_emi_shortfall_is_covered_by_the_steps_never_floored() {
    // S3-R28, short of the instalment: ₹2,500 free against a ₹4,000 instalment; ₹4,000 from an
    // envelope holding ₹4,500 is not enough once the ₹1,500 owed is counted, so the take
    // back grows or the answer is not "₹0 Left".
    let mut i = owner();
    for g in i.goals.iter_mut() {
        (g.skipped, g.saved, g.saved_before) = (true, 0, 0);
    }
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.skipped, b.saved, b.saved_before) = (true, 600_000, 600_000);
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    let v = afford(&i, &p, &ask(400_000));
    assert!(v.how.sums(), "{v:?}");
    assert!(v.how.terms.iter().all(|t| t.label != "Not below ₹0"), "{:?}", v.how);
    assert_eq!(v.verdict, Verdict::FitsIf, "{v:?}");
    assert_eq!(steps(&v), [(StepKind::TakeBack, "Want B", 400_000 + HELD - SHORT_FREE)]);
    assert_eq!(v.how.result_paise, 0);
    // An envelope too small for the price and what is owed: never "Fits".
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.saved, b.saved_before) = (450_000, 450_000);
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    let v = afford(&i, &p, &ask(400_000));
    assert!(v.how.sums(), "{v:?}");
    assert_ne!(v.verdict, Verdict::FitsIf, "{v:?}");
    assert_ne!(v.verdict, Verdict::FitsNow, "{v:?}");
}

/// Short of the instalment: ₹2,500 free against the ₹4,000 instalment held back (₹1,500 owed).
fn short_of_the_instalment(saved_b: i64) -> (PlanInput, Plan) {
    let mut i = owner();
    for g in i.goals.iter_mut() {
        (g.skipped, g.saved, g.saved_before) = (true, 0, 0);
    }
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.skipped, b.saved, b.saved_before) = (true, saved_b, saved_b);
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    (i, p)
}

#[test]
fn a_zero_fee_emi_is_never_refused_for_its_fee() {
    // N1 / S3-R31: with personal money free below ₹0, a ₹0 fee is not "more than your personal
    // money free"; a real fee still is.
    let (i, p) = short_of_the_instalment(0);
    let v = afford(&i, &p, &AffordAsk { pay: Pay::Emi { months: 12, rate_bps: 0, fee_paise: 0 }, ..ask(120_000) });
    assert!(!v.headline.contains("fee"), "{v:?}");
    assert_eq!(v.verdict, Verdict::EmiTooMuch, "{v:?}");
    assert!(v.headline.contains("underfunded"));
    let v = afford(&i, &p, &AffordAsk { pay: Pay::Emi { months: 12, rate_bps: 0, fee_paise: 19_900 }, ..ask(120_000) });
    assert_eq!(v.verdict, Verdict::EmiTooMuch, "{v:?}");
    assert!(v.headline.contains("its fee of"), "{v:?}");
}

#[test]
fn every_verdict_says_what_of_the_instalment_is_owed() {
    // N2 / S3-R31: below ₹0 free, each answer says the shortfall in one sentence.
    let owed = format_inr(HELD - SHORT_FREE);
    assert_eq!(owed, "₹1,500");
    let fits_if = format!("{owed} of what these steps free goes to the EMI instalment your personal money doesn't cover.");
    let other = format!("{owed} of this month's EMI instalment isn't covered by your personal money free.");
    let (i, p) = short_of_the_instalment(600_000);
    let v = afford(&i, &p, &ask(400_000));
    assert_eq!(v.verdict, Verdict::FitsIf);
    assert!(v.say.contains(&fits_if), "{v:?}");
    the_owed_sentence_is_true(&v, None);
    assert!(!v.say.contains(&other), "{v:?}");
    let (i, p) = short_of_the_instalment(0);
    let mut seen = Vec::new();
    for a in [
        ask(400_000),
        AffordAsk { price_paise: 100_000_000, ..ask(0) },
        AffordAsk { pay: Pay::Emi { months: 12, rate_bps: 0, fee_paise: 0 }, ..ask(120_000) },
        AffordAsk { pay: Pay::Emi { months: 3, rate_bps: 0, fee_paise: 0 }, ..ask(10_000_000) },
    ] {
        let v = afford(&i, &p, &a);
        assert!(v.say.contains(&other), "{v:?}");
        assert_eq!(v.say.matches(&owed).count(), 1, "one sentence: {v:?}");
        seen.push(v.verdict);
    }
    assert_eq!(seen, [Verdict::FitsLater, Verdict::NotWithin12, Verdict::EmiTooMuch, Verdict::EmiTooMuch]);
    // Free at or above ₹0: no such sentence.
    let i = owner();
    let v = afford(&i, &owner_plan(&i), &ask(100_000));
    assert!(!v.say.contains("EMI instalment"), "{v:?}");
}

/// Short of the instalment on the owner fixture (goals as they are): ₹2,500 free against ₹4,000 held.
fn owner_short() -> (PlanInput, Plan) {
    let i = owner();
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    (i, p)
}

/// S3-R31 amended: one FitsIf sentence, true whatever the steps are.
fn owed_by_steps(v: &AffordAnswer, named: Option<&str>) {
    assert_eq!(v.verdict, Verdict::FitsIf, "{v:?}");
    let who = named.map_or("these steps".to_string(), |n| format!("{n} and these steps"));
    assert!(v.say.starts_with(&format!("₹1,500 of what {who} free goes to the EMI instalment your personal money doesn't cover.")), "{v:?}");
    assert!(!v.say.contains("of the take back"), "{v:?}");
    assert!(v.how.sums(), "{v:?}");
    the_owed_sentence_is_true(v, named);
}

#[test]
fn a_pause_only_fits_if_says_what_the_steps_free() {
    let (i, p) = owner_short();
    let v = afford(&i, &p, &ask(100));
    owed_by_steps(&v, None);
    assert!(v.steps.iter().all(|s| s.kind == StepKind::Pause), "pauses only: {v:?}");
    assert!(v.headline.contains("pause Want B"), "{v:?}");
}

#[test]
fn a_named_envelope_with_a_small_take_back_says_what_the_steps_free() {
    let (mut i, _) = owner_short();
    let b = i.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.saved, b.saved_before) = (10_000, 10_000);
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    let v = afford(&i, &p, &AffordAsk { envelope_id: Some("Want B".into()), ..ask(10_000) });
    owed_by_steps(&v, Some("Want B"));
    // The envelope gives its ₹100 (less than the ₹1,500 owed); the steps free the rest.
    let from_b = v.how.terms.iter().find(|t| t.label == "Want B").map(|t| t.paise);
    assert_eq!(from_b, Some(10_000), "{v:?}");
    assert!(!v.steps.is_empty(), "{v:?}");
}

#[test]
fn a_take_back_only_fits_if_says_what_the_steps_free() {
    let (i, p) = short_of_the_instalment(600_000);
    let v = afford(&i, &p, &ask(400_000));
    owed_by_steps(&v, None);
    assert!(v.steps.iter().all(|s| s.kind == StepKind::TakeBack), "{v:?}");
}

#[test]
fn a_named_envelope_that_pays_part_of_what_is_owed_is_named_too() {
    // S3-R31 amended again: Want B (named) holds more than the price, so its money pays part of the
    // ₹1,500 owed; a small take back from Want A frees the rest, less than is owed by itself.
    let (mut i, _) = short_of_the_instalment(450_000);
    let a = i.goals.iter_mut().find(|g| g.id == "Want A").unwrap();
    (a.saved, a.saved_before) = (300_000, 300_000);
    let mut p = plan(&i);
    (p.spending.personal_left_paise, p.safe_to_spend.paise) = (SHORT_FREE, SHORT_FREE);
    let v = afford(&i, &p, &AffordAsk { envelope_id: Some("Want B".into()), ..ask(400_000) });
    assert_eq!(v.verdict, Verdict::FitsIf, "{v:?}");
    let freed: i64 = v.steps.iter().map(|s| s.paise).sum();
    assert!(freed > 0 && freed < HELD - SHORT_FREE, "the steps alone free less than is owed: {v:?}");
    assert!(v.say.starts_with("₹1,500 of what Want B and these steps free goes to the EMI instalment your personal money doesn't cover."), "{v:?}");
    the_owed_sentence_is_true(&v, Some("Want B"));
}

/// S3-R31: a FitsIf's owed sentence is true: the steps (and the named envelope, when there is one)
/// free at least what is owed.
fn the_owed_sentence_is_true(v: &AffordAnswer, named: Option<&str>) {
    let term = |l: &str| v.how.terms.iter().find(|t| t.label == l).map_or(0, |t| t.paise);
    let owed = -(term("Personal money free") + term("EMI instalment held back"));
    assert!(owed > 0, "{v:?}");
    let steps: i64 = v.steps.iter().map(|s| s.paise).sum();
    let from_named = named.map_or(0, term);
    assert!(steps + from_named >= owed, "{v:?}");
    let who = named.map_or("these steps".to_string(), |n| format!("{n} and these steps"));
    assert!(v.say.starts_with(&format!("{} of what {who} free goes to", format_inr(owed))), "{v:?}");
}

/// Seen on the owner's data, 22 Dec 2026: ₹127.14 on its way back from Birthday while the personal
/// budget was already over and Dates short by the same ₹127.14. "Can I afford ₹4,000?" counted it as
/// free (ruling 2026-12-22-left-to-spend).
#[test]
fn money_on_its_way_back_that_is_already_needed_is_not_offered_again() {
    use crate::rules::money::input::{TakeBackIn, TakeBackReason};
    use crate::rules::money::test_fixtures::HDFC;
    let mut i = owner();
    i.emis.clear();
    let pending = TakeBackIn {
        id: "pending".into(), goal_id: Some("Want B".into()), reason: TakeBackReason::TakeBack,
        amount: 12_714, on: i.today, to_spending: true, moved_on: None,
    };
    let plenty = plan(&PlanInput { take_backs: vec![pending.clone()], ..i.clone() });
    i.take_backs.push(pending);
    assert_eq!(arriving(&i, &plenty), 12_714, "with cash for everything, all of it is new money");

    // Both envelopes paused, ₹91,081 is needed before any is personal: ₹58,042 fixed payments and
    // card money, ₹16,000 Dates and ₹17,039 savings. The account is ₹1,000 below that, so what lands
    // goes there first.
    for g in i.goals.iter_mut().filter(|g| g.bucket == GoalBucket::Wants) {
        g.skipped = true;
    }
    i.accounts.iter_mut().find(|a| a.id == HDFC).expect("HDFC").balance = 9_108_100 - 100_000;
    let p = plan(&i);
    assert!(p.wants.take_backs[0].can_move);
    assert_eq!((p.safe_to_spend.paise, arriving(&i, &p)), (0, 0));
    let v = afford(&i, &p, &ask(400_000));
    assert_eq!(v.verdict, Verdict::FitsIf, "{v:?}");
    let taken: i64 = v.steps.iter().map(|s| s.paise).sum();
    let hole = v.how.terms.iter().find(|t| t.label == "Already short").map_or(0, |t| -t.paise);
    assert_eq!(hole, 100_000 - 12_714, "₹1,000 less the ₹127.14 on its way: {:?}", v.how);
    assert_eq!(taken, 400_000 + hole, "the steps bring the price and what is already short: {v:?}");
    assert!(v.say.contains("covers what is already short"), "{}", v.say);
    assert!(v.how.terms.iter().all(|t| t.label != "Coming back from envelopes"), "{:?}", v.how);
}

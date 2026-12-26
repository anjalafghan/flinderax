//! Envelope actions decided purely: never a need, rearrange, pause before and after the month's
//! move, resume, take back (preview, range, stale), and bought from the spending account or the
//! reserve.

use time::macros::date;

use super::*;
use crate::rules::money::earmarks::EarmarkKind;
use crate::rules::money::input::{GoalIn, PlanInput, QuestionIn, TakeBackIn, TakeBackReason};
use crate::rules::money::plan;
use crate::rules::money::questions::{AnswerKind, AnswerPart};
use crate::rules::money::test_fixtures::{gold, need, owner_shape, want, KOTAK};

/// The owner's shape (5 Oct 2026, period from 30 Sep) with Want B second, and a need goal
/// Emergency kept in the reserve.
fn owner() -> PlanInput {
    let mut i = owner_shape();
    i.goals[1].priority = 2;
    i.goals.push(GoalIn { name: "Emergency".into(), ..need("emergency", 100_000, 20_000, None, 1) });
    i
}

fn goal_mut<'a>(i: &'a mut PlanInput, id: &str) -> &'a mut GoalIn {
    i.goals.iter_mut().find(|g| g.id == id).expect("the goal")
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("tb{n}")
    }
}

fn run(i: &PlanInput, a: &WantAction) -> Result<Decision, WantRefusal> {
    decide(i, &plan(i), a, &mut ids())
}

fn writes(i: &PlanInput, a: &WantAction) -> Vec<WantWrite> {
    run(i, a).unwrap_or_else(|r| panic!("{a:?}: {r:?}")).writes
}

fn take_back_in(id: &str, goal: &str, reason: TakeBackReason, amount: i64, on: time::Date, to_spending: bool) -> TakeBackIn {
    TakeBackIn { id: id.into(), goal_id: Some(goal.into()), reason, amount, on, to_spending, moved_on: None }
}

fn earmark(p: &Plan, kind: EarmarkKind, ref_id: Option<&str>) -> i64 {
    p.accounts.iter().flat_map(|a| &a.earmarks).filter(|m| m.kind == kind && ref_id.is_none_or(|r| m.ref_id.as_deref() == Some(r))).map(|m| m.paise).sum()
}

#[test]
fn need_goal_is_not_an_envelope() {
    let i = owner();
    let em = || "emergency".to_string();
    for a in [
        WantAction::Reorder { goal_ids: vec![em(), "Want A".into(), "Want B".into()] },
        WantAction::Monthly { goal_id: em(), monthly_paise: Some(1_000) },
        WantAction::Pause { goal_id: em() },
        WantAction::Resume { goal_id: em() },
        WantAction::TakeBack { goal_id: em(), amount_paise: 100, to_spending: true, expect_saved_paise: 2_000_000 },
        WantAction::Bought { goal_id: em(), price_paise: 100, paid_from: PaidFrom::Spending },
        WantAction::Bought { goal_id: em(), price_paise: 100, paid_from: PaidFrom::Reserve { txn_id: "t".into() } },
    ] {
        assert_eq!(run(&i, &a), Err(WantRefusal::NotAnEnvelope), "{a:?}");
    }
    assert_eq!(preview(&i, &plan(&i), "emergency", 100), Err(WantRefusal::NotAnEnvelope));
    assert_eq!((WantRefusal::NotAnEnvelope.status(), WantRefusal::NotAnEnvelope.message()), (404, "Envelope not found"));
}

#[test]
fn reorder_must_name_every_envelope() {
    let i = owner();
    assert_eq!(run(&i, &WantAction::Reorder { goal_ids: vec!["Want B".into()] }), Err(WantRefusal::ReorderSetDiffers));
    assert_eq!(run(&i, &WantAction::Reorder { goal_ids: vec!["Want B".into(), "Want B".into()] }), Err(WantRefusal::ReorderSetDiffers));
    assert_eq!(WantRefusal::ReorderSetDiffers.field(), Some("goal_ids"));
    let w = writes(&i, &WantAction::Reorder { goal_ids: vec!["Want B".into(), "Want A".into()] });
    assert_eq!(w, [WantWrite::SetPriority { goal_id: "Want B".into(), priority: 1 }, WantWrite::SetPriority { goal_id: "Want A".into(), priority: 2 }]);
}

#[test]
fn monthly_is_up_to_the_target() {
    let i = owner();
    let a = |m| WantAction::Monthly { goal_id: "Want A".into(), monthly_paise: m };
    assert_eq!(run(&i, &a(Some(1_519_201))), Err(WantRefusal::MonthlyOutOfRange));
    assert_eq!(run(&i, &a(Some(-1))), Err(WantRefusal::MonthlyOutOfRange));
    assert_eq!(writes(&i, &a(Some(1_519_200))), [WantWrite::SetMonthly { goal_id: "Want A".into(), monthly: Some(1_519_200) }]);
    assert_eq!(writes(&i, &a(None)), [WantWrite::SetMonthly { goal_id: "Want A".into(), monthly: None }]);
}

#[test]
fn pause_before_move_is_a_skip_only() {
    let i = owner();
    let start = plan(&i).period.start;
    let w = writes(&i, &WantAction::Pause { goal_id: "Want B".into() });
    assert_eq!(w, [WantWrite::AddSkip { goal_id: "Want B".into(), period_key: start }, WantWrite::MoveTargetDate { goal_id: "Want B".into(), months: 1 }]);
    // Already paused: nothing to do.
    let mut paused = i.clone();
    apply(&mut paused, &w);
    assert_eq!(writes(&paused, &WantAction::Pause { goal_id: "Want B".into() }), []);
}

/// B moved ₹2,532 this period.
fn moved_b() -> PlanInput {
    let mut i = owner();
    let b = goal_mut(&mut i, "Want B");
    (b.saved_before, b.saved) = (0, 253_200);
    i
}

#[test]
fn pause_after_move_is_one_take_back() {
    let i = moved_b();
    let before = plan(&i);
    let d = run(&i, &WantAction::Pause { goal_id: "Want B".into() }).unwrap();
    let contributions: Vec<&WantWrite> = d.writes.iter().filter(|w| matches!(w, WantWrite::AddContribution { .. })).collect();
    assert_eq!(contributions, [&WantWrite::AddContribution { goal_id: "Want B".into(), amount: -253_200, on: i.today, note: PAUSED }]);
    let tbs: Vec<&TakeBackIn> = d.writes.iter().filter_map(|w| if let WantWrite::AddTakeBack { take_back } = w { Some(take_back) } else { None }).collect();
    assert_eq!(tbs, [&take_back_in("tb1", "Want B", TakeBackReason::Pause, 253_200, i.today, true)]);
    assert!(d.writes.contains(&WantWrite::MoveTargetDate { goal_id: "Want B".into(), months: 1 }), "F-I3 b: every pause moves a dated target");
    assert_eq!(d.say, "Want B is paused this month. Move ₹2,532 from Kotak to HDFC");
    let mut after = i.clone();
    apply(&mut after, &d.writes);
    let p = plan(&after);
    assert_eq!(earmark(&p, EarmarkKind::ToMoveBack, None), 253_200);
    assert_eq!(earmark(&p, EarmarkKind::Envelope, Some("Want B")), earmark(&before, EarmarkKind::Envelope, Some("Want B")) - 253_200);
    assert_eq!(p.budget.personal.paise, before.budget.personal.paise, "E2: the budget does not change");
}

#[test]
fn resume_cancels_an_unmoved_pause() {
    let i = moved_b();
    let start = plan(&i).period.start;
    let mut paused = i.clone();
    apply(&mut paused, &writes(&i, &WantAction::Pause { goal_id: "Want B".into() }));
    let w = writes(&paused, &WantAction::Resume { goal_id: "Want B".into() });
    assert_eq!(
        w,
        [
            WantWrite::RemoveSkip { goal_id: "Want B".into(), period_key: start },
            WantWrite::RemoveTakeBack { take_back_id: "tb1".into() },
            WantWrite::MoveTargetDate { goal_id: "Want B".into(), months: -1 },
        ]
    );
    let mut resumed = paused.clone();
    apply(&mut resumed, &w);
    let (a, b) = (plan(&i), plan(&resumed));
    assert_eq!((b.budget.personal.paise, earmark(&b, EarmarkKind::ToMoveBack, None)), (a.budget.personal.paise, 0));
    // Back where it was; the date's month too (31 Mar went to 30 Apr and back to 30 Mar, as Stage 2's
    // skip undo does: the day is clamped).
    let g = |p: &Plan| p.budget.goals.iter().find(|g| g.id == "Want B").map(|g| (g.saved_paise, g.this_month_paise, g.ready_by.map(|d| (d.year(), d.month())))).unwrap();
    assert_eq!(g(&b), g(&a), "back where it was");
    assert_eq!(run(&i, &WantAction::Resume { goal_id: "Want B".into() }), Err(WantRefusal::NotPaused));
}

#[test]
fn resume_after_money_moved_back_is_409() {
    let i = moved_b();
    let mut paused = i.clone();
    apply(&mut paused, &writes(&i, &WantAction::Pause { goal_id: "Want B".into() }));
    let moved = writes(&paused, &WantAction::MovedBack { take_back_id: "tb1".into() });
    assert_eq!(moved, [WantWrite::RecordTap { take_back_id: "tb1".into(), amount: 253_200, from_account_id: KOTAK.into(), to_account_id: "hdfc".into() }]);
    apply(&mut paused, &moved);
    assert_eq!(run(&paused, &WantAction::Resume { goal_id: "Want B".into() }), Err(WantRefusal::AlreadyMoved));
    assert_eq!(run(&paused, &WantAction::MovedBack { take_back_id: "tb1".into() }), Err(WantRefusal::AlreadyMoved));
    assert_eq!(WantRefusal::AlreadyMoved.status(), 409);
}

/// Shoes: ₹6,000, ₹4,000 saved before this period, ₹2,000 a month, on 10 Dec 2026.
fn shoes() -> PlanInput {
    let mut i = gold();
    i.goals.push(GoalIn { name: "Shoes".into(), monthly: Some(200_000), ..want("shoes", 6_000, 4_000, None) });
    i
}

/// [`shoes`] with the reserve holding everything it promises: gold's reserve is short, and its gap
/// falls on the envelope first (ruling 2026-12-21-funded-money), so none of Shoes is funded there.
fn shoes_backed() -> PlanInput {
    backed(shoes())
}

fn backed(mut i: PlanInput) -> PlanInput {
    let gap = plan(&i).funding.accounts.iter().find(|a| a.account_id == KOTAK).unwrap().gap_paise();
    i.accounts.iter_mut().find(|a| a.id == KOTAK).unwrap().balance += gap;
    i
}

#[test]
fn only_funded_envelope_money_moves_to_spending() {
    let i = shoes();
    let p = plan(&i);
    let f = p.funding.goal("shoes").expect("shoes");
    assert_eq!((f.allocated_paise, f.funded_paise), (400_000, 0), "gold's ₹6,839 gap falls on the envelope first");
    let tb = |to_spending| WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: 200_000, to_spending, expect_saved_paise: 400_000 };
    assert_eq!(run(&i, &tb(true)), Err(WantRefusal::NotBacked));
    assert_eq!((WantRefusal::NotBacked.status(), WantRefusal::NotBacked.field()), (422, Some("amount_paise")));
    // Leaving it in savings only lowers the allocation: it closes the gap, so it is allowed.
    assert!(run(&i, &tb(false)).is_ok());
    // Backed, it moves.
    assert!(run(&shoes_backed(), &tb(true)).is_ok());
}

#[test]
fn preview_matches_the_replanned_envelope_when_pay_stops() {
    let mut i = shoes_backed();
    i.incomes.clear();
    let p = plan(&i);
    let v = preview(&i, &p, "shoes", 200_000).unwrap();
    let action = WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: 200_000, to_spending: true, expect_saved_paise: 400_000 };
    let decision = run(&i, &action).unwrap();
    apply(&mut i, &decision.writes);
    let after = plan(&i);
    assert_eq!(v.ready_after, after.funding.goal("shoes").unwrap().forecast.funded_by);
    assert_eq!((v.ready_before, v.ready_after), (None, None));
    assert!(!v.text.contains("ready in"));
}

#[test]
fn take_back_preview_says_what_changes() {
    let i = shoes_backed();
    let v = preview(&i, &plan(&i), "shoes", 200_000).unwrap();
    assert_eq!((v.ready_before, v.ready_after), (Some(date!(2026 - 12 - 01)), Some(date!(2027 - 01 - 01))));
    assert_eq!(v.text, "Take ₹2,000 from Shoes? Shoes is ready in January, not December.");
    assert_eq!((v.saved_now_paise, v.saved_after_paise, v.from_account.as_str(), v.to_account.as_str()), (400_000, 200_000, "Kotak", "HDFC"));
    // December's move was capped at ₹2,000 before the take-back. Even a ₹6,000
    // monthly setting cannot retroactively increase it to cover another ₹100.
    let mut more = shoes_backed();
    goal_mut(&mut more, "shoes").monthly = Some(600_000);
    let v = preview(&more, &plan(&more), "shoes", 10_000).unwrap();
    let action = WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: 10_000, to_spending: true, expect_saved_paise: 400_000 };
    let d = run(&more, &action).unwrap();
    apply(&mut more, &d.writes);
    let after = plan(&more);
    assert_eq!(after.budget.goals.iter().find(|g| g.id == "shoes").unwrap().this_month_paise, 200_000);
    assert_eq!(v.ready_after, after.funding.goal("shoes").unwrap().forecast.funded_by);
    assert_eq!(v.text, "Take ₹100 from Shoes? Shoes is ready in January, not December.");
    assert_eq!(preview(&i, &plan(&i), "shoes", 0), Err(WantRefusal::AmountOutOfRange));
}

#[test]
fn take_back_over_saved_is_refused() {
    let i = shoes_backed();
    let tb = |amount, expect| WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: amount, to_spending: true, expect_saved_paise: expect };
    assert_eq!(run(&i, &tb(400_001, 400_000)), Err(WantRefusal::AmountOutOfRange));
    assert_eq!(run(&i, &tb(0, 400_000)), Err(WantRefusal::AmountOutOfRange));
    assert_eq!(run(&i, &tb(200_000, 399_900)), Err(WantRefusal::Stale));
    assert_eq!((WantRefusal::AmountOutOfRange.field(), WantRefusal::Stale.status()), (Some("amount_paise"), 409));
    let d = run(&i, &tb(200_000, 400_000)).unwrap();
    assert_eq!(
        d.writes,
        [
            WantWrite::AddContribution { goal_id: "shoes".into(), amount: -200_000, on: i.today, note: TAKEN_BACK },
            WantWrite::AddTakeBack { take_back: take_back_in("tb1", "shoes", TakeBackReason::TakeBack, 200_000, i.today, true) },
        ]
    );
    // M14: left in savings is final, and it says so.
    let kept = run(&i, &WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: 200_000, to_spending: false, expect_saved_paise: 400_000 }).unwrap();
    assert_eq!(kept.say, "₹2,000 of Shoes stays in Kotak as savings. This is final: it can't be moved back later");
}

#[test]
fn a_take_back_can_be_cancelled_until_it_is_moved() {
    let i = shoes_backed();
    let mut taken = i.clone();
    apply(&mut taken, &writes(&i, &WantAction::TakeBack { goal_id: "shoes".into(), amount_paise: 200_000, to_spending: true, expect_saved_paise: 400_000 }));
    let w = writes(&taken, &WantAction::CancelTakeBack { take_back_id: "tb1".into() });
    assert_eq!(w, [WantWrite::RemoveTakeBack { take_back_id: "tb1".into() }]);
    let mut back = taken.clone();
    apply(&mut back, &w);
    let saved = |p: &Plan| p.budget.goals.iter().find(|g| g.id == "shoes").unwrap().saved_paise;
    assert_eq!(saved(&plan(&back)), 400_000);
    assert_eq!(run(&taken, &WantAction::CancelTakeBack { take_back_id: "nope".into() }), Err(WantRefusal::NoSuchTakeBack));
    let moved = writes(&taken, &WantAction::MovedBack { take_back_id: "tb1".into() });
    apply(&mut taken, &moved);
    assert_eq!(run(&taken, &WantAction::CancelTakeBack { take_back_id: "tb1".into() }), Err(WantRefusal::AlreadyMoved));
}

/// Shoes saved ₹6,000 by March, repeating every `repeat` months.
fn full_shoes(repeat: Option<i64>) -> PlanInput {
    let mut i = gold();
    i.goals.push(GoalIn { name: "Shoes".into(), repeat_months: repeat, ..want("shoes", 6_000, 6_000, Some(date!(2027 - 03 - 01))) });
    i
}

#[test]
fn a_purchase_or_pause_cannot_promise_unfunded_money() {
    for funded in [0, 100_000] {
        let mut i = backed(full_shoes(Some(4)));
        i.accounts.iter_mut().find(|a| a.id == KOTAK).unwrap().balance -= 600_000 - funded;
        goal_mut(&mut i, "shoes").monthly = Some(200_000);
        goal_mut(&mut i, "shoes").saved_before = 400_000; // ₹2,000 moved this month
        i.cards.push(crate::rules::money::test_fixtures::card("c1", "Main", 0));
        let p = plan(&i);
        let g = p.budget.goals.iter().find(|g| g.id == "shoes").unwrap();
        assert!(!g.ready);
        assert_eq!(g.status, crate::rules::money::goals::GoalStatus::AwaitingFunding);
        let e = &p.wants.envelopes[0];
        assert_eq!((e.saved_paise, e.funded_paise), (600_000, funded));
        assert_ne!(e.status, crate::rules::money::envelopes::EnvelopeStatus::Ready);
        let v = preview(&i, &p, "shoes", 200_000).unwrap();
        assert_eq!((v.funded_paise, v.ready_before, v.ready_after), (funded, None, None));
        let pause = run(&i, &WantAction::Pause { goal_id: "shoes".into() }).unwrap();
        let mut paused = i.clone();
        apply(&mut paused, &pause.writes);
        assert_eq!(paused.take_backs.iter().map(|t| t.amount).sum::<i64>(), funded);
        assert_eq!(plan(&paused).budget.personal.paise, p.budget.personal.paise);
        let resume = writes(&paused, &WantAction::Resume { goal_id: "shoes".into() });
        apply(&mut paused, &resume);
        assert_eq!(goal_mut(&mut paused, "shoes").saved, 600_000);
        for paid_from in [PaidFrom::Spending, PaidFrom::Card { card_id: "c1".into() }] {
            let card = matches!(paid_from, PaidFrom::Card { .. });
            let d = run(&i, &WantAction::Bought { goal_id: "shoes".into(), price_paise: 600_000, paid_from }).unwrap();
            assert!(d.say.contains(&format_inr(600_000 - funded)), "{}", d.say);
            assert_eq!(d.say.contains("Move "), !card && funded > 0);
            let mut after = i.clone();
            apply(&mut after, &d.writes);
            assert_eq!(after.take_backs.iter().map(|t| t.amount).sum::<i64>(), if card { 0 } else { funded });
            assert_eq!(after.cards[0].bought.iter().map(|(_, n)| n).sum::<i64>(), if card { funded } else { 0 });
            let next = goal_mut(&mut after, "shoes");
            assert!(next.bought);
            assert_eq!(next.saved, 0);
        }
    }
}

#[test]
fn bought_from_spending_restarts_a_repeat() {
    let i = backed(full_shoes(Some(4)));
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Spending };
    assert_eq!(
        writes(&i, &a),
        [
            WantWrite::AddContribution { goal_id: "shoes".into(), amount: -600_000, on: i.today, note: BOUGHT },
            WantWrite::AddTakeBack { take_back: take_back_in("tb1", "shoes", TakeBackReason::Bought, 600_000, i.today, true) },
            WantWrite::MoveTargetDate { goal_id: "shoes".into(), months: 4 },
        ]
    );
    let mut after = i.clone();
    apply(&mut after, &writes(&i, &a));
    let s = after.goals.iter().find(|g| g.id == "shoes").unwrap();
    assert_eq!((s.bought, s.by), (true, Some(date!(2027 - 07 - 01))), "S2-R28: marked bought");
    let once = full_shoes(None);
    assert_eq!(writes(&once, &a).last(), Some(&WantWrite::Archive { goal_id: "shoes".into() }));
    assert_eq!(run(&i, &WantAction::Bought { goal_id: "shoes".into(), price_paise: 0, paid_from: PaidFrom::Spending }), Err(WantRefusal::PriceMismatch));
    // A date already behind it starts over from today, as Stage 2's "Bought".
    let mut late = full_shoes(Some(4));
    goal_mut(&mut late, "shoes").by = Some(date!(2026 - 11 - 01));
    assert_eq!(writes(&late, &a).last(), Some(&WantWrite::SetTargetDate { goal_id: "shoes".into(), by: date!(2027 - 04 - 10) }));
}

/// M3 / S3-R35: bought for less than a one-off envelope holds, it is put away and the rest stays in
/// savings: `say` says so. A repeating one keeps the rest, so nothing more is said.
#[test]
fn bought_for_less_says_where_the_rest_goes() {
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 200_000, paid_from: PaidFrom::Spending };
    let once = run(&backed(full_shoes(None)), &a).unwrap();
    assert_eq!(once.say, format!("Bought Shoes. Move ₹2,000 from {} to HDFC. The ₹4,000 left in Shoes stays in {} as savings", kotak_name(), kotak_name()));
    let repeat = run(&backed(full_shoes(Some(4))), &a).unwrap();
    assert!(!repeat.say.contains("left in"), "{}", repeat.say);
    // Bought for all it holds: no rest to speak of.
    let all = run(&backed(full_shoes(None)), &WantAction::Bought { goal_id: "shoes".into(), price_paise: 600_000, paid_from: PaidFrom::Spending }).unwrap();
    assert!(!all.say.contains("left in"), "{}", all.say);
}

fn kotak_name() -> String {
    gold().accounts.iter().find(|a| a.id == KOTAK).unwrap().name.clone()
}

/// A ₹6,500 withdrawal from Kotak today, a question.
fn with_question(mut i: PlanInput) -> PlanInput {
    i.questions.push(QuestionIn { txn_id: "t-shoes".into(), account_id: KOTAK.into(), merchant: Some("Shop".into()), on: i.today, amount: 650_000, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 });
    i
}

#[test]
fn bought_from_kotak_answers_the_question() {
    // The gold reserve holds more than it promises once its two old questions are answered, by
    // enough to pay the rest with the envelope still live (S3-R16).
    let mut i = with_question(full_shoes(None));
    i.questions.retain(|q| q.txn_id == "t-shoes");
    i.accounts[1].balance += 683_900;
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Reserve { txn_id: "t-shoes".into() } };
    let w = writes(&i, &a);
    let want = |kind, amount, goal: Option<&str>| AnswerPart { kind, amount_paise: amount, goal_id: goal.map(str::to_string), commitment_id: None };
    assert_eq!(
        w,
        [
            WantWrite::Answer { txn_id: "t-shoes".into(), parts: vec![want(AnswerKind::Want, 600_000, Some("shoes")), want(AnswerKind::WantFromSavings, 50_000, None)] },
            WantWrite::AddTakeBack { take_back: take_back_in("tb1", "shoes", TakeBackReason::Bought, 600_000, i.today, false) },
            WantWrite::Archive { goal_id: "shoes".into() },
        ]
    );
    // Applied, the withdrawal is answered and no need goal gave anything.
    let mut after = i.clone();
    apply(&mut after, &w);
    let (b, p) = (plan(&i), plan(&after));
    assert_eq!(p.questions.iter().find(|q| q.txn_id == "t-shoes").map(|q| q.answered_paise), Some(650_000));
    for g in b.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs) {
        assert_eq!(p.budget.goals.iter().find(|x| x.id == g.id).map(|x| x.saved_paise), Some(g.saved_paise), "{}", g.id);
    }
    // No such question, or money from before: 404.
    let other = |txn: &str| WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Reserve { txn_id: txn.into() } };
    assert_eq!(run(&full_shoes(None), &other("t-shoes")), Err(WantRefusal::NotAQuestion));
    assert_eq!(run(&i, &other("before:kotak")), Err(WantRefusal::NotAQuestion));
}

#[test]
fn bought_from_kotak_must_be_the_withdrawal() {
    let mut i = with_question(full_shoes(None));
    i.questions.retain(|q| q.txn_id == "t-shoes");
    i.accounts[1].balance += 600_000;
    let a = |price| WantAction::Bought { goal_id: "shoes".into(), price_paise: price, paid_from: PaidFrom::Reserve { txn_id: "t-shoes".into() } };
    assert_eq!(run(&i, &a(640_000)), Err(WantRefusal::PriceMismatch));
    assert_eq!(WantRefusal::PriceMismatch.field(), Some("price_paise"));
}

/// F-I11: when the rest is more than the reserve has free, answering here would dip a need goal.
#[test]
fn bought_from_kotak_never_takes_from_a_need() {
    // The gold reserve has nothing free: the ₹500 rest would come out of Backup.
    let mut i = with_question(full_shoes(None));
    i.questions.retain(|q| q.txn_id == "t-shoes");
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Reserve { txn_id: "t-shoes".into() } };
    assert_eq!(run(&i, &a), Err(WantRefusal::AnswerInQuestions));
    assert_eq!((WantRefusal::AnswerInQuestions.status(), WantRefusal::AnswerInQuestions.message()), (409, "Answer it in Questions"));
    // Paid in full from the envelope, nothing is dipped.
    let mut whole = i.clone();
    whole.questions[0].amount = 600_000;
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 600_000, paid_from: PaidFrom::Reserve { txn_id: "t-shoes".into() } };
    assert!(run(&whole, &a).is_ok());
}


/// S3-R16: the rest is checked with the envelope still live. Put away in the check, its money would
/// count as free and the rest would come out of need money (a gap): the boundary is the same
/// whether it repeats or not, to the paisa.
#[test]
fn bought_from_kotak_is_checked_with_the_envelope_still_live() {
    for repeat in [Some(4), None] {
        let at = |extra: i64| {
            let mut i = with_question(full_shoes(repeat));
            i.questions.retain(|q| q.txn_id == "t-shoes");
            i.accounts[1].balance += extra;
            run(&i, &WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Reserve { txn_id: "t-shoes".into() } }).map(|_| ())
        };
        assert_eq!(at(683_899), Err(WantRefusal::AnswerInQuestions), "repeat {repeat:?}");
        assert_eq!(at(683_900), Ok(()), "repeat {repeat:?}");
    }
}

#[test]
fn a_dated_envelope_says_its_new_monthly() {
    // S3-R30: an envelope that follows its date is still ready on its date after a take back, but
    // asks more a month from next month: the preview says how much.
    let mut i = gold();
    i.goals.push(GoalIn { name: "Birthday".into(), ..want("bday", 20_000, 4_000, Some(date!(2027 - 06 - 01))) });
    let i = backed(i);
    let v = preview(&i, &plan(&i), "bday", 200_000).unwrap();
    assert_eq!(v.text, "Take ₹2,000 from Birthday? Birthday is still ready in June, at ₹3,000 a month from January, not ₹2,666.67.");
    // A set monthly amount does not change: only the month.
    let s = shoes_backed();
    assert!(!preview(&s, &plan(&s), "shoes", 200_000).unwrap().text.contains("a month from"));
}

/// I4 (S6-R1): bought on a card, the envelope's money stays in Kotak as that card's money until the
/// bill that carries the purchase; nothing is moved to the spending account.
#[test]
fn bought_on_a_card_holds_the_envelope_money_for_its_bill() {
    let mut i = backed(full_shoes(Some(4)));
    i.cards.push(crate::rules::money::test_fixtures::card("c1", "Main HDFC", 0));
    let a = WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Card { card_id: "c1".into() } };
    assert_eq!(
        writes(&i, &a),
        [
            WantWrite::AddContribution { goal_id: "shoes".into(), amount: -600_000, on: i.today, note: BOUGHT },
            WantWrite::AddTakeBack { take_back: take_back_in("tb1", "shoes", TakeBackReason::Bought, 600_000, i.today, false) },
            WantWrite::HoldOnCard { take_back_id: "tb1".into(), card_id: "c1".into() },
            WantWrite::MoveTargetDate { goal_id: "shoes".into(), months: 4 },
        ]
    );
    let mut after = i.clone();
    apply(&mut after, &writes(&i, &a));
    assert_eq!(after.cards.iter().find(|c| c.card_id == "c1").unwrap().bought, vec![(i.today, 600_000)]);
    let say = decide(&i, &plan(&i), &a, &mut || "tb1".to_string()).unwrap().say;
    assert!(say.contains("Main HDFC") && !say.contains("Move"), "{say}");
    // Only a card of yours.
    assert_eq!(run(&i, &WantAction::Bought { goal_id: "shoes".into(), price_paise: 650_000, paid_from: PaidFrom::Card { card_id: "nope".into() } }), Err(WantRefusal::NoSuchCard));
}

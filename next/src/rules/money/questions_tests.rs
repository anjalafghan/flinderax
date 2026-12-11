use time::macros::date;

use super::*;
use crate::rules::money::input::{AnswerIn, BeforeAnswerIn, GoalDraw, QuestionIn};
use crate::rules::money::replay;
use crate::rules::money::earmarks::{AccountEarmarks, EarmarkKind};
use crate::rules::money::input::{Bucket, GoalIn};
use crate::rules::money::test_fixtures::{commitment, gold, need, want, HDFC, KOTAK};
use crate::rules::money::{plan, Plan};

const TODAY: Date = date!(2026 - 12 - 10);

fn row(id: &str, account: &str, role: Role, on: Date, amount: i64, debit: bool, merchant: &str) -> LedgerRow {
    LedgerRow {
        txn_id: id.into(),
        account_id: account.into(),
        role,
        on,
        amount,
        debit,
        category: "uncategorized".into(),
        merchant: Some(merchant.into()),
        raw: None,
    }
}

fn kotak_debit(id: &str, on: Date, amount: i64) -> LedgerRow {
    row(id, KOTAK, Role::Reserve, on, amount, true, "Merchant A")
}

fn account<'a>(p: &'a Plan, id: &str) -> &'a AccountEarmarks {
    p.accounts.iter().find(|a| a.account_id == id).unwrap()
}

fn question<'a>(p: &'a Plan, txn: &str) -> &'a QuestionOut {
    p.questions.iter().find(|q| q.txn_id == txn).unwrap()
}

fn part(kind: AnswerKind, amount: i64) -> AnswerPart {
    AnswerPart { kind, amount_paise: amount, goal_id: None, commitment_id: None }
}

fn goal_draw(id: &str, amount: i64, refill: i64) -> DrawOut {
    DrawOut { goal_id: Some(id.into()), commitment_id: None, due_on: None, amount_paise: amount, refill_monthly_paise: refill }
}

/// `input` with `txn` answered by `parts`: an answer stores only its parts (S2-R13).
fn with_answer(mut input: PlanInput, txn: &str, parts: Vec<AnswerPart>) -> PlanInput {
    input.answers.retain(|a| a.txn_id != txn);
    input.answers.push(AnswerIn { txn_id: txn.into(), parts });
    input
}

/// Answers `txn` and plans: the draws `plan()` derived for it, and the plan.
fn answer(input: &PlanInput, txn: &str, parts: Vec<AnswerPart>) -> (Vec<DrawOut>, Plan) {
    let p = plan(&with_answer(input.clone(), txn, parts));
    (question(&p, txn).draws.clone(), p)
}

/// Kotak's free and every goal's saved money.
fn outcome(p: &Plan) -> (i64, Vec<(String, i64)>) {
    (account(p, KOTAK).free.paise, p.budget.goals.iter().map(|g| (g.id.clone(), g.saved_paise)).collect())
}

// ---------- classify ----------

#[test]
fn cred_pass_through_is_not_a_question() {
    let credit = row("c", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 123_400, false, "UPI-ACME-1-PAID VIA CRE");
    let rows = [credit.clone(), kotak_debit("d", date!(2026 - 12 - 03), 123_400)];
    assert_eq!(cred_pairs(&rows), [("c".to_string(), "d".to_string())]);
    assert!(classify(&rows, &Known::default(), replay::window_start(TODAY), TODAY).is_empty());
    // S2-R4: the pair is within ±3 days, so the 6th still pairs; four days apart it is a question.
    let rows = [credit.clone(), kotak_debit("d", date!(2026 - 12 - 06), 123_400)];
    assert!(classify(&rows, &Known::default(), replay::window_start(TODAY), TODAY).is_empty());
    let rows = [credit, kotak_debit("d", date!(2026 - 12 - 07), 123_400)];
    assert_eq!(classify(&rows, &Known::default(), replay::window_start(TODAY), TODAY), ["d"]);
}

#[test]
fn cred_pairs_are_one_to_one_and_nearest_first() {
    let rows = [
        row("c", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 50_000, false, "X PAID VIA CRED"),
        kotak_debit("far", date!(2026 - 12 - 01), 50_000),
        kotak_debit("near", date!(2026 - 12 - 04), 50_000),
        // A plain credit of the same amount never pairs.
        row("other", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 50_000, false, "SALARY"),
    ];
    assert_eq!(cred_pairs(&rows), [("c".to_string(), "near".to_string())]);
    // The far one is left: a question.
    assert_eq!(classify(&rows, &Known::default(), replay::window_start(TODAY), TODAY), ["far"]);
}

#[test]
fn classify_leaves_out_what_the_ledger_explains() {
    let mut rent = commitment("Rent", 22_000, 3, Some(KOTAK), Bucket::Needs);
    rent.id = "rent".into();
    let known = Known {
        move_txns: ["moved".to_string()].into(),
        card_dues: vec![(1_800_000, date!(2026 - 11 - 13))],
        reserve_commitments: vec![rent],
        autoposts: vec![(KOTAK.into(), date!(2026 - 12 - 01), 100_000)],
    };
    let rows = [
        kotak_debit("old", date!(2026 - 10 - 20), 10_000),
        kotak_debit("moved", date!(2026 - 12 - 02), 500_000),
        kotak_debit("own", date!(2026 - 12 - 05), 600_000),
        // Into another savings account (an RD): the money stays saved.
        row("own-in", "rd", Role::Other, date!(2026 - 12 - 06), 600_000, false, "FROM SELF"),
        row("card-text", KOTAK, Role::Reserve, date!(2026 - 12 - 04), 700_000, true, "CREDIT CARD PAYMENT"),
        row("card-kind", KOTAK, Role::Reserve, date!(2026 - 12 - 04), 710_000, true, "Payment towards your credit card"),
        kotak_debit("card-due", date!(2026 - 11 - 20), 1_800_000),
        kotak_debit("rent", date!(2026 - 12 - 04), 2_200_000),
        kotak_debit("auto", date!(2026 - 12 - 02), 100_000),
        row("hdfc", HDFC, Role::Spending, date!(2026 - 12 - 08), 245_000, true, "Merchant A"),
        row("refund", KOTAK, Role::Reserve, date!(2026 - 12 - 08), 245_000, false, "Merchant A"),
        kotak_debit("gold", date!(2026 - 12 - 09), 3_291_000),
        kotak_debit("gift", date!(2026 - 12 - 08), 245_000),
        // A transfer's credit pairs once: a second equal debit is a question.
        kotak_debit("own-2", date!(2026 - 12 - 05), 600_000),
    ];
    assert_eq!(classify(&rows, &known, replay::window_start(TODAY), TODAY), ["own-2", "gift", "gold"]);
}

#[test]
fn money_moved_to_the_spending_account_is_asked() {
    // Task 11 (production copy): the two December withdrawals each landed in HDFC the same day.
    // Money moved to the spending account has left the reserve's promises (the spec's "Moved to
    // HDFC" answer), so it is a question; money moved to another savings account stays saved.
    let rows = [
        kotak_debit("to-hdfc", date!(2026 - 12 - 09), 3_291_000),
        row("hdfc-in", HDFC, Role::Spending, date!(2026 - 12 - 09), 3_291_000, false, "FROM SELF"),
        kotak_debit("to-rd", date!(2026 - 12 - 05), 600_000),
        row("rd-in", "rd", Role::Other, date!(2026 - 12 - 05), 600_000, false, "RD INSTALMENT"),
    ];
    assert_eq!(classify(&rows, &Known::default(), replay::window_start(TODAY), TODAY), ["to-hdfc"]);
}

// ---------- allocate ----------

#[test]
fn the_gold_answered_as_invested() {
    let (draws, p) = answer(&gold(), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    assert_eq!(draws, [goal_draw("backup", 634_500, 0), goal_draw("emergency", 153_400, 2_400_000)]);
    let kotak = account(&p, KOTAK);
    assert_eq!((kotak.free.paise, kotak.gap.is_none()), (0, true), "{kotak:?}");
    let saved: Vec<(&str, i64)> = p.budget.goals.iter().map(|g| (g.id.as_str(), g.saved_paise)).collect();
    assert_eq!(saved, [("emergency", 1_846_600), ("backup", 0)]);
    assert_eq!(p.budget.goals[0].back_on_track_by, Some(date!(2027 - 01 - 01)), "₹1,534 refills at ₹24,000 a month");
}

fn with_office(mut i: PlanInput) -> PlanInput {
    let mut office = commitment("Office travel", 2_000, 1, Some(HDFC), Bucket::Needs);
    office.id = "office".into();
    office.category = "transport".into();
    office.spread = true;
    i.commitments.push(office);
    i
}

#[test]
fn the_8_dec_split() {
    let i = with_office(gold());
    assert_eq!(question(&plan(&i), "t-gift").free_before_paise, 2_748_100);
    let parts = vec![
        part(AnswerKind::WantFromSavings, 200_000),
        AnswerPart { commitment_id: Some("office".into()), ..part(AnswerKind::Need, 45_000) },
    ];
    let (draws, p) = answer(&i, "t-gift", parts);
    assert!(draws.is_empty(), "free before was ₹27,481: {draws:?}");
    let office = p.spending.spread_paid.iter().find(|s| s.commitment_id == "office").expect("office is spread");
    assert_eq!(office.paid_paise, 45_000);
    assert_eq!(question(&p, "t-gift").answered_paise, 245_000);
    // The gap is still the 9 Dec one's, untouched.
    assert_eq!(account(&p, KOTAK).free.paise, -787_900);
}

#[test]
fn a_need_draws_its_set_aside_first() {
    let i = gold();
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 100_000, free_before_paise: -10_000, ..question(&p, "t-gold").clone() };
    let parts = [AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 100_000) }];
    let held = held_set_asides(&i, &p, KOTAK);
    assert_eq!(held, [BillSetAside { commitment_id: "insurance".into(), due: date!(2027 - 01 - 12), amount: 95_800 }]);
    let draws = allocate(&q, &parts, account(&p, KOTAK), &p.budget.goals, &held).unwrap();
    let insurance = DrawOut { goal_id: None, commitment_id: Some("insurance".into()), due_on: Some(date!(2027 - 01 - 12)), amount_paise: 95_800, refill_monthly_paise: 0 };
    assert_eq!(draws, [insurance, goal_draw("backup", 4_200, 0)]);
}

#[test]
fn a_set_aside_draw_lowers_its_earmark_and_moves_no_paise() {
    let i = gold();
    let p = plan(&i);
    let parts = vec![AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 3_291_000) }];
    let (draws, after) = answer(&i, "t-gold", parts);
    assert_eq!(draws.iter().map(|d| d.amount_paise).sum::<i64>(), 787_900);
    let (k0, k1) = (account(&p, KOTAK), account(&after, KOTAK));
    assert_eq!(k1.balance_paise, k0.balance_paise);
    assert!(k1.earmarks.iter().all(|m| m.kind != EarmarkKind::BillSetAside), "{:?}", k1.earmarks);
    assert_eq!(k1.free.paise, 0);
}

#[test]
fn wants_are_never_dipped_unless_picked() {
    let mut i = gold();
    i.bill_set_asides.clear();
    i.goals = vec![
        GoalIn { id: "shoes".into(), ..want("shoes", 10_000, 5_000, Some(date!(2027 - 06 - 30))) },
        GoalIn { id: "n".into(), ..need("n", 1_000, 100, None, 1) },
    ];
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 100_000, free_before_paise: 0, ..question(&p, "t-gold").clone() };
    let draws = allocate(&q, &[part(AnswerKind::Invested, 100_000)], account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    let n = p.budget.goals.iter().find(|g| g.id == "n").unwrap();
    assert_eq!(draws, [goal_draw("n", 10_000, refill_of(n))], "₹900 stays a gap");
    // Picked, the want gives what it holds first.
    let picked = [AnswerPart { goal_id: Some("shoes".into()), ..part(AnswerKind::Want, 100_000) }];
    let draws = allocate(&q, &picked, account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    let shoes = p.budget.goals.iter().find(|g| g.id == "shoes").unwrap();
    assert_eq!(draws, [goal_draw("shoes", 100_000, refill_of(shoes))]);
}

#[test]
fn free_before_is_shared_in_part_order() {
    let i = gold();
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 300_000, free_before_paise: 150_000, ..question(&p, "t-gold").clone() };
    let parts = [part(AnswerKind::Invested, 100_000), part(AnswerKind::MovedToSpending, 200_000)];
    let draws = allocate(&q, &parts, account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    // ₹1,500 free covers the first part and half the second; ₹1,500 is a dip on Backup.
    assert_eq!(draws, [goal_draw("backup", 150_000, 0)]);
}

#[test]
fn answers_that_cannot_be_taken() {
    let i = gold();
    let p = plan(&i);
    let q = question(&p, "t-gold");
    let k = account(&p, KOTAK);
    let go = |parts: &[AnswerPart]| allocate(q, parts, k, &p.budget.goals, &[]).err();
    assert_eq!(go(&[part(AnswerKind::Invested, 3_290_000)]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[part(AnswerKind::Invested, 3_291_000), part(AnswerKind::Invested, 0)]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[part(AnswerKind::Want, 3_291_000)]), Some(AnswerRefusal::WantNeedsAGoal));
    assert_eq!(go(&[part(AnswerKind::Need, 3_291_000)]), Some(AnswerRefusal::NeedNeedsABill));
    let want_of = |g: &str| AnswerPart { goal_id: Some(g.into()), ..part(AnswerKind::Want, 3_291_000) };
    assert_eq!(go(&[want_of("emergency")]), Some(AnswerRefusal::NotAWantGoal));
    assert_eq!(go(&[want_of("nope")]), Some(AnswerRefusal::NotAWantGoal));
    let need_of = |g: &str| AnswerPart { goal_id: Some(g.into()), ..part(AnswerKind::Need, 3_291_000) };
    assert_eq!(go(&[need_of("nope")]), Some(AnswerRefusal::NotANeed));
    assert_eq!(go(&[need_of("emergency")]), None);
}

#[test]
fn an_untaken_draw_dips_the_next_need() {
    // A draw asks Backup for more than it now holds (its money was taken back since): the rest
    // continues the dip order (S2-R5/R8) instead of leaving a gap.
    let mut i = gold();
    i.questions[1].answered = 3_291_000;
    i.questions[0].answered = 245_000;
    i.goals[1].draws = vec![GoalDraw { amount: 787_900, on: date!(2026 - 11 - 09), refill_monthly: 0 }];
    let p = plan(&i);
    let kotak = account(&p, KOTAK);
    assert_eq!((kotak.free.paise, kotak.gap.is_none()), (0, true), "{kotak:?}");
    let saved: Vec<(&str, i64, i64)> = p.budget.goals.iter().map(|g| (g.id.as_str(), g.saved_paise, g.untaken_paise)).collect();
    assert_eq!(saved, [("emergency", 1_846_600, 0), ("backup", 0, 153_400)]);
    // The extra draw keeps the original draw's day, so "back on track" does not slide with today.
    let first = crate::rules::money::plan_once(&i);
    let next = replay::reroute_untaken(&i, &first).expect("a dip");
    assert_eq!(next.goals[0].draws, [GoalDraw { amount: 153_400, on: date!(2026 - 11 - 09), refill_monthly: 2_400_000 }]);
}

#[test]
fn an_unanswered_shortfall_is_never_dipped() {
    // S2-R6: the gold gap is unanswered money, so no goal is trimmed to hide it.
    let p = plan(&gold());
    assert_eq!(account(&p, KOTAK).free.paise, -787_900);
    assert!(p.budget.goals.iter().all(|g| g.drawn_paise == 0));
}

// ---------- answers replayed by plan() (S2-R13) ----------

fn with_shoes() -> PlanInput {
    let mut i = gold();
    i.goals.push(GoalIn { id: "shoes".into(), saved: 500_000, saved_before: 500_000, ..want("shoes", 20_000, 0, Some(date!(2027 - 06 - 30))) });
    i
}

fn from_shoes(amount: i64) -> Vec<AnswerPart> {
    vec![AnswerPart { goal_id: Some("shoes".into()), ..part(AnswerKind::Want, amount) }]
}

#[test]
fn answers_in_any_order_give_the_same_plan() {
    let gold_first = with_answer(with_answer(with_shoes(), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]), "t-gift", from_shoes(245_000));
    let gift_first = with_answer(with_answer(with_shoes(), "t-gift", from_shoes(245_000)), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    let (a, b) = (plan(&gold_first), plan(&gift_first));
    assert_eq!(serde_json::to_value(&a).unwrap(), serde_json::to_value(&b).unwrap());
    // Replayed oldest withdrawal first: the gift comes out of Shoes, then the gold out of what was
    // free and the needs, lowest priority first.
    let shoes = outcome(&a).1.into_iter().find(|(id, _)| id == "shoes").unwrap().1;
    assert_eq!((account(&a, KOTAK).free.paise, shoes), (0, 255_000));
    assert_eq!(outcome(&a).1[0], ("emergency".to_string(), 1_591_600));
}

#[test]
fn clearing_an_earlier_answer_recomputes_the_later_ones() {
    let both = with_answer(with_answer(with_shoes(), "t-gift", from_shoes(245_000)), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    let mut cleared = both.clone();
    cleared.answers.retain(|a| a.txn_id != "t-gift");
    let only_gold = with_answer(with_shoes(), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    assert_eq!(outcome(&plan(&cleared)), outcome(&plan(&only_gold)));
    assert_ne!(outcome(&plan(&cleared)), outcome(&plan(&both)));
}

#[test]
fn an_answer_whose_question_is_gone_is_ignored() {
    let mut i = with_answer(gold(), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    i.questions.retain(|q| q.txn_id != "t-gold");
    i.answers.push(AnswerIn { txn_id: "nowhere".into(), parts: vec![part(AnswerKind::Invested, 1)] });
    let p = plan(&i);
    assert!(p.budget.goals.iter().all(|g| g.drawn_paise == 0));
}

#[test]
fn a_bill_answered_from_its_set_aside_is_held_once() {
    // S2-R14: the withdrawal paid Insurance's 12 Jan bill. Once that date is in the pay period, the
    // bill is not held again as a fixed payment.
    let mut i = gold();
    i.questions.retain(|q| q.txn_id == "t-gold");
    // All of the ₹11,496 (S2-R16: less would leave the rest still to pay).
    let parts = vec![
        AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 1_149_600) },
        part(AnswerKind::Invested, 3_291_000 - 1_149_600),
    ];
    let i = with_answer(i, "t-gold", parts);
    let now = plan(&i);
    assert_eq!(question(&now, "t-gold").draws[0].due_on, Some(date!(2027 - 01 - 12)));
    assert!(account(&now, KOTAK).gap.is_none());
    let later = plan(&PlanInput { today: date!(2027 - 01 - 05), ..i });
    let kotak = account(&later, KOTAK);
    assert!(kotak.earmarks.iter().all(|m| m.kind != EarmarkKind::FixedPayments), "{:?}", kotak.earmarks);
    assert!(kotak.gap.is_none(), "{kotak:?}");
    assert_eq!(kotak.free.paise, 0);
}

#[test]
fn answers_that_validate_refuses() {
    let i = with_shoes();
    let p = plan(&i);
    let q = question(&p, "t-gold");
    let go = |parts: Vec<AnswerPart>| replay::validate(&i, &p, q, &parts).err();
    let both = AnswerPart { goal_id: Some("emergency".into()), commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 3_291_000) };
    assert_eq!(go(vec![both]), Some(AnswerRefusal::GoalOrBill));
    let unknown = AnswerPart { commitment_id: Some("someone-elses".into()), ..part(AnswerKind::Need, 3_291_000) };
    assert_eq!(go(vec![unknown]), Some(AnswerRefusal::NotANeed));
    assert_eq!(go(from_shoes(3_291_000)), None);
    // Shoes marked to be kept in HDFC: an envelope's money is in the reserve all the same (E1).
    let mut kept = i.clone();
    kept.goals[2].keep = true;
    let pk = plan(&kept);
    assert_eq!(replay::validate(&kept, &pk, question(&pk, "t-gold"), &from_shoes(3_291_000)).err(), None);
    // Money that left another account: not that account's envelope.
    let elsewhere = QuestionOut { account_id: "other-reserve".into(), ..q.clone() };
    assert_eq!(replay::validate(&i, &p, &elsewhere, &from_shoes(3_291_000)).err(), Some(AnswerRefusal::NotInThisAccount));
}

// ---------- money that went before the window (S2-R12, S2-R17) ----------

/// A before-answer given when the window started `window_start`.
fn before_answer(window_start: Date, parts: Vec<AnswerPart>) -> BeforeAnswerIn {
    BeforeAnswerIn { account_id: KOTAK.into(), window_start, parts, undated_seen: i64::MAX }
}

fn open_questions(p: &Plan) -> Vec<(String, i64)> {
    p.questions.iter().filter(|q| q.answered_paise < q.amount_paise).map(|q| (q.txn_id.clone(), q.amount_paise - q.answered_paise)).collect()
}

/// Gold with the 9 Dec withdrawal on 20 Oct instead: older than the window, never answered.
fn gold_aged() -> PlanInput {
    let mut i = gold();
    i.questions.retain(|q| q.txn_id == "t-gold");
    i.questions[0].on = date!(2026 - 10 - 20);
    i
}

#[test]
fn an_aged_out_withdrawal_is_asked_as_money_from_before() {
    let mut i = gold_aged();
    let p = plan(&i);
    let before = question(&p, &replay::before_id(KOTAK));
    assert_eq!((before.amount_paise, before.free_before_paise, before.on), (787_900, 0, date!(2026 - 10 - 26)));
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 787_900)], "20 Oct is not asked on its own");
    i.before_answers.push(before_answer(date!(2026 - 10 - 27), vec![part(AnswerKind::Invested, 787_900)]));
    let p = plan(&i);
    assert!(account(&p, KOTAK).gap.is_none());
    assert_eq!(outcome(&p).1, [("emergency".to_string(), 1_846_600), ("backup".to_string(), 0)], "needs dip lowest priority first");
    assert!(open_questions(&p).is_empty(), "nothing left to ask: {:?}", p.questions);
    let listed = &question(&p, &replay::before_id(KOTAK)).before_answers;
    assert_eq!((listed.len(), listed[0].applied_paise), (1, 787_900), "the answer is listed, so it can be cleared");
}

#[test]
fn the_window_sliding_never_counts_money_twice() {
    // ₹5,429 that no withdrawal explains, answered with the window starting 1 Oct; 8 Dec explains
    // the other ₹2,450.
    let mut i = gold();
    i.questions.retain(|q| q.txn_id == "t-gift");
    assert_eq!(question(&plan(&i), &replay::before_id(KOTAK)).amount_paise, 542_900);
    i.before_answers.push(before_answer(date!(2026 - 10 - 01), vec![part(AnswerKind::Invested, 542_900)]));
    assert_eq!(account(&plan(&i), KOTAK).free.paise, -245_000, "only the 8 Dec one is left");
    // That withdrawal ages out unanswered (it went after 1 Oct): only its ₹2,450 is asked.
    let mut slid = i.clone();
    slid.questions[0].on = date!(2026 - 10 - 20);
    let p = plan(&slid);
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 245_000)]);
    // Answered before it aged out, nothing more is asked.
    let answered = with_answer(i, "t-gift", vec![part(AnswerKind::WantFromSavings, 245_000)]);
    let p = plan(&answered);
    assert!(open_questions(&p).is_empty(), "{:?}", p.questions);
    assert!(account(&p, KOTAK).gap.is_none());
}

#[test]
fn a_before_answer_explains_only_money_gone_before_its_window() {
    // S2-R17 (was probe_stale_before_answer_absorbs_new_money).
    let mut i = gold();
    i.questions.clear();
    i.before_answers.push(before_answer(date!(2026 - 10 - 01), vec![part(AnswerKind::Invested, 787_900)]));
    assert_eq!(outcome(&plan(&i)).1[1], ("backup".to_string(), 0));
    // The gap closes (a credit nothing explains): the answer counts for nothing now.
    i.accounts[1].balance += 787_900;
    let p = plan(&i);
    assert_eq!(outcome(&p).1, [("emergency".to_string(), 2_000_000), ("backup".to_string(), 634_500)]);
    assert_eq!(question(&p, &replay::before_id(KOTAK)).before_answers[0].applied_paise, 0);
    // A new ₹3,000 leaves on 20 Oct and ages out unanswered: it went after 1 Oct, so it is asked,
    // not taken by the old answer.
    i.accounts[1].balance -= 300_000;
    i.questions.push(QuestionIn { txn_id: "t-new".into(), account_id: KOTAK.into(), merchant: None, on: date!(2026 - 10 - 20), amount: 300_000, answered: 0, uncovered: 0 });
    let p = plan(&i);
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 300_000)]);
    assert_eq!(outcome(&p).1[1], ("backup".to_string(), 634_500), "no goal money taken for it");
    assert_eq!(account(&p, KOTAK).gap.as_ref().map(|g| g.paise), Some(300_000));
}

#[test]
fn a_before_answer_covers_money_gone_undated_only_up_to_what_it_saw() {
    // S2-R18: answered about the 20 Oct withdrawal, when nothing had gone without a withdrawal.
    let mut i = gold_aged();
    i.before_answers.push(BeforeAnswerIn { undated_seen: 0, ..before_answer(date!(2026 - 10 - 27), vec![part(AnswerKind::Invested, 787_900)]) });
    assert!(open_questions(&plan(&i)).is_empty());
    // That withdrawal is explained since (the money came back), and later the bank's figure comes
    // in ₹3,000 lower, with no debit to show for it: that is asked, not taken by the old answer.
    i.questions.clear();
    i.accounts[1].balance += 787_900 - 300_000;
    let p = plan(&i);
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 300_000)]);
    assert_eq!(question(&p, &replay::before_id(KOTAK)).before_answers[0].applied_paise, 0);
    assert_eq!(account(&p, KOTAK).gap.as_ref().map(|g| g.paise), Some(300_000));
    // One that saw ₹1,000 of it covers that much.
    i.before_answers[0].undated_seen = 100_000;
    let p = plan(&i);
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 200_000)]);
    assert_eq!(replay::undated_shortfall(&i, KOTAK), 300_000, "what an answer now would see");
}

#[test]
fn a_before_answer_about_undated_money_ratchets_down_when_the_gap_closes() {
    // S2-R22 (was the review's probe_undated_stale): answered about ₹7,879 no withdrawal shows.
    let mut i = gold();
    i.questions.clear();
    let seen = replay::undated_shortfall(&i, KOTAK);
    assert_eq!(seen, 787_900);
    i.before_answers.push(BeforeAnswerIn { undated_seen: seen, ..before_answer(date!(2026 - 10 - 27), vec![part(AnswerKind::Invested, 787_900)]) });
    assert!(open_questions(&plan(&i)).is_empty());
    assert!(replay::undated_ratchet(&i).is_empty(), "nothing to lower while that money is still short");
    // The gap closes: what the answer saw comes down to what is short now.
    i.accounts[1].balance += 787_900;
    assert_eq!(replay::undated_ratchet(&i), [(KOTAK.to_string(), 0)]);
    i.before_answers[0].undated_seen = 0; // what settle stores
    // Later ₹3,000 goes with no debit to show for it: asked, and no goal money taken for it.
    i.accounts[1].balance -= 300_000;
    let p = plan(&i);
    assert_eq!(open_questions(&p), [(replay::before_id(KOTAK), 300_000)]);
    assert_eq!(outcome(&p).1[1], ("backup".to_string(), 634_500));
    assert_eq!(account(&p, KOTAK).gap.as_ref().map(|g| g.paise), Some(300_000));
    assert!(replay::undated_ratchet(&i).is_empty(), "never raised again");
}

#[test]
fn a_before_answer_that_no_longer_holds_asks_again() {
    // Was probe_before_answer_with_deleted_goal: a want from Shoes, Shoes since deleted.
    let mut i = with_shoes();
    i.questions.clear();
    i.before_answers.push(before_answer(date!(2026 - 10 - 27), vec![AnswerPart { goal_id: None, ..part(AnswerKind::Want, 787_900) }]));
    let p = plan(&i);
    let q = question(&p, &replay::before_id(KOTAK));
    // The ₹7,879 and Shoes' ₹5,000 (kept in Kotak) are short; none of it counted.
    assert_eq!((q.amount_paise, q.answered_paise), (1_287_900, 0), "all of it is asked");
    assert_eq!(q.before_answers.len(), 1, "listed back");
    assert_eq!(q.before_answers[0].applied_paise, 0);
    assert_eq!(account(&p, KOTAK).gap.as_ref().map(|g| g.paise), Some(1_287_900));
}

#[test]
fn an_answer_nothing_could_cover_stays_its_own_gap() {
    // Was probe_answered_leftover_needs_empty: no need goal money is left for the 9 Dec answer.
    let mut i = with_shoes();
    for g in i.goals.iter_mut().filter(|g| g.id != "shoes") {
        g.saved = 0;
        g.saved_before = 0;
    }
    i.goals[2].saved = 2_500_000;
    i.goals[2].saved_before = 2_500_000;
    i.bill_set_asides.clear();
    let i = with_answer(with_answer(i, "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]), "t-gift", vec![part(AnswerKind::WantFromSavings, 245_000)]);
    let p = plan(&i);
    let gap = account(&p, KOTAK).gap.clone().unwrap();
    assert_eq!(gap.paise, 557_600);
    assert_eq!(gap.causes.iter().map(|c| (c.txn_id.as_str(), c.on, c.took_paise)).collect::<Vec<_>>(), [("t-gold", date!(2026 - 12 - 09), 557_600)]);
    assert!(gap.text.contains("9 Dec"), "{}", gap.text);
    assert!(p.questions.iter().all(|q| q.txn_id != replay::before_id(KOTAK)), "not asked as money from before: {:?}", p.questions);
}

#[test]
fn a_before_answer_is_one_part() {
    let i = gold_aged();
    let p = plan(&i);
    let q = question(&p, &replay::before_id(KOTAK));
    let two = vec![part(AnswerKind::Invested, 700_000), part(AnswerKind::WantFromSavings, 87_900)];
    assert_eq!(replay::validate(&i, &p, q, &two).err(), Some(AnswerRefusal::NoSplit));
}

#[path = "questions_bill_tests.rs"]
mod bills;
#[path = "questions_props.rs"]
mod props;

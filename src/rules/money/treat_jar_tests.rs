//! The treat jar in the engine (Stage 4 Task 4). Budget ₹1,000; Emergency and Backup are the
//! safety net. Synthetic figures throughout.

use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::rules::money::budget::budget;
use crate::rules::money::earmarks::EarmarkKind;
use crate::rules::money::input::{GoalIn, PlanInput, TakeBackIn, TakeBackReason};
use crate::rules::money::period::Period;
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{gold, need, KOTAK};
use crate::rules::week::out::personal_for_share;

const NOV30: Date = date!(2026 - 11 - 30);
const OCT30: Date = date!(2026 - 10 - 30);

/// `gold()` (10 Dec 2026, pay on the 30th, period from 30 Nov) with no questions, ₹30,000 of savings
/// after the SIP, Emergency (pace ₹20,000) and Backup (pace ₹9,500) as the safety net, and a jar
/// since this period at the default ₹1,000.
fn jar_input() -> PlanInput {
    let mut i = gold();
    i.questions.clear();
    i.incomes[0].amount = 10_100_000;
    let by = Some(date!(2027 - 01 - 31));
    i.goals = vec![
        GoalIn { safety_net: true, by, name: "Emergency".into(), ..need("emergency", 40_000, 0, None, 1) },
        GoalIn { safety_net: true, by, name: "Backup".into(), ..need("backup", 19_000, 0, None, 2) },
    ];
    i.treat = TreatIn { since: Some(NOV30), setting_paise: 100_000, ..Default::default() };
    i
}

fn fill(key: Date, amount: i64) -> JarEntryIn {
    JarEntryIn { period_key: key, move_ref: format!("tap:{key}-{amount}"), amount, on: key, at: format!("{key}T05:00:00Z"), goal_id: None }
}

fn month(key: Date) -> JarMonthIn {
    JarMonthIn { period_key: key, budget: 100_000, on: key, at: format!("{key}T05:00:00Z") }
}

/// Weeks from Monday `first` on, `n` of them, `good` each.
fn weeks(first: Date, goods: &[bool]) -> Vec<(Date, i64)> {
    goods.iter().enumerate().map(|(k, g)| (first + Duration::weeks(k as i64), if *g { 5 } else { 0 })).collect()
}

fn bud(i: &PlanInput) -> crate::rules::money::budget::Budget {
    budget(i, crate::rules::money::budget::period_money_month(&Period::of(i.today, &i.incomes), i))
}

fn out(i: &PlanInput) -> TreatJarOut {
    let period = Period::of(i.today, &i.incomes);
    jar(i, &bud(i), &period)
}

fn treat_spend(id: &str, amount: i64, on: Date, moved: bool) -> TakeBackIn {
    TakeBackIn { id: id.into(), goal_id: None, reason: TakeBackReason::Treat, amount, on, to_spending: true, moved_on: moved.then_some(on) }
}

#[test]
fn the_treat_line_comes_after_the_safety_minimums() {
    let i = jar_input();
    let b = bud(&i);
    assert_eq!(b.rest_savings_paise, 3_000_000);
    assert_eq!(b.treat_paise, 50_000, "₹30,000 less the paces ₹29,500");
    assert_eq!(b.needs_goals_paise, 2_950_000);
    let keys: Vec<&str> = b.savings_split.iter().map(|l| l.key).collect();
    assert_eq!(keys, ["card_emis", "sip", "need_goals", "treat_jar", "plain_savings"]);
    assert_eq!(b.savings_split.iter().map(|l| l.paise).sum::<i64>(), b.savings_paise);
    let mut rich = jar_input();
    rich.incomes[0].amount = 11_100_000;
    let b = bud(&rich);
    assert_eq!(b.treat_paise, 100_000);
    assert_eq!(b.savings_split.iter().map(|l| l.paise).sum::<i64>(), b.savings_paise);
}

/// F-C4: a dated need above Emergency in priority takes its pace first; the line still leaves
/// Emergency its whole pace.
#[test]
fn the_line_never_takes_a_safety_pace_behind_a_higher_need() {
    let mut i = jar_input();
    let by = Some(date!(2027 - 01 - 31));
    i.goals = vec![
        GoalIn { by, ..need("house", 40_000, 0, None, 1) },
        GoalIn { safety_net: true, by, ..need("emergency", 19_000, 0, None, 2) },
    ];
    let b = bud(&i);
    assert_eq!(b.treat_paise, 50_000);
    let em = b.goals.iter().find(|g| g.id == "emergency").unwrap();
    assert_eq!(em.this_month_paise, 950_000, "Emergency keeps its pace");
    assert_eq!(em.status, crate::rules::money::goals::GoalStatus::OnTrack);
}

#[test]
fn no_jar_before_since() {
    let mut i = jar_input();
    i.treat.since = Some(date!(2026 - 12 - 30));
    let p = plan(&i);
    assert_eq!(p.budget.treat_paise, 0);
    assert_eq!(p.budget.savings_split.iter().find(|l| l.key == "treat_jar").unwrap().paise, 0);
    assert!(!p.treat_jar.on);
    assert!(p.accounts.iter().flat_map(|a| &a.earmarks).all(|m| m.kind != EarmarkKind::TreatJar));
}

#[test]
fn a_good_week_unlocks_a_quarter() {
    let mut i = jar_input();
    i.treat.fills = vec![fill(NOV30, 100_000)];
    i.treat.decided = weeks(NOV30, &[true]);
    let o = out(&i);
    assert_eq!((o.unlocked_paise, o.locked_paise, o.good_weeks_this_period), (25_000, 75_000, 1));
    // Five good weeks in a closed period: never more than the budget.
    let mut i = jar_input();
    i.treat.since = Some(OCT30);
    i.treat.months = vec![month(OCT30)];
    i.treat.fills = vec![fill(OCT30, 100_000)];
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[true; 5]);
    let o = out(&i);
    assert_eq!((o.unlocked_paise, o.locked_paise), (100_000, 0));
    assert!(o.sweeps_due.is_empty());
}

#[test]
fn short_move_unlocks_no_more_than_filled() {
    let mut i = jar_input();
    i.treat.since = Some(OCT30);
    i.treat.months = vec![month(OCT30)];
    i.treat.fills = vec![fill(OCT30, 60_000)];
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[true; 5]);
    assert_eq!(out(&i).unlocked_paise, 60_000);
}

/// The October period (30 Oct to 29 Nov) with two good weeks: its last week (23 Nov) freezes on
/// 7 Dec, and then ₹500 is swept to Backup (Emergency is full).
fn october_two_good() -> PlanInput {
    let mut i = jar_input();
    i.treat.since = Some(OCT30);
    i.treat.months = vec![month(OCT30)];
    i.treat.fills = vec![fill(OCT30, 100_000)];
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[false, true, true, false, false]);
    i.goals[0].saved = 4_000_000;
    i.goals[0].saved_before = 4_000_000;
    i
}

#[test]
fn month_end_sweeps_the_locked_part_to_the_next_need() {
    let i = october_two_good();
    let o = out(&i);
    assert_eq!(o.sweeps_due, vec![SweepDue { period_key: OCT30, amount_paise: 50_000, parts: vec![SweepPart { goal_id: "backup".into(), amount_paise: 50_000 }] }]);
    let mut early = october_two_good();
    early.today = date!(2026 - 12 - 06);
    assert!(out(&early).sweeps_due.is_empty(), "not frozen yet");
}

/// F-C3: a sweep goes only to need goals held in the jar's reserve, each up to what it still needs;
/// the rest stays free savings.
#[test]
fn a_sweep_goes_only_to_needs_in_the_reserve() {
    let mut i = october_two_good();
    i.goals[0].saved = 0;
    i.goals[0].saved_before = 0;
    i.goals[0].keep = true;
    i.goals[1].saved = 1_870_000;
    i.goals[1].saved_before = 1_870_000;
    let o = out(&i);
    assert_eq!(o.sweeps_due.len(), 1);
    assert_eq!(o.sweeps_due[0].amount_paise, 50_000);
    assert_eq!(o.sweeps_due[0].parts, vec![SweepPart { goal_id: "backup".into(), amount_paise: 30_000 }]);
}

/// A model test (F-M13: the database never reaches it, since sync writes only the current period):
/// a fill for a period already swept ₹500 is swept once more, exactly its late part not unlocked.
#[test]
fn a_late_fill_is_swept_once() {
    let mut i = october_two_good();
    i.treat.sweeps = vec![JarEntryIn { move_ref: "sweep:1".into(), goal_id: Some("backup".into()), ..fill(OCT30, 50_000) }];
    assert!(out(&i).sweeps_due.is_empty());
    i.treat.fills.push(JarEntryIn { move_ref: "txn:late".into(), ..fill(OCT30, 40_000) });
    let o = out(&i);
    assert_eq!(o.sweeps_due.iter().map(|d| d.amount_paise).collect::<Vec<_>>(), vec![40_000]);
    let due = o.sweeps_due[0].clone();
    crate::rules::money::treats_apply::apply_sweep(&mut i, &due);
    assert!(out(&i).sweeps_due.is_empty(), "swept once");
}

#[test]
fn unlocked_stays_up_to_three_months() {
    let mut i = jar_input();
    let keys = [date!(2026 - 07 - 30), date!(2026 - 08 - 30), date!(2026 - 09 - 30), OCT30];
    i.treat.since = Some(keys[0]);
    i.treat.months = keys.iter().map(|k| month(*k)).collect();
    i.treat.fills = keys.iter().map(|k| fill(*k, 100_000)).collect();
    i.treat.decided = weeks(date!(2026 - 07 - 27), &[true; 18]);
    let o = out(&i);
    assert_eq!(o.sweeps_due.iter().map(|d| (d.period_key, d.amount_paise)).collect::<Vec<_>>(), vec![(OCT30, 100_000)]);
    assert_eq!((o.unlocked_paise, o.locked_paise, o.balance_paise), (300_000, 100_000, 400_000));
}

/// Review Focus 1: ₹250 unlocked and spent, then the week turns not good: nothing goes below 0.
#[test]
fn relocking_after_a_spend_never_goes_below_zero() {
    let mut i = october_two_good();
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[false, true, false, false, false]);
    i.take_backs = vec![treat_spend("tb1", 25_000, date!(2026 - 11 - 20), true)];
    let o = out(&i);
    assert_eq!((o.unlocked_paise, o.balance_paise), (0, 75_000));
    assert_eq!(o.sweeps_due[0].amount_paise, 75_000);
    // The week turns not good after the spend.
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[false; 5]);
    let o = out(&i);
    assert_eq!((o.unlocked_paise, o.balance_paise, o.sweeps_due[0].amount_paise), (0, 75_000, 75_000));
    let due = o.sweeps_due[0].clone();
    crate::rules::money::treats_apply::apply_sweep(&mut i, &due);
    let o = out(&i);
    assert_eq!((o.unlocked_paise, o.locked_paise, o.balance_paise), (0, 0, 0));
    assert!(o.sweeps_due.is_empty());
}

/// F-I13: a payday moving from the 30th to the 1st keeps the October period's unlocks and sweep.
#[test]
fn a_payday_change_keeps_past_unlocks() {
    let before = out(&october_two_good());
    let mut i = october_two_good();
    i.incomes[0].day = 1;
    let after = out(&i);
    assert_eq!((after.unlocked_paise, after.sweeps_due.clone()), (before.unlocked_paise, before.sweeps_due.clone()));
    assert_eq!(after.unlocked_paise, 50_000);
}

#[test]
fn proposal_after_the_safety_net() {
    assert_eq!(proposal_paise(4_678_900), 230_000);
    assert_eq!(proposal_paise(1_000_000), 100_000);
    assert_eq!(proposal_paise(20_000_000), 500_000);
    let mut i = jar_input();
    for g in &mut i.goals {
        g.saved = g.target;
        g.saved_before = g.target;
    }
    i.treat.last_period_moved_paise = 4_000_000;
    i.treat.last_period_sip_paise = 678_900;
    let p = out(&i).proposal.expect("a proposal");
    assert_eq!((p.paise, p.from_label.as_str()), (230_000, "December money"));
    assert_eq!(p.text, "Your safety net is full. Make treats ₹2,300 a month from December money? That's 5% of what you saved and invested last month.");
    // After this period's move it applies from the next money month.
    let mut moved = i.clone();
    moved.allocation.moved = 100;
    assert_eq!(out(&moved).proposal.unwrap().from_label, "January money");
    // ₹1,000 is the budget already: nothing to propose.
    let mut same = i.clone();
    same.treat.last_period_moved_paise = 1_000_000;
    same.treat.last_period_sip_paise = 0;
    assert_eq!(out(&same).proposal, None);
    let mut answered = i.clone();
    answered.treat.answered_period = Some(NOV30);
    assert_eq!(out(&answered).proposal, None);
    let mut not_full = i.clone();
    not_full.goals[1].saved = 0;
    assert_eq!(out(&not_full).proposal, None);
}

#[test]
fn the_jar_is_an_earmark_in_the_reserve() {
    let mut i = jar_input();
    i.treat.fills = vec![fill(NOV30, 100_000)];
    i.treat.treats = vec![TreatListIn { id: "t1".into(), name: "Perfume".into(), kind: TreatKind::Money, cost: Some(50_000), unlock_weeks: None, unlock_jar: None, created_on: NOV30, archived: false }];
    i.treat.claims = vec![ClaimIn { id: "c1".into(), treat_id: "t1".into(), on: i.today, take_back_id: Some("tb1".into()) }];
    i.take_backs = vec![treat_spend("tb1", 50_000, i.today, false)];
    let p = plan(&i);
    let kotak = p.accounts.iter().find(|a| a.account_id == KOTAK).unwrap();
    let jar = kotak.earmarks.iter().find(|m| m.kind == EarmarkKind::TreatJar).expect("a treat_jar earmark");
    assert_eq!((jar.paise, p.treat_jar.balance_paise), (50_000, 50_000));
    let to_move = kotak.earmarks.iter().find(|m| m.kind == EarmarkKind::ToMoveBack).expect("the treat to move");
    assert_eq!((to_move.label.as_str(), to_move.paise), ("Treat: Perfume, to move", 50_000));
    let sum: i64 = kotak.earmarks.iter().map(|m| m.paise).sum();
    assert_eq!(sum + kotak.free.paise, kotak.balance_paise);
}

#[test]
fn a_moved_treat_is_personal_money() {
    let mut i = jar_input();
    i.treat.fills = vec![fill(NOV30, 100_000)];
    i.take_backs = vec![treat_spend("tb1", 50_000, i.today, true)];
    let p = plan(&i);
    let term = p.budget.personal.how.terms.iter().find(|t| t.label == "Treat from the jar").expect("the term");
    assert_eq!(term.paise, 50_000);
    assert_eq!(personal_for_share(&p.budget), p.budget.personal.paise - 50_000, "F-I2");
    assert_eq!(p.treat_jar.balance_paise, 50_000);
}

/// S4-M20: an answered withdrawal takes the jar's locked money right after free savings, before any
/// need goal; the draw comes off the jar.
#[test]
fn a_dip_takes_locked_jar_money_before_needs() {
    use crate::rules::money::input::AnswerIn;
    use crate::rules::money::questions::{AnswerKind, AnswerPart};
    let mut i = gold();
    i.treat = TreatIn { since: Some(NOV30), setting_paise: 100_000, fills: vec![fill(NOV30, 100_000)], ..Default::default() };
    i.answers = vec![AnswerIn { txn_id: "t-gold".into(), parts: vec![AnswerPart { kind: AnswerKind::Need, amount_paise: 3_187_000, goal_id: None, commitment_id: None }] }];
    let p = plan(&i);
    let q = p.questions.iter().find(|q| q.txn_id == "t-gold").unwrap();
    let jar = q.draws.iter().find(|d| d.goal_id.as_deref() == Some(TREAT_JAR_REF)).unwrap_or_else(|| panic!("a draw on the jar: {q:?} {:?}", p.treat_jar));
    assert_eq!(jar.amount_paise, 100_000);
    let goals: i64 = q.draws.iter().filter(|d| d.goal_id.as_deref() != Some(TREAT_JAR_REF)).map(|d| d.amount_paise).sum();
    assert!(goals > 0, "then the needs");
    assert_eq!(goals + jar.amount_paise + q.free_before_paise.max(0), 3_187_000);
    assert_eq!((p.treat_jar.balance_paise, p.treat_jar.locked_paise), (0, 0));
}

/// F-C1: as at a withdrawal, the jar holds only what was recorded by then.
#[test]
fn as_at_leaves_out_later_jar_entries() {
    use crate::rules::money::input_dated::{BalanceBefore, WithdrawalAt};
    let mut i = gold();
    i.dated.balances = vec![BalanceBefore { txn_id: "t-gift".into(), paise: 2_046_400 }];
    i.dated.instants = vec![WithdrawalAt { txn_id: "t-gift".into(), at: "2026-12-08T06:00:00Z".into() }];
    i.treat.fills = vec![
        JarEntryIn { on: date!(2026 - 12 - 01), at: "2026-12-01T05:00:00Z".into(), ..fill(NOV30, 60_000) },
        JarEntryIn { move_ref: "txn:later".into(), on: date!(2026 - 12 - 08), at: "2026-12-08T07:00:00Z".into(), ..fill(NOV30, 40_000) },
    ];
    i.treat.draws = vec![(date!(2026 - 12 - 09), 10_000)];
    let then = i.as_at("t-gift", KOTAK, date!(2026 - 12 - 08)).unwrap();
    assert_eq!(then.treat.fills.iter().map(|f| f.amount).collect::<Vec<_>>(), vec![60_000]);
    assert!(then.treat.draws.is_empty());
}

/// A dip draws on the jar only in the reserve that holds it (the first): a withdrawal from a second
/// reserve never takes "treat_jar", and the jar keeps its locked money.
#[test]
fn a_dip_in_another_reserve_leaves_the_jar_alone() {
    use crate::rules::money::input::{AnswerIn, QuestionIn, Role};
    use crate::rules::money::questions::{AnswerKind, AnswerPart};
    use crate::rules::money::test_fixtures::acct;
    let mut i = gold();
    i.accounts.push(acct("sbi", "SBI", 0, false, Role::Reserve));
    i.goals.push(GoalIn { account_id: Some("sbi".into()), saved: 500_000, saved_before: 500_000, ..need("car", 1_000_000, 0, None, 3) });
    i.treat = TreatIn { since: Some(NOV30), setting_paise: 100_000, fills: vec![fill(NOV30, 100_000)], ..Default::default() };
    i.questions = vec![QuestionIn { txn_id: "t-sbi".into(), account_id: "sbi".into(), merchant: Some("Merchant C".into()), on: date!(2026 - 12 - 09), amount: 600_000, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 }];
    i.answers = vec![AnswerIn { txn_id: "t-sbi".into(), parts: vec![AnswerPart { kind: AnswerKind::Need, amount_paise: 600_000, goal_id: None, commitment_id: None }] }];
    let p = plan(&i);
    let q = p.questions.iter().find(|q| q.txn_id == "t-sbi").unwrap_or_else(|| panic!("the question: {:?}", p.questions));
    assert!(q.draws.iter().all(|d| d.goal_id.as_deref() != Some(TREAT_JAR_REF)), "no jar draw: {:?}", q.draws);
    assert!(q.draws.iter().any(|d| d.goal_id.as_deref() == Some("car")), "the dip falls on the need held there: {q:?}");
    assert_eq!(p.treat_jar.locked_paise, 100_000);
}

/// S4-R26: turning treats off never sweeps the jar's earned (unlocked) money to the needs: a closed
/// period with no line (budget 0) has no three-months cap to go past; the jar stays as it is.
#[test]
fn turning_treats_off_keeps_the_earned_money() {
    let mut i = jar_input();
    i.treat.since = Some(OCT30);
    i.treat.months = vec![month(OCT30), JarMonthIn { budget: 0, ..month(NOV30) }];
    i.treat.fills = vec![fill(OCT30, 100_000)];
    i.treat.decided = weeks(date!(2026 - 10 - 26), &[true; 5]);
    i.treat.setting_paise = 0;
    i.today = date!(2027 - 01 - 20);
    let o = out(&i);
    assert!(o.sweeps_due.is_empty(), "nothing swept: {:?}", o.sweeps_due);
    assert_eq!((o.balance_paise, o.unlocked_paise), (100_000, 100_000));
}

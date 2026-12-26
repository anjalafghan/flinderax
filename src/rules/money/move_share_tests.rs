//! One row per move (S3-R37): each move fills in plan order, a later move never re-shares an earlier
//! one, a bought goal keeps its rows (S2-R28, F-I3), and the rows never add up to more than moved
//! (F-I4).

use proptest::prelude::*;
use time::macros::date;

use super::*;
use crate::rules::money::budget::Budget;
use crate::rules::money::input::{AllocationState, AnswerIn, GoalIn};
use crate::rules::money::input_dated::WithdrawalAt;
use crate::rules::money::questions::{AnswerKind, AnswerPart};
use crate::rules::money::test_fixtures::{fixture, gold, need};

/// A budget with these bills and goals (id, this month, kept), in this order.
fn budget_of(bills: i64, goals: &[(&str, i64, bool)]) -> Budget {
    let mut i = fixture();
    i.goals = vec![need("template", 100_000, 0, None, 1)];
    let mut b = plan(&i).budget;
    let template = b.goals[0].clone();
    b.reserve_needs_paise = bills;
    b.wants_set_aside_paise = 0;
    b.goals = goals.iter().map(|(id, this, keep)| GoalPlan { id: (*id).into(), this_month_paise: *this, keep: *keep, ..template.clone() }).collect();
    b
}

use crate::rules::money::goals::GoalPlan;

fn goal(id: &str) -> FillTarget {
    FillTarget::Goal(id.into())
}

fn mv(n: usize, at: &str, amount: i64) -> MoveIn {
    let day = crate::rules::dates::parse_ymd_prefix(at).unwrap_or(time::Date::MIN);
    MoveIn { move_ref: format!("tap:m{n}"), at: at.into(), day, amount }
}

/// The input's moves, its allocation moved their sum.
fn with_moves(mut i: PlanInput, moves: Vec<MoveIn>) -> PlanInput {
    i.allocation = AllocationState { moved: moves.iter().map(|m| m.amount).sum(), skipped: 0, moves };
    i
}

fn rows_of<'a>(s: &'a [MoveShare], move_ref: &str) -> Vec<(&'a FillTarget, i64)> {
    s.iter().filter(|r| r.move_ref == move_ref).map(|r| (&r.target, r.paise)).collect()
}

#[test]
fn each_move_fills_in_plan_order() {
    let b = budget_of(200_000, &[("emergency", 1_000_000, false), ("backup", 500_000, false)]);
    assert_eq!(fill(&b, 1_200_000, 0, &[]), vec![(goal("emergency"), 1_000_000), (goal("backup"), 0)]);
    // A second move of ₹6,000: Backup's ₹5,000, and ₹1,000 of savings no goal takes.
    let both = fill(&b, 1_800_000, 0, &[]);
    assert_eq!(both, vec![(goal("emergency"), 1_000_000), (goal("backup"), 500_000)]);
    // Kept goals take no move money, and the move's order is the plan's.
    let kept = budget_of(200_000, &[("kept", 300_000, true), ("emergency", 1_000_000, false)]);
    assert_eq!(fill(&kept, 1_200_000, 0, &[]), vec![(goal("emergency"), 1_000_000)]);
    assert_eq!(keep_shares(&kept), vec![("kept".to_string(), 300_000)]);
}

#[test]
fn each_move_has_its_own_rows() {
    // gold(): Emergency then Backup; a move in two parts gives each part only what it added.
    let i = gold();
    let b = plan(&i).budget;
    let total: i64 = b.allocation_paise;
    let i = with_moves(i, vec![mv(1, "2026-12-01T03:00:00Z", total / 2), mv(2, "2026-12-02T03:00:00Z", total - total / 2)]);
    let s = shares(&i, 0, &[]);
    let whole = fill(&b, total, 0, &[]);
    for (t, paise) in &whole {
        let sum: i64 = s.iter().filter(|r| &r.target == t).map(|r| r.paise).sum();
        assert_eq!(sum, *paise, "{t:?}: the parts add up to the whole move's fill");
    }
    assert_eq!(rows_of(&s, "tap:m1").iter().map(|r| r.1).sum::<i64>(), fill(&b, total / 2, 0, &[]).iter().map(|r| r.1).sum::<i64>());
}

/// gold() with Emergency ₹15,000 short of ₹35,000 by June: a draw on it raises its share.
fn dated_gold() -> PlanInput {
    let mut i = gold();
    i.goals[0].by = Some(date!(2027 - 06 - 01));
    i.goals[0].target = 3_500_000;
    i
}

/// dated_gold() with the 9 Dec withdrawal answered "invested", at 05:00 that day.
fn answered_between(first: i64, second: i64) -> PlanInput {
    let mut i = dated_gold();
    i.answers = vec![AnswerIn { txn_id: "t-gold".into(), parts: vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: 3_187_000, goal_id: None, commitment_id: None }] }];
    i.dated.instants = vec![WithdrawalAt { txn_id: "t-gold".into(), at: "2026-12-09T05:00:00Z".into() }];
    with_moves(i, vec![mv(1, "2026-12-01T03:00:00Z", first), mv(2, "2026-12-10T03:00:00Z", second)])
}

#[test]
fn a_second_move_never_reshares_the_first() {
    let alloc = plan(&dated_gold()).budget.allocation_paise;
    let first = alloc * 9 / 10;
    let at_1 = "2026-12-01T03:00:00Z";
    let mut seen = Vec::new();
    for pct in [5, 10, 50] {
        let i = answered_between(first, alloc * pct / 100);
        let then = plan(&i.as_moved(at_1)).budget;
        let want: Vec<(FillTarget, i64)> = fill(&then, first, 0, &[]).into_iter().filter(|r| r.1 != 0).collect();
        let got: Vec<(FillTarget, i64)> = rows_of(&shares(&i, 0, &[]), "tap:m1").into_iter().map(|(t, p)| (t.clone(), p)).collect();
        assert_eq!(got, want, "{pct}%: move 1's rows are those of the plan at move 1");
        let today: Vec<(FillTarget, i64)> = fill(&plan(&i).budget, first, 0, &[]).into_iter().filter(|r| r.1 != 0).collect();
        assert_ne!(today, want, "the answer re-paces the goals: today's plan would share move 1 differently");
        seen.push(got);
    }
    assert!(seen.iter().all(|s| *s == seen[0]), "whatever the second move's size: {seen:?}");
    // Move 1 is the record once the answer is dated after it; move 2 is not.
    let i = answered_between(first, alloc / 10);
    assert_eq!(frozen_moves(&i), vec!["tap:m1"]);
}

/// S2-R28 / F-I3: a goal bought this period keeps what it held of the move; its rows are not the
/// move's to share, and the goals after it take only what is left after it.
#[test]
fn bought_goal_keeps_its_rows() {
    let b = budget_of(0, &[("emergency", 1_000_000, false), ("shoes", 400_000, false), ("backup", 500_000, false)]);
    let frozen = vec![("shoes".to_string(), 400_000)];
    assert_eq!(fill(&b, 1_200_000, 0, &frozen), vec![(goal("emergency"), 800_000), (goal("backup"), 0)], "the bought goal's money comes off first");
    let mut i = gold();
    i.goals.push(GoalIn { bought: true, ..need("shoes", 4_000, 4_000, None, 3) });
    let alloc = plan(&i).budget.allocation_paise;
    let i = with_moves(i, vec![mv(1, "2026-12-01T03:00:00Z", alloc)]);
    let s = shares(&i, 0, &[("shoes".to_string(), 400_000)]);
    assert!(s.iter().all(|r| r.target != goal("shoes")), "no row of the bought goal is the move's: {s:?}");
}

fn goals_strategy() -> impl Strategy<Value = Vec<(i64, i64, bool)>> {
    prop::collection::vec((1i64..200_000, 0i64..150_000, prop::bool::weighted(0.2)), 1..5)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    /// F-I4: every row ≥ 0, a move's rows never more than it moved, all rows never more than moved
    /// less the bills and what archived goals kept; with no answer between moves they add up to
    /// exactly what the unkept goals take of it.
    #[test]
    fn prop_rows_add_up_to_what_moved_less_bills(
        goals in goals_strategy(),
        amounts in prop::collection::vec(0i64..3_000_000, 1..4),
        to_archived in 0i64..300_000,
        answer_after in proptest::option::of(0usize..3),
    ) {
        let mut i = gold();
        for (n, (target, saved, keep)) in goals.iter().enumerate() {
            i.goals.push(GoalIn { keep: *keep, by: Some(date!(2027 - 06 - 01)), ..need(&format!("g{n}"), *target, (*saved).min(*target), None, 3 + n as i64) });
        }
        let moves: Vec<MoveIn> = amounts.iter().enumerate().map(|(n, a)| mv(n, &format!("2026-12-0{}T03:00:00Z", n + 1), *a)).collect();
        let mut i = with_moves(i, moves);
        if let Some(k) = answer_after {
            // The withdrawal answered after move k (dated between it and the next).
            i.answers = vec![AnswerIn { txn_id: "t-gold".into(), parts: vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: 3_187_000, goal_id: None, commitment_id: None }] }];
            i.dated.instants = vec![WithdrawalAt { txn_id: "t-gold".into(), at: format!("2026-12-0{}T05:00:00Z", k.min(amounts.len() - 1) + 1) }];
        }
        let b = plan(&i).budget;
        let s = shares(&i, to_archived, &[]);
        let bills = b.reserve_needs_paise + b.wants_set_aside_paise;
        for m in &i.allocation.moves {
            let rows: Vec<i64> = s.iter().filter(|r| r.move_ref == m.move_ref).map(|r| r.paise).collect();
            prop_assert!(rows.iter().all(|r| *r > 0), "{rows:?}");
            prop_assert!(rows.iter().sum::<i64>() <= m.amount);
        }
        let total: i64 = s.iter().map(|r| r.paise).sum();
        let moved: i64 = amounts.iter().sum();
        prop_assert!(total <= (moved - bills - to_archived).max(0), "{total} > {moved} - {bills} - {to_archived}");
        let answered_between = i.answers.iter().any(|_| i.allocation.moves.iter().any(|m| i.dated.instants.iter().any(|w| w.at > m.at)));
        if !answered_between {
            let unkept: i64 = b.goals.iter().filter(|g| !g.keep).map(|g| g.this_month_paise).sum();
            prop_assert_eq!(total, unkept.min((moved - bills - to_archived).max(0)));
        }
    }
}

/// Bug 1 (19 Dec, S7-T26): saved money in raises this month's goal shares, but only from its own
/// day. A move made before it landed is shared under the plan without it, so a move that went
/// beyond the goals then (the rest was plain savings) never takes goal money it did not move, and
/// an answered withdrawal between them keeps the draws it had.
#[test]
fn money_in_never_reshares_a_move_made_before_it() {
    let mut i = dated_gold();
    i.goals[1].target = 5_000_000;
    let alloc = plan(&i).budget.allocation_paise;
    let at_1 = "2026-12-01T03:00:00Z";
    let base = with_moves(i, vec![mv(1, at_1, alloc + 2_000_000)]);
    let mut saved = base.clone();
    saved.bank_rows.push(crate::rules::money::input::BankRow {
        txn_id: "in".into(),
        on: date!(2026 - 12 - 10),
        amount: 3_179_721,
        debit: false,
        account_id: crate::rules::money::test_fixtures::HDFC.into(),
        role: crate::rules::money::input::Role::Spending,
        spends: true,
        category: crate::rules::money::money_in::SAVE.into(),
        personal_extra: false, pass_through: false,
        moved: false,
    });
    assert!(plan(&saved).budget.allocation_paise > alloc, "the saved money joins this month's savings");
    let rows = |i: &PlanInput| rows_of(&shares(i, 0, &[]), "tap:m1").into_iter().map(|(t, p)| (t.clone(), p)).collect::<Vec<_>>();
    assert_eq!(rows(&saved), rows(&base), "move 1 was made before the money came in");
    // A move on or after the money's day takes it to the goals, all of it: what move 1 put beyond
    // the goals then stays savings.
    let mut later = saved.clone();
    later.allocation.moves.push(mv(2, "2026-12-10T06:00:00Z", 3_179_721));
    later.allocation.moved += 3_179_721;
    let s = shares(&later, 0, &[]);
    assert_eq!(rows_of(&s, "tap:m2").iter().map(|r| r.1).sum::<i64>(), 3_179_721, "{s:?}");
}

/// The jar's fills of this pay period as settling writes them from the moves' shares.
fn resettled(i: &PlanInput) -> (PlanInput, Vec<MoveShare>) {
    use crate::rules::money::treat_jar::JarEntryIn;
    let start = plan(i).period.start;
    let s = shares(i, 0, &[]);
    let mut next = i.clone();
    next.treat.fills.retain(|f| f.period_key != start);
    for r in s.iter().filter(|r| r.target == FillTarget::TreatJar) {
        let m = i.allocation.moves.iter().find(|m| m.move_ref == r.move_ref).unwrap();
        next.treat.fills.push(JarEntryIn { period_key: start, move_ref: r.move_ref.clone(), amount: r.paise, on: m.day, at: m.at.clone(), goal_id: None });
    }
    (next, s)
}

fn assigned(s: &[MoveShare], t: &FillTarget) -> i64 {
    s.iter().filter(|r| r.target == *t).map(|r| r.paise).sum()
}

/// A full safety net and ₹76,000 of savings: ₹20,000 moved fills the jar (₹1,000), then `later`.
fn part_moved(moves: Vec<MoveIn>) -> PlanInput {
    use crate::rules::money::treat_jar::{JarMonthIn, TreatIn};
    let mut i = gold();
    i.questions.clear();
    i.incomes[0].amount = 14_700_000;
    i.goals = vec![GoalIn { safety_net: true, ..need("emergency", 100_000, 100_000, None, 1) }, need("later", 500_000, 0, None, 2)];
    let start = date!(2026 - 11 - 30);
    i.treat = TreatIn { since: Some(start), setting_paise: 100_000, months: vec![JarMonthIn { period_key: start, budget: 100_000, on: start, at: "2026-12-01T03:00:00Z".into() }], ..Default::default() };
    with_moves(i, moves)
}

/// A treat enjoyed for `paise` from the jar.
fn spend(i: &mut PlanInput, paise: i64) {
    use crate::rules::money::input::{TakeBackIn, TakeBackReason};
    i.take_backs.push(TakeBackIn { id: "tb".into(), goal_id: None, reason: TakeBackReason::Treat, amount: paise, on: i.today, to_spending: true, moved_on: None });
}

/// Money a treat has spent is the jar's: a goal raised after a part move never gets it too.
#[test]
fn a_spent_treat_is_never_also_a_goals_after_a_part_move() {
    let i = part_moved(vec![mv(1, "2026-12-01T03:00:00Z", 2_000_000)]);
    let (mut i, s) = resettled(&i);
    assert_eq!(plan(&i).budget.rest_savings_paise, 7_600_000);
    assert_eq!((assigned(&s, &FillTarget::TreatJar), assigned(&s, &goal("later"))), (100_000, 1_900_000));
    spend(&mut i, 25_000);
    // Emergency now needs ₹75,750 this month: all the savings but the ₹250 spent.
    i.goals[0].target += 7_575_000;
    i.goals[0].by = Some(date!(2026 - 12 - 31));
    for pass in 0..3 {
        let (next, s) = resettled(&i);
        let p = plan(&next);
        assert_eq!(p.budget.goals[0].this_month_paise, 7_575_000);
        assert_eq!((assigned(&s, &FillTarget::TreatJar), assigned(&s, &goal("emergency"))), (25_000, 1_975_000), "pass {pass}: {s:?}");
        assert_eq!((p.treat_jar.shortfall, p.treat_jar.balance_paise), (0, 0), "pass {pass}");
        i = next;
    }
    // The rest of the month's move goes to Emergency, not to the jar a second time.
    i.allocation.moves.push(mv(2, "2026-12-05T03:00:00Z", 5_600_000));
    i.allocation.moved += 5_600_000;
    let (_, s) = resettled(&i);
    assert_eq!((assigned(&s, &FillTarget::TreatJar), assigned(&s, &goal("emergency"))), (25_000, 7_575_000), "{s:?}");
}

/// The jar's rest keeps its place: after the goals ahead of it, one row a move.
#[test]
fn the_unspent_part_of_the_line_fills_in_its_place() {
    let mut b = budget_of(0, &[("emergency", 1_000_000, false), ("later", 500_000, false)]);
    (b.treat_paise, b.treat_committed_paise, b.treat_fill_at) = (100_000, 25_000, 1);
    let jar = FillTarget::TreatJar;
    assert_eq!(fill(&b, 500_000, 0, &[]), vec![(jar.clone(), 25_000), (goal("emergency"), 475_000), (jar.clone(), 0), (goal("later"), 0)]);
    assert_eq!(fill(&b, 1_100_000, 0, &[]), vec![(jar.clone(), 25_000), (goal("emergency"), 1_000_000), (jar.clone(), 75_000), (goal("later"), 0)]);
    assert_eq!(fill(&b, 10_000, 0, &[])[0], (jar, 10_000), "a move that shrank gives no more than it moved");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Whatever is moved, spent from the jar and raised after: each rupee moved goes to one place,
    /// the jar keeps what was spent from it, and settling again changes nothing.
    #[test]
    fn prop_a_moved_rupee_is_assigned_once(
        amounts in prop::collection::vec(1i64..4_000_000, 1..4),
        spent_pct in 0i64..=100,
        raise in 0i64..9_000_000,
        dated in any::<bool>(),
        later_first in any::<bool>(),
        extra in 0i64..4_000_000,
    ) {
        let moves: Vec<MoveIn> = amounts.iter().enumerate().map(|(n, a)| mv(n, &format!("2026-12-0{}T03:00:00Z", n + 1), *a)).collect();
        let (mut i, _) = resettled(&part_moved(moves));
        let jar: i64 = i.treat.fills.iter().map(|f| f.amount).sum();
        let spent = jar * spent_pct / 100;
        if spent > 0 {
            spend(&mut i, spent);
        }
        i.goals[0].target += raise;
        i.goals[0].by = dated.then_some(date!(2026 - 12 - 31));
        if later_first {
            i.goals.swap(0, 1);
        }
        if extra > 0 {
            i.allocation.moves.push(mv(9, "2026-12-08T03:00:00Z", extra));
            i.allocation.moved += extra;
        }
        let (once, s) = resettled(&i);
        let p = plan(&once);
        let b = &p.budget;
        for m in &i.allocation.moves {
            let rows: Vec<&MoveShare> = s.iter().filter(|r| r.move_ref == m.move_ref).collect();
            prop_assert!(rows.iter().map(|r| r.paise).sum::<i64>() <= m.amount);
            for r in &rows {
                prop_assert_eq!(rows.iter().filter(|x| x.target == r.target).count(), 1, "one row a target a move: {:?}", &rows);
            }
        }
        let moved: i64 = i.allocation.moves.iter().map(|m| m.amount).sum();
        let bills = b.card_emis_paise + b.reserve_needs_paise + b.wants_set_aside_paise;
        let wanted = b.treat_paise + b.goals.iter().map(|g| g.this_month_paise).sum::<i64>();
        prop_assert_eq!(s.iter().map(|r| r.paise).sum::<i64>(), wanted.min((moved - bills).max(0)), "all of it assigned, once: {:?}", &s);
        prop_assert!(assigned(&s, &FillTarget::TreatJar) >= spent, "the jar holds what it spent");
        prop_assert_eq!(p.treat_jar.shortfall, 0);
        let (_, again) = resettled(&once);
        prop_assert_eq!(again, s, "settled");
    }
}

/// A treat's money was spent whatever became of the move that brought it: undone and recorded
/// again, or with savings too small for a while, the jar comes back to what it gave out.
#[test]
fn a_spent_treat_gets_its_money_back_first() {
    let (mut i, _) = resettled(&part_moved(vec![mv(1, "2026-12-01T03:00:00Z", 2_000_000)]));
    spend(&mut i, 25_000);
    i.goals[0].target += 7_575_000;
    i.goals[0].by = Some(date!(2026 - 12 - 31));
    let split = |i: &PlanInput| {
        let (next, _) = resettled(i);
        let (next, s) = resettled(&next);
        let jar = plan(&next).treat_jar;
        (next, assigned(&s, &FillTarget::TreatJar), assigned(&s, &goal("emergency")), jar.shortfall, jar.balance_paise)
    };
    // Undone: nothing moved, so nothing is in the jar, and the ₹250 is a shortfall.
    let moves = std::mem::take(&mut i.allocation.moves);
    let (mut undone, jar, emergency, short, balance) = split(&with_moves(i.clone(), Vec::new()));
    assert_eq!((jar, emergency, short, balance), (0, 0, 25_000, 0));
    // The same money recorded again.
    undone = with_moves(undone, moves.clone());
    let (again, jar, emergency, short, balance) = split(&undone);
    assert_eq!((jar, emergency, short, balance), (25_000, 1_975_000, 0, 0));
    // Less moved than was spent: never more in the jar than moved.
    let (_, jar, emergency, short, _) = split(&with_moves(again.clone(), vec![mv(1, "2026-12-01T03:00:00Z", 10_000)]));
    assert_eq!((jar, emergency, short), (10_000, 0, 15_000));
    // Savings below what was spent, then back.
    let mut low = again;
    let allowance = low.settings.spending;
    low.settings.spending = Some(allowance.unwrap() + 7_590_000);
    let (mut low, jar, _, short, _) = split(&low);
    assert_eq!((plan(&low).budget.rest_savings_paise, jar, short), (10_000, 10_000, 15_000));
    low.settings.spending = allowance;
    let (_, jar, emergency, short, _) = split(&low);
    assert_eq!((jar, emergency, short), (25_000, 1_975_000, 0));
}

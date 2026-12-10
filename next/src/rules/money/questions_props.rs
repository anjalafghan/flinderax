//! Property tests for the reserve's answers: no paise move, and the order of answers never matters.

use proptest::prelude::*;
use time::macros::date;

use super::*;

prop_compose! {
    fn a_part()(kind in 0usize..5, pick in 0usize..3, weight in 1i64..100) -> (AnswerKind, usize, i64) {
        (AnswerKind::ALL[kind], pick, weight)
    }
}

/// Splits `total` into parts by weight (each at least 1 paisa), naming goals and the bill.
fn parts_of(total: i64, raw: &[(AnswerKind, usize, i64)]) -> Vec<AnswerPart> {
    let n = raw.len().min(usize::try_from(total).unwrap_or(1)).max(1);
    let raw = &raw[..n];
    let weights: i64 = raw.iter().map(|r| r.2).sum();
    let mut left = total;
    raw.iter()
        .enumerate()
        .map(|(i, &(kind, pick, w))| {
            let amount = if i + 1 == n { left } else { (total * w / weights).clamp(1, left - (n - i - 1) as i64) };
            left -= amount;
            let (goal_id, commitment_id) = match kind {
                AnswerKind::Want => (Some("shoes".to_string()), None),
                AnswerKind::Need if pick == 0 => (None, Some("insurance".to_string())),
                AnswerKind::Need => (Some(["emergency", "backup", "emergency"][pick].to_string()), None),
                _ => (None, None),
            };
            AnswerPart { kind, amount_paise: amount, goal_id, commitment_id }
        })
        .collect()
}

fn total(a: &AccountEarmarks) -> i64 {
    a.earmarks.iter().map(|m| m.paise).sum()
}

prop_compose! {
    /// The gold reserve with random goal money, set-aside, balance and three withdrawals.
    fn reserve()(
        balance in 0i64..10_000_000,
        saved in prop::array::uniform3(0i64..3_000_000),
        set_aside in 0i64..2_000_000,
        amounts in prop::array::uniform3(1i64..4_000_000),
    ) -> PlanInput {
        let mut i = with_shoes();
        i.accounts[1].balance = balance;
        for (g, s) in i.goals.iter_mut().zip(saved) {
            g.saved = s;
            g.saved_before = s;
        }
        i.bill_set_asides[0].amount = set_aside;
        i.questions[0].amount = amounts[0];
        i.questions[1].amount = amounts[1];
        let third = QuestionIn { txn_id: "t-third".into(), on: date!(2026 - 12 - 08), amount: amounts[2], ..i.questions[0].clone() };
        i.questions.push(third);
        i
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Answering moves no paise: every balance stays, each account's earmarks and free sum to it,
    /// the reserve's earmarks fall by exactly the draws plan() derived and its free rises by the
    /// same, no goal is left below zero, and money is left a gap only when no need goal has any.
    /// Several answers at once, and goal money taken back after answering (the reroute path).
    #[test]
    fn prop_draws_move_no_paise(
        i in reserve(),
        which in prop::array::uniform3(any::<bool>()),
        raw in prop::array::uniform3(prop::collection::vec(a_part(), 1..4)),
        taken_back in 0i64..3_000_000,
    ) {
        let unanswered = plan(&i);
        let mut answered = i.clone();
        for (k, q) in i.questions.iter().enumerate().filter(|(k, _)| which[*k]) {
            answered.answers.push(AnswerIn { txn_id: q.txn_id.clone(), parts: parts_of(q.amount, &raw[k]) });
        }
        let after = plan(&answered);
        for (a, b) in unanswered.accounts.iter().zip(&after.accounts) {
            prop_assert_eq!(a.balance_paise, b.balance_paise);
            prop_assert_eq!(total(b) + b.free.paise, b.balance_paise);
        }
        let drawn: i64 = after.questions.iter().flat_map(|q| &q.draws).map(|d| d.amount_paise).sum();
        let (k0, k1) = (account(&unanswered, KOTAK), account(&after, KOTAK));
        prop_assert_eq!(total(k0) - total(k1), drawn, "{:?} -> {:?}", k0.earmarks, k1.earmarks);
        prop_assert_eq!(k1.free.paise - k0.free.paise, drawn);
        prop_assert!(after.budget.goals.iter().all(|g| g.saved_paise >= 0));
        for q in after.questions.iter().filter(|q| q.answered_paise > 0) {
            let left = q.amount_paise - q.free_before_paise.max(0) - q.draws.iter().map(|d| d.amount_paise).sum::<i64>();
            if left > 0 {
                for g in after.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs) {
                    prop_assert_eq!(g.saved_paise, 0, "{} still holds money", g.id);
                }
            }
        }

        // Goal money taken back after the answers: draws it can no longer cover dip the next need.
        let mut back = answered.clone();
        back.goals[0].saved -= taken_back.min(back.goals[0].saved);
        let p = plan(&back);
        for a in &p.accounts {
            prop_assert_eq!(total(a) + a.free.paise, a.balance_paise);
        }
        prop_assert!(p.budget.goals.iter().all(|g| g.saved_paise >= 0));
    }

    /// S2-R13: the plan depends only on which answers are stored, never on the order they were
    /// given, cleared or given again.
    #[test]
    fn prop_answer_order_never_matters(
        i in reserve(),
        raw in prop::array::uniform3(prop::collection::vec(a_part(), 1..4)),
        ops in prop::collection::vec((0usize..3, any::<bool>()), 0..8),
        order in Just(vec![0usize, 1, 2]).prop_shuffle(),
    ) {
        let txn = |k: usize| i.questions[k].txn_id.clone();
        let parts = |k: usize| parts_of(i.questions[k].amount, &raw[k]);
        // A history of answering and clearing...
        let mut live = i.clone();
        for &(k, keep) in &ops {
            live.answers.retain(|a| a.txn_id != txn(k));
            if keep {
                live.answers.push(AnswerIn { txn_id: txn(k), parts: parts(k) });
            }
        }
        // ...against the same final answers given at once, in another order.
        let mut fresh = i.clone();
        for &k in &order {
            if live.answers.iter().any(|a| a.txn_id == txn(k)) {
                fresh.answers.push(AnswerIn { txn_id: txn(k), parts: parts(k) });
            }
        }
        prop_assert_eq!(outcome(&plan(&live)), outcome(&plan(&fresh)));
    }
}

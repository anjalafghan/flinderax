//! Property tests for the reserve's answers: no paise move, the order of answers never matters,
//! and answers about money from before never count more than went before their window.

use proptest::prelude::*;
use time::macros::date;

use super::*;

prop_compose! {
    fn a_part()(kind in 0usize..AnswerKind::ALL.len(), pick in 0usize..3, weight in 1i64..100) -> (AnswerKind, usize, i64) {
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
        // A part answered "Just spending" never dips (S5-R1): only answers without one are checked.
        let mine = |txn: &str| answered.answers.iter().any(|a| a.txn_id == txn && a.parts.iter().any(|p| p.kind == AnswerKind::Myself));
        for q in after.questions.iter().filter(|q| q.answered_paise > 0 && !mine(&q.txn_id)) {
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

    /// S5-R1: "Just spending" parts never dip a goal: an answer's draws never come to more than its
    /// other parts, the reserve's earmarks still sum to its balance, and answering only "Just
    /// spending" leaves every goal's money where it was.
    #[test]
    fn prop_myself_never_dips_a_goal(
        i in reserve(),
        which in prop::array::uniform3(any::<bool>()),
        raw in prop::array::uniform3(prop::collection::vec(a_part(), 1..4)),
    ) {
        let unanswered = plan(&i);
        let mut mixed = i.clone();
        let mut only = i.clone();
        for (k, q) in i.questions.iter().enumerate().filter(|(k, _)| which[*k]) {
            mixed.answers.push(AnswerIn { txn_id: q.txn_id.clone(), parts: parts_of(q.amount, &raw[k]) });
            only.answers.push(AnswerIn { txn_id: q.txn_id.clone(), parts: vec![part(AnswerKind::Myself, q.amount)] });
        }
        let p = plan(&mixed);
        for a in &p.accounts {
            prop_assert_eq!(total(a) + a.free.paise, a.balance_paise);
        }
        for a in &mixed.answers {
            let others: i64 = a.parts.iter().filter(|x| x.kind != AnswerKind::Myself).map(|x| x.amount_paise).sum();
            let drawn: i64 = question(&p, &a.txn_id).draws.iter().map(|d| d.amount_paise).sum();
            prop_assert!(drawn <= others, "{} drew {} for {} of other parts", a.txn_id, drawn, others);
        }
        let p = plan(&only);
        for (g0, g1) in unanswered.budget.goals.iter().zip(&p.budget.goals) {
            prop_assert_eq!(g1.drawn_paise, g0.drawn_paise);
            prop_assert_eq!(g1.saved_paise, g0.saved_paise);
        }
        for a in &p.accounts {
            prop_assert_eq!(total(a) + a.free.paise, a.balance_paise);
        }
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

    /// S2-R17: answers about money from before, taken in their windows' order, never count more
    /// than went before each one's window; what they count plus what is still asked is all of it.
    #[test]
    fn prop_before_answers_count_only_money_gone_before_their_window(
        i in reserve(),
        aged in prop::array::uniform3(prop::option::of(0i64..40)),
        answers in prop::collection::vec((0usize..4, 1i64..2_000_000, 0usize..3), 1..4),
    ) {
        let mut i = i;
        // Some withdrawals went before the window (from 1 Oct), unanswered.
        for (q, back) in i.questions.iter_mut().zip(aged) {
            if let Some(d) = back {
                q.on = date!(2026 - 10 - 26) - time::Duration::days(d);
            }
        }
        let windows = [date!(2026 - 09 - 01), date!(2026 - 10 - 10), date!(2026 - 10 - 20), date!(2026 - 10 - 27)];
        for &(w, amount, kind) in &answers {
            let part = match kind {
                0 => AnswerPart { goal_id: Some("backup".into()), ..part(AnswerKind::Need, amount) },
                1 => part(AnswerKind::WantFromSavings, amount),
                _ => part(AnswerKind::Invested, amount),
            };
            i.before_answers.push(BeforeAnswerIn { account_id: KOTAK.into(), window_start: windows[w], parts: vec![part], undated_seen: i64::MAX });
        }
        let p = plan(&i);
        let q = question(&p, &replay::before_id(KOTAK));
        let mut sorted: Vec<&BeforeAnswerIn> = i.before_answers.iter().collect();
        sorted.sort_by_key(|b| b.window_start);
        let mut so_far = 0;
        for (b, out) in sorted.iter().zip(&q.before_answers) {
            prop_assert_eq!(b.window_start, out.window_start);
            so_far += out.applied_paise;
            prop_assert!(out.applied_paise <= b.parts[0].amount_paise);
            prop_assert!(so_far <= replay::shortfall_before(&i, KOTAK, b.window_start), "{} by {}", so_far, b.window_start);
        }
        prop_assert_eq!(q.answered_paise, so_far);
        prop_assert_eq!(q.amount_paise, replay::shortfall_before(&i, KOTAK, replay::window_start(i.today)));
        prop_assert!(p.budget.goals.iter().all(|g| g.saved_paise >= 0));
    }
}

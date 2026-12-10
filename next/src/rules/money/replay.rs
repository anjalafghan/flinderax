//! The reserve's answers, replayed by `plan()` (S2-R13). An answer stores only its parts; its draws
//! are worked out on every plan, replaying the stored answers oldest withdrawal first (the
//! transaction id breaks a tie), so the result never depends on the order the answers were given,
//! cleared or given again.
//!
//! For each answer, in that order:
//! 1. the bill due dates it paid are marked paid (S2-R14), so what was free before it is worked out
//!    without holding them;
//! 2. [`allocate`] gives its draws, from the plan with the earlier answers in;
//! 3. they go into the input: goal draws, set-asides net of draws, the question answered.
//!
//! Then draws a goal can no longer cover continue the dip ([`reroute_untaken`], S2-R5/R8), and each
//! reserve's gap that no question in the window explains is asked once as money that went before
//! the window (S2-R12). Its answers record amounts and dip like any other (nothing was free before
//! it), after the transactions' answers.

use std::collections::HashMap;

use time::{Date, Duration};

use super::calendar::{add_months, clamped, commitment_dates};
use super::earmarks::{goal_account, QuestionOut};
use super::goals::GoalPlan;
use super::input::{Accounts, AnswerIn, AnsweredBill, BillSetAside, GoalBucket, GoalDraw, PlanInput};
use super::questions::{allocate, check, held_set_asides, refill_of, AnswerKind, AnswerPart, AnswerRefusal, DrawOut, QUESTION_DAYS};
use super::{plan_once, Plan};

const BEFORE: &str = "before:";

/// The id of a reserve's "money that went before" question.
pub fn before_id(account_id: &str) -> String {
    format!("{BEFORE}{account_id}")
}

/// The reserve a "money that went before" question is about.
pub fn before_account(id: &str) -> Option<&str> {
    id.strip_prefix(BEFORE)
}

/// The first day a withdrawal is still asked about on its own.
pub fn window_start(today: Date) -> Date {
    today - Duration::days(QUESTION_DAYS - 1)
}

/// The "money that went before" question for `account_id`: `amount` of it, nothing free before it.
fn before_question(account_id: &str, amount: i64, today: Date) -> QuestionOut {
    QuestionOut {
        txn_id: before_id(account_id),
        account_id: account_id.into(),
        on: window_start(today) - Duration::days(1),
        merchant: None,
        amount_paise: amount,
        answered_paise: 0,
        free_before_paise: 0,
        took_goal_money_paise: amount,
        draws: Vec::new(),
    }
}

/// Whether `parts` can answer `q`: [`check`], plus a bill that is one of yours, a want envelope kept
/// in the account the money left, and one part for money that went before.
pub fn validate(input: &PlanInput, plan: &Plan, q: &QuestionOut, parts: &[AnswerPart]) -> Result<(), AnswerRefusal> {
    if before_account(&q.txn_id).is_some() && parts.len() > 1 {
        return Err(AnswerRefusal::NoSplit);
    }
    check(q, parts, &plan.budget.goals)?;
    let accts = Accounts::of(&input.accounts);
    for p in parts {
        match p.kind {
            AnswerKind::Need => {
                if let Some(c) = &p.commitment_id
                    && !input.commitments.iter().any(|x| &x.id == c && x.active)
                {
                    return Err(AnswerRefusal::NotANeed);
                }
            }
            AnswerKind::Want => {
                if let Some(g) = p.goal_id.as_deref().and_then(|id| plan.budget.goals.iter().find(|g| g.id == id))
                    && goal_account(g, &input.accounts, &accts) != Some(q.account_id.as_str())
                {
                    return Err(AnswerRefusal::NotInThisAccount);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The due date a `need` naming bill `cid` paid: the soonest set-aside held for it, else its first
/// due date on or after the withdrawal within one cycle. `None` for a spread payment (its debits
/// pay it down instead).
fn due_paid(input: &PlanInput, held: &[BillSetAside], cid: &str, on: Date) -> Option<Date> {
    let c = input.commitments.iter().find(|c| c.id == cid)?;
    if c.spread {
        return None;
    }
    if let Some(s) = held.iter().filter(|s| s.commitment_id == cid).min_by_key(|s| s.due) {
        return Some(s.due);
    }
    let (y, m) = add_months(on.year(), on.month(), i32::try_from(c.freq.period_months()).unwrap_or(12));
    commitment_dates(c, on, clamped(y, m, on.day())).into_iter().next()
}

/// Puts an answer's draws into the input: goal draws dated the withdrawal's day, set-asides net of
/// their draws, and the question answered.
fn apply(input: &mut PlanInput, q: &QuestionOut, parts: &[AnswerPart], draws: &[DrawOut]) {
    let answered = parts.iter().map(|p| p.amount_paise.max(0)).fold(0i64, i64::saturating_add);
    if let Some(x) = input.questions.iter_mut().find(|x| x.txn_id == q.txn_id) {
        x.answered = x.answered.saturating_add(answered);
    }
    for d in draws {
        match (&d.goal_id, &d.commitment_id, d.due_on) {
            (Some(g), _, _) => {
                if let Some(goal) = input.goals.iter_mut().find(|x| &x.id == g) {
                    goal.draws.push(GoalDraw { amount: d.amount_paise, on: q.on, refill_monthly: d.refill_monthly_paise });
                }
            }
            (None, Some(c), Some(due)) => input.bill_set_asides.push(BillSetAside { commitment_id: c.clone(), due, amount: d.amount_paise.saturating_neg() }),
            _ => {}
        }
    }
}

/// The plan with every stored answer replayed.
pub fn run(input: &PlanInput) -> Plan {
    let mut cur = input.clone();
    cur.answers.clear();
    cur.before_answers.clear();
    let on_of = |a: &AnswerIn| input.questions.iter().find(|q| q.txn_id == a.txn_id).map(|q| q.on);
    let mut answers: Vec<&AnswerIn> = input.answers.iter().filter(|a| on_of(a).is_some()).collect();
    answers.sort_by(|a, b| (on_of(a), &a.txn_id).cmp(&(on_of(b), &b.txn_id)));
    answers.dedup_by(|a, b| a.txn_id == b.txn_id);

    // txn id -> (draws, free before it).
    let mut done: HashMap<String, (Vec<DrawOut>, i64)> = HashMap::new();
    let mut p = plan_once(&cur);
    for a in answers {
        let Some(q) = p.questions.iter().find(|q| q.txn_id == a.txn_id && q.answered_paise == 0) else { continue };
        if validate(&cur, &p, q, &a.parts).is_err() {
            continue;
        }
        let held = held_set_asides(&cur, &p, &q.account_id);
        let mut next = cur.clone();
        for part in a.parts.iter().filter(|x| x.kind == AnswerKind::Need && x.goal_id.is_none()) {
            if let Some(cid) = &part.commitment_id {
                let due = due_paid(&cur, &held, cid, q.on);
                next.answered_bills.push(AnsweredBill { txn_id: a.txn_id.clone(), commitment_id: cid.clone(), on: q.on, amount: part.amount_paise, due });
            }
        }
        let paid_bills;
        let pb: &Plan = if next.answered_bills.len() == cur.answered_bills.len() {
            &p
        } else {
            paid_bills = plan_once(&next);
            &paid_bills
        };
        let Some(q) = pb.questions.iter().find(|q| q.txn_id == a.txn_id) else { continue };
        let Some(reserve) = pb.accounts.iter().find(|x| x.account_id == q.account_id) else { continue };
        let Ok(draws) = allocate(q, &a.parts, reserve, &pb.budget.goals, &held_set_asides(&next, pb, &q.account_id)) else { continue };
        let q = q.clone();
        apply(&mut next, &q, &a.parts, &draws);
        done.insert(a.txn_id.clone(), (draws, q.free_before_paise));
        cur = next;
        p = plan_once(&cur);
    }
    if let Some(next) = reroute_untaken(&cur, &p) {
        cur = next;
        p = plan_once(&cur);
    }

    // Money that went before the window (S2-R12): asked from the gap the transactions leave. An
    // answer counts only up to what is missing now (a gap since closed lowers no goal).
    let (asks, mut room) = before_asks(input, &cur, &p);
    for b in &input.before_answers {
        let Some(left) = room.get_mut(&b.account_id) else { continue };
        let parts = fit(&b.parts, left);
        let amount = parts.iter().map(|x| x.amount_paise).fold(0i64, i64::saturating_add);
        if amount <= 0 {
            continue;
        }
        let q = before_question(&b.account_id, amount, input.today);
        if validate(&cur, &p, &q, &parts).is_err() {
            continue;
        }
        let Some(reserve) = p.accounts.iter().find(|x| x.account_id == b.account_id) else { continue };
        let Ok(draws) = allocate(&q, &parts, reserve, &p.budget.goals, &held_set_asides(&cur, &p, &b.account_id)) else { continue };
        apply(&mut cur, &q, &parts, &draws);
        p = plan_once(&cur);
    }

    for q in &mut p.questions {
        if let Some((draws, before)) = done.remove(&q.txn_id) {
            q.draws = draws;
            q.free_before_paise = before;
        }
    }
    for (account_id, remaining) in asks {
        if remaining > 0 {
            p.questions.push(before_question(&account_id, remaining, input.today));
        }
    }
    p
}

/// `parts` cut to `left` in order (what does not fit is dropped); `left` goes down by what is kept.
fn fit(parts: &[AnswerPart], left: &mut i64) -> Vec<AnswerPart> {
    let mut out = Vec::new();
    for p in parts {
        let amount = p.amount_paise.max(0).min(*left);
        if amount > 0 {
            *left -= amount;
            out.push(AnswerPart { amount_paise: amount, ..p.clone() });
        }
    }
    out
}

/// Each reserve with what of its gap no question in the window explains: (account, still to ask)
/// after its answers about money from before, and account -> all that is missing.
fn before_asks(input: &PlanInput, cur: &PlanInput, p: &Plan) -> (Vec<(String, i64)>, HashMap<String, i64>) {
    let accts = Accounts::of(&cur.accounts);
    let mut room = HashMap::new();
    let asks = p
        .accounts
        .iter()
        .filter(|a| accts.reserve.iter().any(|r| r.id == a.account_id))
        .map(|a| {
            let took = p.questions.iter().filter(|q| q.account_id == a.account_id).map(|q| q.took_goal_money_paise).fold(0i64, i64::saturating_add);
            let unexplained = a.free.paise.saturating_neg().max(0).saturating_sub(took).max(0);
            room.insert(a.account_id.clone(), unexplained);
            let answered = input
                .before_answers
                .iter()
                .filter(|b| b.account_id == a.account_id)
                .flat_map(|b| &b.parts)
                .map(|x| x.amount_paise.max(0))
                .fold(0i64, i64::saturating_add);
            (a.account_id.clone(), unexplained.saturating_sub(answered).max(0))
        })
        .collect();
    (asks, room)
}

/// S2-R5/R8: a draw takes at most what its goal holds. When draws asked a goal for more than it now
/// holds (its money was taken back since) and the account is short, the rest continues the dip
/// order: free first (only a shortfall is dipped), then need goals placed in that account from the
/// lowest priority up, each extra draw dated as the draw it continues. Only answered money is
/// dipped this way; an unanswered shortfall stays a gap (S2-R6). The input with those extra draws,
/// when there are any.
pub fn reroute_untaken(input: &PlanInput, plan: &Plan) -> Option<PlanInput> {
    let accts = Accounts::of(&input.accounts);
    let mut next: Option<PlanInput> = None;
    for a in plan.accounts.iter().filter(|a| a.free.paise < 0) {
        let here = |g: &&GoalPlan| goal_account(g, &input.accounts, &accts) == Some(a.account_id.as_str());
        // The parts of draws their goals could not cover, each with its day, oldest first.
        let mut pieces: Vec<(Date, i64)> = Vec::new();
        for g in plan.budget.goals.iter().filter(here).filter(|g| g.untaken_paise > 0) {
            let Some(gi) = input.goals.iter().find(|x| x.id == g.id) else { continue };
            let mut draws: Vec<&GoalDraw> = gi.draws.iter().filter(|d| d.amount > 0).collect();
            draws.sort_by_key(|d| d.on);
            let mut room = gi.saved.max(0);
            for d in draws {
                let took = d.amount.min(room);
                room -= took;
                if d.amount > took {
                    pieces.push((d.on, d.amount - took));
                }
            }
        }
        pieces.sort();
        let mut short = a.free.paise.saturating_neg();
        let mut held: HashMap<&str, i64> = HashMap::new();
        for (on, amount) in pieces {
            let mut rest = amount.min(short);
            for g in plan.budget.goals.iter().rev().filter(here).filter(|g| g.bucket == GoalBucket::Needs) {
                let h = held.entry(g.id.as_str()).or_insert(g.saved_paise.max(0));
                let take = rest.min(*h);
                if take <= 0 {
                    continue;
                }
                *h -= take;
                rest -= take;
                short -= take;
                let next = next.get_or_insert_with(|| input.clone());
                if let Some(goal) = next.goals.iter_mut().find(|x| x.id == g.id) {
                    goal.draws.push(GoalDraw { amount: take, on, refill_monthly: refill_of(g) });
                }
            }
        }
    }
    next
}

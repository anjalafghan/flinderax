//! The reserve's answers, replayed by `plan()` (S2-R13). An answer stores only its parts; its draws
//! are worked out on every plan, replaying the stored answers oldest withdrawal first (by day,
//! then instant; the transaction id breaks an exact tie), so the result never depends on the order the answers were given,
//! cleared or given again.
//!
//! Within a day they replay by the withdrawal's instant (S2-R50), so two same-day answers never
//! depend on their ids.
//!
//! For each answer, in that order, from the plan with the earlier answers in:
//! 1. each bill it names is paid on one due date: the first one on or after the withdrawal, within a
//!    cycle, that earlier answers have not paid (S2-R14). What the reserve holds for that date (a
//!    set-aside, or a fixed payment before payday) is the part's own earmark;
//! 2. [`allocate_among`] gives its draws (a goal put away since the answer still counts, S2-R31);
//! 3. they go into the input: goal draws, the question answered, what nothing could cover (it stays
//!    a gap labelled with the withdrawal, S2-R17), and the bills paid toward their due dates. A due
//!    date is paid once answers paid all of it; less lowers what it still needs (S2-R16).
//!
//! Then draws a goal can no longer cover continue the dip ([`reroute_untaken`], S2-R5/R8), and each
//! reserve's gap that no withdrawal explains, or that withdrawals now older than the window left,
//! is asked once as money that went before the window (S2-R12). Its answers each explain only money
//! that left before the window they were given in, count only what they apply, and dip like any
//! other (nothing was free before them), after the transactions' answers (S2-R17). An answer about
//! old money that names a bill pays no due date: the money went before the window, and a spread
//! payment is paid down only by the withdrawals it is answered from.

use std::collections::HashMap;

use time::{Date, Duration};

use super::calendar::{add_months, clamped, commitment_dates};
use super::earmarks::{goal_account, QuestionOut};
use super::goals::GoalPlan;
use super::input::{Accounts, AnswerIn, AnsweredBill, BeforeAnswerIn, BillSetAside, GoalBucket, GoalDraw, PlanInput};
use super::questions::{allocate_among, allocated, check, Allocated, held_set_asides, refill_of, AnswerKind, AnswerPart, AnswerRefusal, BeforeAnswerOut, DrawOut, QUESTION_DAYS};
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

/// The "money that went before" question for `account_id`: `open` still to answer, `applied` of
/// its answers counted, nothing free before it.
fn before_question(account_id: &str, open: i64, applied: i64, today: Date, answers: Vec<BeforeAnswerOut>) -> QuestionOut {
    QuestionOut {
        txn_id: before_id(account_id),
        account_id: account_id.into(),
        on: window_start(today) - Duration::days(1),
        merchant: None,
        amount_paise: open.saturating_add(applied),
        answered_paise: applied,
        free_before_paise: 0,
        took_goal_money_paise: open,
        draws: Vec::new(),
        before_answers: answers,
    }
}

/// Whether `parts` can answer `q`: [`check`], plus a bill that is one of yours, a want envelope kept
/// in the account the money left, and one part for money that went before.
pub fn validate(input: &PlanInput, plan: &Plan, q: &QuestionOut, parts: &[AnswerPart]) -> Result<(), AnswerRefusal> {
    validate_among(input, &plan.budget.goals, q, parts)
}

/// The goals an answer already given may name: the live ones, and those put away since (S2-R31),
/// at what they hold after the draws replayed so far. A new answer may name only live ones.
fn given_targets(input: &PlanInput, plan: &Plan) -> Vec<GoalPlan> {
    let mut all = plan.budget.goals.clone();
    all.extend(super::goals::goal_plan(&input.archived_goals, 0, input.today));
    all
}

/// The goals put away that hold money in `account_id`, for an answer already given (S2-R31).
fn archived_in(input: &PlanInput, account_id: &str) -> Vec<GoalPlan> {
    let accts = Accounts::of(&input.accounts);
    super::goals::goal_plan(&input.archived_goals, 0, input.today)
        .into_iter()
        .filter(|g| goal_account(g, &input.accounts, &accts) == Some(account_id))
        .collect()
}

/// The treat jar's locked money a dip in `account_id` may take: all of it in the reserve that holds
/// the jar (the first), nothing in any other account.
fn jar_locked_in(input: &PlanInput, plan: &Plan, account_id: &str) -> i64 {
    let holds = Accounts::of(&input.accounts).reserve.first().is_some_and(|r| r.id == account_id);
    if holds { plan.treat_jar.locked_paise } else { 0 }
}

/// [`validate`] against `goals`.
fn validate_among(input: &PlanInput, goals: &[GoalPlan], q: &QuestionOut, parts: &[AnswerPart]) -> Result<(), AnswerRefusal> {
    if before_account(&q.txn_id).is_some() && parts.len() > 1 {
        return Err(AnswerRefusal::NoSplit);
    }
    // S5-R1: "Just spending" is spending of the withdrawal's pay period, never money from before.
    if before_account(&q.txn_id).is_some() && parts.iter().any(|p| p.kind == AnswerKind::Myself) {
        return Err(AnswerRefusal::MyselfNotBefore);
    }
    check(q, parts, goals)?;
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
                if let Some(g) = p.goal_id.as_deref().and_then(|id| goals.iter().find(|g| g.id == id))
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

/// The due date a `need` naming bill `cid` pays: the first on or after the withdrawal, within one
/// cycle, that earlier answers have not paid. `None` for a spread payment (its debits pay it down
/// instead) or a bill with no such date.
fn due_paid(input: &PlanInput, cid: &str, on: Date) -> Option<Date> {
    let c = input.commitments.iter().find(|c| c.id == cid)?;
    if c.spread {
        return None;
    }
    let (y, m) = add_months(on.year(), on.month(), i32::try_from(c.freq.period_months()).unwrap_or(12));
    commitment_dates(c, on, clamped(y, m, on.day())).into_iter().find(|d| input.still_due(c, *d) > 0)
}

/// The bills `parts` name, each with the due date it pays and how much: (bill, due, amount).
fn bills_paid(input: &PlanInput, parts: &[AnswerPart], on: Date) -> Vec<(String, Option<Date>, i64)> {
    let mut out: Vec<(String, Option<Date>, i64)> = Vec::new();
    for p in parts.iter().filter(|p| p.kind == AnswerKind::Need && p.goal_id.is_none()) {
        let Some(cid) = &p.commitment_id else { continue };
        match out.iter_mut().find(|x| &x.0 == cid) {
            Some(x) => x.2 = x.2.saturating_add(p.amount_paise),
            None => out.push((cid.clone(), due_paid(input, cid, on), p.amount_paise)),
        }
    }
    out
}

/// What the reserve `account_id` holds for each of those due dates: the set-aside for it, or, due
/// before payday, the fixed payment still to go.
fn bill_holds(input: &PlanInput, plan: &Plan, account_id: &str, bills: &[(String, Option<Date>, i64)]) -> Vec<BillSetAside> {
    let held = held_set_asides(input, plan, account_id);
    let mut out = Vec::new();
    for (cid, due, _) in bills {
        let Some(due) = *due else { continue };
        if let Some(s) = held.iter().find(|s| &s.commitment_id == cid && s.due == due) {
            out.push(s.clone());
        } else if let Some(c) = input.commitments.iter().find(|c| &c.id == cid && c.account_id.as_deref() == Some(account_id))
            && due >= input.today
            && due < plan.period.until
        {
            out.push(BillSetAside { commitment_id: cid.clone(), due, amount: input.still_due(c, due) });
        }
    }
    out
}

/// Puts an answer's goal draws into the input, dated the withdrawal's day, and answers its question.
/// `myself_gap` is what of its "Just spending" parts free money did not cover (S5-R1).
fn apply(input: &mut PlanInput, q: &QuestionOut, parts: &[AnswerPart], draws: &[DrawOut], uncovered: i64, myself_gap: i64) {
    let answered = parts.iter().map(|p| p.amount_paise.max(0)).fold(0i64, i64::saturating_add);
    let myself = parts.iter().filter(|p| p.kind == AnswerKind::Myself).map(|p| p.amount_paise.max(0)).fold(0i64, i64::saturating_add);
    if let Some(x) = input.questions.iter_mut().find(|x| x.txn_id == q.txn_id) {
        x.answered = x.answered.saturating_add(answered);
        x.uncovered = uncovered;
        x.myself = x.myself.saturating_add(myself);
        x.myself_gap = myself_gap.min(uncovered).max(0);
    }
    for d in draws {
        // S4-M20: a draw on the jar's locked money comes off the jar.
        if d.goal_id.as_deref() == Some(super::treat_jar::TREAT_JAR_REF) {
            input.treat.draws.push((q.on, d.amount_paise));
            continue;
        }
        let goals = input.goals.iter_mut().chain(input.archived_goals.iter_mut());
        if let Some(goal) = d.goal_id.as_ref().and_then(|g| goals.into_iter().find(|x| &x.id == g)) {
            let at = input.dated.instants.iter().find(|w| w.txn_id == q.txn_id).map(|w| w.at.clone());
            goal.draws.push(GoalDraw { at, amount: d.amount_paise, on: q.on, refill_monthly: d.refill_monthly_paise });
        }
    }
}

/// An answered withdrawal's draws and what was free before it.
type Done = HashMap<String, (Vec<DrawOut>, i64)>;

/// The input and plan with every transaction's answer replayed (and untaken draws rerouted).
fn with_answers(input: &PlanInput) -> (PlanInput, Plan, Done) {
    let mut cur = input.clone();
    // The treat jar's decided weeks, once for every pass (F-M22); its draws come from the answers.
    cur.treat.decided = crate::rules::week::out::decided(input);
    cur.treat.draws.clear();
    cur.answers.clear();
    cur.before_answers.clear();
    let on_of = |a: &AnswerIn| input.questions.iter().find(|q| q.txn_id == a.txn_id).map(|q| q.on);
    // S2-R50: within a day, by the withdrawal's instant; the id only breaks an exact tie.
    let at_of = |a: &AnswerIn| input.dated.instants.iter().find(|w| w.txn_id == a.txn_id).map(|w| w.at.as_str());
    let mut answers: Vec<&AnswerIn> = input.answers.iter().filter(|a| on_of(a).is_some()).collect();
    answers.sort_by(|a, b| (on_of(a), at_of(a), &a.txn_id).cmp(&(on_of(b), at_of(b), &b.txn_id)));
    answers.dedup_by(|a, b| a.txn_id == b.txn_id);

    let mut done = Done::new();
    let mut p = plan_once(&cur);
    for a in answers {
        let Some(q) = p.questions.iter().find(|q| q.txn_id == a.txn_id && q.answered_paise == 0) else { continue };
        if validate_among(&cur, &given_targets(&cur, &p), q, &a.parts).is_err() {
            continue;
        }
        // S2-R45: worked out from the account as it stood just before the withdrawal, when the
        // loader dated it; nothing dated after it changes its draws.
        let then = cur.as_at(&q.txn_id, &q.account_id, q.on);
        let then_plan = then.as_ref().map(plan_once);
        let (at_input, at_plan) = match (&then, &then_plan) {
            (Some(i), Some(tp)) => (i, tp),
            _ => (&cur, &p),
        };
        let Some(reserve) = at_plan.accounts.iter().find(|x| x.account_id == q.account_id) else { continue };
        let mut q = q.clone();
        if then.is_some() {
            q.free_before_paise = reserve.free.paise;
        }
        let bills = bills_paid(&cur, &a.parts, q.on);
        let holds = bill_holds(at_input, at_plan, &q.account_id, &bills);
        let Ok(Allocated { draws, myself_gap }) = allocated(&q, &a.parts, reserve, &at_plan.budget.goals, &archived_in(at_input, &q.account_id), &holds, jar_locked_in(at_input, at_plan, &q.account_id)) else { continue };
        let covered = draws.iter().map(|d| d.amount_paise).fold(q.free_before_paise.max(0), i64::saturating_add);
        apply(&mut cur, &q, &a.parts, &draws, q.amount_paise.saturating_sub(covered).max(0), myself_gap);
        for (cid, due, amount) in bills {
            cur.answered_bills.push(AnsweredBill { txn_id: a.txn_id.clone(), commitment_id: cid, on: q.on, amount, due });
        }
        done.insert(a.txn_id.clone(), (draws, q.free_before_paise));
        p = plan_once(&cur);
    }
    // T2-1: "Just spending" from a pay period that has ended is still the account's gap only for
    // what was not moved back; the rest of a shortfall stays a gap or a question (S2-R6).
    if moved_back(&mut cur, p.period.start) {
        p = plan_once(&cur);
    }
    if let Some(next) = reroute_untaken(&cur, &p) {
        cur = next;
        p = plan_once(&cur);
    }
    (cur, p, done)
}

/// Fix round 2 (T2-1): lowers each "Just spending" answer dated before `period_start` to what of
/// it was not moved back ([`PlanInput::myself_moved_back`]): only that is its gap, and only that
/// is dipped once its period has ended. Whether anything changed.
fn moved_back(input: &mut PlanInput, period_start: Date) -> bool {
    let mut accounts: Vec<String> = input.questions.iter().filter(|q| q.myself_gap > 0 && q.on < period_start).map(|q| q.account_id.clone()).collect();
    accounts.sort();
    accounts.dedup();
    let mut changed = false;
    for account in accounts {
        for (txn, moved) in input.myself_moved_back(&account) {
            let Some(q) = input.questions.iter_mut().find(|q| q.txn_id == txn && q.on < period_start) else { continue };
            let gap = q.myself_gap.min(q.myself.saturating_sub(moved).max(0));
            if gap < q.myself_gap {
                q.uncovered = q.uncovered.saturating_sub(q.myself_gap - gap).max(0);
                q.myself_gap = gap;
                changed = true;
            }
        }
    }
    changed
}

/// A reserve's money that went before the window, by when (S2-R17).
struct Shortfall {
    /// What no withdrawal explains and has been short all through the window so far (its floor,
    /// S3-R2): it went before the window.
    undated: i64,
    /// What no withdrawal explains beyond the lowest it has been since the window began (S2-R50,
    /// S3-R2): the account holds less than it promises, but nothing says it went before the
    /// window, so it is not asked as such (it is once the window has moved past when it appeared).
    recent: i64,
    /// What unanswered withdrawals older than the window took: (day, amount).
    aged: Vec<(Date, i64)>,
}

impl Shortfall {
    /// What of it went before `day`.
    fn before(&self, day: Date) -> i64 {
        self.before_seen(day, i64::MAX)
    }

    /// What of it went before `day`, counting of the undated part no more than `undated_seen`, what
    /// an answer saw of it when it was given (S2-R18).
    fn before_seen(&self, day: Date, undated_seen: i64) -> i64 {
        self.aged.iter().filter(|(on, _)| *on < day).map(|x| x.1).fold(self.undated.min(undated_seen.max(0)), i64::saturating_add)
    }
}

/// Each unlocked reserve's shortfall that no withdrawal in the window explains.
fn shortfalls(input: &PlanInput, p: &Plan) -> Vec<(String, Shortfall)> {
    let accts = Accounts::of(&input.accounts);
    let since = window_start(input.today);
    p.accounts
        .iter()
        .filter(|a| accts.reserve.iter().any(|r| r.id == a.account_id))
        .map(|a| {
            let mine: Vec<&QuestionOut> = p.questions.iter().filter(|q| q.account_id == a.account_id).collect();
            let took = mine.iter().map(|q| q.took_goal_money_paise).fold(0i64, i64::saturating_add);
            // A tap the bank has not shown is no loss to ask about (S2-R47).
            let short = a.free.paise.saturating_neg().max(0);
            let undated = short.saturating_sub(input.tapped_to(&a.account_id).min(short)).saturating_sub(took).max(0);
            let aged: Vec<(Date, i64)> = mine
                .iter()
                .filter(|q| q.on < since && q.answered_paise == 0 && q.took_goal_money_paise > 0)
                .map(|q| (q.on, q.took_goal_money_paise))
                .collect();
            let old = undated.min(undated_floor(input, &a.account_id, since, &aged).unwrap_or(undated));
            (a.account_id.clone(), Shortfall { undated: old, recent: undated - old, aged })
        })
        .collect()
}

/// S3-R2: the lowest `account_id` has been short since the window began with no withdrawal to show
/// for it (the floor): measured as the window began and just after each real figure since, each
/// from the account as it stood then (its balance, the goal money, set-asides and card money put
/// there by then), less what the withdrawals older than the window took and what unanswered ones in
/// the window had taken by then. Only that much of today's shortfall can be money from before the
/// window; once it has been 0 inside the window, none is. `None` when the loader gave no balance
/// for the window's start (a hand-built input): all of the shortfall is old, as before S2-R50.
fn undated_floor(input: &PlanInput, account_id: &str, since: Date, aged: &[(Date, i64)]) -> Option<i64> {
    let aged: i64 = aged.iter().map(|x| x.1).fold(0i64, i64::saturating_add);
    let undated_in = |then: &PlanInput| -> Option<i64> {
        let p = plan_once(then);
        let short = p.accounts.iter().find(|a| a.account_id == account_id)?.free.paise.saturating_neg().max(0);
        let asked = input
            .questions
            .iter()
            .filter(|q| q.account_id == account_id && q.on >= since && q.on <= then.today)
            .map(|q| q.amount.saturating_sub(q.answered.max(0)).max(0))
            .fold(0i64, i64::saturating_add);
        Some(short.saturating_sub(aged).saturating_sub(asked).max(0))
    };
    let mut floor = undated_in(&input.as_window_began(account_id, since)?)?;
    for then in input.as_at_figures_since(account_id) {
        if let Some(u) = undated_in(&then) {
            floor = floor.min(u);
        }
    }
    Some(floor)
}

/// What of `account_id`'s money that went before `day` no withdrawal in the window explains: the
/// most that answers about money from before given then can count.
pub fn shortfall_before(input: &PlanInput, account_id: &str, day: Date) -> i64 {
    let (cur, p, _) = with_answers(input);
    shortfalls(&cur, &p).into_iter().find(|(id, _)| id == account_id).map_or(0, |(_, s)| s.before(day))
}

/// What of `account_id`'s shortfall no withdrawal shows (an "Avl Bal" correction down, money gone
/// before any withdrawal joy has): what an answer about money from before given now sees of it.
pub fn undated_shortfall(input: &PlanInput, account_id: &str) -> i64 {
    let (cur, p, _) = with_answers(input);
    shortfalls(&cur, &p).into_iter().find(|(id, _)| id == account_id).map_or(0, |(_, s)| s.undated)
}

/// S2-R22: each reserve whose before-answers saw more money gone without a withdrawal than is short
/// now, with what is short now. Settling lowers what they saw to it (never raises it), so once the
/// gap closes a later loss of that kind is asked rather than taken by the old answer.
pub fn undated_ratchet(input: &PlanInput) -> Vec<(String, i64)> {
    if input.before_answers.is_empty() {
        return Vec::new();
    }
    let (cur, p, _) = with_answers(input);
    shortfalls(&cur, &p)
        .into_iter()
        .filter(|(id, s)| input.before_answers.iter().any(|b| &b.account_id == id && b.undated_seen > s.undated))
        .map(|(id, s)| (id, s.undated))
        .collect()
}

/// `parts` cut to `left` in order (what does not fit is dropped).
fn fit(parts: &[AnswerPart], left: i64) -> Vec<AnswerPart> {
    let mut left = left.max(0);
    let mut out = Vec::new();
    for p in parts {
        let amount = p.amount_paise.max(0).min(left);
        if amount > 0 {
            left -= amount;
            out.push(AnswerPart { amount_paise: amount, ..p.clone() });
        }
    }
    out
}

/// The plan with every stored answer replayed.
pub fn run(input: &PlanInput) -> Plan {
    run_with(input, true)
}

/// [`run`], with the funding forecast (`forecast`) or without it (a past week's budget only).
pub(crate) fn run_with(input: &PlanInput, forecast: bool) -> Plan {
    let (mut cur, mut p, mut done) = with_answers(input);
    let since = window_start(input.today);

    // Money that went before the window (S2-R12/R17), from the gap the transactions leave.
    let owed = shortfalls(&cur, &p);
    let mut befores: Vec<&BeforeAnswerIn> = input.before_answers.iter().collect();
    befores.sort_by_key(|b| b.window_start);
    let mut applied: HashMap<String, i64> = HashMap::new();
    let mut outs: HashMap<String, Vec<BeforeAnswerOut>> = HashMap::new();
    for b in befores {
        let Some((_, money)) = owed.iter().find(|(id, _)| *id == b.account_id) else { continue };
        let so_far = applied.get(&b.account_id).copied().unwrap_or(0);
        // Only money that went before its window, less what earlier answers already explained.
        // and of money no withdrawal shows, no more than it saw (S2-R18).
        let parts = fit(&b.parts, money.before_seen(b.window_start.min(since), b.undated_seen).saturating_sub(so_far));
        let amount = parts.iter().map(|x| x.amount_paise).fold(0i64, i64::saturating_add);
        let mut out = BeforeAnswerOut { window_start: b.window_start, parts: b.parts.clone(), applied_paise: 0, draws: Vec::new() };
        let q = before_question(&b.account_id, amount, 0, input.today, Vec::new());
        // One that no longer holds (its goal deleted) counts nothing: that money is asked again.
        if amount > 0
            && validate_among(&cur, &given_targets(&cur, &p), &before_question(&b.account_id, total(&b.parts), 0, input.today, Vec::new()), &b.parts).is_ok()
            && let Some(reserve) = p.accounts.iter().find(|x| x.account_id == b.account_id)
            && let Ok(draws) = allocate_among(&q, &parts, reserve, &p.budget.goals, &archived_in(&cur, &b.account_id), &[], jar_locked_in(&cur, &p, &b.account_id))
        {
            apply(&mut cur, &q, &parts, &draws, 0, 0);
            applied.insert(b.account_id.clone(), so_far.saturating_add(amount));
            out.applied_paise = amount;
            out.draws = draws;
            p = plan_once(&cur);
        }
        outs.entry(b.account_id.clone()).or_default().push(out);
    }

    for q in &mut p.questions {
        if let Some((draws, before)) = done.remove(&q.txn_id) {
            q.draws = draws;
            q.free_before_paise = before;
        }
    }
    // A withdrawal older than the window with no answer is asked only as money from before.
    p.questions.retain(|q| q.on >= since || q.answered_paise > 0);
    // A shortfall that appeared since the window began is said as such (S2-R50).
    for (account_id, money) in owed.iter().filter(|(_, m)| m.recent > 0) {
        let questions = p.questions.clone();
        if let Some(a) = p.accounts.iter_mut().find(|a| &a.account_id == account_id) {
            super::earmarks::say_recent_shortfall(a, &questions, money.recent);
        }
    }
    for (account_id, money) in owed {
        let got = applied.get(&account_id).copied().unwrap_or(0);
        let open = money.before(since).saturating_sub(got).max(0);
        let answers = outs.remove(&account_id).unwrap_or_default();
        if open > 0 || !answers.is_empty() {
            p.questions.push(before_question(&account_id, open, got, input.today, answers));
        }
    }
    super::with_week(&cur, p, forecast)
}

/// What `parts` add up to.
fn total(parts: &[AnswerPart]) -> i64 {
    parts.iter().map(|x| x.amount_paise.max(0)).fold(0i64, i64::saturating_add)
}

/// S2-R5/R8: a draw takes at most what its goal holds. When draws asked a goal for more than it now
/// holds (its money was taken back since) and the account is short, the rest continues the dip
/// order: free first (only a shortfall is dipped), then need goals placed in that account from the
/// lowest priority up, each extra draw dated as the draw it continues. Only answered money is
/// dipped this way; an unanswered shortfall stays a gap (S2-R6). "Just spending" from a pay period
/// that has ended without it moving back is dipped the same way (M-9). The input with those extra
/// draws, when there are any.
pub fn reroute_untaken(input: &PlanInput, plan: &Plan) -> Option<PlanInput> {
    let accts = Accounts::of(&input.accounts);
    let mut next: Option<PlanInput> = None;
    for a in plan.accounts.iter().filter(|a| a.free.paise < 0) {
        let here = |g: &&GoalPlan| goal_account(g, &input.accounts, &accts) == Some(a.account_id.as_str());
        // The parts of draws their goals could not cover, each with its day, oldest first.
        let mut pieces: Vec<(Date, Option<String>, i64)> = Vec::new();
        for g in plan.budget.goals.iter().filter(here).filter(|g| g.untaken_paise > 0) {
            let Some(gi) = input.goals.iter().find(|x| x.id == g.id) else { continue };
            let mut draws: Vec<&GoalDraw> = gi.draws.iter().filter(|d| d.amount > 0).collect();
            draws.sort_by(|a, b| (a.on, &a.at).cmp(&(b.on, &b.at)));
            let mut room = gi.saved.max(0);
            for d in draws {
                let took = d.amount.min(room);
                room -= took;
                if d.amount > took {
                    pieces.push((d.on, d.at.clone(), d.amount - took));
                }
            }
        }
        // Fix round 1 (M-9): "Just spending" free money did not cover goes back with the savings
        // move of its own pay period. Once that period has ended and the account is still short,
        // it is an ordinary dip, dated the withdrawal's day.
        for q in input.questions.iter().filter(|q| q.account_id == a.account_id && q.myself_gap > 0 && q.on < plan.period.start) {
            let at = input.dated.instants.iter().find(|w| w.txn_id == q.txn_id).map(|w| w.at.clone());
            pieces.push((q.on, at, q.myself_gap));
        }
        pieces.sort();
        let mut short = a.free.paise.saturating_neg();
        let mut held: HashMap<&str, i64> = HashMap::new();
        for (on, at, amount) in pieces {
            let mut rest = amount.min(short);
            for g in plan.budget.goals.iter().rev().filter(here).filter(|g| g.bucket == GoalBucket::Needs && !g.protected) {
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
                    goal.draws.push(GoalDraw { at: at.clone(), amount: take, on, refill_monthly: refill_of(g) });
                }
            }
        }
    }
    next
}

#[cfg(test)]
#[path = "replay_props.rs"]
mod props;

//! Money leaving the reserve gets one question: "₹2,450 left Kotak on 8 Dec. What was it?"
//!
//! * [`classify`] says which reserve debits are questions: those that are none of a known move, a
//!   transfer to an own account, a card bill, a fixed payment, an auto-posting, or a CRED
//!   pass-through ([`cred_pairs`]).
//! * [`allocate`] turns an answer (one part, or a split) into draws on the reserve's earmarks: each
//!   part first on its own earmark (the want goal picked, the bill's set-aside or need goal), then
//!   what was free before the withdrawal absorbs the rest, and what is still left is a dip on need
//!   goals from the lowest priority up. Want goals are never dipped unless picked. Anything left
//!   stays a gap.
//! * [`apply_answers`] puts stored answers into the plan's input: questions answered, bills paid
//!   (a spread payment counts the withdrawal, once), goal draws and set-asides net of draws.
//!
//! Answering moves no paise: the reserve's balance stays, only what it is earmarked for changes.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::earmarks::{AccountEarmarks, EarmarkKind, QuestionOut};
use super::goals::GoalPlan;
use super::input::{AnsweredBill, BankRow, BillSetAside, CommitmentIn, GoalBucket, GoalDraw, PlanInput, Role};
use super::income::is_card_payment_credit;
use super::spending::matched_payments;
use crate::rules::{alerts::debit_kind, ingest::is_card_bill_payment};

/// How far back a reserve debit is still asked about.
pub const QUESTION_DAYS: i64 = 45;
/// How far apart a debit and the equal credit in another own account may be and still be a transfer.
pub const TRANSFER_DAYS: i64 = 3;
/// How far apart a CRED credit and its equal debit may be (S2-R4).
pub const CRED_DAYS: i64 = 3;
/// How far from a card's due date a debit of its bill's amount is still that bill.
pub const CARD_DUE_DAYS: i64 = 10;
/// How far from an auto-posting's day the bank row it stands for may land.
pub const AUTOPOST_DAYS: i64 = 3;

/// One own-account bank row, as the questions read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub txn_id: String,
    pub account_id: String,
    /// The account's role (a locked account reads as `Other`).
    pub role: Role,
    pub on: Date,
    pub amount: i64,
    pub debit: bool,
    pub category: String,
    pub merchant: Option<String>,
    pub raw: Option<String>,
}

impl LedgerRow {
    /// The merchant, else the narration: what to show for it.
    pub fn text(&self) -> Option<&str> {
        self.merchant.as_deref().filter(|m| !m.trim().is_empty()).or(self.raw.as_deref())
    }

    /// As the plan's bank row.
    pub fn bank_row(&self, pass_through: bool) -> BankRow {
        BankRow {
            txn_id: self.txn_id.clone(),
            on: self.on,
            amount: self.amount,
            debit: self.debit,
            account_id: self.account_id.clone(),
            role: self.role,
            category: self.category.clone(),
            pass_through,
        }
    }
}

/// What the ledger already explains.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Transactions linked to a move (`moves.from_txn_id` / `to_txn_id`).
    pub move_txns: HashSet<String>,
    /// Each card's bill: (amount due, due date).
    pub card_dues: Vec<(i64, Date)>,
    /// Fixed payments paid from a reserve account.
    pub reserve_commitments: Vec<CommitmentIn>,
    /// Debits auto-posted: (account, day, amount).
    pub autoposts: Vec<(String, Date, i64)>,
}

/// CRED pass-through pairs (S2-R4): a credit ending "PAID VIA CRE(D)" and a debit of the same amount
/// on any own account within [`CRED_DAYS`]. One to one, nearest first (the same account first on a
/// tie). (credit txn id, debit txn id).
pub fn cred_pairs(rows: &[LedgerRow]) -> Vec<(String, String)> {
    let mut used: HashSet<usize> = HashSet::new();
    let mut pairs = Vec::new();
    let mut credits: Vec<usize> =
        (0..rows.len()).filter(|&i| !rows[i].debit && is_card_payment_credit("credit", rows[i].merchant.as_deref(), rows[i].raw.as_deref())).collect();
    credits.sort_by(|&a, &b| (rows[a].on, &rows[a].txn_id).cmp(&(rows[b].on, &rows[b].txn_id)));
    for c in credits {
        let credit = &rows[c];
        let best = (0..rows.len())
            .filter(|&i| rows[i].debit && rows[i].amount == credit.amount && !used.contains(&i))
            .map(|i| (i, (rows[i].on - credit.on).whole_days().abs()))
            .filter(|(_, gap)| *gap <= CRED_DAYS)
            .min_by_key(|&(i, gap)| (gap, rows[i].account_id != credit.account_id, rows[i].on, rows[i].txn_id.clone()));
        if let Some((d, _)) = best {
            used.insert(d);
            pairs.push((credit.txn_id.clone(), rows[d].txn_id.clone()));
        }
    }
    pairs
}

/// One to one, nearest first: for each of `wanted` (in order), the closest unused row of `rows`
/// that `fits` within `days`. The indexes of `wanted` that found one.
fn pair_up(wanted: &[usize], rows: &[LedgerRow], days: i64, fits: impl Fn(&LedgerRow, &LedgerRow) -> bool) -> HashSet<usize> {
    let mut used: HashSet<usize> = HashSet::new();
    let mut found = HashSet::new();
    for &w in wanted {
        let best = (0..rows.len())
            .filter(|i| !used.contains(i) && fits(&rows[w], &rows[*i]))
            .map(|i| (i, (rows[i].on - rows[w].on).whole_days().abs()))
            .filter(|(_, gap)| *gap <= days)
            .min_by_key(|&(i, gap)| (gap, rows[i].on, rows[i].txn_id.clone()));
        if let Some((i, _)) = best {
            used.insert(i);
            found.insert(w);
        }
    }
    found
}

/// The reserve debits of the last [`QUESTION_DAYS`] that nothing explains, oldest first.
pub fn classify(rows: &[LedgerRow], known: &Known, today: Date) -> Vec<String> {
    let from = today - Duration::days(QUESTION_DAYS - 1);
    let cred: HashSet<String> = cred_pairs(rows).into_iter().flat_map(|(c, d)| [c, d]).collect();
    let mut asked: Vec<usize> = (0..rows.len())
        .filter(|&i| {
            let r = &rows[i];
            r.debit && r.role == Role::Reserve && r.on >= from && r.on <= today && r.amount > 0 && !cred.contains(&r.txn_id) && !known.move_txns.contains(&r.txn_id)
        })
        .collect();
    asked.sort_by(|&a, &b| (rows[a].on, &rows[a].txn_id).cmp(&(rows[b].on, &rows[b].txn_id)));

    // A card bill: by its words, or by a card's amount due near its due date.
    asked.retain(|&i| {
        let r = &rows[i];
        let text = [r.merchant.as_deref(), r.raw.as_deref()].into_iter().flatten();
        let by_words = text.into_iter().any(|t| is_card_bill_payment(t) || debit_kind(t) == Some("transfer"));
        let by_due = known.card_dues.iter().any(|&(due, on)| due > 0 && due == r.amount && (r.on - on).whole_days().abs() <= CARD_DUE_DAYS);
        !(by_words || by_due)
    });
    // A transfer to an own account: an equal credit in another of them.
    let own = pair_up(&asked, rows, TRANSFER_DAYS, |d, c| {
        !c.debit && c.amount == d.amount && c.account_id != d.account_id && !cred.contains(&c.txn_id)
    });
    asked.retain(|i| !own.contains(i));
    // A fixed payment from the reserve, as the plan matches them.
    let bank: Vec<BankRow> = asked.iter().map(|&i| rows[i].bank_row(false)).collect();
    let views: Vec<&BankRow> = bank.iter().collect();
    let commitments: Vec<&CommitmentIn> = known.reserve_commitments.iter().collect();
    let accounts: Vec<&str> = commitments.iter().filter_map(|c| c.account_id.as_deref()).collect();
    let paid: HashSet<usize> = matched_payments(&views, &commitments, &accounts, from, today).into_iter().map(|(r, _)| asked[r]).collect();
    asked.retain(|i| !paid.contains(i));
    // An auto-posting stands for it.
    let mut posted = vec![false; known.autoposts.len()];
    asked.retain(|&i| {
        let r = &rows[i];
        let hit = known
            .autoposts
            .iter()
            .enumerate()
            .filter(|(k, (acct, on, amount))| !posted[*k] && *acct == r.account_id && *amount == r.amount && (r.on - *on).whole_days().abs() <= AUTOPOST_DAYS)
            .min_by_key(|(_, (_, on, _))| (r.on - *on).whole_days().abs())
            .map(|(k, _)| k);
        if let Some(k) = hit {
            posted[k] = true;
        }
        hit.is_none()
    });
    asked.into_iter().map(|i| rows[i].txn_id.clone()).collect()
}

/// What a part of an answer says the money was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum AnswerKind {
    /// A want, from the envelope (want goal) picked.
    Want,
    /// A want paid from free savings.
    WantFromSavings,
    /// A need or bill: the bill (commitment) or need goal picked.
    Need,
    /// Invested (anything outside the SIP).
    Invested,
    /// Moved to the spending account.
    MovedToSpending,
}

impl AnswerKind {
    pub const ALL: [AnswerKind; 5] = [Self::Want, Self::WantFromSavings, Self::Need, Self::Invested, Self::MovedToSpending];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Want => "want",
            Self::WantFromSavings => "want_from_savings",
            Self::Need => "need",
            Self::Invested => "invested",
            Self::MovedToSpending => "moved_to_spending",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// One part of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct AnswerPart {
    pub kind: AnswerKind,
    pub amount_paise: i64,
    /// The want goal (a `want`) or need goal (a `need`) it was for.
    #[serde(default)]
    pub goal_id: Option<String>,
    /// The bill it was (a `need`).
    #[serde(default)]
    pub commitment_id: Option<String>,
}

/// Money an answer takes out of one earmark: a goal's saved money, or a bill's set-aside for one
/// due date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DrawOut {
    pub goal_id: Option<String>,
    pub commitment_id: Option<String>,
    #[ts(type = "string | null")]
    pub due_on: Option<Date>,
    pub amount_paise: i64,
    /// The goal refills at this a month (0 for a set-aside).
    pub refill_monthly_paise: i64,
}

/// Why an answer can't be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerRefusal {
    PartsDontAddUp,
    WantNeedsAGoal,
    NeedNeedsABill,
    NotAWantGoal,
    NotANeed,
}

impl AnswerRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::PartsDontAddUp => "The parts must add up to the withdrawal, each more than ₹0",
            Self::WantNeedsAGoal => "Pick the want it was for, or say it was a want from savings",
            Self::NeedNeedsABill => "Pick the bill or need it was for",
            Self::NotAWantGoal => "That is not one of your wants",
            Self::NotANeed => "That is not one of your bills or needs",
        }
    }
}

/// The draws an answer makes on `reserve`'s earmarks. `set_asides` is what each bill's set-aside
/// holds there per due date ([`held_set_asides`]); `goals` is the plan's goals in priority order.
pub fn allocate(debit: &QuestionOut, parts: &[AnswerPart], reserve: &AccountEarmarks, goals: &[GoalPlan], set_asides: &[BillSetAside]) -> Result<Vec<DrawOut>, AnswerRefusal> {
    check(debit, parts, goals)?;
    let goal = |id: &str| goals.iter().find(|g| g.id == id);
    // What each goal holds here, and each bill's set-aside per due date (soonest first).
    let mut held: HashMap<&str, i64> = HashMap::new();
    for m in reserve.earmarks.iter().filter(|m| matches!(m.kind, EarmarkKind::NeedGoal | EarmarkKind::WantGoal)) {
        if let Some(id) = m.ref_id.as_deref() {
            *held.entry(id).or_default() += m.paise.max(0);
        }
    }
    let mut sa: Vec<(&str, Date, i64)> = set_asides.iter().filter(|s| s.amount > 0).map(|s| (s.commitment_id.as_str(), s.due, s.amount)).collect();
    sa.sort_by_key(|s| s.1);
    // Never more than the reserve's earmark for the bill.
    let mut room: HashMap<&str, i64> = HashMap::new();
    for m in reserve.earmarks.iter().filter(|m| m.kind == EarmarkKind::BillSetAside) {
        if let Some(id) = m.ref_id.as_deref() {
            *room.entry(id).or_default() += m.paise.max(0);
        }
    }

    let mut draws: Vec<DrawOut> = Vec::new();
    let mut lefts: Vec<i64> = Vec::with_capacity(parts.len());
    for p in parts {
        let mut left = p.amount_paise;
        // 1. Its own earmark.
        if let Some(id) = p.goal_id.as_deref().filter(|_| matches!(p.kind, AnswerKind::Want | AnswerKind::Need)) {
            let g = goal(id).ok_or(AnswerRefusal::NotANeed)?;
            left -= take_goal(&mut draws, &mut held, g, left);
        } else if let Some(cid) = p.commitment_id.as_deref().filter(|_| p.kind == AnswerKind::Need) {
            for s in sa.iter_mut().filter(|s| s.0 == cid) {
                let r = room.entry(cid).or_default();
                let take = left.min(s.2).min(*r);
                if take > 0 {
                    s.2 -= take;
                    *r -= take;
                    left -= take;
                    push(&mut draws, DrawOut { goal_id: None, commitment_id: Some(cid.to_string()), due_on: Some(s.1), amount_paise: take, refill_monthly_paise: 0 });
                }
            }
        }
        lefts.push(left);
    }
    // 2. What was free before it, shared in part order.
    let mut free = debit.free_before_paise.max(0);
    for left in &mut lefts {
        let take = (*left).min(free);
        *left -= take;
        free -= take;
    }
    // 3. A dip on need goals, the lowest priority first.
    let mut rest: i64 = lefts.iter().sum();
    for g in goals.iter().rev().filter(|g| g.bucket == GoalBucket::Needs) {
        if rest <= 0 {
            break;
        }
        rest -= take_goal(&mut draws, &mut held, g, rest);
    }
    // 4. Anything left stays a gap.
    Ok(draws)
}

/// The kinds and amounts of an answer's parts.
fn check(debit: &QuestionOut, parts: &[AnswerPart], goals: &[GoalPlan]) -> Result<(), AnswerRefusal> {
    let sum = parts.iter().try_fold(0i64, |acc, p| if p.amount_paise > 0 { acc.checked_add(p.amount_paise) } else { None });
    if parts.is_empty() || sum != Some(debit.amount_paise) {
        return Err(AnswerRefusal::PartsDontAddUp);
    }
    let bucket = |id: &Option<String>| id.as_deref().and_then(|id| goals.iter().find(|g| g.id == id)).map(|g| g.bucket);
    for p in parts {
        match p.kind {
            AnswerKind::Want if p.goal_id.is_none() => return Err(AnswerRefusal::WantNeedsAGoal),
            AnswerKind::Want if bucket(&p.goal_id) != Some(GoalBucket::Wants) => return Err(AnswerRefusal::NotAWantGoal),
            AnswerKind::Need if p.goal_id.is_none() && p.commitment_id.is_none() => return Err(AnswerRefusal::NeedNeedsABill),
            AnswerKind::Need if p.goal_id.is_some() && bucket(&p.goal_id) != Some(GoalBucket::Needs) => return Err(AnswerRefusal::NotANeed),
            _ => {}
        }
    }
    Ok(())
}

/// Takes up to `want` from what `g` holds here; what it took.
fn take_goal<'a>(draws: &mut Vec<DrawOut>, held: &mut HashMap<&'a str, i64>, g: &'a GoalPlan, want: i64) -> i64 {
    let h = held.entry(g.id.as_str()).or_default();
    let take = want.min(*h).max(0);
    if take > 0 {
        *h -= take;
        push(draws, DrawOut { goal_id: Some(g.id.clone()), commitment_id: None, due_on: None, amount_paise: take, refill_monthly_paise: refill_of(g) });
    }
    take
}

/// Adds a draw, joining one on the same earmark.
fn push(draws: &mut Vec<DrawOut>, d: DrawOut) {
    match draws.iter_mut().find(|x| x.goal_id == d.goal_id && x.commitment_id == d.commitment_id && x.due_on == d.due_on) {
        Some(x) => x.amount_paise += d.amount_paise,
        None => draws.push(d),
    }
}

/// What each bill's set-aside holds in `account_id`, per due date, as the earmarks count it.
pub fn held_set_asides(input: &PlanInput, plan: &super::Plan, account_id: &str) -> Vec<BillSetAside> {
    let mut out = Vec::new();
    for fund in super::bills::sinking_funds(input, &plan.budget).iter().filter(|f| f.account_id.as_deref() == Some(account_id)) {
        // Due before payday it is a fixed payment, not a set-aside (as the earmarks count it).
        if fund.due >= plan.period.until && fund.saved_paise > 0 {
            out.push(BillSetAside { commitment_id: fund.commitment_id.clone(), due: fund.due, amount: fund.saved_paise });
        }
        let mut later: Vec<BillSetAside> = Vec::new();
        for s in input.bill_set_asides.iter().filter(|s| s.commitment_id == fund.commitment_id && s.due > fund.due) {
            match later.iter_mut().find(|x| x.due == s.due) {
                Some(x) => x.amount = x.amount.saturating_add(s.amount),
                None => later.push(s.clone()),
            }
        }
        later.sort_by_key(|s| s.due);
        out.extend(later.into_iter().filter(|s| s.amount > 0));
    }
    out
}

/// An answer as stored: its parts and the draws it made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAnswer {
    pub txn_id: String,
    /// The withdrawal's day.
    pub on: Date,
    pub parts: Vec<AnswerPart>,
    pub draws: Vec<DrawOut>,
}

/// Puts stored answers into the plan's input: each question's answered amount, the bills paid,
/// goal draws, and bill set-asides net of their draws (as negative entries for the due date).
pub fn apply_answers(input: &mut PlanInput, answers: &[StoredAnswer]) {
    for a in answers {
        let answered = a.parts.iter().map(|p| p.amount_paise.max(0)).fold(0i64, i64::saturating_add);
        if let Some(q) = input.questions.iter_mut().find(|q| q.txn_id == a.txn_id) {
            q.answered = q.answered.saturating_add(answered);
        }
        for p in a.parts.iter().filter(|p| p.kind == AnswerKind::Need) {
            if let Some(cid) = &p.commitment_id {
                input.answered_bills.push(AnsweredBill { txn_id: a.txn_id.clone(), commitment_id: cid.clone(), on: a.on, amount: p.amount_paise });
            }
        }
        for d in &a.draws {
            match (&d.goal_id, &d.commitment_id, d.due_on) {
                (Some(g), _, _) => {
                    if let Some(goal) = input.goals.iter_mut().find(|x| &x.id == g) {
                        goal.draws.push(GoalDraw { amount: d.amount_paise, on: a.on, refill_monthly: d.refill_monthly_paise });
                    }
                }
                (None, Some(c), Some(due)) => input.bill_set_asides.push(BillSetAside { commitment_id: c.clone(), due, amount: d.amount_paise.saturating_neg() }),
                _ => {}
            }
        }
    }
}

/// S2-R5/R8: a draw takes at most what its goal holds. When stored draws asked a goal for more
/// than it now holds (its money was taken back since) and the account is short, the rest continues
/// the dip order: free first (only a shortfall is dipped), then need goals placed in that account
/// from the lowest priority up. Only answered money is dipped this way; an unanswered shortfall
/// stays a gap (S2-R6). The input with those extra draws, when there are any.
pub fn reroute_untaken(input: &PlanInput, plan: &super::Plan) -> Option<PlanInput> {
    let accts = super::input::Accounts::of(&input.accounts);
    let mut next: Option<PlanInput> = None;
    for a in plan.accounts.iter().filter(|a| a.free.paise < 0) {
        let here = |g: &&GoalPlan| super::earmarks::goal_account(g, &input.accounts, &accts) == Some(a.account_id.as_str());
        let untaken = plan.budget.goals.iter().filter(here).map(|g| g.untaken_paise.max(0)).fold(0i64, i64::saturating_add);
        let mut rest = untaken.min(a.free.paise.saturating_neg());
        for g in plan.budget.goals.iter().rev().filter(here).filter(|g| g.bucket == GoalBucket::Needs) {
            let take = rest.min(g.saved_paise.max(0));
            if take <= 0 {
                continue;
            }
            rest -= take;
            let next = next.get_or_insert_with(|| input.clone());
            if let Some(goal) = next.goals.iter_mut().find(|x| x.id == g.id) {
                goal.draws.push(GoalDraw { amount: take, on: input.today, refill_monthly: refill_of(g) });
            }
        }
    }
    next
}

/// A goal's refill pace for a draw: this month's share, else what it needs a month.
pub fn refill_of(g: &GoalPlan) -> i64 {
    if g.this_month_paise > 0 { g.this_month_paise } else { g.needs_monthly_paise.max(0) }
}

#[cfg(test)]
#[path = "questions_tests.rs"]
mod tests;

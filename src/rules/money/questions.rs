//! Money leaving the reserve gets one question: "₹2,380 left Kotak on 8 Dec. What was it?"
//!
//! * [`classify`] says which reserve debits are questions: those that are none of a known move, a
//!   transfer to an own savings account (money moved to the spending account is asked), a card bill, a fixed payment, an auto-posting, or a CRED
//!   pass-through ([`cred_pairs`]).
//! * [`allocate`] turns an answer (one part, or a split) into draws on the reserve's earmarks: each
//!   part first on its own earmark (the want goal picked, the bill's set-aside or need goal), then
//!   what was free before the withdrawal absorbs the rest, and what is still left is a dip on need
//!   goals from the lowest priority up. Want goals are never dipped unless picked. Anything left
//!   stays a gap. A `myself` part ("Just spending", S5-R1) takes only free money and never dips:
//!   the rest of it is a gap until this month's savings move brings it back.
//! * `replay` (called by `plan()`) works the draws out from the stored answers every time, oldest
//!   withdrawal first, so they never depend on the order the answers were given (S2-R13).
//!
//! Answering moves no paise: the reserve's balance stays, only what it is earmarked for changes.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use time::Date;

use super::earmarks::{AccountEarmarks, EarmarkKind, QuestionOut};
use super::goals::GoalPlan;
use super::input::{BankRow, BillSetAside, CommitmentIn, GoalBucket, PlanInput, Role};
use super::spending::matched_payments;
use crate::rules::classify::{Rail, pays_card_bill};
use crate::rules::pairing::{nearest_pairs, Dated};

/// How far back a reserve debit is still asked about.
pub const QUESTION_DAYS: i64 = 45;
/// How far apart a debit and the equal credit in another own account may be and still be a transfer.
pub const TRANSFER_DAYS: i64 = 3;
/// How far apart a CRED credit and its equal debit may be (S2-R4).
pub const CRED_DAYS: i64 = 3;
/// How far apart a wallet's top-up and the spending account's debit for it may be, in days.
pub const TOP_UP_DAYS: i64 = 3;
/// How far from a card's due date a debit of its bill's amount is still that bill.
pub const CARD_DUE_DAYS: i64 = 10;
/// How far from an auto-posting's day the bank row it stands for may land.
pub const AUTOPOST_DAYS: i64 = 3;

/// One own-account bank row, as the questions read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRow {
    pub personal_extra: bool,
    pub txn_id: String,
    pub account_id: String,
    /// The account's role (a locked account reads as `Other`).
    pub role: Role,
    /// Its debits are spending ([`super::account::Account::counts_spending`]).
    pub spends: bool,
    /// On a wallet ([`super::account::Kind::Wallet`]).
    pub wallet: bool,
    pub on: Date,
    pub amount: i64,
    pub debit: bool,
    pub category: String,
    pub merchant: Option<String>,
    pub raw: Option<String>,
    /// Its structural fact (`transactions.rail`).
    pub rail: Option<Rail>,
}

impl Dated for LedgerRow {
    fn day(&self) -> Date {
        self.on
    }
}

impl LedgerRow {
    /// The merchant, else the narration: what to show for it.
    pub fn text(&self) -> Option<&str> {
        self.merchant.as_deref().filter(|m| !m.trim().is_empty()).or(self.raw.as_deref())
    }

    /// As the plan's bank row.
    pub fn bank_row(&self, pass_through: bool, moved: bool) -> BankRow {
        BankRow {
            txn_id: self.txn_id.clone(),
            on: self.on,
            amount: self.amount,
            debit: self.debit,
            account_id: self.account_id.clone(),
            role: self.role,
            spends: self.spends,
            category: self.category.clone(),
            personal_extra: self.personal_extra,
            pass_through,
            moved,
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
    let mut credits: Vec<&LedgerRow> =
        rows.iter().filter(|r| !r.debit && r.rail == Some(Rail::CredPassThrough)).collect();
    credits.sort_by(|a, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
    let fits = |credit: &&LedgerRow, d: &LedgerRow| d.debit && d.amount == credit.amount;
    let tiebreak = |credit: &&LedgerRow, d: &LedgerRow| (d.account_id != credit.account_id, d.on, d.txn_id.clone());
    nearest_pairs(&credits, rows, CRED_DAYS, fits, tiebreak).into_iter().map(|(c, d)| (credits[c].txn_id.clone(), rows[d].txn_id.clone())).collect()
}

/// Section 2: the spending account's debit that paid a wallet's top-up, worked out for one newly
/// read row (`txn_id`, a wallet credit or a spending debit): the debit to file `transfer`, if any.
/// A top-up is a wallet credit filed `transfer` (never a refund). It takes the nearest spending debit
/// of its amount within [`TOP_UP_DAYS`] that could be paying for travel (uncategorized, travel,
/// office travel) and nothing else holds (`taken`: moves, taps, CRED pairs, rows set by hand). A
/// top-up that already has such a debit filed `transfer` takes no other, so reading more rows
/// never files a second one.
pub fn top_up_debit(rows: &[LedgerRow], txn_id: &str, taken: &HashSet<String>) -> Option<String> {
    let near = |a: &LedgerRow, b: &LedgerRow| a.amount == b.amount && (a.on - b.on).whole_days().abs() <= TOP_UP_DAYS;
    let free = |r: &LedgerRow| r.debit && r.role == Role::Spending && !taken.contains(&r.txn_id);
    let could_pay = |r: &LedgerRow| free(r) && matches!(r.category.as_str(), "uncategorized" | "travel" | "office_travel");
    let open_top_up = |c: &LedgerRow| c.wallet && !c.debit && c.category == "transfer" && !rows.iter().any(|d| free(d) && d.category == "transfer" && near(c, d));
    let nearest = |c: &LedgerRow| {
        rows.iter().filter(|d| could_pay(d) && near(c, d)).min_by_key(|d| ((d.on - c.on).whole_days().abs(), d.on, d.txn_id.clone())).map(|d| d.txn_id.clone())
    };
    let row = rows.iter().find(|r| r.txn_id == txn_id)?;
    if row.wallet {
        return if open_top_up(row) { nearest(row) } else { None };
    }
    if !could_pay(row) {
        return None;
    }
    let mut credits: Vec<&LedgerRow> = rows.iter().filter(|c| open_top_up(c) && near(c, row)).collect();
    credits.sort_by_key(|c| ((c.on - row.on).whole_days().abs(), c.on, c.txn_id.clone()));
    credits.into_iter().find_map(|c| nearest(c).filter(|d| d == txn_id))
}

/// The reserve debits of the last [`QUESTION_DAYS`] that nothing explains, oldest first.
pub fn classify(rows: &[LedgerRow], known: &Known, from: Date, today: Date) -> Vec<String> {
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
        let by_words = text.into_iter().any(pays_card_bill);
        let by_due = known.card_dues.iter().any(|&(due, on)| due > 0 && due == r.amount && (r.on - on).whole_days().abs() <= CARD_DUE_DAYS);
        !(by_words || by_due)
    });
    // A transfer to an own account where the money stays saved: an equal credit in another of
    // them. Money moved to the spending account has left the reserve's promises, so it is asked
    // ("Moved to HDFC" is one of the answers; Task 11, the production copy's December withdrawals).
    let wanted: Vec<&LedgerRow> = asked.iter().map(|&i| &rows[i]).collect();
    let own_fits = |d: &&LedgerRow, c: &LedgerRow| {
        !c.debit && c.amount == d.amount && c.account_id != d.account_id && c.role != Role::Spending && !cred.contains(&c.txn_id)
    };
    let own: HashSet<usize> =
        nearest_pairs(&wanted, rows, TRANSFER_DAYS, own_fits, |_, c| (c.on, c.txn_id.clone())).into_iter().map(|(w, _)| asked[w]).collect();
    asked.retain(|i| !own.contains(i));
    // A fixed payment from the reserve, as the plan matches them.
    let bank: Vec<BankRow> = asked.iter().map(|&i| rows[i].bank_row(false, false)).collect();
    let views: Vec<&BankRow> = bank.iter().collect();
    let commitments: Vec<&CommitmentIn> = known.reserve_commitments.iter().collect();
    let accounts: Vec<&str> = commitments.iter().filter_map(|c| c.account_id.as_deref()).collect();
    let paid: HashSet<usize> = matched_payments(&views, &commitments, &accounts, from, today).into_iter().map(|(r, _)| asked[r]).collect();
    asked.retain(|i| !paid.contains(i));
    // An auto-posting stands for it.
    let wanted: Vec<&LedgerRow> = asked.iter().map(|&i| &rows[i]).collect();
    let posts: Vec<(Date, (&str, i64))> = known.autoposts.iter().map(|(acct, on, amount)| (*on, (acct.as_str(), *amount))).collect();
    let post_fits = |r: &&LedgerRow, (_, (acct, amount)): &(Date, (&str, i64))| *acct == r.account_id && *amount == r.amount;
    let posted: HashSet<usize> = nearest_pairs(&wanted, &posts, AUTOPOST_DAYS, post_fits, |_, _| ()).into_iter().map(|(w, _)| asked[w]).collect();
    asked.retain(|i| !posted.contains(i));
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
    /// Just spending, from your own money (S5-R1): personal spending this pay period. It takes the
    /// reserve's free money and never dips a goal; the rest stays a gap until this month's savings
    /// move brings it back. Never an answer about money from before.
    Myself,
}

impl AnswerKind {
    pub const ALL: [AnswerKind; 6] = [Self::Want, Self::WantFromSavings, Self::Need, Self::Invested, Self::MovedToSpending, Self::Myself];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Want => "want",
            Self::WantFromSavings => "want_from_savings",
            Self::Need => "need",
            Self::Invested => "invested",
            Self::MovedToSpending => "moved_to_spending",
            Self::Myself => "myself",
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

/// One answer about a reserve's money that went before the window, and what of it counts (S2-R17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BeforeAnswerOut {
    /// It explains only money that left before this day.
    #[ts(type = "string")]
    pub window_start: Date,
    pub parts: Vec<AnswerPart>,
    /// What of it counts: never more than went before `window_start` and is not otherwise
    /// explained; 0 for one that no longer holds (its goal deleted), which then asks again.
    pub applied_paise: i64,
    pub draws: Vec<DrawOut>,
}

/// Why an answer can't be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerRefusal {
    PartsDontAddUp,
    WantNeedsAGoal,
    NotAWantGoal,
    NotANeed,
    /// A need names a goal and a bill: it is one or the other. Naming neither is allowed ("Not one in
    /// particular", T4-c1): it draws like an unnamed need, on the need goals in the dip order.
    GoalOrBill,
    /// A want whose envelope is kept in another account.
    NotInThisAccount,
    /// The "money that went before" question takes one part.
    NoSplit,
    /// "Just spending" is this pay period's spending: never money from before (S5-R1).
    MyselfNotBefore,
}

impl AnswerRefusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::PartsDontAddUp => "The parts must add up to the withdrawal, each more than ₹0",
            Self::WantNeedsAGoal => "Pick the want it was for, or say it was a want from savings",
            Self::NotAWantGoal => "That is not one of your wants",
            Self::NotANeed => "That is not one of your bills or needs",
            Self::GoalOrBill => "Pick the bill or the need goal, not both",
            Self::NotInThisAccount => "That want's money is kept in another account",
            Self::NoSplit => "Say what that money was in one part",
            Self::MyselfNotBefore => "Money that went before can't be just spending: say what it was",
        }
    }
}

/// The draws an answer makes on `reserve`'s earmarks. `set_asides` is what the reserve holds for
/// the bills it names, per due date (a set-aside, or a fixed payment before payday); `goals` is the
/// plan's goals in priority order.
pub fn allocate(debit: &QuestionOut, parts: &[AnswerPart], reserve: &AccountEarmarks, goals: &[GoalPlan], set_asides: &[BillSetAside]) -> Result<Vec<DrawOut>, AnswerRefusal> {
    allocate_among(debit, parts, reserve, goals, &[], set_asides, 0)
}

/// [`allocate`] for an answer already given: it may also name a goal put away since (`archived`,
/// those kept in this reserve), which holds what it saved (it has no earmark) and is never dipped
/// (S2-R31).
pub(crate) fn allocate_among(
    debit: &QuestionOut,
    parts: &[AnswerPart],
    reserve: &AccountEarmarks,
    goals: &[GoalPlan],
    archived: &[GoalPlan],
    set_asides: &[BillSetAside],
    jar_locked: i64,
) -> Result<Vec<DrawOut>, AnswerRefusal> {
    allocated(debit, parts, reserve, goals, archived, set_asides, jar_locked).map(|a| a.draws)
}

/// An answer's draws, and what of its `myself` parts free money did not cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Allocated {
    pub draws: Vec<DrawOut>,
    /// S5-R1: a `myself` part takes only free money; the rest of it stays a gap, your own money
    /// paid from the reserve, until this month's savings move brings it back.
    pub myself_gap: i64,
}

/// [`allocate_among`], with what its `myself` parts leave as a gap (S5-R1: an exception to S2-R5's
/// dip order, they skip the goals).
pub(crate) fn allocated(
    debit: &QuestionOut,
    parts: &[AnswerPart],
    reserve: &AccountEarmarks,
    goals: &[GoalPlan],
    archived: &[GoalPlan],
    set_asides: &[BillSetAside],
    jar_locked: i64,
) -> Result<Allocated, AnswerRefusal> {
    let all: Vec<GoalPlan> = goals.iter().chain(archived).cloned().collect();
    check(debit, parts, &all)?;
    let goal = |id: &str| goals.iter().chain(archived).find(|g| g.id == id);
    // What each goal holds here, and each bill's set-aside per due date (soonest first).
    let mut held: HashMap<&str, i64> = archived.iter().map(|g| (g.id.as_str(), g.saved_paise.max(0))).collect();
    for m in reserve.earmarks.iter().filter(|m| matches!(m.kind, EarmarkKind::NeedGoal | EarmarkKind::Envelope)) {
        if let Some(id) = m.ref_id.as_deref() {
            *held.entry(id).or_default() += m.paise.max(0);
        }
    }
    // What the reserve holds for each bill's due date (a set-aside, or a fixed payment before
    // payday), soonest first.
    let mut sa: Vec<(&str, Date, i64)> = set_asides.iter().filter(|s| s.amount > 0).map(|s| (s.commitment_id.as_str(), s.due, s.amount)).collect();
    sa.sort_by_key(|s| s.1);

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
                let take = left.min(s.2);
                if take > 0 {
                    s.2 -= take;
                    left -= take;
                    push(&mut draws, DrawOut { goal_id: None, commitment_id: Some(cid.to_string()), due_on: Some(s.1), amount_paise: take, refill_monthly_paise: 0 });
                }
            }
        }
        lefts.push(left);
    }
    // 2. What was free before it, shared in part order; "Just spending" parts last, so the other
    //    parts follow their own rules whatever the split has, and the order of the parts never
    //    matters (S5-T5).
    let myself = |k: usize| parts[k].kind == AnswerKind::Myself;
    let mut free = debit.free_before_paise.max(0);
    for k in (0..parts.len()).filter(|&k| !myself(k)).chain((0..parts.len()).filter(|&k| myself(k))) {
        let take = lefts[k].min(free);
        lefts[k] -= take;
        free -= take;
    }
    // 3. A dip on the treat jar's locked money (S4-M20: it would be swept to the needs anyway),
    //    then on need goals, the lowest priority first; a `myself` part never dips (S5-R1).
    let myself_gap: i64 = (0..parts.len()).filter(|&k| myself(k)).map(|k| lefts[k]).fold(0i64, i64::saturating_add);
    let mut rest: i64 = (0..parts.len()).filter(|&k| !myself(k)).map(|k| lefts[k]).fold(0i64, i64::saturating_add);
    let jar = rest.min(jar_locked).max(0);
    if jar > 0 {
        rest -= jar;
        push(&mut draws, DrawOut { goal_id: Some(super::treat_jar::TREAT_JAR_REF.into()), commitment_id: None, due_on: None, amount_paise: jar, refill_monthly_paise: 0 });
    }
    for g in goals.iter().rev().filter(|g| g.bucket == GoalBucket::Needs && !g.protected) {
        if rest <= 0 {
            break;
        }
        rest -= take_goal(&mut draws, &mut held, g, rest);
    }
    // 4. Anything left stays a gap.
    Ok(Allocated { draws, myself_gap })
}

/// The kinds and amounts of an answer's parts.
pub(crate) fn check(debit: &QuestionOut, parts: &[AnswerPart], goals: &[GoalPlan]) -> Result<(), AnswerRefusal> {
    let sum = parts.iter().try_fold(0i64, |acc, p| if p.amount_paise > 0 { acc.checked_add(p.amount_paise) } else { None });
    if parts.is_empty() || sum != Some(debit.amount_paise) {
        return Err(AnswerRefusal::PartsDontAddUp);
    }
    let bucket = |id: &Option<String>| id.as_deref().and_then(|id| goals.iter().find(|g| g.id == id)).map(|g| g.bucket);
    for p in parts {
        match p.kind {
            AnswerKind::Want if p.goal_id.is_none() => return Err(AnswerRefusal::WantNeedsAGoal),
            AnswerKind::Want if bucket(&p.goal_id) != Some(GoalBucket::Wants) => return Err(AnswerRefusal::NotAWantGoal),
            AnswerKind::Need if p.goal_id.is_some() && p.commitment_id.is_some() => return Err(AnswerRefusal::GoalOrBill),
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
        for s in &mut later {
            s.amount = s.amount.saturating_sub(input.paid_toward(&s.commitment_id, s.due));
        }
        out.extend(later.into_iter().filter(|s| s.amount > 0));
    }
    out
}

/// A goal's refill pace for a draw: this month's share, else what it needs a month.
pub fn refill_of(g: &GoalPlan) -> i64 {
    if g.this_month_paise > 0 { g.this_month_paise } else { g.needs_monthly_paise.max(0) }
}

/// A split's running total as typed (review m2): what the parts place, and what is left of `due`
/// (negative: too much). A blank part counts nothing yet; the first part that isn't an amount is
/// `problem` ("Part 2: ...") and counts nothing. Read by `validate::paise_from_text`, as saving does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SplitTally {
    pub due_paise: i64,
    pub placed_paise: i64,
    pub left_paise: i64,
    pub problem: Option<String>,
}

pub fn split_tally(due_paise: i64, amounts: &[String]) -> SplitTally {
    let mut placed: i64 = 0;
    let mut problem = None;
    for (i, a) in amounts.iter().enumerate() {
        if a.trim().is_empty() {
            continue;
        }
        match crate::validate::paise_from_text(a) {
            Ok(p) => placed = placed.saturating_add(p),
            Err(e) if problem.is_none() => problem = Some(format!("Part {}: {e}", i + 1)),
            Err(_) => {}
        }
    }
    SplitTally { due_paise, placed_paise: placed, left_paise: due_paise.saturating_sub(placed), problem }
}

#[cfg(test)]
#[path = "questions_tests.rs"]
mod tests;

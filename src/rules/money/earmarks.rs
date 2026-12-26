//! Every account's money, earmarked: what each rupee of its balance is for, in order, and what is
//! free. The earmarks plus free add up to the balance exactly; a negative free is a gap, shown with
//! the withdrawals that caused it.
//!
//! * **Reserve:** goals kept there and every envelope (E1), money taken back out of envelopes to
//!   move back, bills' set-asides, fixed payments it pays before payday, and the card money already
//!   moved there (D1: only the covered part).
//! * **Spending account:** fixed payments before payday, card money still to move, the savings
//!   top-up to move, goals kept there (D2), Dates, and what is left to spend.
//! * **Dates RD:** kept for Dates. **Other locked accounts:** their goals, then locked.
//!
//! A promise (a goal, a set-aside, a fixed payment, card money) is never cut: when the account
//! holds less, free goes below zero and the gap says so. A share of what is left (savings to move,
//! Dates, left to spend, locked) is cut to what is left, so it is never more than is there.

use serde::Serialize;
use time::Date;

use super::bills::SinkingFund;
use super::cash::{card_parts, Cash, Outflows};
use super::goals::GoalPlan;
use super::how::{Figure, How, Term};
use super::input::{AccountIn, Accounts, GoalBucket, PlanInput, Role};
use super::input_dated::TAPPED_LABEL;
use super::period::Period;
use super::questions::{BeforeAnswerOut, DrawOut};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum EarmarkKind {
    NeedGoal,
    /// A want goal's money (Stage 3: always in the reserve, E1).
    Envelope,
    /// Taken back out of an envelope and not moved to the spending account yet: one per take back,
    /// a promise (never cut, never spare).
    ToMoveBack,
    /// The treat jar's money (Stage 4): a promise in the reserve, after the envelopes (S4-15).
    TreatJar,
    BillSetAside,
    FixedPayments,
    CardMoney,
    CardMoneyToMove,
    /// What of a tap the bank has not shown, kept where it left (S2-R47).
    TappedNotSeen,
    EarlyPay,
    SavingsToMove,
    /// Kept in the spending account for the card money and bills the reserve can't pay.
    ReserveBills,
    Dates,
    LeftToSpend,
    Locked,
}

impl EarmarkKind {
    /// A goal's money: a need goal or an envelope.
    pub fn is_goal(self) -> bool {
        matches!(self, Self::NeedGoal | Self::Envelope)
    }

    /// The earmark a goal of `bucket` holds its money in.
    pub fn of_goal(bucket: GoalBucket) -> Self {
        if bucket == GoalBucket::Needs { Self::NeedGoal } else { Self::Envelope }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Earmark {
    pub kind: EarmarkKind,
    pub label: String,
    pub paise: i64,
    /// The goal or commitment it is for.
    pub ref_id: Option<String>,
}

/// A withdrawal that pushed an account below what it promised.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GapCause {
    pub txn_id: String,
    #[ts(type = "string")]
    pub on: Date,
    pub amount_paise: i64,
    /// How much of the promised money it took.
    pub took_paise: i64,
    /// Money tapped as moved here that the bank has not shown yet (S2-R47): `txn_id` is the tap.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub tapped: bool,
    /// What of `took_paise` is your own money paid from this account: a withdrawal answered "Just
    /// spending" that free money did not cover (S5-R1). The savings move of its pay period puts
    /// it back.
    #[serde(skip_serializing_if = "is_zero")]
    #[ts(as = "Option<i64>", optional)]
    pub myself_paise: i64,
    /// `myself_paise` is from a pay period that ended without it moving back (M-9): it is no
    /// longer on its way back with this month's move, and need goals are dipped for it first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub not_moved_back: bool,
}

/// What an account is short of its earmarks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Gap {
    pub paise: i64,
    /// Newest first.
    pub causes: Vec<GapCause>,
    /// "₹31,870 on 9 Dec took ₹6,839 of goal money".
    pub text: String,
    /// What of it appeared since the question window began with no withdrawal to show for it
    /// (S2-R50, S3-R2): not money from before; a balance to check or a statement to import.
    #[serde(skip_serializing_if = "is_zero")]
    #[ts(as = "Option<i64>", optional)]
    pub recent_paise: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// The bank's own figure disagreeing with the engine's (filled by the bank-text checks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BankCheck {
    pub at: String,
    pub expected_paise: i64,
    pub bank_paise: i64,
    pub diff_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct AccountEarmarks {
    pub account_id: String,
    pub name: String,
    pub role: Role,
    pub balance_paise: i64,
    /// When the balance was last true (R17).
    pub balance_as_of: Option<String>,
    /// Where that balance came from: `bank_text`, `statement`, `typed`, else an estimate (S5-R11).
    pub balance_source: Option<String>,
    pub earmarks: Vec<Earmark>,
    /// What the earmarks promise: each one above zero, added up.
    pub promised_paise: i64,
    /// Balance less every earmark; below zero it is the gap.
    pub free: Figure,
    pub gap: Option<Gap>,
    pub bank_check: Option<BankCheck>,
}

/// A reserve withdrawal waiting for (or with) an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct QuestionOut {
    pub txn_id: String,
    pub account_id: String,
    #[ts(type = "string")]
    pub on: Date,
    pub merchant: Option<String>,
    pub amount_paise: i64,
    pub answered_paise: i64,
    /// What the account had free just before it, replaying unanswered withdrawals oldest first.
    /// For an answered one: what was free before it when its answer was worked out.
    pub free_before_paise: i64,
    /// The goal money (or other promised money) it took.
    pub took_goal_money_paise: i64,
    /// What its answer took out of goals and set-asides (worked out by `plan()`, S2-R13).
    pub draws: Vec<DrawOut>,
    /// For a reserve's "money that went before" question: its answers so far.
    pub before_answers: Vec<BeforeAnswerOut>,
}

/// What the earmarks are worked out from.
pub struct EarmarksIn<'a> {
    pub input: &'a PlanInput,
    pub accts: &'a Accounts<'a>,
    pub period: &'a Period,
    pub out: &'a Outflows,
    pub card_charge: i64,
    pub cash: &'a Cash,
    pub goals: &'a [GoalPlan],
    pub funds: &'a [SinkingFund],
    pub jar: &'a super::treat_jar::TreatJarOut,
}

/// The account a goal's money sits in: its own account; else the spending account if it is kept
/// there, else the reserve, else the spending account.
pub fn goal_account<'a>(g: &GoalPlan, accounts: &'a [AccountIn], accts: &Accounts<'a>) -> Option<&'a str> {
    if let Some(a) = g.account_id.as_deref().and_then(|id| accounts.iter().find(|a| a.id == id)) {
        return Some(a.id.as_str());
    }
    let (spend, reserve) = (accts.spend.first().map(|a| a.id.as_str()), accts.reserve.first().map(|a| a.id.as_str()));
    if g.keep { spend.or(reserve) } else { reserve.or(spend) }
}

/// What the goals kept in the spending account(s) hold: it is not free cash there (D2).
pub fn kept_goals(input: &PlanInput, accts: &Accounts, goals: &[GoalPlan]) -> i64 {
    goals
        .iter()
        .filter(|g| goal_account(g, &input.accounts, accts).is_some_and(|id| accts.spend.iter().any(|a| a.id == id)))
        .map(|g| g.saved_paise.max(0))
        .fold(0i64, i64::saturating_add)
}

/// One earmark on its way in, and whether it may be cut to what is left.
struct Item {
    mark: Earmark,
    cut: bool,
}

fn item(kind: EarmarkKind, label: impl Into<String>, paise: i64, ref_id: Option<String>, cut: bool) -> Item {
    Item { mark: Earmark { kind, label: label.into(), paise: paise.max(0), ref_id }, cut }
}

/// Every account's earmarks, in the input's order, and the questions with their replay.
pub fn earmarks(f: &EarmarksIn) -> (Vec<AccountEarmarks>, Vec<QuestionOut>) {
    let mut questions = Vec::new();
    let pool = pool_marks(f);
    let accounts = f
        .input
        .accounts
        .iter()
        .map(|a| {
            let marks = match pool.iter().find(|(id, _)| *id == a.id) {
                Some((_, marks)) => marks.clone(),
                None => settle(a.balance, items_of(f, a)),
            };
            let free = free_of(a, &marks);
            let (gap, mut qs) = gap_of(f, a, &marks, free.paise);
            questions.append(&mut qs);
            AccountEarmarks {
                account_id: a.id.clone(),
                name: a.name.clone(),
                role: a.role,
                balance_paise: a.balance,
                balance_as_of: a.balance_as_of.clone(),
                balance_source: a.balance_source.clone(),
                promised_paise: marks.iter().map(|m| m.paise.max(0)).fold(0i64, i64::saturating_add),
                earmarks: marks,
                free,
                gap,
                bank_check: bank_check(f.input, &a.id),
            }
        })
        .collect();
    questions.sort_by(|a: &QuestionOut, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
    (accounts, questions)
}

/// The account's latest "Avl Bal" check, when the bank's figure differed from what joy expected
/// (a later one that agrees clears it).
fn bank_check(input: &PlanInput, account_id: &str) -> Option<BankCheck> {
    let c = input.balance_checks.iter().find(|c| c.account_id == account_id)?;
    let diff = c.bank.saturating_sub(c.expected);
    (diff != 0).then(|| BankCheck { at: c.at.clone(), expected_paise: c.expected, bank_paise: c.bank, diff_paise: diff })
}

/// The goals whose money sits in `a`, as earmarks.
fn goal_marks(f: &EarmarksIn, a: &AccountIn) -> Vec<Earmark> {
    f.goals
        .iter()
        .filter(|g| goal_account(g, &f.input.accounts, f.accts) == Some(a.id.as_str()) && g.saved_paise > 0)
        .map(|g| Earmark { kind: EarmarkKind::of_goal(g.bucket), label: g.name.clone(), paise: g.saved_paise, ref_id: Some(g.id.clone()) })
        .collect()
}

/// The spending pool (every spending account, or every open account when none has a role): the
/// cash figures are worked out over the pool, so its earmarks are laid over its accounts in order,
/// an earmark split across accounts when one runs out. Each account first holds its own goals.
/// A promise that does not fit stays whole on the first account (its gap); a share of what is left
/// always fits, because it was worked out from what the pool holds.
fn pool_marks(f: &EarmarksIn) -> Vec<(String, Vec<Earmark>)> {
    let pool = &f.accts.spend;
    if pool.is_empty() {
        return Vec::new();
    }
    let goals: Vec<Vec<Earmark>> = pool.iter().map(|a| goal_marks(f, a)).collect();
    let mut room: Vec<i64> = pool
        .iter()
        .zip(&goals)
        .map(|(a, g)| a.balance.saturating_sub(g.iter().map(|m| m.paise).fold(0i64, i64::saturating_add)).max(0))
        .collect();
    let (mut before, mut after) = (vec![Vec::new(); pool.len()], vec![Vec::new(); pool.len()]);
    let card = if f.accts.have_reserve() { (EarmarkKind::CardMoneyToMove, "Card money to move") } else { (EarmarkKind::CardMoney, "Card bills") };
    lay(&mut before, &mut room, (EarmarkKind::FixedPayments, "Fixed payments"), f.out.from_spending, false);
    lay(&mut before, &mut room, card, f.card_charge, false);
    // What a tap took out of an account that the bank has not shown leaving: still there, promised.
    for (i, a) in pool.iter().enumerate() {
        let early = f.input.early_pay(&a.id);
        if early > 0 {
            add(&mut before[i], EarmarkKind::EarlyPay, "Next month’s pay", early);
            room[i] = room[i].saturating_sub(early).max(0);
        }
        let tapped = f.input.tapped_from(&a.id);
        if tapped > 0 {
            add(&mut before[i], EarmarkKind::TappedNotSeen, TAPPED_LABEL, tapped);
            room[i] = room[i].saturating_sub(tapped).max(0);
        }
    }
    lay(&mut before, &mut room, (EarmarkKind::SavingsToMove, "Savings to move"), f.cash.alloc_to_move, true);
    lay(&mut before, &mut room, (EarmarkKind::ReserveBills, "Bills savings can't cover"), f.cash.reserve_bills, true);
    lay(&mut after, &mut room, (EarmarkKind::Dates, "Kept for Dates"), f.cash.for_dates, true);
    lay(&mut after, &mut room, (EarmarkKind::LeftToSpend, "Left to spend"), f.cash.safe, true);
    pool.iter()
        .zip(before.into_iter().zip(goals).zip(after))
        .map(|(a, ((b, g), z))| (a.id.clone(), b.into_iter().chain(g).chain(z).collect()))
        .collect()
}

/// Lays `paise` over the accounts' room in order. What does not fit is dropped for a share
/// (`cut`) and put whole on the first account for a promise.
fn lay(out: &mut [Vec<Earmark>], room: &mut [i64], (kind, label): (EarmarkKind, &str), paise: i64, cut: bool) {
    let mut left = paise.max(0);
    for (marks, r) in out.iter_mut().zip(room.iter_mut()) {
        let take = left.min(*r);
        if take > 0 {
            add(marks, kind, label, take);
            *r = r.saturating_sub(take);
            left = left.saturating_sub(take);
        }
    }
    if left > 0 && !cut {
        add(&mut out[0], kind, label, left);
    }
}

fn add(marks: &mut Vec<Earmark>, kind: EarmarkKind, label: &str, paise: i64) {
    match marks.iter_mut().find(|m| m.kind == kind) {
        Some(m) => m.paise = m.paise.saturating_add(paise),
        None => marks.push(Earmark { kind, label: label.into(), paise, ref_id: None }),
    }
}

/// The earmarks of an account outside the spending pool, in their order, before cutting.
fn items_of(f: &EarmarksIn, a: &AccountIn) -> Vec<Item> {
    let (input, accts) = (f.input, f.accts);
    let is = |set: &[&AccountIn]| set.first().is_some_and(|x| x.id == a.id);
    let mut out: Vec<Item> = goal_marks(f, a).into_iter().map(|mark| Item { mark, cut: false }).collect();
    // Money taken back out of envelopes, waiting to move back, sits where the envelopes do.
    if is(&accts.reserve) {
        out.extend(to_move_back(input));
        // The treat jar, and each treat still to move back (Stage 4): promises, never cut.
        out.push(item(EarmarkKind::TreatJar, "Treat jar", f.jar.balance_paise, None, false));
        out.extend(treat_to_move_back(input));
    }
    out.push(item(EarmarkKind::TappedNotSeen, TAPPED_LABEL, input.tapped_from(&a.id), None, false));
    if a.locked {
        let (kind, label) = if a.dates_purpose { (EarmarkKind::Dates, "Kept for Dates") } else { (EarmarkKind::Locked, "Locked") };
        out.push(item(kind, label, a.balance, None, true));
        return out;
    }
    if accts.have_reserve() {
        if a.role == Role::Reserve {
            out.extend(set_asides(input, f.period, f.funds, a));
        }
        if is(&accts.reserve) {
            out.push(item(EarmarkKind::FixedPayments, "Fixed payments", f.out.from_reserve, None, false));
        }
        // The card money already moved for a bill sits where the bill is paid from.
        out.push(item(EarmarkKind::CardMoney, "Card money", card_money_at(input, accts, &a.id), None, false));
    }
    // A wallet kept for a need with a budget (the Rail wallet, S7-T1) holds the rest for it.
    if let Some(category) = a.held_for() {
        let c = input.commitments.iter().find(|c| c.active && c.spread && c.category == category);
        let label = c.map_or_else(|| category.to_string(), |c| c.label.clone());
        out.push(item(EarmarkKind::FixedPayments, label, a.balance, c.map(|c| c.id.clone()), true));
    }
    // An account kept for Dates holds the rest for Dates, after anything it holds as the reserve.
    if a.dates_purpose {
        out.push(item(EarmarkKind::Dates, "Kept for Dates", a.balance, None, true));
    }
    out
}

/// The card money that sits in account `id`: moved to it, or held in it, for the bills it pays.
fn card_money_at(input: &PlanInput, accts: &Accounts, id: &str) -> i64 {
    input
        .cards
        .iter()
        .filter(|c| card_home(c.pay_from.as_deref(), input, accts) == Some(id))
        .map(|c| card_parts(c).0)
        .fold(0i64, i64::saturating_add)
}

/// Where a card's bill is paid from, so where its money is moved to and sits: its pay-from account
/// when that is open, not kept for Dates and not in the spending pool; else the reserve. The move
/// button and the earmark both use this.
pub fn card_home<'a>(pay_from: Option<&str>, input: &'a PlanInput, accts: &Accounts<'a>) -> Option<&'a str> {
    match pay_from.and_then(|id| input.accounts.iter().find(|a| a.id == id && !a.locked && !a.dates_purpose)) {
        Some(a) if !accts.spend.iter().any(|s| s.id == a.id) => Some(a.id.as_str()),
        _ => accts.reserve.first().map(|a| a.id.as_str()),
    }
}

/// Promises stay whole; shares of what is left are cut to it, in order. Zero earmarks are dropped.
fn settle(balance: i64, items: Vec<Item>) -> Vec<Earmark> {
    let promised = items.iter().filter(|i| !i.cut).map(|i| i.mark.paise).fold(0i64, i64::saturating_add);
    let mut left = balance.saturating_sub(promised);
    items
        .into_iter()
        .filter_map(|Item { mut mark, cut }| {
            if cut {
                mark.paise = mark.paise.min(left.max(0));
                left = left.saturating_sub(mark.paise);
            }
            (mark.paise > 0).then_some(mark)
        })
        .collect()
}

fn free_of(a: &AccountIn, marks: &[Earmark]) -> Figure {
    let how = marks.iter().fold(How::new(Term::new(format!("{} balance", a.name), a.balance)), |how, m| how.minus(m.label.clone(), m.paise));
    Figure::of(how.equals("Free"))
}

/// The gap below zero and its causes, and the account's questions replayed.
fn gap_of(f: &EarmarksIn, a: &AccountIn, marks: &[Earmark], free: i64) -> (Option<Gap>, Vec<QuestionOut>) {
    // Money tapped as moved here that the bank has not shown explains the gap first (S2-R47): no
    // withdrawal took it, and no answer is asked about it.
    let tapped = f.input.tapped_to(&a.id).min(free.saturating_neg().max(0));
    // The withdrawals are replayed from free money with that part of the gap set apart.
    let rest = free.saturating_add(tapped);
    let mut asked: Vec<_> = f.input.questions.iter().filter(|q| q.account_id == a.id).collect();
    asked.sort_by(|x, y| (x.on, &x.txn_id).cmp(&(y.on, &y.txn_id)));
    let open = |q: &&super::input::QuestionIn| q.amount.saturating_sub(q.answered.max(0)).max(0);
    // Replay the unanswered withdrawals oldest first, from what was free before all of them.
    let start = asked.iter().map(open).fold(rest, i64::saturating_add);
    let mut running = start;
    let mut questions = Vec::new();
    for q in &asked {
        let unanswered = open(q);
        let before = if unanswered > 0 { running } else { start };
        let after = before.saturating_sub(unanswered);
        let took = after.saturating_neg().max(0).saturating_sub(before.saturating_neg().max(0)).max(0);
        if unanswered > 0 {
            running = after;
        }
        questions.push(QuestionOut {
            txn_id: q.txn_id.clone(),
            account_id: q.account_id.clone(),
            on: q.on,
            merchant: q.merchant.clone(),
            amount_paise: q.amount,
            answered_paise: q.answered,
            free_before_paise: before,
            took_goal_money_paise: took,
            draws: Vec::new(),
            before_answers: Vec::new(),
        });
    }
    // What answered withdrawals' answers could not cover takes what is still short after the
    // unanswered ones, oldest first: that much of the gap stays theirs (S2-R17).
    let mut unclaimed = rest.saturating_neg().max(0).saturating_sub(questions.iter().map(|q| q.took_goal_money_paise).fold(0i64, i64::saturating_add)).max(0);
    // Of that, what is your own money paid from the reserve ("Just spending", S5-R1).
    let mut own = vec![0i64; questions.len()];
    // This period's goes back with the move, so no more of it than the move still has to bring
    // (final review I-1): once the move is made or skipped, a shortfall is short, not on its way.
    let mut to_move = f.cash.alloc_remaining.max(0);
    for (k, (q, out)) in asked.iter().zip(questions.iter_mut()).enumerate() {
        if open(q) == 0 && q.uncovered > 0 {
            let took = q.uncovered.min(unclaimed);
            out.took_goal_money_paise = took;
            own[k] = q.myself_gap.min(took).max(0);
            if q.on >= f.period.start {
                own[k] = own[k].min(to_move);
                to_move -= own[k];
            }
            unclaimed -= took;
        }
    }
    if free >= 0 {
        return (None, questions);
    }
    let short = free.saturating_neg();
    let mut causes: Vec<GapCause> = questions
        .iter()
        .zip(own)
        .filter(|(q, _)| q.took_goal_money_paise > 0)
        .map(|(q, own)| GapCause {
            txn_id: q.txn_id.clone(),
            on: q.on,
            amount_paise: q.amount_paise,
            took_paise: q.took_goal_money_paise,
            tapped: false,
            myself_paise: own,
            // M-9: its pay period ended without it moving back.
            not_moved_back: own > 0 && q.on < f.period.start,
        })
        .collect();
    causes.reverse();
    // No withdrawal took any of it: the account's own debits say where it went.
    if causes.is_empty() && rest < 0 {
        causes = debit_causes(f, a, rest.saturating_neg());
    }
    if tapped > 0 {
        causes.splice(0..0, tapped_causes(f.input, &a.id, tapped));
    }
    let text = gap_text(short, &causes, &what_is_short(marks, short), &a.name, None);
    (Some(Gap { paise: short, causes, text, recent_paise: 0 }), questions)
}

#[path = "earmarks_reserve.rs"]
mod reserve;
pub(crate) use reserve::{owed_short, Owed};
use reserve::{set_asides, to_move_back, treat_to_move_back};

#[path = "earmarks_gap.rs"]
mod gap;
use gap::{debit_causes, gap_text, tapped_causes, what_is_short};
pub(crate) use gap::say_recent_shortfall;

#[cfg(test)]
#[path = "earmarks_tests.rs"]
mod tests;

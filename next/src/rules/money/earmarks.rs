//! Every account's money, earmarked: what each rupee of its balance is for, in order, and what is
//! free. The earmarks plus free add up to the balance exactly; a negative free is a gap, shown with
//! the withdrawals that caused it.
//!
//! * **Reserve:** goals kept there, bills' set-asides, fixed payments it pays before payday, and
//!   the card money already moved there (D1: only the covered part).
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
use super::calendar::short_date;
use super::cash::{card_parts, Cash, Outflows};
use super::goals::GoalPlan;
use super::how::{format_inr, Figure, How, Term};
use super::input::{AccountIn, Accounts, GoalBucket, PlanInput, Role};
use super::period::Period;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EarmarkKind {
    NeedGoal,
    WantGoal,
    BillSetAside,
    FixedPayments,
    CardMoney,
    CardMoneyToMove,
    SavingsToMove,
    Dates,
    LeftToSpend,
    Locked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Earmark {
    pub kind: EarmarkKind,
    pub label: String,
    pub paise: i64,
    /// The goal or commitment it is for.
    pub ref_id: Option<String>,
}

/// A withdrawal that pushed an account below what it promised.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GapCause {
    pub txn_id: String,
    pub on: Date,
    pub amount_paise: i64,
    /// How much of the promised money it took.
    pub took_paise: i64,
}

/// What an account is short of its earmarks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub paise: i64,
    /// Newest first.
    pub causes: Vec<GapCause>,
    /// "₹32,910 on 9 Dec took ₹7,879 of goal money".
    pub text: String,
}

/// The bank's own figure disagreeing with the engine's (filled by the bank-text checks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BankCheck {
    pub at: String,
    pub expected_paise: i64,
    pub bank_paise: i64,
    pub diff_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountEarmarks {
    pub account_id: String,
    pub name: String,
    pub role: Role,
    pub balance_paise: i64,
    /// When the balance was last true (R17).
    pub balance_as_of: Option<String>,
    pub earmarks: Vec<Earmark>,
    /// Balance less every earmark; below zero it is the gap.
    pub free: Figure,
    pub gap: Option<Gap>,
    pub bank_check: Option<BankCheck>,
}

/// A reserve withdrawal waiting for (or with) an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestionOut {
    pub txn_id: String,
    pub account_id: String,
    pub on: Date,
    pub merchant: Option<String>,
    pub amount_paise: i64,
    pub answered_paise: i64,
    /// What the account had free just before it, replaying unanswered withdrawals oldest first.
    pub free_before_paise: i64,
    /// The goal money (or other promised money) it took.
    pub took_goal_money_paise: i64,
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
    let accounts = f
        .input
        .accounts
        .iter()
        .map(|a| {
            let items = items_of(f, a);
            let marks = settle(a.balance, items);
            let free = free_of(a, &marks);
            let (gap, mut qs) = gap_of(f, a, free.paise);
            questions.append(&mut qs);
            AccountEarmarks {
                account_id: a.id.clone(),
                name: a.name.clone(),
                role: a.role,
                balance_paise: a.balance,
                balance_as_of: a.balance_as_of.clone(),
                earmarks: marks,
                free,
                gap,
                bank_check: None,
            }
        })
        .collect();
    questions.sort_by(|a: &QuestionOut, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
    (accounts, questions)
}

/// The earmarks of one account, in their order, before cutting.
fn items_of(f: &EarmarksIn, a: &AccountIn) -> Vec<Item> {
    let (input, accts) = (f.input, f.accts);
    let is = |set: &[&AccountIn]| set.first().is_some_and(|x| x.id == a.id);
    let goals: Vec<Item> = f
        .goals
        .iter()
        .filter(|g| goal_account(g, &input.accounts, accts) == Some(a.id.as_str()) && g.saved_paise > 0)
        .map(|g| {
            let kind = if g.bucket == GoalBucket::Needs { EarmarkKind::NeedGoal } else { EarmarkKind::WantGoal };
            item(kind, g.name.clone(), g.saved_paise, Some(g.id.clone()), false)
        })
        .collect();
    let mut out = Vec::new();
    if is(&accts.spend) {
        out.push(item(EarmarkKind::FixedPayments, "Fixed payments", f.out.from_spending, None, false));
        if accts.have_reserve() {
            out.push(item(EarmarkKind::CardMoneyToMove, "Card money to move", f.card_charge, None, false));
        } else {
            out.push(item(EarmarkKind::CardMoney, "Card bills", f.card_charge, None, false));
        }
        out.push(item(EarmarkKind::SavingsToMove, "Savings to move", f.cash.alloc_to_move, None, true));
        out.extend(goals);
        out.push(item(EarmarkKind::Dates, "Kept for Dates", f.cash.for_dates, None, true));
        out.push(item(EarmarkKind::LeftToSpend, "Left to spend", f.cash.safe, None, true));
        return out;
    }
    out.extend(goals);
    if a.dates_purpose {
        out.push(item(EarmarkKind::Dates, "Kept for Dates", a.balance, None, true));
        return out;
    }
    if a.locked {
        out.push(item(EarmarkKind::Locked, "Locked", a.balance, None, true));
        return out;
    }
    if accts.have_reserve() {
        if a.role == Role::Reserve {
            out.extend(set_asides(f, a));
        }
        if is(&accts.reserve) {
            out.push(item(EarmarkKind::FixedPayments, "Fixed payments", f.out.from_reserve, None, false));
        }
        // The card money already moved for a bill sits where the bill is paid from.
        let covered = input
            .cards
            .iter()
            .filter(|c| card_home(c.pay_from.as_deref(), input, accts) == Some(a.id.as_str()))
            .map(|c| card_parts(c).0)
            .fold(0i64, i64::saturating_add);
        out.push(item(EarmarkKind::CardMoney, "Card money", covered, None, false));
    }
    out
}

/// Where a card's covered money sits: its pay-from account when that is an open account, else the
/// reserve.
fn card_home<'a>(pay_from: Option<&str>, input: &'a PlanInput, accts: &Accounts<'a>) -> Option<&'a str> {
    match pay_from.and_then(|id| input.accounts.iter().find(|a| a.id == id && !a.locked && !a.dates_purpose)) {
        Some(a) if accts.spend.first().is_none_or(|s| s.id != a.id) => Some(a.id.as_str()),
        _ => accts.reserve.first().map(|a| a.id.as_str()),
    }
}

/// The set-asides of the bills paid from `a` that are not due before payday (those are fixed
/// payments), plus money put toward a later due date of the same bill.
fn set_asides(f: &EarmarksIn, a: &AccountIn) -> Vec<Item> {
    f.funds
        .iter()
        .filter(|fund| fund.account_id.as_deref() == Some(a.id.as_str()))
        .filter_map(|fund| {
            let calendar = if fund.due >= f.period.payday1 { fund.saved_paise } else { 0 };
            let later = f
                .input
                .bill_set_asides
                .iter()
                .filter(|s| s.commitment_id == fund.commitment_id && s.due > fund.due)
                .map(|s| s.amount.max(0))
                .fold(0i64, i64::saturating_add);
            let paise = calendar.saturating_add(later);
            (paise > 0).then(|| item(EarmarkKind::BillSetAside, fund.label.clone(), paise, Some(fund.commitment_id.clone()), false))
        })
        .collect()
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
fn gap_of(f: &EarmarksIn, a: &AccountIn, free: i64) -> (Option<Gap>, Vec<QuestionOut>) {
    let mut asked: Vec<_> = f.input.questions.iter().filter(|q| q.account_id == a.id).collect();
    asked.sort_by(|x, y| (x.on, &x.txn_id).cmp(&(y.on, &y.txn_id)));
    let open = |q: &&super::input::QuestionIn| q.amount.saturating_sub(q.answered.max(0)).max(0);
    // Replay the unanswered withdrawals oldest first, from what was free before all of them.
    let start = asked.iter().map(open).fold(free, i64::saturating_add);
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
        });
    }
    if free >= 0 {
        return (None, questions);
    }
    let short = free.saturating_neg();
    let causes: Vec<GapCause> = if asked.is_empty() {
        debit_causes(f, a, short)
    } else {
        let mut c: Vec<GapCause> = questions
            .iter()
            .filter(|q| q.took_goal_money_paise > 0)
            .map(|q| GapCause { txn_id: q.txn_id.clone(), on: q.on, amount_paise: q.amount_paise, took_paise: q.took_goal_money_paise })
            .collect();
        c.reverse();
        c
    };
    let what = if a.role == Role::Reserve { "goal money" } else { "money set aside" };
    let text = gap_text(short, &causes, what);
    (Some(Gap { paise: short, causes, text }), questions)
}

/// Without questions: the account's debits this period, newest first, until they cover the gap.
fn debit_causes(f: &EarmarksIn, a: &AccountIn, short: i64) -> Vec<GapCause> {
    let mut rows: Vec<_> = f
        .input
        .bank_rows
        .iter()
        .filter(|r| r.account_id == a.id && r.debit && !r.pass_through && r.on >= f.period.start && r.on <= f.input.today && r.amount > 0)
        .collect();
    rows.sort_by(|x, y| (y.on, &y.txn_id).cmp(&(x.on, &x.txn_id)));
    let mut left = short;
    let mut out = Vec::new();
    for r in rows {
        if left <= 0 {
            break;
        }
        let took = r.amount.min(left);
        left -= took;
        out.push(GapCause { txn_id: r.txn_id.clone(), on: r.on, amount_paise: r.amount, took_paise: took });
    }
    out
}

fn gap_text(short: i64, causes: &[GapCause], what: &str) -> String {
    if causes.is_empty() {
        return format!("{} short", format_inr(short));
    }
    let mut parts: Vec<String> = causes
        .iter()
        .map(|c| format!("{} on {} took {} of {what}", format_inr(c.amount_paise), short_date(c.on), format_inr(c.took_paise)))
        .collect();
    let explained = causes.iter().map(|c| c.took_paise).fold(0i64, i64::saturating_add);
    if explained < short {
        parts.push(format!("{} more is short from before", format_inr(short - explained)));
    }
    parts.join("; ")
}

#[cfg(test)]
#[path = "earmarks_tests.rs"]
mod tests;

//! Money in: "₹31,000 came into HDFC on 18 Dec. What was it?" (S7-T13).
//!
//! Money that lands in the spending account and nothing explains (not salary, not a move between
//! your own accounts, not a tap, not a CRED pass-through) used to raise the balance and sit,
//! silently, as "held back to fit your allowance". Now it asks, with two answers:
//!
//! * **Save it** (`money_in_save`): the amount joins this month's savings (`budget`: the rest of
//!   savings and the allocation grow by it), so it is held as "Money in to move", the action moves
//!   it to the reserve as an allocation move, and that move fills the goals the way every savings
//!   move does (need goals that are behind first, by priority).
//! * **Spend it** (`money_in_spend`): it is added to this pay period's personal allowance.
//!
//! The answer is the row's category, locked: counted from the period's bank rows, once each. A
//! typed balance that is ₹1,000 or more above what joy expected asks the same question for the gap;
//! answering it types one credit for it ([`GAP_PAYEE`]). Pure.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use time::Date;

use super::autopost::tolerance;
use super::calendar::short_date;
use super::how::format_inr;
use super::input::{BankRow, PlanInput, Role};
use super::questions::{LedgerRow, TRANSFER_DAYS};
use crate::rules::classify::Rail;
use crate::rules::pairing::nearest_pairs;

/// The least that asks: ₹1,000.
pub const MIN_PAISE: i64 = 100_000;
/// The category "Save it" files the row under.
pub const SAVE: &str = "money_in_save";
/// The category "Spend it" files the row under.
pub const SPEND: &str = "money_in_spend";
/// The payee of the credit typed for a balance gap.
pub const GAP_PAYEE: &str = "Money in";
/// How far from a typed money-in row a bank row of its amount is the same money.
pub const SAME_DAYS: i64 = 3;
/// The id of a balance gap's question: `gap:<account>`.
pub const GAP_PREFIX: &str = "gap:";

/// The two answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum MoneyInAnswer {
    Save,
    Spend,
}

impl MoneyInAnswer {
    pub fn category(self) -> &'static str {
        match self {
            Self::Save => SAVE,
            Self::Spend => SPEND,
        }
    }
}

/// One money-in question still open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoneyInIn {
    /// The credit's txn id, or `gap:<account>`.
    pub id: String,
    pub account_id: String,
    pub on: Date,
    pub amount: i64,
}

/// One money-in question as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct MoneyInOut {
    /// What the answer names: the credit's txn id, or `gap:<account>`.
    pub id: String,
    pub account_id: String,
    #[ts(type = "string")]
    pub on: Date,
    pub amount_paise: i64,
    /// "₹31,000 came into HDFC on 18 Dec. What was it?"
    pub text: String,
}

/// What already explains a credit, as the loader read it.
#[derive(Debug, Clone, Default)]
pub struct Explained {
    /// Rows linked to a move or a tap, rows a "Moved to HDFC" answer landed as, and rows whose
    /// category was set by hand (the person already said what it was).
    pub txns: HashSet<String>,
    /// What each pay comes to: a credit about that much is salary.
    pub pay: Vec<i64>,
    /// Typed money-in credits: (account, day, amount). A bank row of the same amount dated from the
    /// period's start to that day + [`SAME_DAYS`] is that money again ([`covers`]), never asked or
    /// counted twice.
    pub typed: Vec<(String, Date, i64)>,
}

/// A typed figure holds everything up to its day: a credit of a typed money-in row's amount dated
/// from the pay period's start (the caller's `from`) to the typed day + [`SAME_DAYS`] is that money.
pub fn covers(typed_on: Date, credit_on: Date) -> bool {
    (credit_on - typed_on).whole_days() <= SAME_DAYS
}

/// About a pay (or the partner's money): salary, not money in.
fn is_pay(pay: &[i64], amount: i64) -> bool {
    pay.iter().any(|&p| p > 0 && (amount - p).abs() <= tolerance(p))
}

/// A category a credit can have and still be unexplained: not filed, or filed only by its wording
/// (a payee in the holder's own name is filed `transfer` as it comes in; that alone is no pair).
fn open_category(c: &str) -> bool {
    matches!(c, "uncategorized" | "transfer" | "income")
}

/// The spending-account credits from `from` to `today` that ask, oldest first: ₹1,000 or more,
/// filed under nothing that explains them, and paired with nothing (an equal debit on another own
/// account within [`TRANSFER_DAYS`], one to one; a CRED pass-through; salary; a typed money-in
/// row of the same amount).
pub fn asked<'a>(rows: &'a [LedgerRow], ex: &Explained, from: Date, today: Date) -> Vec<&'a LedgerRow> {
    let mut credits: Vec<&LedgerRow> = rows
        .iter()
        .filter(|r| {
            !r.debit
                && r.role == Role::Spending
                && r.amount >= MIN_PAISE
                && r.on >= from
                && r.on <= today
                && open_category(&r.category)
                && !matches!(r.rail, Some(Rail::CredPassThrough | Rail::Interest))
                && !ex.txns.contains(&r.txn_id)
                && !is_pay(&ex.pay, r.amount)
                && !ex.typed.iter().any(|(a, on, amount)| *a == r.account_id && *amount == r.amount && covers(*on, r.on))
        })
        .collect();
    credits.sort_by(|a, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
    let fits = |c: &&LedgerRow, d: &LedgerRow| d.debit && d.amount == c.amount && d.account_id != c.account_id;
    let paired: HashSet<usize> = nearest_pairs(&credits, rows, TRANSFER_DAYS, fits, |_, d| (d.on, d.txn_id.clone())).into_iter().map(|(c, _)| c).collect();
    credits.into_iter().enumerate().filter(|(i, _)| !paired.contains(i)).map(|(_, c)| c).collect()
}

/// A typed balance check on a spending account: the day it speaks for, what joy expected, what was typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedCheck {
    pub account_id: String,
    pub on: Date,
    pub expected: i64,
    pub bank: i64,
}

/// The question a typed balance asks: ₹1,000 or more above what joy expected, in this pay period,
/// not about a pay (review I3), and no credit of that amount on the account from `from` to its day
/// + [`SAME_DAYS`] to explain it (review I2).
pub fn gap(check: &TypedCheck, rows: &[LedgerRow], ex: &Explained, from: Date, today: Date) -> Option<MoneyInIn> {
    let gap = check.bank.saturating_sub(check.expected);
    let explained = rows.iter().any(|r| !r.debit && r.account_id == check.account_id && r.amount == gap && r.on >= from && covers(check.on, r.on));
    (gap >= MIN_PAISE && check.on >= from && check.on <= today && !explained && !is_pay(&ex.pay, gap)).then(|| MoneyInIn {
        id: format!("{GAP_PREFIX}{}", check.account_id),
        account_id: check.account_id.clone(),
        on: check.on,
        amount: gap,
    })
}

/// What the spending account's credits from `from` to `to` were said to be: (saved, to spend).
pub fn totals(rows: &[BankRow], from: Date, to: Date) -> (i64, i64) {
    let sum = |cat: &str| {
        rows.iter()
            .filter(|r| !r.debit && r.role == Role::Spending && r.on >= from && r.on <= to && r.category == cat)
            .map(|r| r.amount.max(0))
            .fold(0i64, i64::saturating_add)
    };
    (sum(SAVE), sum(SPEND))
}

/// What of the saved money in is still to move: what was saved less the savings moves made since
/// the first saved credit's day (those moved it; a move before it was the month's own savings).
pub fn to_move(input: &PlanInput, from: Date, saved: i64) -> i64 {
    if saved <= 0 {
        return 0;
    }
    let first = input
        .bank_rows
        .iter()
        .filter(|r| !r.debit && r.role == Role::Spending && r.on >= from && r.on <= input.today && r.category == SAVE)
        .map(|r| r.on)
        .min();
    let Some(first) = first else { return 0 };
    let moved = input.allocation.moves.iter().filter(|m| m.day >= first).map(|m| m.amount.max(0)).fold(0i64, i64::saturating_add);
    saved.saturating_sub(moved).max(0)
}

/// The open questions, worded.
pub fn outs(input: &PlanInput) -> Vec<MoneyInOut> {
    input
        .money_in
        .iter()
        .map(|q| {
            let name = input.accounts.iter().find(|a| a.id == q.account_id).map_or("the spending account", |a| a.name.as_str());
            MoneyInOut {
                id: q.id.clone(),
                account_id: q.account_id.clone(),
                on: q.on,
                amount_paise: q.amount,
                text: format!("{} came into {name} on {}. What was it?", format_inr(q.amount), short_date(q.on)),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "money_in_tests.rs"]
mod tests;

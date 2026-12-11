//! The engine's dated input (a sibling of `input.rs`): what it needs to see an account as it stood
//! at one of its withdrawals (S2-R45), and the taps the bank has shown only part of (S2-R47).
//!
//! An answered withdrawal's draws depend only on the account as it stood just before it: joy's
//! expected balance then (the loader's [`BalanceBefore`], R17), less the earmarks as they stood
//! then. [`PlanInput::as_at`] rebuilds the input as of the withdrawal's day from the dated rows
//! here: goal money from contributions dated on or before it, set-asides made on or before it,
//! card money moved on or before it, and the calendar (fixed payments, bill accruals) of its day.
//! Anything dated after it (a lower real figure, a contribution, a tap, a new earmark) changes
//! nothing there: it lands in today's free money, as a gap or an undated "before" question.
//! Things of the withdrawal's own day count as before it, except the balance, which is by instant.

use time::Date;

use super::input::{BillSetAside, PlanInput};

/// A reserve withdrawal's balance just before it (S2-R45, R17): the last real figure at or before
/// it plus the moves between; with no figure that early, the first figure after it reckoned back
/// through the bank rows between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceBefore {
    pub txn_id: String,
    pub paise: i64,
}

/// Money put toward a goal, with its day (a period's move is dated by the moves that brought it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedContribution {
    pub goal_id: String,
    pub on: Date,
    pub amount: i64,
}

/// Money put toward a bill's due date, with the day it was put there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedSetAside {
    pub commitment_id: String,
    pub due: Date,
    pub made_on: Date,
    pub amount: i64,
}

/// Card money moved (or marked as already there) for one bill, with its day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedCardMove {
    pub card_id: String,
    pub due: Option<Date>,
    pub on: Date,
    pub amount: i64,
}

/// The dated rows behind [`PlanInput::as_at`]. Empty (the default) when a test builds an input by
/// hand: then an answered withdrawal is worked out from today's free money, as before S2-R45.
#[derive(Debug, Clone, Default)]
pub struct DatedIn {
    pub balances: Vec<BalanceBefore>,
    pub contributions: Vec<DatedContribution>,
    pub set_asides: Vec<DatedSetAside>,
    pub card_moves: Vec<DatedCardMove>,
}

/// What of an "I moved" tap the bank has not shown, once it has shown some (S2-R20): the tap's own
/// balance moves gave way, so the rest is in neither balance. It stays earmarked in the account it
/// left ("Tapped, not seen yet") until it is seen or cleared, and the account it went to shows the
/// money its goals were credited with as a gap with that cause (S2-R47).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TappedIn {
    pub move_id: String,
    pub from_account_id: String,
    pub to_account_id: String,
    /// The tap's local day.
    pub on: Date,
    pub paise: i64,
}

/// The label of the earmark and of the gap's cause.
pub const TAPPED_LABEL: &str = "Tapped, not seen yet";

impl PlanInput {
    /// The input as reserve `account_id` stood just before its withdrawal `txn_id` on `on`
    /// (S2-R45): `on` is today, the account holds its balance then, goals hold what was put in by
    /// then (the draws already worked out are all of earlier withdrawals), and set-asides and card
    /// money are what had been put there by then. `None` when the loader gave no balance for it.
    pub fn as_at(&self, txn_id: &str, account_id: &str, on: Date) -> Option<PlanInput> {
        let before = self.dated.balances.iter().find(|b| b.txn_id == txn_id)?.paise;
        let mut at = self.clone();
        at.today = on;
        at.tapped.clear();
        if let Some(a) = at.accounts.iter_mut().find(|a| a.id == account_id) {
            a.balance = before;
        }
        let sum = |it: &mut dyn Iterator<Item = i64>| it.fold(0i64, i64::saturating_add);
        for g in at.goals.iter_mut().chain(at.archived_goals.iter_mut()) {
            let then = sum(&mut self.dated.contributions.iter().filter(|c| c.goal_id == g.id && c.on <= on).map(|c| c.amount));
            g.saved = then;
            g.saved_before = g.saved_before.min(then);
            g.draws.retain(|d| d.on <= on);
        }
        let mut set_asides: Vec<BillSetAside> = Vec::new();
        for s in self.dated.set_asides.iter().filter(|s| s.made_on <= on) {
            match set_asides.iter_mut().find(|x| x.commitment_id == s.commitment_id && x.due == s.due) {
                Some(x) => x.amount = x.amount.saturating_add(s.amount),
                None => set_asides.push(BillSetAside { commitment_id: s.commitment_id.clone(), due: s.due, amount: s.amount }),
            }
        }
        at.bill_set_asides = set_asides;
        for c in &mut at.cards {
            let moved = |due: Option<Date>| sum(&mut self.dated.card_moves.iter().filter(|m| m.card_id == c.card_id && m.due == due && m.on <= on).map(|m| m.amount));
            c.due_covered = moved(c.due_date);
            c.next_covered = moved(c.next_due_date);
        }
        Some(at)
    }

    /// What taps the bank has only partly shown left out of `account_id`'s balance (S2-R47).
    pub fn tapped_from(&self, account_id: &str) -> i64 {
        self.tapped.iter().filter(|t| t.from_account_id == account_id).map(|t| t.paise.max(0)).fold(0i64, i64::saturating_add)
    }

    /// What taps the bank has only partly shown never brought into `account_id` (S2-R47).
    pub fn tapped_to(&self, account_id: &str) -> i64 {
        self.tapped.iter().filter(|t| t.to_account_id == account_id).map(|t| t.paise.max(0)).fold(0i64, i64::saturating_add)
    }
}

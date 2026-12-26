//! One goal-contribution row per monthly move (S3-R37, Stage 4 Task 0). The month's money reaches
//! the reserve in one move or several; each move fills the bills' shares first, then the goals in
//! plan order, each up to this month's share, and savings get the rest. A move's rows are what it
//! added on top of the moves before it, under the plan as it stood when it landed: a withdrawal
//! answered after a move never re-shares it, and a second move never re-shares the first, so an
//! answered withdrawal's draws, worked out from the money moved before it, stay what they were
//! (S2-R45).

use super::budget::Budget;
use super::input::PlanInput;
use super::plan;

/// One counted allocation move of the current pay period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveIn {
    /// `tap:<move_id>` for an "I moved" tap, `txn:<to_txn_id>` for a move made from a reserve credit
    /// (stable across relinks, which recreate bank moves).
    pub move_ref: String,
    /// When the money moved (`…Z`): the tap's `created_at`, or a bank move's credit row's instant.
    pub at: String,
    /// `at`'s local day (S7-T13: a money-in move counts from the credit's day).
    pub day: time::Date,
    pub amount: i64,
}

/// Where a move's money goes beyond the bills' shares.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FillTarget {
    Goal(String),
    /// The treat line (Stage 4): after every goal ordered at or before the last unfinished
    /// safety-net goal, before every other goal (S4-11, F-C4).
    TreatJar,
}

/// What `amount` moved so far fills under budget `b`: the reserve's bills and wants shares first,
/// then what goals put away this period kept (`to_archived`) and what bought goals hold (`frozen`,
/// S2-R28, F-I3), then what the treat jar has already given out, then each goal in plan order up to
/// its share this month, the rest of the jar's line in its place among them. Money a treat spent is
/// the jar's whatever a goal needs since: given to the goal too, one rupee would be in two places.
/// Goals kept in the spending account take no move money, nor do frozen goals (their rows stay as
/// they are). The jar can come twice: what it gets is the sum.
pub fn fill(b: &Budget, amount: i64, to_archived: i64, frozen: &[(String, i64)]) -> Vec<(FillTarget, i64)> {
    let held: i64 = frozen.iter().map(|f| f.1.max(0)).fold(0i64, i64::saturating_add);
    let mut left = amount
        .saturating_sub(b.card_emis_paise)
        .saturating_sub(b.reserve_needs_paise)
        .saturating_sub(b.wants_set_aside_paise)
        .saturating_sub(to_archived)
        .saturating_sub(held)
        .max(0);
    let mut out = Vec::new();
    let committed = b.treat_committed_paise.clamp(0, b.treat_paise.max(0));
    if committed > 0 {
        let give = committed.min(left);
        left -= give;
        out.push((FillTarget::TreatJar, give));
    }
    let line = b.treat_paise - committed;
    for (k, g) in b.goals.iter().enumerate() {
        if k == b.treat_fill_at && line > 0 {
            let give = line.min(left);
            left -= give;
            out.push((FillTarget::TreatJar, give));
        }
        if g.keep || frozen.iter().any(|f| f.0 == g.id) {
            continue;
        }
        let give = g.this_month_paise.max(0).min(left);
        left -= give;
        out.push((FillTarget::Goal(g.id.clone()), give));
    }
    if b.treat_fill_at >= b.goals.len() && line > 0 {
        out.push((FillTarget::TreatJar, line.min(left)));
    }
    out
}

/// One move's share for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveShare {
    pub move_ref: String,
    pub target: FillTarget,
    pub paise: i64,
}

/// Every move's rows: what [`fill`] at its cumulative amount adds on top of the rows of the moves
/// before it, each under the plan as it stood when the move landed: [`PlanInput::as_moved`] when an
/// answer is dated after it, and without saved money in that came after its day (S7-T26), else the
/// plan as it stands. Rows of 0 are left out.
pub fn shares(input: &PlanInput, to_archived: i64, frozen: &[(String, i64)]) -> Vec<MoveShare> {
    shares_with(input, &plan(input).budget, to_archived, frozen)
}

/// [`shares`] with today's budget already worked out (`now`).
pub fn shares_with(input: &PlanInput, now: &Budget, to_archived: i64, frozen: &[(String, i64)]) -> Vec<MoveShare> {
    // S7-T26: saved money in counts from its own day. A move before it is shared without it, so it
    // never takes goal money it did not move (an answered withdrawal between them keeps its draws).
    let saved_after = |r: &super::input::BankRow, day: time::Date| !r.debit && r.role == super::input::Role::Spending && r.category == super::money_in::SAVE && r.on > day;
    let mut out: Vec<MoveShare> = Vec::new();
    // The plan at each move, cached by how many answers and saved money-in rows it leaves out
    // (later moves leave out no more).
    let mut cached: Option<((usize, usize), Budget)> = None;
    let mut before = 0i64;
    for m in &input.allocation.moves {
        let after = |txn: &str| input.dated.instants.iter().any(|w| w.txn_id == txn && w.at > m.at);
        let later = input.answers.iter().filter(|a| after(&a.txn_id)).count();
        let key = (later, input.bank_rows.iter().filter(|r| saved_after(r, m.day)).count());
        let b = if key == (0, 0) {
            now
        } else {
            if cached.as_ref().is_none_or(|c| c.0 != key) {
                let mut then = input.as_moved(&m.at);
                then.bank_rows.retain(|r| !saved_after(r, m.day));
                cached = Some((key, super::plan_unforecast(&then).budget));
            }
            &cached.as_ref().expect("cached").1
        };
        let upto = before.saturating_add(m.amount.max(0));
        // What it adds on top of what the moves before it gave (they may have been shared under a
        // plan without money in that came since), never taking any back, never more than it moved.
        let mut left = m.amount.max(0);
        let earlier = out.len();
        // What the fills of this move so far have used up of each target's earlier rows.
        let mut filled: Vec<(FillTarget, i64)> = Vec::new();
        for (target, paise) in fill(b, upto, to_archived, frozen) {
            // The jar comes twice: its earlier rows come off the first part, then the second.
            let before_it = filled.iter().filter(|u| u.0 == target).map(|u| u.1).fold(0i64, i64::saturating_add);
            let had = out[..earlier].iter().filter(|r| r.target == target).map(|r| r.paise).fold(0i64, i64::saturating_add).saturating_sub(before_it).max(0);
            filled.push((target.clone(), paise));
            let paise = paise.saturating_sub(had).clamp(0, left);
            left -= paise;
            if paise == 0 {
                continue;
            }
            match out[earlier..].iter_mut().find(|r| r.target == target) {
                Some(row) => row.paise = row.paise.saturating_add(paise),
                None => out.push(MoveShare { move_ref: m.move_ref.clone(), target, paise }),
            }
        }
        before = upto;
    }
    out
}

/// Goals kept in the spending account: this month's share, set aside there on payday (ref `keep`).
pub fn keep_shares(b: &Budget) -> Vec<(String, i64)> {
    b.goals.iter().filter(|g| g.keep && g.this_month_paise > 0).map(|g| (g.id.clone(), g.this_month_paise)).collect()
}

/// The moves whose rows are the record (F-C2): an answered withdrawal is dated at or after them
/// (S3-R36: the same second counts as before it), so their rows are never rewritten once written.
pub fn frozen_moves(input: &PlanInput) -> Vec<&str> {
    input
        .allocation
        .moves
        .iter()
        .filter(|m| input.answers.iter().any(|a| input.dated.instants.iter().any(|w| w.txn_id == a.txn_id && w.at >= m.at)))
        .map(|m| m.move_ref.as_str())
        .collect()
}

#[cfg(test)]
#[path = "move_share_tests.rs"]
mod tests;

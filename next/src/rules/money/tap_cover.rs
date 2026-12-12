//! Which bank rows show which "I moved" taps (S3-R6): one pure function over the facts, so the link
//! between taps and the bank can be worked out again from scratch after any write and never drifts.
//!
//! A tap says "I moved ₹X from the spending account to the reserve". The bank shows money moving as
//! rows: a pair (a reserve credit and the spending debit paired with it), a credit alone (its debit
//! not seen yet), or a debit alone (sent to SELF, its credit not seen yet). [`cover`] shares each
//! row's amount across the taps it can be, in this order:
//!
//! 1. **Exact** (S2-R23): a tap nothing has shown yet takes a row of exactly its amount within
//!    `MATCH_DAYS` (a take back's tap: or from the day the take back was made, S3-R33), whole (a pair first; else a credit for its reserve side and a debit for its
//!    spending side). The smaller rows taken before are then nobody's part.
//! 2. **One transfer for a day's taps**: the taps of one day nothing has shown yet (a card's bill
//!    and its spends since are two taps, one transfer) take the smallest pair within `MATCH_DAYS`
//!    that covers them all; what it brings beyond them is its own (S3-R3).
//! 3. **Parts** (S2-R20, S3-R3, S3-R4): taps in (day, created) order, each takes from the rows within
//!    `MATCH_DAYS` of it what it has still not seen, on each side: first the pairs (both sides by
//!    the same share), in (day, order) order; then credits alone, each showing the reserve side for
//!    its amount as a pair does (S3-R9: only the spending side stays unseen, S2-R20), and debits
//!    alone (the spending side) only when they reach what the tap still has to see on that side. A
//!    tap shown in full takes nothing more (S3-R1).
//! 4. **Late rest** (S2-R50 b): a tap the bank has shown part of takes a pair of exactly its unseen
//!    rest from later in the question window.
//!
//! What of a row no tap takes is the row's own: a pair's is its own allocation (savings first,
//! then card money); a credit's waits for its debit (S3-R5); a debit's is nobody's.
//! Pure: no IO, no clock.

use std::collections::HashMap;

use time::Date;

use super::{questions::QUESTION_DAYS, transfers::MATCH_DAYS};

/// An "I moved" tap from `from` (a spending account) to `to` (a reserve).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tap {
    pub id: String,
    /// The local day it was tapped.
    pub day: Date,
    /// Its order within the day: when it was recorded, then its rowid (S3-R10: never its id).
    pub order: String,
    pub amount: i64,
    pub from: String,
    pub to: String,
    /// What rows outside this working showed of it already (the spending side, the reserve side).
    pub held_from: i64,
    pub held_to: i64,
    /// A take back's tap: the day the take back was made (S3-R33). Its money may have moved any day
    /// from then, so it takes rows from that day (no more than `QUESTION_DAYS` before the tap) up
    /// to `MATCH_DAYS` after the tap, as well as within `MATCH_DAYS` of the tap. `None`: within
    /// `MATCH_DAYS` of the tap.
    pub since: Option<Date>,
}

impl Tap {
    /// Whether a row of day `day` is near enough to show this tap (steps 1 to 3).
    fn near_day(&self, day: Date) -> bool {
        if days_apart(day, self.day) <= MATCH_DAYS {
            return true;
        }
        self.since.is_some_and(|since| day >= since && day <= self.day && (self.day - day).whole_days() < QUESTION_DAYS)
    }
}

/// A bank row: a pair, a credit alone or a debit alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The credit's id (a pair or a credit), else the debit's.
    pub id: String,
    /// The reserve the credit went into (`None`: a debit alone).
    pub to: Option<String>,
    /// The spending account the debit left (`None`: a credit alone).
    pub from: Option<String>,
    /// The credit's day (a pair's), else the debit's.
    pub day: Date,
    /// Its order within the day: when it was stored, then its rowid (S3-R10).
    pub order: String,
    pub amount: i64,
    /// What taps outside this working already hold of it.
    pub held: i64,
}

impl Row {
    fn is_pair(&self) -> bool {
        self.to.is_some() && self.from.is_some()
    }
}

/// A tap's share of a row, in paise.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Share {
    pub tap: String,
    pub row: String,
    pub paise: i64,
}

/// What of a tap the bank has not shown, per side, as the working goes.
#[derive(Clone, Copy)]
struct Open {
    from: i64,
    to: i64,
}

fn days_apart(a: Date, b: Date) -> i64 {
    (a - b).whole_days().abs()
}

/// Whether `row` can show money of `tap`: the same accounts on the sides it has.
fn same_way(tap: &Tap, row: &Row) -> bool {
    row.to.as_ref().is_none_or(|to| *to == tap.to) && row.from.as_ref().is_none_or(|from| *from == tap.from)
}

/// What `row` (with `left` of it free) can show of a tap still `open`.
fn fits(row: &Row, left: i64, open: Open) -> i64 {
    let room = match (row.to.is_some(), row.from.is_some()) {
        (true, true) => open.to.min(open.from),
        (true, false) => open.to,
        (false, true) => open.from,
        (false, false) => 0,
    };
    left.min(room).max(0)
}

/// The shares of `rows` each tap of `taps` takes (see the module docs). Neither the order of
/// `taps` nor of `rows` matters: both are put in their own order first.
pub fn cover(taps: &[Tap], rows: &[Row]) -> Vec<Share> {
    let mut taps: Vec<&Tap> = taps.iter().filter(|t| t.amount > 0).collect();
    taps.sort_by(|a, b| (a.day, &a.order, &a.id).cmp(&(b.day, &b.order, &b.id)));
    let mut rows: Vec<&Row> = rows.iter().filter(|r| r.amount > 0).collect();
    rows.sort_by(|a, b| (a.day, &a.order, &a.id).cmp(&(b.day, &b.order, &b.id)));
    let mut left: Vec<i64> = rows.iter().map(|r| (r.amount - r.held.max(0)).max(0)).collect();
    let mut open: Vec<Open> = taps.iter().map(|t| Open { from: (t.amount - t.held_from.max(0)).max(0), to: (t.amount - t.held_to.max(0)).max(0) }).collect();
    let mut out: HashMap<(usize, usize), i64> = HashMap::new();
    let mut take = |ti: usize, ri: usize, paise: i64, left: &mut Vec<i64>, open: &mut Vec<Open>| {
        if paise <= 0 {
            return;
        }
        left[ri] -= paise;
        if rows[ri].to.is_some() {
            open[ti].to -= paise;
        }
        if rows[ri].from.is_some() {
            open[ti].from -= paise;
        }
        *out.entry((ti, ri)).or_default() += paise;
    };

    // 1. Exact: a tap nothing has shown takes a whole row of its amount.
    for (ti, tap) in taps.iter().enumerate() {
        if open[ti].from < tap.amount || open[ti].to < tap.amount {
            continue;
        }
        let exact = |want_to: bool, want_from: bool, left: &[i64]| {
            rows.iter().enumerate().position(|(ri, r)| {
                r.to.is_some() == want_to && r.from.is_some() == want_from && r.amount == tap.amount && left[ri] == r.amount && same_way(tap, r) && tap.near_day(r.day)
            })
        };
        if let Some(ri) = exact(true, true, &left) {
            take(ti, ri, tap.amount, &mut left, &mut open);
            continue;
        }
        if let Some(ri) = exact(true, false, &left) {
            take(ti, ri, tap.amount, &mut left, &mut open);
        }
        if let Some(ri) = exact(false, true, &left) {
            take(ti, ri, tap.amount, &mut left, &mut open);
        }
    }

    // 2. One transfer for a day's taps: the smallest pair that covers all of them.
    let mut done = vec![false; taps.len()];
    for ti in 0..taps.len() {
        if done[ti] {
            continue;
        }
        let tap = taps[ti];
        let group: Vec<usize> = (ti..taps.len())
            .filter(|&tj| {
                let t = taps[tj];
                t.day == tap.day && t.from == tap.from && t.to == tap.to && open[tj].from == t.amount && open[tj].to == t.amount
            })
            .collect();
        for &tj in &group {
            done[tj] = true;
        }
        if group.is_empty() {
            continue;
        }
        let total: i64 = group.iter().map(|&tj| taps[tj].amount).sum();
        let best = rows
            .iter()
            .enumerate()
            .filter(|(ri, r)| r.is_pair() && same_way(tap, r) && tap.near_day(r.day) && left[*ri] >= total)
            .min_by_key(|(ri, r)| (left[*ri] - total, days_apart(r.day, tap.day), r.day, r.order.clone(), r.id.clone()))
            .map(|(ri, _)| ri);
        if let Some(ri) = best {
            for &tj in &group {
                take(tj, ri, taps[tj].amount, &mut left, &mut open);
            }
        }
    }

    // 3. Parts: each tap, in order, takes what it has not seen from the rows around it: the pairs
    // first, then rows alone that reach what it still has to see on their side.
    for (ti, tap) in taps.iter().enumerate() {
        let near = |r: &Row| same_way(tap, r) && tap.near_day(r.day);
        for (ri, row) in rows.iter().enumerate() {
            if row.is_pair() && near(row) {
                let paise = fits(row, left[ri], open[ti]);
                take(ti, ri, paise, &mut left, &mut open);
            }
        }
        for credit_side in [true, false] {
            let alone = |r: &Row| !r.is_pair() && r.to.is_some() == credit_side && near(r);
            let still = if credit_side { open[ti].to } else { open[ti].from };
            let there: i64 = rows.iter().enumerate().filter(|(_, r)| alone(r)).map(|(ri, _)| left[ri]).sum();
            // A credit shows the reserve side for its amount (S3-R9); debits alone only once they
            // reach what the tap still has to see on the spending side.
            if still <= 0 || (!credit_side && there < still) {
                continue;
            }
            for (ri, row) in rows.iter().enumerate() {
                if alone(row) {
                    let paise = fits(row, left[ri], open[ti]);
                    take(ti, ri, paise, &mut left, &mut open);
                }
            }
        }
    }

    // 4. Late rest: a pair of exactly a partly shown tap's rest, later in the question window.
    for (ti, tap) in taps.iter().enumerate() {
        let shown = (tap.amount - open[ti].from).max(tap.amount - open[ti].to);
        let rest = tap.amount - shown;
        if shown <= 0 || rest <= 0 {
            continue;
        }
        let late = rows.iter().enumerate().position(|(ri, r)| {
            let apart = days_apart(r.day, tap.day);
            r.is_pair() && same_way(tap, r) && apart > MATCH_DAYS && apart < QUESTION_DAYS && r.amount == rest && left[ri] == r.amount && fits(r, left[ri], open[ti]) == rest
        });
        if let Some(ri) = late {
            take(ti, ri, rest, &mut left, &mut open);
        }
    }

    let mut shares: Vec<Share> = out.into_iter().map(|((ti, ri), paise)| Share { tap: taps[ti].id.clone(), row: rows[ri].id.clone(), paise }).collect();
    shares.sort();
    shares
}

/// What `shares` show of the tap `tap` on each side: (spending, reserve), with what was held
/// already.
pub fn seen(tap: &Tap, rows: &[Row], shares: &[Share]) -> (i64, i64) {
    let mut from = tap.held_from.max(0);
    let mut to = tap.held_to.max(0);
    for s in shares.iter().filter(|s| s.tap == tap.id) {
        if let Some(r) = rows.iter().find(|r| r.id == s.row) {
            if r.from.is_some() {
                from += s.paise;
            }
            if r.to.is_some() {
                to += s.paise;
            }
        }
    }
    (from, to)
}

/// What a tap of `amount` still stands for, the bank having shown `seen_from` and `seen_to` of it:
/// all of it until the bank shows any, then no more than the bank has shown on either side
/// (S2-R20).
pub fn stands(amount: i64, seen_from: i64, seen_to: i64) -> i64 {
    if seen_from <= 0 && seen_to <= 0 { amount } else { amount.min(seen_from.max(seen_to)) }
}

/// What of `row` no tap holds (its own, when it is a pair).
pub fn own(row: &Row, shares: &[Share]) -> i64 {
    let taken: i64 = shares.iter().filter(|s| s.row == row.id).map(|s| s.paise).sum();
    (row.amount - row.held.max(0) - taken).max(0)
}

#[cfg(test)]
#[path = "tap_cover_tests.rs"]
mod tests;

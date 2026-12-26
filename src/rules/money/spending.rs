//! What counts as spending, which bank lines pay a fixed payment, and the spending allowance split
//! into Personal and Dates. Ported from the old `planner/spend.rs` and `spending_of`, with one
//! change (D3): a fixed payment paid in bits (`spread`) is paid down by debits of its category
//! from **any** own account, plus reserve withdrawals answered as that payment. Only the spending
//! account's debits count against the allowance, as before.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use time::{Date, Duration};

use super::budget::Budget;
use super::calendar::{commitment_dates, day_in_month_offset, month_index};
use super::envelopes::back_from_envelopes;
use super::input::{BankRow, Bucket, CommitmentIn, PlanInput, Role};
use super::period::{scale, Period};
use super::questions::TOP_UP_DAYS;
use crate::rules::alerts::is_spending;
use crate::rules::pairing::{nearest_pairs, Dated};

/// How far from its due day a payment may land and still be that bill.
pub const MATCH_DAYS: i64 = 3;

/// Categories of spending the plan already holds on their own lines (bills, rent, EMIs, fees, the
/// donation commitment, office travel), so a debit filed under one never counts against the
/// allowance: not within its line, and not past it either (an over-run is a need, S7-T1).
pub const PLAN_HELD: [&str; 6] = ["bills", "rent", "emi", "fees", "donation", "office_travel"];

/// The needs with a budget of their own, paid in bits (office travel, S7-T1): held like the rest of
/// [`PLAN_HELD`], but what went on them is still shown as spending in Money › Spending
/// ([`used_on_budgets`]), and a wallet filed under one keeps its money for it.
pub const BUDGETED: [&str; 1] = ["office_travel"];

/// Whether a debit of this category is spending out of the allowance.
pub fn against_allowance(category: &str) -> bool {
    is_spending(category) && !PLAN_HELD.contains(&category)
}

/// Only guards against automatically reclassifying large health payments from a note.
pub const EMERGENCY_PAISE: i64 = 1_000_000;

pub fn is_emergency(category: &str, amount: i64) -> bool {
    category == "health" && amount >= EMERGENCY_PAISE
}

/// Health debits count in full until funding is explicitly recorded, at any amount.
pub(crate) fn counts_against_allowance(r: &BankRow) -> bool {
    r.debit && (r.personal_extra || against_allowance(&r.category))
}

/// What one spending row (not matched to a fixed payment) adds to spending: a debit that counts
/// against the allowance, less what of it paid a spread payment (`covered`); a refund takes off.
/// One rule for the month (`spend_seen`) and the week (`rules::week::week_spent`, S4-R7).
pub(crate) fn spend_amount(r: &BankRow, covered: i64) -> i64 {
    match (r.debit, counts_against_allowance(r)) {
        (true, true) => r.amount.saturating_sub(covered),
        (true, false) => 0,
        (false, _) => r.amount.saturating_neg(),
    }
}

impl Dated for BankRow {
    fn day(&self) -> Date {
        self.on
    }
}

/// Whether a debit with this category can be the payment of a fixed payment: one the plan holds
/// anyway or one nobody tagged yet. A tagged everyday spend is never taken for a bill.
fn can_pay_commitment(category: &str) -> bool {
    (!against_allowance(category) && !BUDGETED.contains(&category)) || matches!(category, "uncategorized" | "other" | "people")
}

/// Which debits pay a fixed payment of one of `spend_accounts`: for each due date in the window,
/// the nearest unused debit of exactly that amount within [`MATCH_DAYS`]. Then, once every exact
/// match is made (so a part never takes another bill's own debit, re-review F-1), a due date still
/// unpaid may be paid by unused debits within [`MATCH_DAYS`] that add up to exactly its amount and
/// are of its kind ([`part_of`]): a SIP taken as several ACH debits. (row, commitment) pairs.
pub fn matched_payments(rows: &[&BankRow], commitments: &[&CommitmentIn], spend_accounts: &[&str], from: Date, to: Date) -> Vec<(usize, usize)> {
    let window = (from - Duration::days(MATCH_DAYS), to + Duration::days(MATCH_DAYS + 1));
    let mine = |c: &CommitmentIn| c.active && c.account_id.as_deref().is_some_and(|a| spend_accounts.contains(&a));
    // Every due date in the window, as (day, commitment), commitment by commitment.
    let dues: Vec<(Date, usize)> = commitments
        .iter()
        .enumerate()
        .filter(|(_, c)| mine(c))
        .flat_map(|(ci, c)| commitment_dates(c, window.0, window.1).into_iter().map(move |due| (due, ci)))
        .collect();
    let exact = |&(_, ci): &(Date, usize), r: &&BankRow| {
        let c = commitments[ci];
        r.debit && !r.personal_extra && can_pay_commitment(&r.category) && r.amount == c.amount && c.account_id.as_deref() == Some(r.account_id.as_str())
    };
    let found = nearest_pairs(&dues, rows, MATCH_DAYS, exact, |_, _| ());
    let mut used: HashSet<usize> = found.iter().map(|&(_, i)| i).collect();
    let mut pairs: Vec<(usize, usize)> = found.iter().map(|&(w, i)| (i, dues[w].1)).collect();
    let paid: HashSet<usize> = found.iter().map(|&(w, _)| w).collect();
    let unpaid = dues.iter().enumerate().filter(|(w, _)| !paid.contains(w)).map(|(_, &(due, ci))| (ci, due));
    for (ci, due) in unpaid {
        let c = commitments[ci];
        let parts: Vec<(usize, i64)> = rows
            .iter()
            .enumerate()
            .filter(|(i, r)| {
                r.debit
                    && !r.personal_extra
                    && part_of(c, &r.category)
                    && r.amount > 0
                    && r.amount < c.amount
                    && !used.contains(i)
                    && c.account_id.as_deref() == Some(r.account_id.as_str())
                    && (r.on - due).whole_days().abs() <= MATCH_DAYS
            })
            .map(|(i, r)| (i, r.amount))
            .collect();
        if let Some(found) = adding_up(&parts, c.amount) {
            for i in found {
                used.insert(i);
                pairs.push((i, ci));
            }
        }
    }
    pairs
}

/// Whether a debit filed `category` can be one part of `c` paid in parts: one of its own category,
/// or, for a payment into savings (a SIP, filed by the bank as investments), an investment. A
/// payment with no category, or an untagged one, is never paid in parts.
fn part_of(c: &CommitmentIn, category: &str) -> bool {
    let own = !c.category.is_empty() && !matches!(c.category.as_str(), "uncategorized" | "other") && category == c.category;
    own || (c.bucket == Bucket::Savings && category == "investments")
}

/// The most debits [`matched_payments`] looks at for one due date paid in parts.
const MAX_PARTS: usize = 12;

/// The first set of `parts` (row, amount), in order, whose amounts add up to exactly `target`; at
/// least two of them. Only the first [`MAX_PARTS`] are tried.
fn adding_up(parts: &[(usize, i64)], target: i64) -> Option<Vec<usize>> {
    fn go(parts: &[(usize, i64)], from: usize, left: i64, chosen: &mut Vec<usize>) -> bool {
        if left == 0 {
            return chosen.len() >= 2;
        }
        for k in from..parts.len() {
            let (i, amount) = parts[k];
            if amount <= left {
                chosen.push(i);
                if go(parts, k + 1, left - amount, chosen) {
                    return true;
                }
                chosen.pop();
            }
        }
        false
    }
    let parts = &parts[..parts.len().min(MAX_PARTS)];
    let mut chosen = Vec::new();
    go(parts, 0, target, &mut chosen).then_some(chosen)
}

/// Whether a debit may be the payment of a fixed payment: a debit of a spread payment's category
/// (any account), or one of exactly a fixed payment's amount, from its account, within
/// [`MATCH_DAYS`] of a due day, whatever it is filed as. Wider than [`spend_seen`]'s matching (it
/// ignores the category, which debit is nearest and the account's role), so a caller that must
/// never turn a paid bill into spending (the note rule, F-C3) can refuse on it, and gets the same
/// answer before and after a statement re-files the row.
pub fn may_pay_fixed(category: &str, account_id: Option<&str>, amount: i64, on: Date, commitments: &[CommitmentIn]) -> bool {
    let window = (on - Duration::days(MATCH_DAYS), on + Duration::days(MATCH_DAYS + 1));
    commitments.iter().filter(|c| c.active).any(|c| {
        if c.spread {
            return !c.category.is_empty() && c.category == category;
        }
        c.amount == amount
            && account_id.is_none_or(|a| c.account_id.as_deref() == Some(a))
            && !commitment_dates(c, window.0, window.1).is_empty()
    })
}

/// Whether a debit may be a payment into an account kept for Dates (a trips RD, `Bucket::Dates`):
/// a fixed payment into one, of exactly this amount, from this account, on any day.
pub fn may_pay_dates_rd(account_id: Option<&str>, amount: i64, commitments: &[CommitmentIn]) -> bool {
    commitments
        .iter()
        .any(|c| c.bucket == Bucket::Dates && c.amount == amount && account_id.is_none_or(|a| c.account_id.as_deref() == Some(a)))
}

/// What the bank rows say about this period.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpendSeen {
    /// Spending against the allowance.
    pub spent: i64,
    /// Fixed payments seen paid (a spread one once its debits reach its amount).
    pub paid: Vec<String>,
    /// For each spread payment: what has paid it so far, never past its amount.
    pub spread_paid: Vec<(String, i64)>,
    /// For each bank row that paid a spread payment: (txn_id, how much of it).
    pub covered: Vec<(String, i64)>,
    /// The bank rows matched to a fixed payment (txn_ids): never spending.
    pub matched: Vec<String>,
    /// The spending account's debits paired with a top-up of a wallet kept for a budget (txn_ids):
    /// moves of your own money, never spending and never used on the budget (S7-T1).
    pub top_ups: Vec<String>,
    /// What left the spending account for a need with a budget of its own ([`BUDGETED`], office
    /// travel) past that budget: it comes out of the savings move, never personal money (S7-T1).
    pub budget_over: i64,
}

impl SpendSeen {
    /// For a spread fixed payment, what has paid it so far this period.
    pub fn spread_of(&self, c: &CommitmentIn) -> Option<i64> {
        (c.spread && !c.id.is_empty()).then(|| self.spread_paid.iter().find(|(id, _)| *id == c.id).map_or(0, |(_, p)| *p))
    }
}

/// Spending and fixed payments seen paid in `[from, to]`. Pass-through rows (CRED pairs) are never
/// counted. A spread payment takes, in order, the withdrawals answered as it, then debits of its
/// category from any own account, oldest first, up to its amount; a debit answered as a bill is
/// counted only through its answer (PF9). Only spending-account debits count against the allowance,
/// and reserve withdrawals answered "Just spending" (S5-R1).
pub fn spend_seen(input: &PlanInput, from: Date, to: Date) -> SpendSeen {
    spend_seen_rows(input, &input.bank_rows, from, to)
}

/// [`spend_seen`] over `bank_rows` in place of the input's own (the week reads a pay period before
/// this one with that period's rows, S4-R9); everything else comes from `input`.
pub fn spend_seen_rows(input: &PlanInput, bank_rows: &[BankRow], from: Date, to: Date) -> SpendSeen {
    let answered: HashSet<&str> = input.answered_bills.iter().map(|a| a.txn_id.as_str()).collect();
    let rows: Vec<&BankRow> = bank_rows
        .iter()
        .filter(|r| !r.pass_through && r.on >= from && r.on <= to && !answered.contains(r.txn_id.as_str()))
        .collect();
    let is_spend_row = |r: &BankRow| r.spends && (r.debit || r.category == "refund");
    let spend_rows: Vec<usize> = (0..rows.len()).filter(|&i| is_spend_row(rows[i])).collect();
    let spend_accounts: Vec<&str> = input.accounts.iter().filter(|a| a.role == Role::Spending).map(|a| a.id.as_str()).collect();

    let single: Vec<&CommitmentIn> = input.commitments.iter().filter(|c| !c.spread).collect();
    let spend_view: Vec<&BankRow> = spend_rows.iter().map(|&i| rows[i]).collect();
    let pairs = matched_payments(&spend_view, &single, &spend_accounts, from, to);
    let matched: HashSet<usize> = pairs.iter().map(|(r, _)| spend_rows[*r]).collect();
    let mut paid: Vec<String> = pairs.into_iter().map(|(_, c)| single[c].id.clone()).collect();

    let mut covered = vec![0i64; rows.len()];
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| (rows[i].on, i));
    let mut spread_paid = Vec::new();
    let mut budget_rows: HashSet<usize> = HashSet::new();
    let top_ups = top_ups_into(input, &rows, &matched);
    for c in input.commitments.iter().filter(|c| c.spread && c.active && !c.id.is_empty()) {
        let owed = (spread_times(c, from, to) as i64).saturating_mul(c.amount);
        let mut got = 0i64;
        for a in input.answered_bills.iter().filter(|a| a.commitment_id == c.id && a.on >= from && a.on <= to) {
            got = got.saturating_add(a.amount.max(0).min(owed.saturating_sub(got).max(0)));
        }
        // The wallets kept for it (S7-T1): a top-up into one pays it; their own fares never do (the
        // top-up already counted). A debit paired as a top-up pays only as that, never also as a
        // debit of its category.
        let wallets: Vec<&str> = input.accounts.iter().filter(|a| !c.category.is_empty() && a.held_for() == Some(c.category.as_str())).map(|a| a.id.as_str()).collect();
        for &i in &order {
            let r = rows[i];
            let fare_from_its_wallet = wallets.contains(&r.account_id.as_str());
            let pays = match top_ups.get(&i) {
                Some(for_category) => !c.category.is_empty() && *for_category == c.category,
                None => !c.category.is_empty() && r.category == c.category && !fare_from_its_wallet,
            };
            if r.personal_extra || matched.contains(&i) || !r.debit || !pays {
                continue;
            }
            if r.role == Role::Spending && BUDGETED.contains(&c.category.as_str()) {
                budget_rows.insert(i);
            }
            if got >= owed {
                continue;
            }
            let take = r.amount.saturating_sub(covered[i]).min(owed.saturating_sub(got)).max(0);
            covered[i] = covered[i].saturating_add(take);
            got = got.saturating_add(take);
        }
        if got >= owed {
            paid.push(c.id.clone());
        }
        spread_paid.push((c.id.clone(), got));
    }

    let spent = spend_rows
        .iter()
        .filter(|i| !matched.contains(i) && !top_ups.contains_key(i))
        .map(|&i| (rows[i], covered[i]))
        .map(|(r, cov)| spend_amount(r, cov))
        .fold(0i64, i64::saturating_add)
        // Reserve withdrawals answered "Just spending" are your own spending too (S5-R1).
        .saturating_add(input.myself_spent(from, to))
        .max(0);
    paid.sort();
    paid.dedup();
    let budget_over = budget_rows.iter().map(|&i| rows[i].amount.saturating_sub(covered[i]).max(0)).fold(0i64, i64::saturating_add);
    let covered = (0..rows.len()).filter(|&i| covered[i] > 0).map(|i| (rows[i].txn_id.clone(), covered[i])).collect();
    let mut matched: Vec<String> = matched.iter().map(|&i| rows[i].txn_id.clone()).collect();
    matched.sort();
    let mut top_ups: Vec<String> = top_ups.keys().map(|&i| rows[i].txn_id.clone()).collect();
    top_ups.sort();
    SpendSeen { spent, paid, spread_paid, covered, matched, top_ups, budget_over }
}

/// Top-ups into the wallets kept for a budget (S7-T1): each credit there filed `transfer` takes a
/// spending account debit of its amount within [`TOP_UP_DAYS`], one to one, nearest first. It looks
/// first among debits filed office travel (a top-up debit filed so by hand stays locked, and ingest
/// never re-files it), and only then among debits filed `transfer` (the one ingest re-filed,
/// `rules::money::questions::top_up_debit`). Never a my-travel or unfiled debit: ingest re-files an
/// unlocked one that is a top-up, so one still filed so is spending (re-review R1). Never a debit a
/// move, a tap or a CRED pair holds, nor one matched to a fixed payment. The debits' indexes in
/// `rows`, each with the budget's category. A debit with no credit (the wallet's text not read
/// yet) pays nothing.
fn top_ups_into(input: &PlanInput, rows: &[&BankRow], matched: &HashSet<usize>) -> HashMap<usize, String> {
    let held: Vec<(&str, &str)> = input.accounts.iter().filter_map(|a| Some((a.id.as_str(), a.held_for()?))).collect();
    let mut out = HashMap::new();
    if held.is_empty() {
        return out;
    }
    let budget_of = |r: &BankRow| held.iter().find(|(id, _)| *id == r.account_id).map(|(_, c)| *c);
    let mut credits: Vec<&BankRow> = rows.iter().copied().filter(|r| !r.debit && r.category == "transfer" && budget_of(r).is_some()).collect();
    let free = |i: usize| {
        let d = rows[i];
        d.debit && d.role == Role::Spending && !d.moved && !d.pass_through && !matched.contains(&i)
    };
    for tier in ["office_travel", "transfer"] {
        let candidates: Vec<usize> = (0..rows.len()).filter(|&i| free(i) && !out.contains_key(&i) && rows[i].category == tier).collect();
        let view: Vec<&BankRow> = candidates.iter().map(|&i| rows[i]).collect();
        let pairs = nearest_pairs(&credits, &view, TOP_UP_DAYS, |c, d| d.amount == c.amount, |_, d| (d.on, d.txn_id.clone()));
        let mut taken = HashSet::new();
        for (c, d) in pairs {
            out.insert(candidates[d], budget_of(credits[c]).unwrap_or_default().to_string());
            taken.insert(c);
        }
        credits = credits.into_iter().enumerate().filter(|(c, _)| !taken.contains(c)).map(|(_, r)| r).collect();
    }
    out
}

/// What went on the needs with a budget of their own ([`BUDGETED`], office travel) from `from` to
/// `to`, by category: (category, paise, rows). Every debit filed under one from an account whose
/// debits are spending (the spending account's rickshaw, the Rail wallet's fares), whether or not
/// it paid the budget down: what was used, less money back filed under it. Never a top-up (that
/// is a move of your own money) and never a pass-through row. Money › Spending shows these beside the allowance's spending (S7-T1).
pub fn used_on_budgets(input: &PlanInput, from: Date, to: Date) -> Vec<(String, i64, i64)> {
    let answered: HashSet<&str> = input.answered_bills.iter().map(|a| a.txn_id.as_str()).collect();
    let top_ups = spend_seen(input, from, to).top_ups;
    let mut by: Vec<(String, i64, i64)> = Vec::new();
    for r in input.bank_rows.iter().filter(|r| {
        r.spends
            && !r.pass_through
            && r.on >= from
            && r.on <= to
            && !r.personal_extra
            && BUDGETED.contains(&r.category.as_str())
            && !answered.contains(r.txn_id.as_str())
            && !top_ups.contains(&r.txn_id)
    }) {
        // Money back filed under the budget (a cancelled ticket) comes off what was used.
        let (paise, rows) = if r.debit { (r.amount, 1) } else { (r.amount.saturating_neg(), 0) };
        match by.iter_mut().find(|c| c.0 == r.category) {
            Some(c) => {
                c.1 = c.1.saturating_add(paise);
                c.2 += rows;
            }
            None => by.push((r.category.clone(), paise, rows)),
        }
    }
    by.retain(|c| c.1 > 0);
    by
}

/// How many times a spread payment falls due in a window from `from` to `to`: its due dates in it,
/// else those in the month from `from` (a pay period's due date may still be ahead), else once —
/// unless it is paused, ended or not started in the month that month ends in (S7-T3: a paused
/// budget, or a one-month budget after its month, takes no debits; before, it took them anyway).
fn spread_times(c: &CommitmentIn, from: Date, to: Date) -> usize {
    let seen = commitment_dates(c, from, to + Duration::days(1)).len();
    if seen > 0 {
        return seen;
    }
    let month_later = day_in_month_offset(from, 1, from.day());
    let ahead = commitment_dates(c, from, month_later).len();
    if ahead > 0 {
        return ahead;
    }
    let mi = month_index(month_later);
    usize::from(c.active && c.in_range(mi) && !c.is_paused(mi))
}

/// What [`spending_of`] counts as spent from `from` to `to`, by category: (category, paise, rows).
/// The same rows and amounts as [`spend_seen`] (including known rows when tracking is incomplete); a
/// reserve withdrawal answered "Just spending" is `from_reserve`, and each card's spending this
/// period (less what paid a want or need it pays) is `cards`. Money > Spending's breakdown shows
/// these, so it never disagrees with the plan (batch A fix round 1).
pub fn spent_by_category(input: &PlanInput, spending: &Spending, from: Date, to: Date) -> Vec<(String, i64, i64)> {
    let mut by: Vec<(String, i64, i64)> = Vec::new();
    let mut add = |category: &str, paise: i64, rows: i64| match by.iter_mut().find(|c| c.0 == category) {
        Some(c) => {
            c.1 = c.1.saturating_add(paise);
            c.2 += rows;
        }
        None => by.push((category.to_string(), paise, rows)),
    };
    if spending.tracked || spending.spent_paise > 0 {
        let seen = spend_seen(input, from, to);
        let answered: HashSet<&str> = input.answered_bills.iter().map(|a| a.txn_id.as_str()).collect();
        for r in &input.bank_rows {
            let spend = r.spends && (r.debit || r.category == "refund");
            if r.pass_through || !spend || r.on < from || r.on > to || answered.contains(r.txn_id.as_str()) || seen.matched.contains(&r.txn_id) || seen.top_ups.contains(&r.txn_id) {
                continue;
            }
            let covered = seen.covered.iter().find(|(t, _)| *t == r.txn_id).map_or(0, |c| c.1);
            let amount = spend_amount(r, covered);
            if amount != 0 {
                add(&r.category, amount, i64::from(amount > 0));
            }
        }
        add("from_reserve", input.myself_spent(from, to), 0);
    }
    for c in &input.cards {
        if let Some(s) = c.spent_this_period {
            add("cards", s.saturating_sub(c.planned_paid).max(0), 0);
        }
    }
    let mut by = net_refunds(by);
    by.retain(|c| c.1 > 0);
    by
}

/// Money › Spending's "Spent" and its categories (S7-T1): the plan's spending against the allowance
/// ([`spent_by_category`], adding up to `spending.spent_paise`) plus what went on the needs with a
/// budget of their own ([`used_on_budgets`]), so the categories add up to the total exactly.
pub fn shown_spent(input: &PlanInput, spending: &Spending, from: Date, to: Date) -> (i64, Vec<(String, i64, i64)>) {
    let mut by = spent_by_category(input, spending, from, to);
    let used = used_on_budgets(input, from, to);
    let total = used.iter().map(|c| c.1).fold(spending.spent_paise, i64::saturating_add);
    by.extend(used);
    (total, by)
}

/// Money back (a refund, a negative line) taken off the categories so they add up to what was spent
/// and no share is over 100% (S6-T12): off the largest category first (ties by name), each down to
/// nothing at most. The negative lines go; a category brought to nothing is left at 0 here, and
/// `spent_by_category` then drops it with the other empty ones.
pub(crate) fn net_refunds(by: Vec<(String, i64, i64)>) -> Vec<(String, i64, i64)> {
    let mut back: i64 = by.iter().filter(|c| c.1 < 0).map(|c| c.1).fold(0i64, i64::saturating_sub);
    let mut out: Vec<(String, i64, i64)> = by.into_iter().filter(|c| c.1 >= 0).collect();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by(|&a, &b| out[b].1.cmp(&out[a].1).then_with(|| out[a].0.cmp(&out[b].0)));
    for i in order {
        if back == 0 {
            break;
        }
        let take = back.min(out[i].1);
        out[i].1 -= take;
        back -= take;
    }
    out
}

/// One spread payment and what has paid it so far this period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SpreadPaid {
    pub commitment_id: String,
    pub paid_paise: i64,
}

/// Spending so far this period against the spending allowance.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Spending {
    /// False for incomplete coverage. `spent_paise` still includes known activity.
    pub tracked: bool,
    pub spent_paise: i64,
    /// Allowance assumed used before tracking started, at an even pace.
    pub before_tracking_paise: i64,
    pub allowance_paise: i64,
    /// Personal left plus Dates left, each counted from zero.
    pub left_paise: i64,
    pub overspend_paise: i64,
    /// The allowance less your share of Dates and want goals (skipped needs added back).
    pub personal_allowance_paise: i64,
    pub personal_left_paise: i64,
    /// The Dates part, when you share Dates.
    pub dates: Option<DatesSpending>,
    /// Fixed payments seen paid this period.
    pub paid_commitments: Vec<String>,
    /// Spread payments and what has paid them so far.
    pub spread_paid: Vec<SpreadPaid>,
}

/// The Dates part of the allowance: your share of the Dates budget plus the partner's spending
/// money, less what has gone on dates. `left_paise` is negative when dates went over.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct DatesSpending {
    pub allowance_paise: i64,
    pub spent_paise: i64,
    pub left_paise: i64,
}

/// The Dates part of the allowance this month: (your share, everything for Dates less what goes
/// into a Dates RD). `None` without Dates.
pub fn dates_allowance(input: &PlanInput) -> Option<(i64, i64)> {
    let d = input.dates?;
    let yours = d.budget.saturating_sub(d.partner_covers).max(0);
    Some((yours, yours.saturating_add(input.partner.available()).saturating_sub(input.dates_saving_now()).max(0).saturating_add(d.carry.max(0))))
}

/// The spending allowance, split into Personal and Dates when you share Dates: actual spend when
/// known, else an even pace over the period. Neither part going over eats the other.
pub fn spending_of(input: &PlanInput, period: &Period, budget: &Budget, seen: &SpendSeen, wants_in_period: i64) -> Spending {
    let allowance = budget.spending_paise;
    let wants_listed = budget.wants_listed_paise;
    let cards = &input.cards;
    let bank_spent = seen.spent;
    // With no cards, the bank's own debits are the whole picture once there are any.
    let tracked = if cards.is_empty() { bank_spent > 0 || input.groceries.advanced_paise > 0 || input.groceries.restored_paise > 0 } else { cards.iter().all(|c| c.spent_this_period.is_some()) };
    // What a card's spending paid of a want or need it pays was planned: not Myself's (S6-R1).
    let card_spent = cards.iter().filter_map(|c| c.spent_this_period.map(|s| s.saturating_sub(c.planned_paid).max(0))).fold(0i64, i64::saturating_add);
    let spent = card_spent.saturating_add(bank_spent.max(0));

    let split = dates_allowance(input);
    let personal = match split {
        Some((yours, _)) => allowance.saturating_sub(input.partner.spending()).saturating_sub(yours).saturating_sub(input.partner.fronted()),
        None => allowance,
    }
    .saturating_sub(budget.wants_goals_paise)
    .max(0);
    // Taken back out of envelopes and moved to the spending account this period (S3-R14): it is
    // personal money again, all of it now (it arrived in the period, so none of it is "before
    // tracking", and it is not paced over the period).
    // And treats moved from the jar this period (S4-18): the same rule.
    // And money that came in this period to spend (S7-T13): the same rule.
    let back = back_from_envelopes(input, period.start).saturating_add(super::treat_jar::treat_back(input, period.start)).saturating_add(budget.money_in_spent_paise).saturating_add(input.rollover.keep).saturating_add(input.groceries.delta());
    let dates = split.map(|(_, all)| {
        let spent = input.dates.map_or(0, |d| d.spent.max(0));
        DatesSpending { allowance_paise: all, spent_paise: spent, left_paise: all.saturating_sub(spent) }
    });
    // One label per payment: Myself is your payments that are not a date's. What dates cost never
    // comes into it, so linking one paid for last month can't hand money back.
    let personal_spent = spent.saturating_sub(input.dates.map_or(0, |d| d.own_paid.max(0))).max(0);

    let before_tracking = match (tracked, cards.iter().filter_map(|c| c.tracked_since).min()) {
        (true, Some(b)) => scale(personal, (b - period.start).whole_days().clamp(0, period.days_total), period.days_total),
        _ => 0,
    };
    // A missing card can't erase purchases we already saw. Use the more conservative
    // remainder, without counting those purchases again on top of the estimated pace.
    let known = personal.saturating_sub(wants_listed).saturating_sub(before_tracking).saturating_sub(personal_spent).saturating_add(back);
    let personal_raw = if tracked {
        known
    } else {
        let paced = period.prorate(personal).saturating_sub(wants_in_period).saturating_add(back);
        if personal_spent > 0 { paced.min(known) } else { paced }
    };
    let personal_left = personal_raw.max(0);
    let dates_left = dates.map_or(0, |d| d.left_paise.max(0));
    let overspend = if tracked || personal_spent > 0 { known.saturating_neg().max(0) } else { 0 }
        .saturating_add(dates.map_or(0, |d| d.left_paise.saturating_neg().max(0)));
    Spending {
        tracked,
        spent_paise: spent,
        before_tracking_paise: before_tracking,
        allowance_paise: allowance,
        left_paise: personal_left.saturating_add(dates_left),
        overspend_paise: overspend,
        personal_allowance_paise: personal.saturating_add(back),
        personal_left_paise: personal_left,
        dates,
        paid_commitments: {
            let mut paid = seen.paid.clone();
            paid.extend(cards.iter().flat_map(|c| c.paid_payments.iter().cloned()));
            paid.sort();
            paid.dedup();
            paid
        },
        spread_paid: seen.spread_paid.iter().map(|(id, p)| SpreadPaid { commitment_id: id.clone(), paid_paise: *p }).collect(),
    }
}

#[cfg(test)]
#[path = "spending_tests.rs"]
mod tests;

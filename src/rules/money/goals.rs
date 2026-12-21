//! Goals: an emergency fund, insurance, a pair of shoes. Needs are filled from the savings left
//! after the SIP strictly by priority; wants take a monthly amount out of the spending allowance.
//! A need that can't make its date says what would fix it. Ported from the old `planner/goals.rs`.
//!
//! New in Stage 2: draws. An answered reserve withdrawal can take money out of a goal
//! (`GoalIn::draws`). Saved is then contributions less draws; the goal refills at the monthly
//! amount it had when the withdrawal was answered, so a dated goal's date moves later by
//! `ceil(draw / refill)` months for each draw, and the goal says when it is "back on track":
//! project only the outstanding amount from this month, after dated contributions.
//! Pure: amounts and dates in, a plan out.

use serde::Serialize;
use time::Date;

use super::calendar::{add_months, clamped, first_of_month, month_index, short_month};
use super::envelopes;
use super::how::format_inr;
use super::input::{GoalBucket, GoalIn};
use crate::validate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    Done,
    OnTrack,
    Behind,
    /// No deadline: fills from what's left.
    Open,
    /// Skipped this month: nothing goes in, and its date moved a month later.
    Skipped,
    /// A need further down the list: its turn comes once the ones above it are full. A want with
    /// no date: it starts once it has one.
    Waiting,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct GoalPlan {
    /// Preserve the deadline including extensions from replayed draws when forecasting.
    #[serde(skip)]
    pub(super) effective_deadline: Option<Date>,
    pub id: String,
    pub name: String,
    pub bucket: GoalBucket,
    pub target_paise: i64,
    /// Contributions less draws.
    pub saved_paise: i64,
    /// What this month's move puts towards it: from savings for a need, from the spending
    /// allowance for a want.
    pub this_month_paise: i64,
    /// What it needs each month from now to make its (effective) date.
    pub needs_monthly_paise: i64,
    pub months_left: i64,
    pub status: GoalStatus,
    /// Fully saved and something to buy: take it out of the reserve and buy it.
    pub ready: bool,
    /// For a goal that's behind: the month it would be reached at this month's pace.
    #[ts(type = "string | null")]
    pub reached_by: Option<Date>,
    /// For a goal that's behind or drawn on: what to do about it, plainly.
    pub fixes: Vec<String>,
    /// Skipped this month. Needs stay in savings and wants return to the allowance.
    pub skipped_paise: i64,
    /// Its money stays in the spending account (set aside there) instead of moving to the reserve.
    pub keep: bool,
    /// The account it is kept in.
    pub account_id: Option<String>,
    /// Taken out by answered withdrawals: never more than the goal held.
    pub drawn_paise: i64,
    /// What withdrawals asked of this goal beyond what it held (for the plan's dip order).
    pub untaken_paise: i64,
    /// The date it is planned to be reached: its own date, moved later by its draws' refill months.
    #[ts(type = "string | null")]
    pub ready_by: Option<Date>,
    /// After a draw: the first of the month it is whole again at its refill pace, while that is
    /// still ahead.
    #[ts(type = "string | null")]
    pub back_on_track_by: Option<Date>,
    // Explicitly chosen withdrawals only. Emergency is always protected.
    pub protected: bool,
    pub emergency: bool,
    // Outstanding principal of draws, net of actual later contributions.
    pub refill_left_paise: i64,
    #[serde(skip)]
    pub(super) schedule: Vec<(i32, i64)>,
}

/// Whole months from `today` to `by`, counting the current month (so a goal due this month has 1).
pub fn months_until(today: Date, by: Date) -> i64 {
    let m = i64::from(by.year() - today.year()) * 12 + (i64::from(by.month() as u8) - i64::from(today.month() as u8));
    (m + 1).max(1)
}

/// `today` moved `months` forward. Callers keep `months` within `validate::MAX_MONTHS`.
fn add(today: Date, months: i64) -> Date {
    let (y, m) = add_months(today.year(), today.month(), months as i32);
    clamped(y, m, today.day())
}

/// Ceiling division that cannot overflow: ceil(r / m) = (r - 1) / m + 1, for r >= 1, m >= 1.
pub(crate) fn per_month(remaining: i64, months: i64) -> i64 {
    if remaining <= 0 { 0 } else { (remaining - 1) / months.max(1) + 1 }
}

/// What a goal's draws took. A draw takes at most what the goal holds (S2-R5: saved money never
/// goes below zero): draws are taken oldest first up to `max(saved, 0)`, and only what was taken
/// counts for `drawn_paise` and the refill months. The rest is `untaken`, for the plan's dip order
/// to put elsewhere.
struct Drawn {
    /// Taken from `saved`.
    total: i64,
    /// Taken from `saved_before` (the same draws, capped at what was there before this period).
    before: i64,
    /// Asked of this goal beyond what it held.
    untaken: i64,
    refill_months: i64,
    unpaced: bool,
    /// Each draw that took money, oldest first: what it took and its refill pace a month.
    taken: Vec<(i64, i64)>,
}

fn drawn(g: &GoalIn) -> Drawn {
    let mut draws: Vec<_> = g.draws.iter().filter(|d| d.amount > 0).collect();
    draws.sort_by(|a, b| (a.on, &a.at).cmp(&(b.on, &b.at)));
    let asked = draws.iter().map(|d| d.amount).fold(0i64, i64::saturating_add);
    let mut room = g.saved.max(0);
    let (mut total, mut refill_months, mut unpaced) = (0i64, 0i64, false);
    let mut taken = Vec::new();
    for d in draws {
        let took = d.amount.min(room);
        if took <= 0 {
            break;
        }
        room -= took;
        total = total.saturating_add(took);
        taken.push((took, d.refill_monthly));
        if d.refill_monthly > 0 {
            refill_months = refill_months.saturating_add(per_month(took, d.refill_monthly));
        } else {
            unpaced = true;
        }
    }
    Drawn {
        total,
        before: asked.min(g.saved_before.max(0)),
        untaken: asked.saturating_sub(total),
        refill_months: refill_months.min(validate::MAX_MONTHS),
        unpaced,
        taken,
    }
}

/// A draw took money out of the goal with no refill pace, so it can't say when it is whole again.
pub(crate) fn unpaced(g: &GoalIn) -> bool {
    drawn(g).unpaced
}

/// What a goal's draws refill each month at their paces (S5-R6): month index and amount, from
/// this month on. Draws refill one after another, oldest first, each at its own pace for
/// the [`per_month`] months that [`back_on_track`] counts; a draw's last month takes the rest. Empty
/// when a draw has no pace (it can't say when).
pub(crate) fn refills(g: &GoalIn, today: Date) -> Vec<(i32, i64)> {
    let d = drawn(g);
    if d.unpaced {
        return Vec::new();
    }
    let end = month_index(today).saturating_add(d.refill_months as i32);
    let mut month = month_index(today);
    let mut out = Vec::new();
    for (took, pace) in d.taken {
        let mut left = took;
        while left > 0 && month < end {
            let paise = left.min(pace);
            out.push((month, paise));
            left -= paise;
            month += 1;
        }
    }
    out
}

/// One goal on its way through [`goal_plan`]: its draws, effective date, what it still needs and
/// its pace a month.
struct Row<'a> {
    g: &'a GoalIn,
    d: Drawn,
    by: Option<Date>,
    remaining: i64,
    months_left: i64,
    pace: i64,
}

/// Every goal in plan order (needs before wants, by priority, dated before undated, by date).
fn rows(goals: &[GoalIn], today: Date) -> Vec<Row<'_>> {
    let mut order: Vec<&GoalIn> = goals.iter().collect();
    // A skipped goal keeps its place: it is ordered by its date before the skip (S2-R29).
    let date_of = |g: &GoalIn| if g.skipped { g.by.map(|by| add(by, -1)) } else { g.by };
    order.sort_by_key(|g| (g.bucket == GoalBucket::Wants, g.priority, g.by.is_none(), date_of(g)));
    order
        .into_iter()
        .map(|g| {
            let d = drawn(g);
            let by = g.by.map(|by| add(by, d.refill_months));
            // S2-R29: skipping moved its date a month later, but in the period it is skipped its
            // share is worked out at the date before the skip, so no other goal gets more.
            let share_by = if g.skipped { by.map(|by| add(by, -1)) } else { by };
            let remaining = g.target.saturating_sub(g.saved_before.saturating_sub(d.before)).max(0);
            let months_left = share_by.map_or(0, |by| months_until(today, by));
            let pace = if by.is_some() { per_month(remaining, months_left) } else { 0 };
            Row { g, d, by, remaining, months_left, pace }
        })
        .collect()
}

/// Pass one: each dated need its monthly share, by priority, out of `left` (lowered by each).
fn pass_one(rows: &[Row], left: &mut i64) -> Vec<i64> {
    rows.iter()
        .map(|r| {
            let share = match (r.g.bucket, r.g.bought) {
                // S2-R28: bought this period: what was already moved for it, and no more.
                (GoalBucket::Needs, true) => r.g.moved_this_period().max(0).min(*left),
                (GoalBucket::Needs, false) => r.pace.min(*left),
                (GoalBucket::Wants, _) => 0,
            };
            *left -= share;
            share
        })
        .collect()
}

/// One goal as the treat line sees it (F-C4): in plan order, with its pass-one share on the
/// savings given, what it still needs this month beyond it, and whether it is done or dated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstPass {
    pub id: String,
    pub need: bool,
    pub safety_net: bool,
    pub done: bool,
    pub dated: bool,
    pub first: i64,
    /// What it still needs beyond `first` (pass two's most).
    pub more: i64,
}

/// [`goal_plan`]'s order and pass one alone, on `savings` (F-C4).
pub fn first_pass(goals: &[GoalIn], savings: i64, today: Date) -> Vec<FirstPass> {
    let rows = rows(goals, today);
    let mut left = savings.max(0);
    let first = pass_one(&rows, &mut left);
    rows.iter()
        .zip(first)
        .map(|(r, first)| FirstPass {
            id: r.g.id.clone(),
            need: r.g.bucket == GoalBucket::Needs,
            safety_net: r.g.safety_net,
            done: r.g.saved.saturating_sub(r.d.total) >= r.g.target,
            dated: r.by.is_some(),
            first,
            more: if r.g.bucket == GoalBucket::Needs && !r.g.bought { r.remaining.saturating_sub(first).max(0) } else { 0 },
        })
        .collect()
}

/// This month for every goal. Needs share `savings` (this month's savings after the SIP) in two
/// passes: first each dated need gets its monthly share in priority order (so an early goal can't
/// starve a later one that has a date to keep), then what is left goes strictly by priority, the
/// first taking all it still needs before the next gets anything. Wants (envelopes) each take their
/// set monthly amount, or what is left to save spread over the months to their date, out of the
/// spending allowance ([`envelopes::want_share`]). All arithmetic
/// saturates, so an absurd target can't wrap into negative money.
pub fn goal_plan(goals: &[GoalIn], savings: i64, today: Date) -> Vec<GoalPlan> {
    let rows = rows(goals, today);
    let mut left = savings.max(0);
    let first = pass_one(&rows, &mut left);
    let mut out = Vec::new();
    for (Row { g, d, by, remaining, months_left, pace }, first) in rows.into_iter().zip(first) {
        let saved = g.saved.saturating_sub(d.total);
        let done = saved >= g.target;
        let (mut give, needs, mut status) = match g.bucket {
            GoalBucket::Wants => envelopes::want_share(g, by.is_some(), remaining, pace, done),
            GoalBucket::Needs if g.bought => (first, pace, if done { GoalStatus::Done } else if by.is_some() { GoalStatus::OnTrack } else { GoalStatus::Open }),
            GoalBucket::Needs => {
                // Pass two: what is left, strictly by priority.
                let more = (remaining - first).min(left);
                left -= more;
                let give = first + more;
                let status = if done {
                    GoalStatus::Done
                } else if by.is_some() {
                    if give >= pace { GoalStatus::OnTrack } else { GoalStatus::Behind }
                } else if give > 0 {
                    GoalStatus::Open
                } else {
                    GoalStatus::Waiting
                };
                (give, pace, status)
            }
        };
        // Skipped: worked out as usual so the goals after it get no more than they would have,
        // then given back. A want paused after the month's move keeps what was moved (E2): the
        // budget is unchanged, and the money comes back only through its take back.
        let moved = g.moved_this_period();
        let skipped_paise = if g.skipped && status != GoalStatus::Done {
            status = GoalStatus::Skipped;
            if g.bucket == GoalBucket::Wants && moved > 0 {
                give = moved;
                0
            } else {
                std::mem::take(&mut give)
            }
        } else {
            0
        };
        let mut reached_by = None;
        let mut fixes = Vec::new();
        if status == GoalStatus::Behind {
            if give > 0 {
                // Months from now at this pace; `remaining >= 1` here, so this is at least 1.
                let months_away = (remaining - 1) / give;
                if months_away <= validate::MAX_MONTHS {
                    let when = add(today, months_away);
                    reached_by = Some(when);
                    fixes.push(format!("Move the date to {}", short_month(when)));
                }
            }
            fixes.push(format!("Put in {} more a month", format_inr(needs - give)));
            fixes.push("Move it higher in the list".to_string());
        }
        let back_on_track_by = back_on_track(&d, done, today);
        if d.total > 0 && d.unpaced && !done {
            fixes.push("Refills once the goals above it are full".to_string());
        }
        out.push(GoalPlan {
            effective_deadline: by,
            id: g.id.clone(),
            name: g.name.clone(),
            bucket: g.bucket,
            target_paise: g.target,
            saved_paise: saved,
            this_month_paise: give,
            needs_monthly_paise: needs,
            months_left,
            status,
            ready: done && g.to_buy && g.target > 0,
            reached_by,
            fixes,
            skipped_paise,
            // E1 (F-I1): an envelope's money is in the reserve, whatever its hold or account, so
            // every caller of `goal_account` (earmarks, draws, spare money, Safe to Spend, the
            // budget's kept money, the order, the goal sync) agrees on where it is.
            keep: g.keep && g.bucket == GoalBucket::Needs,
            account_id: g.account_id.clone().filter(|_| g.bucket == GoalBucket::Needs),
            drawn_paise: d.total,
            protected: g.bucket == GoalBucket::Needs && (!g.to_buy || g.safety_net),
            emergency: g.bucket == GoalBucket::Needs && !g.to_buy,
            refill_left_paise: d.total.min(g.target.saturating_sub(saved).max(0)),
            schedule: Vec::new(),
            untaken_paise: d.untaken,
            ready_by: match (g.bucket, g.monthly) {
                (GoalBucket::Wants, Some(m)) if m > 0 => {
                    // What it holds after this period's take backs (F-C1): the ready month says
                    // where the money really is.
                    let held = g.saved_before.saturating_sub(d.before).saturating_sub(g.taken_back);
                    envelopes::ready_month(g.target, held, m, today, g.skipped)
                }
                _ => by,
            },
            back_on_track_by,
        });
    }
    out
}

/// Project from today. The budget then credits dated deposits before reporting this date.
fn back_on_track(d: &Drawn, done: bool, today: Date) -> Option<Date> {
    if done || d.unpaced || d.refill_months == 0 {
        return None;
    }
    Some(first_of_month(month_index(today).saturating_add(d.refill_months as i32)))
}

/// Replay only contributions made after each withdrawal. Each credit can
/// restore at most one rupee per rupee, oldest outstanding withdrawal first.
/// Historical draws remain intact for ledger accounting and deadline shifts.
pub(super) fn apply_refills(i: &super::input::PlanInput, plans: &mut [GoalPlan]) {
    for p in plans.iter_mut().filter(|p| p.drawn_paise > 0) {
        let Some(raw) = i.goals.iter().find(|g| g.id == p.id) else {
            continue;
        };
        let mut open = raw.clone();
        open.draws.sort_by(|a, b| (a.on, &a.at).cmp(&(b.on, &b.at)));
        let mut available = p.drawn_paise;
        for d in &mut open.draws {
            d.amount = d.amount.clamp(0, available);
            available -= d.amount;
        }
        let mut credits: Vec<_> = i
            .dated
            .contributions
            .iter()
            .filter(|c| c.goal_id == p.id && c.amount > 0 && c.on <= i.today)
            .collect();
        credits.sort_by_key(|c| (c.on, &c.at));
        for c in credits {
            let mut left = c.amount;
            for d in &mut open.draws {
                if d.on < c.on || (d.on == c.on && d.at.as_ref().zip(c.at.as_ref()).is_some_and(|(a, b)| a < b)) {
                    let paid = d.amount.min(left);
                    left -= paid;
                    d.amount -= paid;
                    if left == 0 {
                        break;
                    }
                }
            }
        }
        let mut room = p.refill_left_paise;
        for d in &mut open.draws {
            d.amount = d.amount.min(room);
            room -= d.amount;
        }
        p.refill_left_paise -= room;
        p.schedule = refills(&open, i.today);
        if p.refill_left_paise == 0 || !p.schedule.is_empty() {
            p.fixes.retain(|fix| fix != "Refills once the goals above it are full");
        }
        p.back_on_track_by = p.schedule.last().map(|(m, _)| first_of_month(m + 1));
    }
}

/// How many months of costs the savings cover (one decimal, in tenths: 42 = 4.2 months).
pub fn months_covered_tenths(savings: i64, monthly_costs: i64) -> Option<i64> {
    (monthly_costs > 0).then(|| (i128::from(savings.max(0)) * 10 / i128::from(monthly_costs)).min(i128::from(i64::MAX)) as i64)
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod tests;

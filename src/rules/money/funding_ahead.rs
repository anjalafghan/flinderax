//! When each goal is projected to be fully funded, and how a funding gap closes (ruling
//! `2026-12-21-funded-money.md`).
//!
//! The walk is `ahead::periods`: the engine's own `budget()` month after month, so income, fixed
//! payments, the SIP, card EMIs, yearly bills' shares, goal priorities (a goal that fills hands its
//! share to the next), scheduled skips and repeating goals all hold as they do in the plan. Each
//! period starts with what the goals held after the last one's move.
//!
//! A gap is what an account holds less than it promises. Moves into the reserve that the goals do
//! not take (plain savings, a skipped need's share, "Just spending" moved back) arrive unearmarked
//! and close the reserve's gap; nothing else does on its own (a goal's share raises its saved money
//! and the balance alike). Each period the account's allocations are funded again in tier order
//! (`funding::waterfall`) from what it then holds, so a goal is fully funded once its saved money
//! reaches the target *and* the gap no longer falls on it.
//!
//! Assumes scheduled pay arrives and affordable moves are made. It holds the account's other
//! promises (card money, set-asides, the treat jar) at today's figures: a yearly bill's share moves
//! in and is paid out again, leaving the gap where it was. Pure: no record changes.

use serde::Serialize;
use time::Date;

use super::ahead::periods;
use super::budget::{budget, period_money_month, Budget};
use super::calendar::{first_of_month, month_index, short_month};
use super::earmarks::goal_account;
use super::funding::{Claim, GoalForecast, GoalOutlook};
use super::goals::{GoalPlan, GoalStatus};
use super::how::format_inr;
use super::input::{Accounts, GoalBucket, PlanInput};
use super::period::Period;
use super::Plan;

/// How many pay periods after the current one the forecast looks (5 years).
pub const FORECAST_MONTHS: usize = 60;

/// Lowering a goal's saved money to what is really there (a negative contribution the owner makes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GapReduce {
    pub goal_id: String,
    pub name: String,
    pub paise: i64,
}

/// One goal's projected fully-funded month in each way of closing a gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GapImpact {
    pub goal_id: String,
    pub name: String,
    /// Closing it from monthly savings (nothing done).
    #[ts(type = "string | null")]
    pub as_is: Option<Date>,
    /// Moving the whole gap in now.
    #[ts(type = "string | null")]
    pub after_transfer: Option<Date>,
    /// Lowering the goals in `reduce` now.
    #[ts(type = "string | null")]
    pub after_reduce: Option<Date>,
}

/// How an account's gap can close. Read-only: joy never moves money or lowers a goal by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GapRecovery {
    pub account_id: String,
    pub name: String,
    pub balance_paise: i64,
    /// What it promises: cards, bills and goals.
    pub allocated_paise: i64,
    pub awaiting_paise: i64,
    pub overdrawn_paise: i64,
    /// The first of the money month whose move closes it from monthly savings; none when savings
    /// don't go to this account or it is not closed within the forecast.
    #[ts(type = "string | null")]
    pub from_savings_by: Option<Date>,
    /// Moving this much in from elsewhere closes it now (only money you really have).
    pub transfer_paise: i64,
    /// Lowering these goals' saved money closes the part awaiting (their funded money stays).
    pub reduce: Vec<GapReduce>,
    /// Goals whose projected month differs between the three ways, in plan order.
    pub impact: Vec<GapImpact>,
    pub text: String,
}

/// One way the future can go: each goal's first fully-funded period and each account's first
/// period with no gap (`None`: not within the walk).
struct Outcome {
    goal_done: Vec<(String, Option<usize>)>,
    closed: Vec<(String, Option<usize>)>,
}

/// An account as the forecast funds it.
#[derive(Clone)]
struct Home {
    id: String,
    /// Its claims other than goals', at today's figures.
    fixed: Vec<Claim>,
    shortfall: i64,
    /// Scheduled monthly pay into this account. Only spending accounts use it.
    pay: i64,
    pool: bool,
}

/// Fills `plan.funding`'s forecasts and recovery, and says a goal's date fixes from them (the
/// final pass: `with_week`). `input` is the replayed input the plan was made from.
pub(super) fn fill(input: &PlanInput, plan: &mut Plan) {
    let accts = Accounts::of(&input.accounts);
    let period = Period::of(input.today, &input.incomes);
    let month0 = period_money_month(&period, input);
    let walk = periods(input, plan.budget.clone(), month0, FORECAST_MONTHS);
    let reserve = accts.reserve.first().map(|a| a.id.clone());
    let to_come = to_come_now(plan);
    let homes = homes(input, plan, &accts);
    let goals = &plan.budget.goals;
    let still = still_to_move(input, &walk[0].1.goals);
    let as_is = outcome(input, &accts, goals, &walk, &homes, reserve.as_deref(), to_come, &still);
    let at = |k: Option<usize>| k.and_then(|k| month_of(&walk, k));

    let mut recovery = Vec::new();
    // Spending shortfalls already appear in the daily check. Forecast their
    // recovery below without showing a second request to transfer money.
    let in_pool = |id: &str| homes.iter().any(|h| h.pool && h.id == id);
    for a in plan.funding.accounts.iter().filter(|a| a.gap_paise() > 0 && !in_pool(&a.account_id)) {
        let reduce: Vec<GapReduce> = a
            .lines
            .iter()
            .filter(|l| l.awaiting_paise > 0 && l.kind.is_goal())
            .filter_map(|l| Some(GapReduce { goal_id: l.ref_id.clone()?, name: l.label.clone(), paise: l.awaiting_paise }))
            .collect();
        let gap = a.gap_paise();
        // Moving the gap in now: the same months, nothing short in this account.
        let cleared: Vec<Home> = homes.iter().map(|h| Home { shortfall: if h.id == a.account_id { 0 } else { h.shortfall }, ..h.clone() }).collect();
        let transfer = outcome(input, &accts, goals, &walk, &cleared, reserve.as_deref(), to_come, &still);
        // Lowering the goals now: a new walk, since their monthly shares follow what they hold.
        let lowered = lower(input, &reduce);
        let first = budget(&lowered, month0);
        let walk_r = periods(&lowered, first, month0, FORECAST_MONTHS);
        let reduced: i64 = reduce.iter().map(|r| r.paise).fold(0i64, i64::saturating_add);
        let less: Vec<Home> = homes
            .iter()
            .map(|h| Home { shortfall: if h.id == a.account_id { h.shortfall.saturating_sub(reduced).max(0) } else { h.shortfall }, ..h.clone() })
            .collect();
        let still_r = still_to_move(&lowered, &walk_r[0].1.goals);
        let reduced_out = outcome(&lowered, &accts, goals, &walk_r, &less, reserve.as_deref(), to_come, &still_r);
        let at_r = |k: Option<usize>| k.and_then(|k| month_of(&walk_r, k));
        let done_in = |o: &Outcome, id: &str| o.goal_done.iter().find(|(g, _)| g == id).and_then(|(_, k)| *k);
        let impact = goals
            .iter()
            .filter_map(|g| {
                let i = GapImpact {
                    goal_id: g.id.clone(),
                    name: g.name.clone(),
                    as_is: at(done_in(&as_is, &g.id)),
                    after_transfer: at(done_in(&transfer, &g.id)),
                    after_reduce: at_r(done_in(&reduced_out, &g.id)),
                };
                let named = reduce.iter().any(|r| r.goal_id == g.id);
                (named || i.as_is != i.after_transfer || i.as_is != i.after_reduce).then_some(i)
            })
            .collect();
        let closes = reserve.as_deref() == Some(a.account_id.as_str());
        let from_savings_by = if closes { at(as_is.closed.iter().find(|(id, _)| *id == a.account_id).and_then(|(_, k)| *k)) } else { None };
        let text = match (closes, from_savings_by) {
            (true, Some(by)) => format!(
                "{} holds {} less than it promises. The savings your goals don't take close it by {}, if the monthly move is made.",
                a.name,
                format_inr(gap),
                short_month(by)
            ),
            (true, None) => format!(
                "{} holds {} less than it promises, and the savings your goals don't take won't close it within {} years.",
                a.name,
                format_inr(gap),
                FORECAST_MONTHS / 12
            ),
            (false, _) => format!("{} holds {} less than it promises, and monthly savings don't go to it.", a.name, format_inr(gap)),
        };
        recovery.push(GapRecovery {
            account_id: a.account_id.clone(),
            name: a.name.clone(),
            balance_paise: a.balance_paise,
            allocated_paise: a.allocated_paise,
            awaiting_paise: a.awaiting_paise,
            overdrawn_paise: a.overdrawn_paise,
            from_savings_by,
            transfer_paise: gap,
            reduce,
            impact,
            text,
        });
    }

    for (g, f) in goals.iter().zip(plan.funding.goals.iter_mut()) {
        debug_assert_eq!(g.id, f.goal_id);
        let done = f.funded_paise >= g.target_paise && g.target_paise > 0;
        let funded_by = if done { None } else { at(as_is.goal_done.iter().find(|(id, _)| *id == g.id).and_then(|(_, k)| *k)) };
        // Only undated wants without a monthly contribution need a date to begin.
        let wants_date = g.bucket == GoalBucket::Wants && g.effective_deadline.is_none() && g.this_month_paise <= 0 && f.awaiting_paise == 0;
        f.forecast = forecast(g, done, funded_by, wants_date);
    }
    for g in plan.budget.goals.iter_mut() {
        let Some(f) = plan.funding.goals.iter().find(|f| f.goal_id == g.id) else { continue };
        // A scheduled pace can promise an earlier date than income can cover.
        let delayed = g.bucket == GoalBucket::Wants && g.ready_by.is_some_and(|d| {
            f.forecast.funded_by.map_or(month_index(d) <= month0 + FORECAST_MONTHS as i32, |by| month_index(d) < month_index(by))
        });
        if (f.awaiting_paise > 0 || delayed) && f.funded_paise < g.target_paise {
            g.ready_by = f.forecast.funded_by;
            if let Some(e) = plan.wants.envelopes.iter_mut().find(|e| e.id == g.id) {
                e.ready_by = g.ready_by;
                e.ready_word = g.ready_by.map(|d| super::calendar::month_word(d, input.today));
                e.late = None;
                if delayed && f.awaiting_paise == 0 {
                    e.line = f.forecast.text.clone();
                }
            }
        }
        say_fixes(g, &f.forecast);
    }
    let reserve_gap = plan.pots.savings.account_id.as_deref().and_then(|id| recovery.iter().find(|r| r.account_id == id));
    plan.pots.savings.gap_closed_by = reserve_gap.and_then(|r| r.from_savings_by);
    plan.funding.recovery = recovery;
    plan.funding.horizon_months = FORECAST_MONTHS as i64;
    plan.month_line = super::pots::month_line(plan);
}

/// The money month of period `k`: what is whole after its move was made whole by that month.
fn month_of(walk: &[(i32, Budget)], k: usize) -> Option<Date> {
    walk.get(k).map(|(m, _)| first_of_month(*m))
}

/// Of this period's move still to come, what arrives unearmarked: the plain savings and "Just
/// spending" moved back, assuming what was already moved went to them first (so never more than
/// is still to come).
fn to_come_now(plan: &Plan) -> i64 {
    let c = &plan.cash;
    let unmarked = plan.budget.plain_savings_paise.max(0).saturating_add(c.myself_back.max(0));
    let moved = plan.budget.allocation_paise.saturating_add(c.myself_back.max(0)).saturating_sub(c.alloc_remaining).max(0);
    unmarked.saturating_sub(moved).max(0).min(c.alloc_remaining.max(0))
}

/// Every account's claims other than goals', and what it is short now.
fn homes(input: &PlanInput, plan: &Plan, accts: &Accounts) -> Vec<Home> {
    let default = accts.spend.first().map(|a| a.id.as_str());
    plan.accounts
        .iter()
        .zip(&plan.funding.accounts)
        .map(|(a, f)| Home {
            id: a.account_id.clone(),
            fixed: super::funding::claims(a, &plan.budget.goals).into_iter().filter(|c| !c.kind.is_goal()).collect(),
            shortfall: f.gap_paise(),
            pay: input.incomes.iter()
                .filter(|i| i.account_id.as_deref().or(default) == Some(a.account_id.as_str()))
                .map(|i| i.amount).fold(0i64, i64::saturating_add).max(0),
            pool: accts.spend.iter().any(|s| s.id == a.account_id),
        })
        .collect()
}

/// The input with each goal in `reduce` holding that much less (as a negative contribution today
/// would: this period's share is unchanged, later ones follow).
fn lower(input: &PlanInput, reduce: &[GapReduce]) -> PlanInput {
    let mut out = input.clone();
    for g in &mut out.goals {
        if let Some(r) = reduce.iter().find(|r| r.goal_id == g.id) {
            g.saved = g.saved.saturating_sub(r.paise);
        }
    }
    out
}

/// Walks `walk` funding every account at the end of each period, after its move; `goals` gives
/// the tier order (the plan's) and `still` what this period's move still brings each goal.
#[allow(clippy::too_many_arguments)]
fn outcome(input: &PlanInput, accts: &Accounts, goals: &[GoalPlan], walk: &[(i32, Budget)], homes: &[Home], reserve: Option<&str>, to_come: i64, still: &[(String, i64)]) -> Outcome {
    let mut short: Vec<i64> = homes.iter().map(|h| h.shortfall).collect();
    let mut goal_done: Vec<(String, Option<usize>)> = goals.iter().map(|g| (g.id.clone(), None)).collect();
    let mut closed: Vec<(String, Option<usize>)> = homes.iter().map(|h| (h.id.clone(), None)).collect();
    for (k, (month, b)) in walk.iter().enumerate() {
        // Only future disposable pay can repair a spending deficit. Protect the
        // planned reserve move (including plain savings), and use each rupee once
        // even with several spending accounts or paydays in one budget month.
        let mut room = if k > 0 {
            let reserved = if reserve.is_some() { b.plain_savings_paise.max(0) } else { 0 };
            super::planning::capacity(b, &input.planning, 0)
                .saturating_sub(reserved)
                .saturating_sub(super::ahead::emis_in(input, *month))
                .max(0)
        } else { 0 };
        for (i, h) in homes.iter().enumerate() {
            if reserve == Some(h.id.as_str()) {
                let brings = if k == 0 { to_come } else { b.plain_savings_paise.max(0) };
                short[i] = short[i].saturating_sub(brings).max(0);
            } else if h.pool && room > 0 {
                let refill = room.min(h.pay).min(short[i]);
                short[i] -= refill;
                room -= refill;
            }
            if short[i] == 0 && closed[i].1.is_none() && h.shortfall > 0 {
                closed[i].1 = Some(k);
            }
            let mut claims = h.fixed.clone();
            for g in b.goals.iter().filter(|g| goal_account(g, &input.accounts, accts) == Some(h.id.as_str())) {
                // What it holds once the period's move is made: its share (this period: what is
                // still to move), never past its target (as the walk's next period does).
                let share = if k == 0 { still.iter().find(|(id, _)| *id == g.id).map_or(0, |(_, s)| *s) } else { g.this_month_paise.max(0) };
                let held = g.saved_paise.saturating_add(share).min(g.target_paise.max(g.saved_paise));
                if held > 0 {
                    claims.push(Claim::goal(g, goals, held));
                }
            }
            let total = claims.iter().map(|c| c.paise).fold(0i64, i64::saturating_add);
            let (lines, _) = super::funding::waterfall(total.saturating_sub(short[i]), claims);
            for l in lines.iter().filter(|l| l.kind.is_goal()) {
                let Some(target) = b.goals.iter().find(|g| Some(&g.id) == l.ref_id.as_ref()).map(|g| g.target_paise) else { continue };
                if let Some((_, done)) = goal_done.iter_mut().find(|(id, _)| Some(id) == l.ref_id.as_ref())
                    && done.is_none()
                    && target > 0
                    && l.funded_paise >= target
                {
                    *done = Some(k);
                }
            }
        }
    }
    Outcome { goal_done, closed }
}

/// What this period's move still brings each goal: its share less what already moved.
fn still_to_move(input: &PlanInput, goals: &[GoalPlan]) -> Vec<(String, i64)> {
    goals
        .iter()
        .map(|g| {
            let moved = input.goals.iter().find(|i| i.id == g.id).map_or(0, |i| i.moved_this_period().max(0));
            (g.id.clone(), g.this_month_paise.saturating_sub(moved).max(0))
        })
        .collect()
}

/// A goal's forecast in words.
fn forecast(g: &GoalPlan, done: bool, funded_by: Option<Date>, wants_date: bool) -> GoalForecast {
    let deadline = g.effective_deadline;
    let behind = g.status == GoalStatus::Behind;
    let (outlook, text) = match (done, funded_by, deadline) {
        (true, _, _) => (GoalOutlook::Done, "All saved.".to_string()),
        (false, Some(by), Some(dl)) if month_index(by) <= month_index(dl) => {
            // "in time for Mar 2028"; in its own month, "the month it is due".
            let when = if month_index(by) == month_index(dl) { "the month it is due".to_string() } else { format!("in time for {}", short_month(dl)) };
            let text = if behind {
                format!("Behind this month while the goals above it fill; all saved by {}, {when}.", short_month(by))
            } else {
                format!("All saved by {}, {when}.", short_month(by))
            };
            (GoalOutlook::OnTime, text)
        }
        (false, Some(by), Some(dl)) => {
            let late = month_index(by) - month_index(dl);
            let months = if late == 1 { "1 month".to_string() } else { format!("{late} months") };
            (GoalOutlook::Late, format!("All saved by {}, {months} after its date ({}).", short_month(by), short_month(dl)))
        }
        (false, Some(by), None) => (GoalOutlook::Open, format!("All saved by {}.", short_month(by))),
        (false, None, _) if wants_date => (GoalOutlook::Unknown, "No date yet: nothing goes in until it has one.".to_string()),
        (false, None, _) => (GoalOutlook::Unknown, format!("Not all saved within {} years on the current plan.", FORECAST_MONTHS / 12)),
    };
    GoalForecast { outlook, funded_by, deadline, behind_this_month: behind, text }
}

/// What a goal behind this month can do, from its forecast: nothing while it is still on course
/// for its date; projected late, move the date to the projected month (`reached_by`), put in more
/// or move it up; with no projected month, put in more or move it up. The only place these are
/// said.
fn say_fixes(g: &mut GoalPlan, f: &GoalForecast) {
    if g.status != GoalStatus::Behind || matches!(f.outlook, GoalOutlook::OnTime | GoalOutlook::Open | GoalOutlook::Done) {
        return;
    }
    let mut fixes = Vec::new();
    if let (GoalOutlook::Late, Some(by)) = (f.outlook, f.funded_by) {
        g.reached_by = Some(by);
        fixes.push(format!("Move the date to {}", short_month(by)));
    }
    fixes.push(format!("Put in {} more a month", format_inr(g.needs_monthly_paise.saturating_sub(g.this_month_paise).max(0))));
    fixes.push("Move it higher in the list".to_string());
    fixes.append(&mut g.fixes);
    g.fixes = fixes;
}

#[cfg(test)]
#[path = "funding_ahead_tests.rs"]
mod tests;

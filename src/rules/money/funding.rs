//! Allocated, funded and awaiting (ruling `2026-12-21-funded-money.md`).
//!
//! An account's earmarks say what each rupee of it is *allocated* to. When the account holds less
//! than it promises, some allocations are not backed by cash. This module says which ones, by one
//! fixed order of who is paid first, inside each account and never across accounts:
//!
//! 1. card money (card bills already owed);
//! 2. committed money: fixed payments before payday, money tapped or paid early, bill set-asides,
//!    money taken back out of an envelope to move back (already spent);
//! 3. the emergency fund (a need that is not something to buy);
//! 4. planned spending: need goals to buy, then envelopes, then the treat jar;
//! 5. safety nets beyond the emergency fund (a protected need to buy: the opportunity fund);
//! 6. shares of what is left (Dates, left to spend, locked money): always backed, being cut to it.
//!
//! Inside a tier the plan's own order holds (goals by their priority, needs before wants).
//!
//! * **Allocated**: what the plan has earmarked (a goal's saved money, a bill's set-aside).
//! * **Funded**: the part of it backed by the account's cash once every earlier line is paid.
//! * **Awaiting**: allocated less funded.
//! * **Available** (a goal): funded money usable without a named withdrawal: none for a protected
//!   goal (emergency or safety net), all of it otherwise. (An account): its free money, never
//!   below zero.
//!
//! Nothing here changes a record: contributions, draws and balances stay as they are. A negative
//! balance funds nothing and is said as overdrawn, beside what awaits.
//! Pure: the plan's earmarks in, the funding out.

use serde::Serialize;
use time::Date;

use super::earmarks::{AccountEarmarks, EarmarkKind};
use super::goals::GoalPlan;
use super::input::GoalBucket;

/// Who is paid first: the lower, the earlier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum FundingTier {
    Cards,
    Committed,
    Emergency,
    Planned,
    SafetyNet,
    Other,
}

/// One earmark of an account, funded or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FundingLine {
    pub tier: FundingTier,
    pub kind: EarmarkKind,
    pub label: String,
    /// The goal or commitment it is for.
    pub ref_id: Option<String>,
    pub allocated_paise: i64,
    pub funded_paise: i64,
    pub awaiting_paise: i64,
}

/// One account: what it holds, what it promises, what of that is backed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct AccountFunding {
    pub account_id: String,
    pub name: String,
    pub balance_paise: i64,
    pub allocated_paise: i64,
    /// Never more than the balance (nor below zero).
    pub funded_paise: i64,
    /// `allocated − funded`.
    pub awaiting_paise: i64,
    /// What the balance is below zero. `awaiting + overdrawn` is the account's gap.
    pub overdrawn_paise: i64,
    /// Free money: the balance beyond every allocation, never below zero.
    pub available_paise: i64,
    /// In the order they are paid.
    pub lines: Vec<FundingLine>,
}

impl AccountFunding {
    /// What it holds less than it promises: awaiting money plus any overdraft (`gap.paise`).
    pub fn gap_paise(&self) -> i64 {
        self.awaiting_paise.saturating_add(self.overdrawn_paise)
    }
}

/// When a goal is projected to be fully funded (`funding_ahead.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS, Default)]
#[serde(rename_all = "snake_case")]
pub enum GoalOutlook {
    /// Fully funded now.
    Done,
    /// Projected fully funded by its date.
    OnTime,
    /// Projected fully funded, but after its date.
    Late,
    /// No date to keep; projected fully funded.
    Open,
    /// No reliable date: not within the months looked at, or nothing goes in.
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS, Default)]
pub struct GoalForecast {
    pub outlook: GoalOutlook,
    /// The first of the money month whose move makes it fully funded.
    #[ts(type = "string | null")]
    pub funded_by: Option<Date>,
    /// The date it is meant to be ready by (moved later by its draws).
    #[ts(type = "string | null")]
    pub deadline: Option<Date>,
    /// This month's share is below its monthly pace (`GoalStatus::Behind`): not the same as
    /// missing its date.
    pub behind_this_month: bool,
    /// Plainly, one sentence.
    pub text: String,
}

/// One goal's money.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GoalFunding {
    pub goal_id: String,
    pub name: String,
    /// The account its money sits in (none while it holds nothing).
    pub account_id: Option<String>,
    pub tier: FundingTier,
    pub target_paise: i64,
    pub allocated_paise: i64,
    pub funded_paise: i64,
    pub awaiting_paise: i64,
    /// Funded money usable without a named withdrawal (none for a protected goal).
    pub available_paise: i64,
    pub protected: bool,
    pub forecast: GoalForecast,
}

/// The plan's funding: every account, every goal, and how a gap closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS, Default)]
pub struct FundingOut {
    pub accounts: Vec<AccountFunding>,
    pub goals: Vec<GoalFunding>,
    /// One per account with money awaiting funding (worked out on the plan's final pass).
    pub recovery: Vec<super::funding_ahead::GapRecovery>,
    /// How many pay periods ahead the forecast looks.
    pub horizon_months: i64,
}

impl FundingOut {
    pub fn goal(&self, id: &str) -> Option<&GoalFunding> {
        self.goals.iter().find(|g| g.goal_id == id)
    }

    /// What of goal `id`'s money is backed by cash (zero without a funding record).
    pub fn funded_of(&self, id: &str, saved: i64) -> i64 {
        self.goal(id).map_or(0, |g| g.funded_paise).min(saved.max(0))
    }
}

/// The tier of a goal: emergency, a safety net beyond it, or planned spending.
pub fn goal_tier(g: &GoalPlan) -> FundingTier {
    match (g.bucket, g.emergency, g.protected) {
        (GoalBucket::Needs, true, _) => FundingTier::Emergency,
        (GoalBucket::Needs, false, true) => FundingTier::SafetyNet,
        _ => FundingTier::Planned,
    }
}

/// Where an earmark stands: its tier, then its place inside the tier.
fn rank(kind: EarmarkKind, ref_id: Option<&str>, goals: &[GoalPlan]) -> (FundingTier, usize) {
    // Goals keep the plan's order (needs first by priority, then wants); the treat jar follows them.
    let goal = || ref_id.and_then(|id| goals.iter().position(|g| g.id == id));
    match kind {
        EarmarkKind::CardMoney | EarmarkKind::CardMoneyToMove => (FundingTier::Cards, 0),
        EarmarkKind::FixedPayments => (FundingTier::Committed, 0),
        EarmarkKind::EarlyPay => (FundingTier::Committed, 1),
        EarmarkKind::TappedNotSeen => (FundingTier::Committed, 2),
        EarmarkKind::BillSetAside => (FundingTier::Committed, 3),
        EarmarkKind::ToMoveBack => (FundingTier::Committed, 4),
        EarmarkKind::NeedGoal | EarmarkKind::Envelope => match goal() {
            Some(i) => (goal_tier(&goals[i]), i),
            // A goal the plan no longer lists (not expected): planned, last.
            None => (FundingTier::Planned, usize::MAX - 1),
        },
        EarmarkKind::TreatJar => (FundingTier::Planned, usize::MAX),
        EarmarkKind::SavingsToMove | EarmarkKind::ReserveBills => (FundingTier::Other, 0),
        EarmarkKind::Dates => (FundingTier::Other, 1),
        EarmarkKind::LeftToSpend => (FundingTier::Other, 2),
        EarmarkKind::Locked => (FundingTier::Other, 3),
    }
}

/// An earmark on its way into the waterfall.
#[derive(Debug, Clone)]
pub(crate) struct Claim {
    pub tier: FundingTier,
    pub order: usize,
    pub kind: EarmarkKind,
    pub label: String,
    pub ref_id: Option<String>,
    pub paise: i64,
}

impl Claim {
    /// Goal `g` holding `paise`, ranked as its earmark is (`goals`: the plan's order).
    pub(crate) fn goal(g: &GoalPlan, goals: &[GoalPlan], paise: i64) -> Claim {
        let kind = EarmarkKind::of_goal(g.bucket);
        let (tier, order) = rank(kind, Some(&g.id), goals);
        Claim { tier, order, kind, label: g.name.clone(), ref_id: Some(g.id.clone()), paise: paise.max(0) }
    }
}

/// The claims of an account's earmarks.
pub(crate) fn claims(a: &AccountEarmarks, goals: &[GoalPlan]) -> Vec<Claim> {
    a.earmarks
        .iter()
        .map(|m| {
            let (tier, order) = rank(m.kind, m.ref_id.as_deref(), goals);
            Claim { tier, order, kind: m.kind, label: m.label.clone(), ref_id: m.ref_id.clone(), paise: m.paise.max(0) }
        })
        .collect()
}

/// Pays `claims` out of `balance` in tier order (a stable sort keeps equal ranks in their order).
pub(crate) fn waterfall(balance: i64, mut claims: Vec<Claim>) -> (Vec<FundingLine>, Totals) {
    claims.sort_by_key(|c| (c.tier, c.order));
    let mut left = balance.max(0);
    let mut t = Totals::default();
    let lines = claims
        .into_iter()
        .map(|c| {
            let funded = c.paise.min(left);
            left -= funded;
            t.allocated = t.allocated.saturating_add(c.paise);
            t.funded = t.funded.saturating_add(funded);
            FundingLine { tier: c.tier, kind: c.kind, label: c.label, ref_id: c.ref_id, allocated_paise: c.paise, funded_paise: funded, awaiting_paise: c.paise - funded }
        })
        .collect();
    t.awaiting = t.allocated.saturating_sub(t.funded);
    t.overdrawn = balance.saturating_neg().max(0);
    t.available = left;
    (lines, t)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub allocated: i64,
    pub funded: i64,
    pub awaiting: i64,
    pub overdrawn: i64,
    pub available: i64,
}

/// One account's funding.
pub fn account_funding(a: &AccountEarmarks, goals: &[GoalPlan]) -> AccountFunding {
    let (lines, t) = waterfall(a.balance_paise, claims(a, goals));
    AccountFunding {
        account_id: a.account_id.clone(),
        name: a.name.clone(),
        balance_paise: a.balance_paise,
        allocated_paise: t.allocated,
        funded_paise: t.funded,
        awaiting_paise: t.awaiting,
        overdrawn_paise: t.overdrawn,
        available_paise: t.available,
        lines,
    }
}

/// Every account's funding and every goal's (forecasts and recovery are left for the final pass).
pub fn funding(accounts: &[AccountEarmarks], goals: &[GoalPlan]) -> FundingOut {
    let accounts: Vec<AccountFunding> = accounts.iter().map(|a| account_funding(a, goals)).collect();
    let goals = goals
        .iter()
        .map(|g| {
            let line = accounts.iter().find_map(|a| {
                a.lines
                    .iter()
                    .find(|l| l.kind.is_goal() && l.ref_id.as_deref() == Some(g.id.as_str()))
                    .map(|l| (a.account_id.clone(), l))
            });
            let (account_id, allocated, funded) = match line {
                Some((id, l)) => (Some(id), l.allocated_paise, l.funded_paise),
                None => (None, 0, 0),
            };
            GoalFunding {
                goal_id: g.id.clone(),
                name: g.name.clone(),
                account_id,
                tier: goal_tier(g),
                target_paise: g.target_paise,
                allocated_paise: allocated,
                funded_paise: funded,
                awaiting_paise: allocated - funded,
                available_paise: if g.protected { 0 } else { funded },
                protected: g.protected,
                forecast: GoalForecast::default(),
            }
        })
        .collect();
    FundingOut { accounts, goals, recovery: Vec::new(), horizon_months: 0 }
}

#[cfg(test)]
#[path = "funding_tests.rs"]
mod tests;

//! Where the money is (ruling `2026-12-22-left-to-spend.md`): what the accounts hold today, split
//! once by what it is kept for, and what is promised beyond it. Today shows this as one card, so
//! "how much do I have" and "what have I promised it to" are answered by figures that add up:
//! `have_paise` is the sum of the parts, and the `Spend` part is Safe to spend itself.
//! Pure: the plan's funding in, the split out. Investments outside these accounts are not here.

use serde::Serialize;

use super::calendar::month_name;
use super::earmarks::EarmarkKind;
use super::funding::{AccountFunding, FundingLine, FundingTier};
use super::how::format_inr;
use super::input::Role;
use super::Plan;

/// What a rupee is kept for, in the order it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum StandingKind {
    /// Yours: Safe to spend.
    Spend,
    /// Card money, fixed payments, bill set-asides, and what the reserve can't pay of them.
    Bills,
    Dates,
    /// Goals, envelopes, the treat jar, this month's savings and plain savings.
    Savings,
    /// Between accounts: taken back, or tapped and not seen by the bank yet.
    Moving,
    /// Pay for next month, and spending-account money beyond this month's allowance.
    Later,
    /// Deposits that can't be taken out now.
    Locked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct StandingPart {
    pub kind: StandingKind,
    pub paise: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Standing {
    /// Every account's balance, an overdrawn one counting as nothing. The parts add up to it.
    pub have_paise: i64,
    /// Above zero only, `Spend` always.
    pub parts: Vec<StandingPart>,
    /// Promised beyond what the accounts hold (each account's gap, added up).
    pub short_paise: i64,
    /// What that falls on and when it closes, in one or two sentences; empty when nothing is short.
    pub short_text: String,
}

fn kind_of(l: &FundingLine) -> StandingKind {
    match l.kind {
        EarmarkKind::LeftToSpend => StandingKind::Spend,
        EarmarkKind::CardMoney | EarmarkKind::CardMoneyToMove | EarmarkKind::FixedPayments | EarmarkKind::BillSetAside | EarmarkKind::ReserveBills => StandingKind::Bills,
        EarmarkKind::Dates => StandingKind::Dates,
        EarmarkKind::NeedGoal | EarmarkKind::Envelope | EarmarkKind::TreatJar | EarmarkKind::SavingsToMove => StandingKind::Savings,
        EarmarkKind::ToMoveBack | EarmarkKind::TappedNotSeen => StandingKind::Moving,
        EarmarkKind::EarlyPay => StandingKind::Later,
        EarmarkKind::Locked => StandingKind::Locked,
    }
}

/// "a", "a and b", "a, b and c".
fn list(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((only, _)) => only.clone(),
        None => String::new(),
    }
}

/// What a shortage falls on: goals by name, everything owed as "cards and bills".
fn short_text(p: &Plan, short: i64) -> String {
    if short <= 0 {
        return String::new();
    }
    let waiting = || p.funding.accounts.iter().flat_map(|a| &a.lines).filter(|l| l.awaiting_paise > 0);
    let owed = |l: &FundingLine| matches!(l.tier, FundingTier::Cards | FundingTier::Committed);
    let bills_short = waiting().any(owed);
    let mut on: Vec<String> = Vec::new();
    if bills_short {
        on.push("cards and bills".into());
    }
    on.extend(waiting().filter(|l| !owed(l)).map(|l| l.label.clone()));
    let overdrawn: i64 = p.funding.accounts.iter().map(|a| a.overdrawn_paise).fold(0, i64::saturating_add);
    let mut out = if on.is_empty() {
        format!("{} overdrawn.", format_inr(short))
    } else {
        format!("{} promised to {} isn't in the bank yet.", format_inr(short), list(&on))
    };
    if !bills_short && overdrawn == 0 {
        out.push_str(" Cards and bills are covered.");
    }
    let s = &p.pots.savings;
    if s.gap_paise == short && s.back_with_move_paise >= short {
        out.push_str(" This month's savings move puts it back.");
    } else if let [r] = p.funding.recovery.as_slice() {
        // One account's gap, and it is the whole shortage: the month walk says when it closes.
        if let Some(by) = r.from_savings_by.filter(|_| r.transfer_paise == short) {
            out.push_str(&format!(" On course to be there by {} {}.", month_name(by.month()), by.year()));
        }
    }
    out
}

/// The accounts' money today, each rupee once.
pub fn standing(p: &Plan) -> Standing {
    let mut sums = std::collections::BTreeMap::from([(StandingKind::Spend, 0i64)]);
    let mut add = |kind, paise: i64| {
        let sum = sums.entry(kind).or_default();
        *sum = sum.saturating_add(paise);
    };
    for (a, f) in p.accounts.iter().zip(&p.funding.accounts) {
        for l in &f.lines {
            add(kind_of(l), l.funded_paise);
        }
        // Money with no promise on it: beyond the allowance where you spend from, else savings.
        let pool = a.role == Role::Spending || f.lines.iter().any(|l| l.kind == EarmarkKind::LeftToSpend);
        add(if pool { StandingKind::Later } else { StandingKind::Savings }, f.available_paise);
    }
    let short = p.funding.accounts.iter().map(AccountFunding::gap_paise).fold(0, i64::saturating_add);
    Standing {
        have_paise: p.accounts.iter().map(|a| a.balance_paise.max(0)).fold(0, i64::saturating_add),
        parts: sums.into_iter().filter(|(k, paise)| *paise > 0 || *k == StandingKind::Spend).map(|(kind, paise)| StandingPart { kind, paise }).collect(),
        short_paise: short,
        short_text: short_text(p, short),
    }
}

#[cfg(test)]
#[path = "standing_tests.rs"]
mod tests;

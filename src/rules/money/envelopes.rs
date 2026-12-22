//! Envelopes: the want goals as the Wants section shows them (Stage 3). The month's wants
//! allowance is Dates + envelopes + wants paid as fixed payments + personal money, and money taken
//! back out of an envelope and moved to the spending account comes back to personal money.
//!
//! * An envelope takes its set monthly amount (`GoalIn::monthly`), or, with none, the Stage 2 pace
//!   to its date ([`want_share`]); it is ready in the month [`ready_month`] names.
//! * Paused before the month's move, it takes nothing and its share is yours to spend. Paused
//!   after the move, it keeps what was moved (E2): the budget does not change, and that money comes
//!   back only through its `pause` take back, once moved.
//! * A take back is two-stage: until it is moved it waits in the reserve ("to move back", a
//!   promise); once moved this pay period it adds to personal money ([`back_from_envelopes`]).
//!
//! Pure: the plan's figures in, the section out.

use serde::Serialize;
use time::Date;

use super::budget::{dates_part, Budget};
use super::calendar::{first_of_month, month_index, month_word, short_date};
use super::goals::{months_until, per_month, GoalPlan, GoalStatus};
use super::how::{format_inr, Figure};
use super::input::{Accounts, GoalBucket, GoalIn, PlanInput, TakeBackIn, TakeBackReason};
use super::period::Period;
use crate::validate;

/// The first of the month an envelope is full: this month counts as the first, `saved_before` is
/// what it held before this period's move, and a pause puts it a month later. A full envelope is
/// ready this month. `None` when it gets nothing a month and is not full.
pub fn ready_month(target: i64, saved_before: i64, monthly: i64, today: Date, paused: bool) -> Option<Date> {
    let left = target.saturating_sub(saved_before);
    let months = if left <= 0 {
        1
    } else if monthly <= 0 {
        return None;
    } else {
        per_month(left, monthly).min(validate::MAX_MONTHS)
    };
    Some(first_of_month(month_index(today) + months as i32 - 1 + i32::from(paused)))
}

/// A want's share this month, what it needs a month, and its status: its set monthly amount (never
/// more than it still needs), else the Stage 2 pace to its date, else nothing (an undated want
/// waits). Bought this period, it keeps what was moved; the new cycle starts next period (S2-R28).
pub(crate) fn want_share(g: &GoalIn, dated: bool, remaining: i64, pace: i64, done: bool) -> (i64, i64, GoalStatus) {
    let monthly = match g.monthly {
        Some(m) => m.max(0).min(remaining),
        None if dated => pace,
        None => 0,
    };
    let needs = if dated { pace } else { g.monthly.unwrap_or(0).max(0) };
    let waiting = match g.monthly {
        Some(m) => m <= 0,
        None => !dated,
    };
    let give = if g.bought && (dated || g.monthly.is_some()) { g.moved_this_period().max(0) } else { monthly };
    let status = if done {
        GoalStatus::Done
    } else if waiting {
        GoalStatus::Waiting
    } else {
        GoalStatus::OnTrack
    };
    (give, needs, status)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum EnvelopeStatus {
    /// Taking its monthly amount.
    Filling,
    /// Paused this pay period.
    Paused,
    /// Holds all it is for.
    Ready,
    /// Gets nothing a month and is not full.
    Waiting,
}

/// One envelope, as the Wants section shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct EnvelopeOut {
    pub id: String,
    pub name: String,
    /// 1..n down the list, by (priority, name, id).
    pub position: i64,
    pub target_paise: i64,
    /// What it holds (contributions less draws).
    pub saved_paise: i64,
    /// Its monthly amount: the one set, else its date's pace.
    pub monthly_paise: i64,
    /// Whether a monthly amount is set (otherwise it follows its date).
    pub monthly_set: bool,
    /// The date it is wished for.
    #[ts(type = "string | null")]
    pub wish_by: Option<Date>,
    /// The first of the month it is full at its monthly amount.
    #[ts(type = "string | null")]
    pub ready_by: Option<Date>,
    /// `ready_by` as the month's word ("February", "May 2031"): the web never formats months (F-I6).
    pub ready_word: Option<String>,
    /// When it is ready after its wished-for month: "Ready in February; ₹3,000 a month makes January".
    pub late: Option<String>,
    /// The line under it (S3-R30): "₹2,000 a month · ready in February", `late`, "Paused this month ·
    /// ₹2,000 a month from January · ready in March", "Holds all it is for" or "Nothing goes in a
    /// month yet".
    pub line: String,
    pub status: EnvelopeStatus,
    pub this_month_paise: i64,
    pub moved_this_period_paise: i64,
    /// Starts over this many months after it is bought.
    pub repeat_months: Option<i64>,
    // What the reserve can actually cover after higher-priority claims.
    pub funded_paise: i64,
}

/// Money taken back out of an envelope: waiting to move back to the spending account, or moved
/// this pay period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct TakeBackOut {
    pub id: String,
    pub goal_id: String,
    /// The envelope's name.
    pub name: String,
    pub reason: TakeBackReason,
    pub amount_paise: i64,
    pub to_spending: bool,
    #[ts(type = "string | null")]
    pub moved_on: Option<Date>,
    /// "Move ₹2,000 from Kotak to HDFC" while it waits; "Moved ₹2,000 from Kotak to HDFC on 5 Oct".
    pub text: String,
    /// Moved, but a Kotak debit answered as something else keeps the bank from showing it (S3-R29):
    /// the answer and the tap disagree. Set by the loader, which decides it as the links are.
    pub blocked: Option<Blocked>,
    // Pending transfers are indivisible. Check the current reserve, even after a later debit.
    pub can_move: bool,
}

/// The withdrawal whose answer disagrees with a take back's "I moved it" (S3-R29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Blocked {
    /// The withdrawal's question.
    pub txn_id: String,
    /// "Your answer to ₹2,000 leaving Kotak on 10 Dec says it wasn't money moved to HDFC; this tap
    /// says it was. The bank can't show the move until one of them changes."
    pub text: String,
}

/// The month's wants: allowance + back = Dates + envelopes + wants listed + personal (unless
/// personal is held at ₹0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct WantsOut {
    pub allowance_paise: i64,
    pub dates_paise: i64,
    /// What the envelopes take this month.
    pub envelopes_paise: i64,
    /// Wants paid as fixed payments.
    pub wants_listed_paise: i64,
    /// Taken back out of envelopes and moved to the spending account this pay period.
    pub back_paise: i64,
    /// The budget's personal money, the same figure (M15).
    pub personal: Figure,
    pub envelopes: Vec<EnvelopeOut>,
    pub take_backs: Vec<TakeBackOut>,
    /// The 12 money months after this one, as "Can I afford it?" takes them for `when`.
    pub months: Vec<MonthChoice>,
}

/// A money month to pick: `value` is what `/api/plan/afford` takes ("2027-03"), `word` what the
/// page shows ("March", "March 2028").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct MonthChoice {
    pub value: String,
    pub word: String,
}

/// The 12 money months after the one `period_start` pays for.
fn months_ahead(input: &PlanInput, period_start: Date) -> Vec<MonthChoice> {
    let now = super::budget::money_month_for(input, period_start);
    (now + 1..=now + 12)
        .map(|m| MonthChoice { value: crate::rules::dates::month_key_of_index(m), word: month_word(first_of_month(m), input.today) })
        .collect()
}

/// What was taken back out of envelopes and moved to the spending account from `period_start`
/// through today: it is personal money again. The one place this is worked out (M15).
pub fn back_from_envelopes(input: &PlanInput, period_start: Date) -> i64 {
    input
        .take_backs
        .iter()
        .filter(|t| t.goal_id.is_some() && t.to_spending && t.moved_on.is_some_and(|d| d >= period_start && d <= input.today))
        .map(|t| t.amount.max(0))
        .fold(0i64, i64::saturating_add)
}

/// Whether `t` still waits to move back to the spending account: its money is in the reserve as
/// "to move back".
pub fn waits_to_move(t: &TakeBackIn) -> bool {
    t.goal_id.is_some() && t.to_spending && t.moved_on.is_none()
}

/// The name of the envelope a take back came out of (one put away since included).
pub fn envelope_name<'a>(input: &'a PlanInput, t: &TakeBackIn) -> &'a str {
    let id = t.goal_id.as_deref().unwrap_or_default();
    input.goals.iter().chain(&input.archived_goals).find(|g| g.id == id).map_or("an envelope", |g| g.name.as_str())
}

/// The take backs the section lists: each still to move back, and each moved this pay period.
fn take_back_outs(input: &PlanInput, period_start: Date, funding: &super::funding::FundingOut) -> Vec<TakeBackOut> {
    let accts = Accounts::of(&input.accounts);
    let reserve = accts.reserve.first().and_then(|r| funding.accounts.iter().find(|a| a.account_id == r.id));
    let rn = accts.reserve.first().map_or("savings", |a| a.name.as_str());
    let sn = accts.spend.first().map_or("your spending account", |a| a.name.as_str());
    input
        .take_backs
        .iter()
        .filter(|t| t.goal_id.is_some() && t.to_spending && t.moved_on.is_none_or(|d| d >= period_start && d <= input.today))
        .map(|t| {
            let can_move = t.moved_on.is_none() && t.amount > 0 && reserve.is_some_and(|a| {
                a.lines.iter().any(|l| l.kind == super::earmarks::EarmarkKind::ToMoveBack
                    && l.ref_id.as_deref() == Some(&t.id) && l.funded_paise >= t.amount)
            });
            TakeBackOut {
                id: t.id.clone(),
                goal_id: t.goal_id.clone().unwrap_or_default(),
                name: envelope_name(input, t).to_string(),
                reason: t.reason,
                amount_paise: t.amount,
                to_spending: t.to_spending,
                moved_on: t.moved_on,
                text: match t.moved_on {
                    None if !can_move => format!("{rn} cannot cover the full {} transfer. Check the balance before moving money.", format_inr(t.amount)),
                    None => format!("Move {} from {rn} to {sn}", format_inr(t.amount)),
                    Some(d) => format!("Moved {} from {rn} to {sn} on {}", format_inr(t.amount), short_date(d)),
                },
                blocked: None,
                can_move,
            }
        })
        .collect()
}

/// One envelope: the plan's figures `g` for the goal `i`.
fn envelope_out(g: &GoalPlan, funded: i64, i: &GoalIn, position: i64, today: Date, next_month: &str) -> EnvelopeOut {
    let monthly = i.monthly.unwrap_or(g.needs_monthly_paise).max(0);
    let full = funded >= g.target_paise && g.target_paise > 0;
    let status = if full {
        EnvelopeStatus::Ready
    } else if i.skipped {
        EnvelopeStatus::Paused
    } else if monthly == 0 || g.status == GoalStatus::AwaitingFunding {
        EnvelopeStatus::Waiting
    } else {
        EnvelopeStatus::Filling
    };
    let late = match (g.ready_by, i.by) {
        (Some(ready), Some(wish)) if !full && month_index(ready) > month_index(wish) => {
            let held = i.saved_before.saturating_sub(i.taken_back).saturating_sub(g.drawn_paise);
            let makes = per_month(i.target.saturating_sub(held), months_until(today, wish));
            Some(format!("Ready in {}; {} a month makes {}", month_word(ready, today), format_inr(makes), month_word(wish, today)))
        }
        _ => None,
    };
    let ready_word = g.ready_by.map(|d| month_word(d, today));
    let line = match (status, &late, &ready_word) {
        (EnvelopeStatus::Ready, ..) => "Holds all it is for".to_string(),
        _ if funded < g.saved_paise => format!("{} more is promised to it but isn't in the bank yet", format_inr(g.saved_paise - funded)),
        (EnvelopeStatus::Paused, _, Some(r)) if monthly > 0 => format!("Paused this month · {} a month from {next_month} · ready in {r}", format_inr(monthly)),
        (EnvelopeStatus::Paused, ..) => "Paused this month".to_string(),
        (_, Some(l), _) => l.clone(),
        (EnvelopeStatus::Filling, _, Some(r)) => format!("{} a month · ready in {r}", format_inr(monthly)),
        _ => "Nothing goes in a month yet".to_string(),
    };
    EnvelopeOut {
        id: g.id.clone(),
        name: g.name.clone(),
        position,
        target_paise: g.target_paise,
        saved_paise: g.saved_paise,
        funded_paise: funded,
        monthly_paise: monthly,
        monthly_set: i.monthly.is_some(),
        wish_by: i.by,
        ready_by: g.ready_by,
        ready_word,
        late,
        line,
        status,
        this_month_paise: g.this_month_paise,
        moved_this_period_paise: i.moved_this_period().max(0),
        repeat_months: i.repeat_months,
    }
}

/// The Wants section of the plan.
pub fn wants(input: &PlanInput, budget: &Budget, funding: &super::funding::FundingOut) -> WantsOut {
    let start = Period::of(input.today, &input.incomes).start;
    let mut envelopes: Vec<(&GoalIn, &GoalPlan)> = budget
        .goals
        .iter()
        .filter(|g| g.bucket == GoalBucket::Wants)
        .filter_map(|g| input.goals.iter().find(|i| i.id == g.id).map(|i| (i, g)))
        .collect();
    envelopes.sort_by(|(a, _), (b, _)| (a.priority, &a.name, &a.id).cmp(&(b.priority, &b.name, &b.id)));
    let months = months_ahead(input, start);
    WantsOut {
        allowance_paise: budget.spending_paise,
        dates_paise: dates_part(input),
        envelopes_paise: budget.wants_goals_paise,
        wants_listed_paise: budget.wants_listed_paise,
        back_paise: back_from_envelopes(input, start),
        personal: budget.personal.clone(),
        envelopes: envelopes.into_iter().zip(1i64..).map(|((i, g), n)| envelope_out(g, funding.funded_of(&g.id, g.saved_paise), i, n, input.today, &months[0].word)).collect(),
        take_backs: take_back_outs(input, start, funding),
        months,
    }
}

#[cfg(test)]
#[path = "envelopes_tests.rs"]
mod tests;

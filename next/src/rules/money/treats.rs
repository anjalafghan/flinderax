//! Treats: the list's state (unlocked or what is still needed), and what enjoying, cancelling and
//! "I moved it" write (Stage 4). Pure: `decide` → `Vec<TreatWrite>`, carried out by
//! `db::money::treats::execute` exactly as [`super::treats_apply::apply`] models it.
//!
//! A money treat is spent as a `treat` take back of its cost, back to the spending account (S3-5:
//! it names no goal); a free one spends nothing. Cancelling a money treat deletes its unmoved take
//! back (its claim goes with it, F-I6); a moved one can't be cancelled.

use serde::Serialize;
use time::Date;

use super::how::format_inr;
use super::input::{PlanInput, TakeBackIn, TakeBackReason};
use super::treat_jar::{ClaimIn, TreatKind, TreatListIn};
use super::Plan;

/// Whether a treat can be enjoyed now, or what it still needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TreatState {
    Unlocked,
    /// "2 more good weeks", "₹750 more in the jar".
    Locked(String),
}

/// The good decided weeks since `since` (a treat's last claim, else the day it was added): weeks
/// whose last day is after it.
pub fn good_weeks_since(plan: &Plan, since: Date) -> i64 {
    plan.treat_jar.decided.iter().filter(|(s, good)| *good && *s + time::Duration::days(6) > since).count() as i64
}

/// When `t` was last enjoyed.
pub fn last_enjoyed(input: &PlanInput, treat_id: &str) -> Option<Date> {
    input.treat.claims.iter().filter(|c| c.treat_id == treat_id).map(|c| c.on).max()
}

/// `t`'s state with `good_weeks` good weeks since it was last enjoyed (or added) and `unlocked`
/// money in the jar (S4-19). A money treat also needs its cost unlocked; a free treat with a jar
/// amount needs that much unlocked and spends nothing.
pub fn treat_state(t: &TreatListIn, good_weeks: i64, unlocked: i64) -> TreatState {
    if let Some(weeks) = t.unlock_weeks
        && good_weeks < weeks
    {
        let n = weeks - good_weeks;
        return TreatState::Locked(if n == 1 { "1 more good week".to_string() } else { format!("{n} more good weeks") });
    }
    let needs = match t.kind {
        TreatKind::Money => t.cost,
        TreatKind::Free => t.unlock_jar,
    };
    match needs {
        Some(need) if unlocked < need => TreatState::Locked(format!("{} more in the jar", format_inr(need - unlocked.max(0)))),
        _ => TreatState::Unlocked,
    }
}

/// `t`'s state today.
pub fn state_of(input: &PlanInput, plan: &Plan, t: &TreatListIn) -> TreatState {
    let since = last_enjoyed(input, &t.id).unwrap_or(t.created_on);
    treat_state(t, good_weeks_since(plan, since), plan.treat_jar.unlocked_paise)
}

/// What can be done with a treat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreatAction {
    /// `expect_unlocked_paise`: the jar's unlocked money as the page read it (a stale page is 409).
    Enjoy { treat_id: String, expect_unlocked_paise: i64 },
    Cancel { claim_id: String },
    /// "I moved it": a money treat's take back is in the spending account now.
    Moved { take_back_id: String },
}

/// One write an action makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreatWrite {
    /// Written after the take back it names.
    AddClaim(ClaimIn),
    AddTakeBack(TakeBackIn),
    /// A money treat's claim goes with its take back (the FK cascades, F-I6); a free one's alone.
    RemoveClaim { claim_id: String },
    /// "I moved it" (the take-back tap writer): reserve → spending account, `amount` each way.
    RecordTap { take_back_id: String, amount: i64 },
}

/// Why an action was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreatRefusal {
    /// Not one of your treats, claims or treat take backs: 404.
    NotATreat,
    /// 409 with what it still needs.
    Locked(String),
    /// The jar changed since the page read it: 409.
    Stale,
    /// Already moved: 409.
    AlreadyMoved,
}

impl TreatRefusal {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotATreat => 404,
            _ => 409,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::NotATreat => "Treat not found".into(),
            Self::Locked(why) => why.clone(),
            Self::Stale => "The jar has changed since this page was read. Look again.".into(),
            Self::AlreadyMoved => "That treat's money has already moved.".into(),
        }
    }
}

/// The writes `action` makes on the settled `input` and `plan`; `new_id` names new rows.
pub fn decide(input: &PlanInput, plan: &Plan, action: &TreatAction, new_id: &mut dyn FnMut() -> String) -> Result<Vec<TreatWrite>, TreatRefusal> {
    match action {
        TreatAction::Enjoy { treat_id, expect_unlocked_paise } => {
            let t = input.treat.treats.iter().find(|t| &t.id == treat_id && !t.archived).ok_or(TreatRefusal::NotATreat)?;
            if *expect_unlocked_paise != plan.treat_jar.unlocked_paise {
                return Err(TreatRefusal::Stale);
            }
            if let TreatState::Locked(why) = state_of(input, plan, t) {
                return Err(TreatRefusal::Locked(why));
            }
            let mut writes = Vec::new();
            let take_back_id = match (t.kind, t.cost) {
                (TreatKind::Money, Some(cost)) => {
                    let id = new_id();
                    writes.push(TreatWrite::AddTakeBack(TakeBackIn {
                        id: id.clone(),
                        goal_id: None,
                        reason: TakeBackReason::Treat,
                        amount: cost,
                        on: input.today,
                        to_spending: true,
                        moved_on: None,
                    }));
                    Some(id)
                }
                _ => None,
            };
            writes.push(TreatWrite::AddClaim(ClaimIn { id: new_id(), treat_id: t.id.clone(), on: input.today, take_back_id }));
            Ok(writes)
        }
        TreatAction::Cancel { claim_id } => {
            let c = input.treat.claims.iter().find(|c| &c.id == claim_id).ok_or(TreatRefusal::NotATreat)?;
            if let Some(tb) = &c.take_back_id
                && input.take_backs.iter().any(|t| &t.id == tb && t.moved_on.is_some())
            {
                return Err(TreatRefusal::AlreadyMoved);
            }
            Ok(vec![TreatWrite::RemoveClaim { claim_id: claim_id.clone() }])
        }
        TreatAction::Moved { take_back_id } => {
            let t = input
                .take_backs
                .iter()
                .find(|t| &t.id == take_back_id && t.reason == TakeBackReason::Treat && input.treat.claims.iter().any(|c| c.take_back_id.as_ref() == Some(take_back_id)))
                .ok_or(TreatRefusal::NotATreat)?;
            if t.moved_on.is_some() {
                return Err(TreatRefusal::AlreadyMoved);
            }
            Ok(vec![TreatWrite::RecordTap { take_back_id: take_back_id.clone(), amount: t.amount }])
        }
    }
}

#[cfg(test)]
#[path = "treats_tests.rs"]
mod tests;

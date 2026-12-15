//! Spare money in the reserve (the reserve half of the old `handlers/surplus.rs`, same paths).
//!
//! * `GET /api/plan/surplus` → `{reserve: SparePlan}`: the engine's own `Plan.spare`.
//! * `POST /api/plan/spare/apply {spare_paise}`: records that plan. A bill's money becomes a
//!   set-aside for its next due date (`bill_set_asides`), a goal's a contribution
//!   (`goal_contributions`). The money is already in the reserve, so no balance moves. A
//!   `spare_paise` that is not the plan's current spare is refused with 409 (the reserve changed
//!   since it was shown); nothing to apply is a 400.
//!
//! The old surplus suggestions (save more, the rewards wishlist) are not ported: the spec removes
//! them.

use axum::{extract::State, http::StatusCode, Extension, Json};
use serde::{Deserialize, Serialize};

use super::{begin_write, finish_write};
use crate::{
    db::money::{goals, plan_for},
    http::{
        auth::User,
        error::{bad_request, AppError},
    },
    rules::money::spare::SparePlan,
    state::AppState,
};

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct SurplusOut {
    pub reserve: SparePlan,
}

/// `GET /api/plan/surplus`.
pub async fn surplus(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<SurplusOut>, AppError> {
    Ok(Json(SurplusOut { reserve: plan_for(&state, &user_id).await?.1.spare }))
}

#[derive(Deserialize)]
pub struct ApplySpare {
    /// The spare the person was shown: if the reserve has changed since, nothing is applied.
    pub spare_paise: i64,
}

/// `POST /api/plan/spare/apply`.
pub async fn apply(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<ApplySpare>) -> Result<Json<SurplusOut>, AppError> {
    let (mut tx, plan) = begin_write(&state, &user_id).await?;
    let spare = plan.spare;
    if spare.spare_paise != p.spare_paise {
        return Err(AppError(StatusCode::CONFLICT, format!("{} has changed since: look at the plan again", spare.account_name)));
    }
    if spare.steps.is_empty() {
        return Err(bad_request("There is no spare money to put to work"));
    }
    let (today, now) = (state.today(), state.now());
    let note = format!("Spare money in {}", spare.account_name);
    for s in &spare.steps {
        match (s.kind, &s.due_on) {
            ("bill", Some(due)) => goals::set_aside(&mut tx, &user_id, &s.id, due, s.amount_paise, now).await?,
            _ => goals::contribute(&mut tx, &s.id, s.amount_paise, today, &note, now).await?,
        }
    }
    let after = finish_write(&state, &user_id, tx).await?;
    Ok(Json(SurplusOut { reserve: after.spare }))
}

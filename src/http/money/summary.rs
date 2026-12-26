//! `GET /api/dashboard/summary`: the engine's whole plan for today.

use axum::{Extension, Json, extract::State};

use crate::{
    db::money::plan_for,
    http::{auth::User, error::AppError},
    rules::money::Plan,
    state::AppState,
};

pub async fn summary(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Plan>, AppError> {
    Ok(Json(plan_for(&state, &user_id).await?.1))
}

/// Read a consistent snapshot without posting any scheduled income or goal moves.
pub async fn calendar(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<crate::rules::money::targets::CalendarTarget>>, AppError> {
    // read-only transaction for one consistent projection
    let mut tx = state.db.begin().await?;
    let input = crate::db::money::load_input_with(&mut tx, &user_id, state.today(), state.utc_offset_minutes, false).await?;
    tx.rollback().await?;
    Ok(Json(crate::rules::money::targets::targets(&input)))
}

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

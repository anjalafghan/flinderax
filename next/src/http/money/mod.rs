//! The money routes. Every one answers from `db::money::plan_for`: one settle, one load, one plan.

pub mod summary;

use axum::{Router, routing::get};

use crate::{http::auth::protected, state::AppState};

/// The money routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/dashboard/summary", get(summary::summary)).with_state(state.clone()))
}

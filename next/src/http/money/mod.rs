//! The money routes. Every one answers from `db::money::plan_for`: one settle, one load, one plan.

pub mod questions;
pub mod summary;

use axum::{
    Router,
    routing::{get, post},
};

use crate::{http::auth::protected, state::AppState};

/// The money routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/dashboard/summary", get(summary::summary))
            .route("/api/money/questions", get(questions::list))
            .route("/api/money/questions/answer", post(questions::answer))
            .route("/api/money/questions/clear", post(questions::clear))
            .with_state(state.clone()),
    )
}

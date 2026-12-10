//! The money routes. Every one answers from `db::money::plan_for`: one settle, one load, one plan.

pub mod moves;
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
            .route("/api/moves/record", post(moves::record))
            .route("/api/moves/undo", post(moves::undo))
            .route("/api/moves/list", get(moves::list))
            .route("/api/moves/transfers", get(moves::transfers))
            .route("/api/moves/purpose", post(moves::purpose))
            .route("/api/money/questions", get(questions::list))
            .route("/api/money/questions/answer", post(questions::answer))
            .route("/api/money/questions/clear", post(questions::clear))
            .with_state(state.clone()),
    )
}

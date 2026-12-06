use axum::{routing::{get, post}, Router};
use crate::handlers::{moves, transfers};
use crate::models::AppState;

pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/record", post(moves::record))
        .route("/undo", post(moves::undo))
        .route("/list", get(moves::list))
        .route("/transfers", get(transfers::list))
        .route("/purpose", post(transfers::set_purpose))
        .with_state(state)
}

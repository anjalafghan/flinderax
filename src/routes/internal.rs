use axum::{routing::post, Router};

use crate::handlers::{backup, push};
use crate::models::AppState;

/// Called by scheduled jobs, not people: each handler checks its own bearer secret (and answers 404
/// when that secret isn't set, as if the route didn't exist).
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/push/run", post(push::run_round))
        .route("/backup/run", post(backup::run))
        .route("/errors", post(crate::server_errors::list))
        .route("/backup/photos", post(backup::photo_list))
        .route("/backup/photos/{name}", post(backup::photo_get))
        .with_state(state)
}

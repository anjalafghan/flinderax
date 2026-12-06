use axum::{
    routing::{get, post},
    Router,
};

use crate::handlers::push;
use crate::models::AppState;

/// This device's notifications: on, off, and whether they are.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/", get(push::status))
        .route("/subscribe", post(push::subscribe))
        .route("/unsubscribe", post(push::unsubscribe))
        .with_state(state)
}

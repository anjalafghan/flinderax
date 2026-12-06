use axum::{
    routing::{get, post},
    Router,
};

use crate::handlers::{couple_goals, wedding};
use crate::models::AppState;

/// Goals we save for together, and a wedding budget's items and payments under one of them.
pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/", get(couple_goals::list).post(couple_goals::create))
        .route("/{id}/contribute", post(couple_goals::contribute))
        .route("/{id}/contributions/{cid}/delete", post(couple_goals::delete_contribution))
        .route("/{id}/archive", post(couple_goals::archive))
        .route("/{id}/budget", get(wedding::budget))
        .route("/{id}/items", post(wedding::create_item))
        .route("/{id}/items/{item_id}", post(wedding::update_item))
        .route("/{id}/items/{item_id}/delete", post(wedding::delete_item))
        .route("/{id}/items/{item_id}/milestones", post(wedding::create_milestone))
        .route("/{id}/milestones/{mid}", post(wedding::update_milestone))
        .route("/{id}/milestones/{mid}/delete", post(wedding::delete_milestone))
        .route("/{id}/milestones/{mid}/pay", post(wedding::pay))
        .route("/{id}/milestones/{mid}/unpay", post(wedding::unpay))
        .with_state(state)
}

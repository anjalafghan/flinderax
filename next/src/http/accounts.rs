//! `GET /api/accounts`: the signed-in person's accounts with each balance and how fresh it is: the
//! real figure's instant and kind, and how many amount-only moves count on top of it, so a page can
//! say "₹X · bank text 5 min ago · 2 moves since". Stage 2 builds the rest of the money engine here.

use axum::{Extension, Json, Router, extract::State, routing::get};

use crate::{
    db::ledger::{self, AccountRow},
    http::{
        auth::{User, protected},
        error::AppError,
    },
    state::AppState,
};

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<AccountRow>>, AppError> {
    Ok(Json(ledger::list_accounts(&state.db, &user_id).await?))
}

/// `GET /api/accounts`, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/accounts", get(list)).with_state(state.clone()))
}

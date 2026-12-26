//! "Which card was this for?" (`rules::money::card_payment`).
//!
//! * The open questions come with the plan (`GET /api/dashboard/summary` → `card_payments`).
//! * `POST /api/money/card_payments/answer {txn_id, card_id}`: takes the payment off that card
//!   (`card_id: null`: not one of my cards) and returns the plan after it. Not one of the caller's
//!   open questions, or not their card: 404.
//! * `POST /api/money/card_payments/clear {txn_id}`: undoes it. No such answer: 404.

use axum::{Extension, Json, extract::State};
use serde::Deserialize;

use crate::{
    db::money::card_payments as db,
    http::{
        auth::User,
        error::{not_found, AppError},
        money::{begin_write_settled, finish_write},
    },
    rules::money::Plan,
    state::AppState,
};

#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct CardPaymentBody {
    pub txn_id: String,
    /// `null`: not one of my cards.
    pub card_id: Option<String>,
}

#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct CardPaymentRef {
    pub txn_id: String,
}

pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<CardPaymentBody>) -> Result<Json<Plan>, AppError> {
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
    let Some(q) = s.input.card_payments.iter().find(|q| q.txn_id == body.txn_id) else { return Err(not_found("No such question")) };
    // Every card of theirs is among the choices.
    if body.card_id.as_ref().is_some_and(|id| !q.cards.iter().any(|c| c.card_id == *id)) {
        return Err(not_found("Card not found"));
    }
    db::answer(&mut tx, &user_id, &q.txn_id, body.card_id.as_deref(), state.now()).await?;
    Ok(Json(finish_write(&state, &user_id, tx).await?))
}

pub async fn clear(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<CardPaymentRef>) -> Result<Json<Plan>, AppError> {
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    if !db::clear(&mut tx, &user_id, &body.txn_id).await? {
        return Err(not_found("No such answer"));
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?))
}

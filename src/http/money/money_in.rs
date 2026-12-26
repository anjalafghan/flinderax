//! Money in (S7-T13): "₹31,000 came into HDFC on 18 Dec. What was it?"
//!
//! * The open questions come with the plan (`GET /api/dashboard/summary` → `money_in`).
//! * `POST /api/money/money_in/answer {id, answer: save | spend}`: files the credit under the answer
//!   (locked), or for a typed balance's gap (`gap:<account>`) types one credit for it, and returns
//!   the plan after it. Not one of the caller's open questions: 404. A gap a credit of its amount
//!   already explains: 409. Honours `Idempotency-Key` (the auth layer's).

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::Deserialize;

use crate::{
    db::money::money_in::{self, Refused},
    http::{
        auth::User,
        error::{not_found, AppError},
        money::{begin_write_settled, finish_write},
    },
    rules::money::{money_in::MoneyInAnswer, Plan},
    state::AppState,
};

#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct MoneyInBody {
    /// The question's id: the credit's txn id, or `gap:<account>`.
    pub id: String,
    pub answer: MoneyInAnswer,
}

pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<MoneyInBody>) -> Result<Json<Plan>, AppError> {
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
    let Some(q) = s.input.money_in.iter().find(|q| q.id == body.id) else { return Err(not_found("No such question")) };
    if let Err(Refused::AlreadyThere) = money_in::answer(&mut tx, &user_id, q, body.answer, s.plan.period.start, state.now()).await? {
        return Err(AppError(StatusCode::CONFLICT, "That money is already in the list: answer it there".into()));
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?))
}

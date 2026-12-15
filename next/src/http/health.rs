//! Health (Stage 4): a weight and a waist every three months, and check-ups.
//!
//! * `GET /api/health` → `HealthOut`.
//! * `POST /api/health/add {kind, measured_on, value | value_x10, note?}`: `value` is the typed
//!   "70.5" (705 tenths). Weight 20.0-300.0, waist 40.0-200.0 (422 `value`); a future or unreadable
//!   day is 422 `measured_on`; a check-up takes no value. Answers `HealthOut`.
//! * `POST /api/health/delete {mark_id}`: another person's id is 404. Answers `HealthOut`.
//!
//! Everything is the caller's own. Every POST honours `Idempotency-Key` (the auth layer's).

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use nanoid::nanoid;
use serde::Deserialize;

use crate::{
    db::health as db,
    http::{
        auth::{protected, User},
        error::{invalid_field, not_found, AppError},
    },
    rules::{
        dates::parse_ymd,
        health::{health_out, tenths, HealthOut, Kind},
    },
    state::AppState,
};

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct AddBody {
    #[ts(type = "\"weight\" | \"waist\" | \"checkup\"")]
    pub kind: String,
    /// `YYYY-MM-DD`, not in the future.
    pub measured_on: String,
    /// As typed: "70.5".
    pub value: Option<String>,
    pub value_x10: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct DeleteBody {
    pub mark_id: String,
}

async fn out(state: &AppState, user_id: &str) -> Result<HealthOut, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(health_out(&db::marks(&mut conn, user_id).await?, state.today()))
}

pub async fn read(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<HealthOut>, AppError> {
    Ok(Json(out(&state, &user_id).await?))
}

pub async fn add(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<AddBody>) -> Result<Response, AppError> {
    let Some(kind) = Kind::parse(&b.kind) else { return Ok(invalid_field("kind", "Pick weight, waist or check-up.")) };
    let Some(on) = parse_ymd(&b.measured_on).filter(|d| *d <= state.today()) else {
        return Ok(invalid_field("measured_on", "Use a day like 2026-12-14, not in the future."));
    };
    let note = b.note.as_deref().unwrap_or("").trim().to_string();
    if note.chars().count() > 400 {
        return Ok(invalid_field("note", "A note is at most 400 characters."));
    }
    let value = match kind {
        Kind::Checkup if b.value.is_some() || b.value_x10.is_some() => return Ok(invalid_field("value", "A check-up has no value.")),
        Kind::Checkup => None,
        _ => {
            let typed = match (&b.value, b.value_x10) {
                (Some(text), _) => tenths(text),
                (None, v) => v,
            };
            let range = if kind == Kind::Weight { 200..=3000 } else { 400..=2000 };
            match typed.filter(|v| range.contains(v)) {
                Some(v) => Some(v),
                None => {
                    let msg = if kind == Kind::Weight { "Weight is 20 to 300 kg, like 70.5." } else { "Waist is 40 to 200 cm, like 82.5." };
                    return Ok(invalid_field("value", msg));
                }
            }
        }
    };
    let kind_text = match kind {
        Kind::Weight => "weight",
        Kind::Waist => "waist",
        Kind::Checkup => "checkup",
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    db::add(&mut tx, &user_id, &nanoid!(), &db::NewMark { kind: kind_text, on, value_x10: value, note: &note }, state.now()).await?;
    tx.commit().await?;
    Ok(Json(out(&state, &user_id).await?).into_response())
}

pub async fn delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<DeleteBody>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::delete(&mut tx, &user_id, &b.mark_id).await? {
        return Err(not_found("No such reading"));
    }
    tx.commit().await?;
    Ok(Json(out(&state, &user_id).await?).into_response())
}

/// The health routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/health", get(read)).route("/api/health/add", post(add)).route("/api/health/delete", post(delete)).with_state(state.clone()))
}

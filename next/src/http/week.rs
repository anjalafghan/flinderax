//! The weekly check (Stage 4).
//!
//! * `GET /api/week` → `WeekOut`: the engine's own `week` (the summary's), through `plan_for`.
//! * `POST /api/week/tick {day, habit, done}`: a gym or healthy answer for a day of this week or last
//!   (422 `day` with `check_refusal`'s words; 422 `habit`).
//! * `POST /api/week/food {day, healthy}`: the food nudge's answer, a healthy tick from `food`.
//! * `POST /api/week/targets {gym_days, healthy_days}`: each 1-7 (422 on the field).
//!
//! Every POST is one write that can change what a week unlocks (F-M16): `begin_write_settled` →
//! write → `finish_write`, and answers the new `WeekOut`. Everything is the caller's own: no route
//! names a person, so another person's week is never reachable. Every POST honours
//! `Idempotency-Key` (the auth layer's).

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;

use super::money::{begin_write_settled, finish_write};
use crate::{
    db::{money::plan_for, week as db},
    http::{
        auth::{protected, User},
        error::{invalid_field, AppError},
    },
    rules::{
        dates::parse_ymd_prefix,
        week::{check_refusal, out::WeekOut, Habit},
    },
    state::AppState,
};

/// A gym or healthy answer for one day.
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TickBody {
    /// `YYYY-MM-DD`.
    pub day: String,
    #[ts(type = "\"gym\" | \"healthy\"")]
    pub habit: String,
    pub done: bool,
}

/// The answer to "Was Tuesday healthy?".
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct FoodBody {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub healthy: bool,
}

/// The week's two targets, days a week.
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TargetsBody {
    pub gym_days: i64,
    pub healthy_days: i64,
}

pub async fn week(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<WeekOut>, AppError> {
    Ok(Json(plan_for(&state, &user_id).await?.1.week))
}

/// One write: `day` checked against this week and last, then `habit` ticked from `source`.
async fn write_tick(state: &AppState, user_id: &str, day: &str, habit: Habit, done: bool, source: &str) -> Result<Response, AppError> {
    let Some(on) = parse_ymd_prefix(day).filter(|_| day.len() == 10) else {
        return Ok(invalid_field("day", "Use a day like 2026-12-14."));
    };
    let (mut tx, s) = begin_write_settled(state, user_id).await?;
    if let Some(why) = check_refusal(on, state.today(), s.input.week.week_start_day) {
        return Ok(invalid_field("day", why));
    }
    db::set_tick(&mut tx, user_id, on, habit, done, source, state.now()).await?;
    Ok(Json(finish_write(state, user_id, tx).await?.week).into_response())
}

pub async fn tick(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TickBody>) -> Result<Response, AppError> {
    let habit = match b.habit.as_str() {
        "gym" => Habit::Gym,
        "healthy" => Habit::Healthy,
        _ => return Ok(invalid_field("habit", "Tick the gym or eating healthy.")),
    };
    write_tick(&state, &user_id, &b.day, habit, b.done, "tap").await
}

pub async fn food(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FoodBody>) -> Result<Response, AppError> {
    write_tick(&state, &user_id, &b.day, Habit::Healthy, b.healthy, "food").await
}

pub async fn targets(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TargetsBody>) -> Result<Response, AppError> {
    for (field, days) in [("gym_days", b.gym_days), ("healthy_days", b.healthy_days)] {
        if !(1..=7).contains(&days) {
            return Ok(invalid_field(field, "Pick 1 to 7 days a week."));
        }
    }
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    db::set_targets(&mut tx, &user_id, b.gym_days, b.healthy_days).await?;
    Ok(Json(finish_write(&state, &user_id, tx).await?.week).into_response())
}

/// The week routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/week", get(week))
            .route("/api/week/tick", post(tick))
            .route("/api/week/food", post(food))
            .route("/api/week/targets", post(targets))
            .with_state(state.clone()),
    )
}

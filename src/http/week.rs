//! The weekly check (Stage 4).
//!
//! * `GET /api/week` → `WeekOut`: the engine's own `week` (the summary's), through `plan_for`.
//! * `GET /api/week/year/{year}` → `HabitYear`: every gym and eating answer of a year, and the days
//!   of your dates (never a surprise still sealed from you).
//! * `POST /api/week/tick {day, habit, done}`: a gym or healthy answer for a day of this week or last
//!   (422 `day` with `check_refusal`'s words; 422 `habit`).
//! * `POST /api/week/food {day, healthy}`: the food nudge's answer, a healthy tick from `food`.
//! * `GET /api/week/settings` → `WeekSettingsOut`: the targets and the eating-out limit, to edit.
//! * `POST /api/week/targets {gym_days, healthy_days, eating_out_cap?}`: each 1-7 (422 on the field);
//!   the limit is rupees as typed, `""` clears it, left out keeps it.
//!
//! Every POST is one write that can change what a week unlocks (F-M16): `begin_write_settled` →
//! write → `finish_write`, and answers the new `WeekOut`. Everything is the caller's own: no route
//! names a person, so another person's week is never reachable. One thing crosses over: a day *both*
//! partners ticked, and only while both have said yes (`POST /api/week/share {on}`). Every POST honours
//! `Idempotency-Key` (the auth layer's).

use axum::{
    extract::{Path, State},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};

use super::money::{begin_write_settled, finish_write};
use crate::{
    db::{money::plan_for, week as db},
    http::{
        auth::{protected, User},
        error::{invalid_field, not_found, AppError},
    },
    rules::{
        dates::parse_ymd_prefix,
        week::{check_refusal, out::WeekOut, Habit},
    },
    state::AppState,
    validate::{paise_from_text, positive_amount},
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

/// The week's two targets, days a week, and the monthly eating-out limit.
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TargetsBody {
    pub gym_days: i64,
    pub healthy_days: i64,
    /// Rupees as typed ("4000", "₹4,000"); `""` means no limit; left out keeps the current one.
    #[serde(default)]
    #[ts(optional)]
    pub eating_out_cap: Option<String>,
}

/// What the weekly check's settings form starts from.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct WeekSettingsOut {
    pub gym_days: i64,
    pub healthy_days: i64,
    pub eating_out_cap_paise: Option<i64>,
}

pub async fn settings(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<WeekSettingsOut>, AppError> {
    let mut conn = state.db.acquire().await?;
    let s = db::settings(&mut conn, &user_id).await?;
    Ok(Json(WeekSettingsOut { gym_days: s.gym_days, healthy_days: s.healthy_days, eating_out_cap_paise: s.eating_out_cap }))
}

pub async fn week(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<WeekOut>, AppError> {
    Ok(Json(plan_for(&state, &user_id).await?.1.week))
}

/// One day of a year's grid: what was answered, and whether you had a date.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct HabitDay {
    /// `YYYY-MM-DD`.
    pub day: String,
    pub gym: Option<bool>,
    pub healthy: Option<bool>,
    pub dates: bool,
    /// Both of you did it, when both of you share your ticks.
    pub both_gym: bool,
    pub both_healthy: bool,
}

/// Whether the days you both did it are shown: only once both have said yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Sharing {
    pub mine: bool,
    pub theirs: bool,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct ShareBody {
    pub on: bool,
}

/// A year of habits: only the days with something to show, oldest first.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct HabitYear {
    pub year: i32,
    /// The first year with an answer or a date, to page back to.
    pub first_year: i32,
    pub today: String,
    /// `None` without a partner.
    pub sharing: Option<Sharing>,
    pub days: Vec<HabitDay>,
}

pub async fn year(State(state): State<AppState>, Extension((user_id, _)): User, Path(year): Path<i32>) -> Result<Json<HabitYear>, AppError> {
    let today = state.today();
    if !(2000..=today.year()).contains(&year) {
        return Err(not_found("No such year"));
    }
    let (first, days) = db::habit_year(&state.db, &user_id, year, today, state.utc_offset_minutes).await?;
    let sharing = db::sharing(&state.db, &user_id).await?;
    Ok(Json(HabitYear { sharing, year, first_year: first.min(today.year()), today: today.to_string(), days }))
}

/// `POST /api/week/share {on}`: whether your partner may see the days you both did a habit. 404 without
/// a partner.
pub async fn share(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<ShareBody>) -> Result<Json<Sharing>, AppError> {
    db::set_sharing(&state.db, &user_id, b.on, state.now()).await?;
    db::sharing(&state.db, &user_id).await?.map(Json).ok_or_else(|| not_found("You have no partner in joy yet"))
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
    // Some(None): clear the limit; None: keep it.
    let cap = match b.eating_out_cap.as_deref().map(str::trim) {
        None => None,
        Some("") => Some(None),
        Some(text) => match paise_from_text(text).and_then(positive_amount) {
            Ok(p) => Some(Some(p)),
            Err(why) => return Ok(invalid_field("eating_out_cap", why)),
        },
    };
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    db::set_targets(&mut tx, &user_id, b.gym_days, b.healthy_days).await?;
    if let Some(cap) = cap {
        db::set_eating_out_cap(&mut tx, &user_id, cap).await?;
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?.week).into_response())
}

use crate::db::practice::{self, Practice, PracticeAction};

async fn practice_get(State(state): State<AppState>, Extension((user, _)): User) -> Result<Json<Practice>, AppError> {
    // read-only transaction: keep the month counts and its days on one snapshot.
    let mut tx = state.db.begin().await?;
    let page = practice::load(&mut tx, &user, state.today()).await?;
    tx.commit().await?;
    Ok(Json(page))
}

async fn practice_post(State(state): State<AppState>, Extension((user, _)): User, Json(action): Json<PracticeAction>) -> Result<Json<Practice>, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let today = state.today();
    practice::write(&mut tx, &user, today, &crate::time::to_rfc3339(state.now()), action).await?;
    let page = practice::load(&mut tx, &user, today).await?;
    tx.commit().await?;
    Ok(Json(page))
}

use crate::db::habits::{self, HabitAction};
use crate::rules::habit_plan::HabitBoard;

async fn habits_get(State(state): State<AppState>, Extension((user, _)): User) -> Result<Json<HabitBoard>, AppError> {
    // read-only transaction: read the week, manual checks and visible dates together.
    let mut tx = state.db.begin().await?;
    let today = state.today();
    let first = habits::start(&mut tx, &user, today).await?;
    let page = habits::load(&mut tx, &user, first, today, state.utc_offset_minutes).await?;
    tx.commit().await?;
    Ok(Json(page))
}

async fn habits_post(State(state): State<AppState>, Extension((user, _)): User, Json(action): Json<HabitAction>) -> Result<Json<HabitBoard>, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let today = state.today();
    let first = habits::start(&mut tx, &user, today).await?;
    habits::write(&mut tx, &user, first, today, state.utc_offset_minutes, action).await?;
    let page = habits::load(&mut tx, &user, first, today, state.utc_offset_minutes).await?;
    tx.commit().await?;
    Ok(Json(page))
}

/// The week routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/week/habits", get(habits_get).post(habits_post))
            .route("/api/week/practice", get(practice_get).post(practice_post))
            .route("/api/week", get(week))
            .route("/api/week/year/{year}", get(year))
            .route("/api/week/tick", post(tick))
            .route("/api/week/food", post(food))
            .route("/api/week/settings", get(settings))
            .route("/api/week/targets", post(targets))
            .route("/api/week/share", post(share))
            .with_state(state.clone()),
    )
}

//! Treats and the treat jar (Stage 4).
//!
//! * `GET /api/treats` → `TreatsOut`: the jar, the list and what can still be cancelled.
//! * `POST /api/treats/create {name, kind, cost | cost_paise, unlock_weeks?, unlock_jar | unlock_jar_paise?}`,
//!   `/update {treat_id, …}`, `/archive {treat_id}`: 422 per field, matching the table's CHECKs;
//!   typed rupees go through `validate::paise_from_text`.
//! * `POST /api/treats/enjoy {treat_id, expect_unlocked_paise}`, `/enjoy/cancel {claim_id}`,
//!   `/moved {take_back_id}`: `treats::decide` on the settled state, then `db::money::treats::execute`
//!   (404 for anything not the caller's, 409 locked, stale or already moved).
//! * `POST /api/treats/budget {answer: "approve" | "decline", paise}`: the safety-net proposal; 409
//!   when `paise` is not the proposal shown (or there is none).
//! * `POST /api/treats/settings {on}`: off sets the line to 0 for every period not frozen yet (M15);
//!   on sets ₹1,000 and, with no jar yet, starts it next pay period.
//!
//! Every POST is one write (`begin_write_settled` → write → `finish_write_settled`) and answers the
//! new `TreatsOut`. Every POST honours `Idempotency-Key` (the auth layer's).

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::Value;

use super::money::{begin_write_settled, finish_write_settled};
use crate::{
    db::money::{plan_for, treats as db, wants::Exec},
    http::{
        auth::{protected, User},
        error::{invalid_field, not_found, AppError},
    },
    rules::money::{
        treat_jar::{TreatKind, TREAT_BASE_PAISE},
        treats::{decide, treats_out, TreatAction, TreatRefusal, TreatsOut},
    },
    state::AppState,
    time::to_rfc3339,
    validate,
};

/// A treat as typed.
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TreatBody {
    #[serde(default)]
    pub treat_id: Option<String>,
    pub name: String,
    #[ts(type = "\"money\" | \"free\"")]
    pub kind: String,
    #[serde(default)]
    pub cost_paise: Option<i64>,
    #[serde(default)]
    pub unlock_weeks: Option<i64>,
    #[serde(default)]
    pub unlock_jar_paise: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TreatIdBody {
    pub treat_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct EnjoyBody {
    pub treat_id: String,
    pub expect_unlocked_paise: i64,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct ClaimBody {
    pub claim_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TreatMovedBody {
    pub take_back_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TreatBudgetBody {
    #[ts(type = "\"approve\" | \"decline\"")]
    pub answer: String,
    pub paise: i64,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct TreatSettingsBody {
    pub on: bool,
}

fn conflict(msg: impl Into<String>) -> Response {
    AppError(StatusCode::CONFLICT, msg.into()).into_response()
}

/// `{name}` as typed rupees stands in for `{name}_paise`.
fn money_text(body: &mut Value, names: &[&str]) -> Result<(), Response> {
    for name in names {
        let paise = format!("{name}_paise");
        if body.get(&paise).is_none_or(Value::is_null)
            && let Some(text) = body.get(*name).and_then(Value::as_str)
        {
            let v = validate::paise_from_text(text).map_err(|e| invalid_field(&paise, e))?;
            body[&paise] = v.into();
        }
        if let Some(o) = body.as_object_mut() {
            o.remove(*name);
        }
    }
    Ok(())
}

/// A checked treat: (name, kind, cost, unlock weeks, unlock jar), the table's CHECKs as 422s.
type Checked = (String, TreatKind, Option<i64>, Option<i64>, Option<i64>);

fn check(mut body: Value) -> Result<(Option<String>, Checked), Response> {
    money_text(&mut body, &["cost", "unlock_jar"])?;
    let b: TreatBody = serde_json::from_value(body).map_err(|e| AppError(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response())?;
    let name = b.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(invalid_field("name", "Give it a name of up to 80 letters."));
    }
    let Some(kind) = TreatKind::parse(&b.kind) else { return Err(invalid_field("kind", "A treat costs money or is free.")) };
    if b.unlock_weeks.is_some_and(|w| !(1..=52).contains(&w)) {
        return Err(invalid_field("unlock_weeks", "Pick 1 to 52 good weeks."));
    }
    match kind {
        TreatKind::Money => {
            if b.cost_paise.is_none_or(|c| c <= 0) {
                return Err(invalid_field("cost_paise", "What does it cost?"));
            }
            if b.unlock_jar_paise.is_some() {
                return Err(invalid_field("unlock_jar_paise", "Only a free treat waits for the jar."));
            }
        }
        TreatKind::Free => {
            if b.cost_paise.is_some() {
                return Err(invalid_field("cost_paise", "A free treat costs nothing."));
            }
            if b.unlock_jar_paise.is_some_and(|j| j <= 0) {
                return Err(invalid_field("unlock_jar_paise", "Say how much the jar should hold."));
            }
            if b.unlock_weeks.is_none() && b.unlock_jar_paise.is_none() {
                return Err(invalid_field("unlock_weeks", "Say how many good weeks it waits for."));
            }
        }
    }
    Ok((b.treat_id, (name, kind, b.cost_paise, b.unlock_weeks, b.unlock_jar_paise)))
}

/// Ends a write and answers the new page.
async fn done(state: &AppState, user_id: &str, tx: sqlx::Transaction<'static, sqlx::Sqlite>) -> Result<Response, AppError> {
    let s = finish_write_settled(state, user_id, tx).await?;
    Ok(Json(treats_out(&s.input, &s.plan)).into_response())
}

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<TreatsOut>, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    Ok(Json(treats_out(&input, &plan)))
}

pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<Value>) -> Result<Response, AppError> {
    let (_, (name, kind, cost, weeks, jar)) = match check(body) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    sqlx::query("INSERT INTO treats (treat_id, user_id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(nanoid::nanoid!())
        .bind(&user_id)
        .bind(name)
        .bind(kind.as_str())
        .bind(cost)
        .bind(weeks)
        .bind(jar)
        .bind(to_rfc3339(state.now()))
        .execute(&mut *tx)
        .await?;
    done(&state, &user_id, tx).await
}

pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<Value>) -> Result<Response, AppError> {
    let (id, (name, kind, cost, weeks, jar)) = match check(body) {
        Ok(c) => c,
        Err(r) => return Ok(r),
    };
    let Some(id) = id else { return Ok(invalid_field("treat_id", "Which treat?")) };
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    let n = sqlx::query("UPDATE treats SET name = ?, kind = ?, cost_paise = ?, unlock_weeks = ?, unlock_jar_paise = ? WHERE treat_id = ? AND user_id = ?")
        .bind(name)
        .bind(kind.as_str())
        .bind(cost)
        .bind(weeks)
        .bind(jar)
        .bind(&id)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(not_found("Treat not found"));
    }
    done(&state, &user_id, tx).await
}

pub async fn archive(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TreatIdBody>) -> Result<Response, AppError> {
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    let n = sqlx::query("UPDATE treats SET archived = 1 WHERE treat_id = ? AND user_id = ?").bind(&b.treat_id).bind(&user_id).execute(&mut *tx).await?.rows_affected();
    if n == 0 {
        return Err(not_found("Treat not found"));
    }
    done(&state, &user_id, tx).await
}

/// One treat action as one write.
async fn act(state: &AppState, user_id: &str, action: TreatAction) -> Result<Response, AppError> {
    let (mut tx, s) = begin_write_settled(state, user_id).await?;
    let writes = match decide(&s.input, &s.plan, &action, &mut || nanoid::nanoid!()) {
        Ok(w) => w,
        Err(TreatRefusal::NotATreat) => return Err(not_found("Treat not found")),
        Err(r) => return Ok(conflict(r.message())),
    };
    let x = Exec { user_id, today: state.today(), now: state.now(), offset_minutes: state.utc_offset_minutes };
    db::execute(&mut tx, &x, &s.input, &writes).await?;
    done(state, user_id, tx).await
}

pub async fn enjoy(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<EnjoyBody>) -> Result<Response, AppError> {
    act(&state, &user_id, TreatAction::Enjoy { treat_id: b.treat_id, expect_unlocked_paise: b.expect_unlocked_paise }).await
}

pub async fn cancel(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<ClaimBody>) -> Result<Response, AppError> {
    act(&state, &user_id, TreatAction::Cancel { claim_id: b.claim_id }).await
}

pub async fn moved(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TreatMovedBody>) -> Result<Response, AppError> {
    act(&state, &user_id, TreatAction::Moved { take_back_id: b.take_back_id }).await
}

/// Sets the jar's settings columns (a person may have no settings row yet).
async fn set_settings(conn: &mut sqlx::SqliteConnection, user_id: &str, budget: Option<i64>, since: Option<String>, answered: Option<String>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO user_settings (user_id, treat_budget_paise, treat_since, treat_answered_period) VALUES (?1, COALESCE(?2, 100000), ?3, ?4)
         ON CONFLICT (user_id) DO UPDATE SET treat_budget_paise = COALESCE(?2, treat_budget_paise), treat_since = COALESCE(treat_since, ?3),
                                              treat_answered_period = COALESCE(?4, treat_answered_period)",
    )
    .bind(user_id)
    .bind(budget)
    .bind(since)
    .bind(answered)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn budget(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TreatBudgetBody>) -> Result<Response, AppError> {
    let approve = match b.answer.as_str() {
        "approve" => true,
        "decline" => false,
        _ => return Ok(invalid_field("answer", "Approve or decline.")),
    };
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
    let Some(proposal) = s.plan.treat_jar.proposal.as_ref().filter(|p| p.paise == b.paise) else {
        return Ok(conflict("That isn't the proposal any more. Look again."));
    };
    let answered = Some(s.plan.period.start.to_string());
    set_settings(&mut tx, &user_id, approve.then_some(proposal.paise), None, answered).await?;
    done(&state, &user_id, tx).await
}

pub async fn settings(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TreatSettingsBody>) -> Result<Response, AppError> {
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
    if b.on {
        set_settings(&mut tx, &user_id, Some(TREAT_BASE_PAISE), Some(s.plan.period.until.to_string()), None).await?;
    } else {
        set_settings(&mut tx, &user_id, Some(0), None, None).await?;
    }
    done(&state, &user_id, tx).await
}

/// The treat routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/treats", get(list))
            .route("/api/treats/create", post(create))
            .route("/api/treats/update", post(update))
            .route("/api/treats/archive", post(archive))
            .route("/api/treats/enjoy", post(enjoy))
            .route("/api/treats/enjoy/cancel", post(cancel))
            .route("/api/treats/moved", post(moved))
            .route("/api/treats/budget", post(budget))
            .route("/api/treats/settings", post(settings))
            .with_state(state.clone()),
    )
}

//! People: catch-ups, follow-ups, dates and facts (Stage 4).
//!
//! * `GET /api/people` → `PeopleOut`; `GET /api/people/{id}` → `PersonOut`.
//! * `POST /api/people/{create,update,archive,unarchive}` and `/caught-up`, `/caught-up/undo` answer
//!   the list (`PeopleOut`); `/dates/*`, `/facts/*` and `/followups/*` answer the person's page.
//!
//! Everything is the caller's own: another person's id answers 404, exactly like an unknown one.
//! Every POST honours `Idempotency-Key` (the auth layer's).

use axum::{
    extract::{Path, State},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use nanoid::nanoid;
use serde::Deserialize;
use time::Date;

use crate::{
    db::people as db,
    http::{
        auth::{protected, User},
        error::{invalid_field, not_found, AppError},
    },
    rules::{
        dates::parse_ymd,
        people::{people_out, possible_day, DateKind, PeopleOut, PersonOut, CATCH_UP_KINDS, CIRCLES},
    },
    state::AppState,
    validate::{paise_from_text, positive_amount},
};

const NOT_FOUND: &str = "No such person";

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct PersonBody {
    pub name: String,
    pub every_days: Option<i64>,
    /// `family`, `close`, `friend`, `work` or `other` (the default).
    #[serde(default)]
    #[ts(optional)]
    pub circle: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct PersonUpdateBody {
    pub person_id: String,
    pub name: String,
    pub every_days: Option<i64>,
    /// Left out: the person keeps their circle.
    #[serde(default)]
    #[ts(optional)]
    pub circle: Option<String>,
    /// Left out: the person keeps their note.
    #[serde(default)]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct PersonIdBody {
    pub person_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct CaughtUpBody {
    pub person_id: String,
    /// `YYYY-MM-DD`, today when left out; never in the future.
    pub on: Option<String>,
    /// How: `call`, `message`, `met`, `visit`, `meal` (coffee or a meal) or `other`.
    #[serde(default)]
    #[ts(optional)]
    pub kind: Option<String>,
    /// Rupees as typed ("450", "₹1,200.50"): the server turns them into paise.
    #[serde(default)]
    #[ts(optional)]
    pub cost: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct UndoCatchUpBody {
    pub catch_up_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct DateBody {
    pub person_id: String,
    pub kind: String,
    pub label: Option<String>,
    pub month: i64,
    pub day: i64,
    pub year: Option<i64>,
    pub remind_days: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct DateUpdateBody {
    pub date_id: String,
    pub kind: String,
    pub label: Option<String>,
    pub month: i64,
    pub day: i64,
    pub year: Option<i64>,
    pub remind_days: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct DateIdBody {
    pub date_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct FactBody {
    pub person_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct FactIdBody {
    pub fact_id: String,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct FollowupBody {
    pub person_id: String,
    pub text: String,
    /// `YYYY-MM-DD`.
    pub due_on: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct FollowupIdBody {
    pub followup_id: String,
}

/// The first field that is wrong, as a 422 naming it.
type Checked<T> = Result<T, Box<Response>>;

fn bad(field: &str, msg: &str) -> Box<Response> {
    Box::new(invalid_field(field, msg))
}

fn name_of(name: &str) -> Checked<String> {
    let name = name.trim();
    if (1..=80).contains(&name.chars().count()) { Ok(name.to_string()) } else { Err(bad("name", "A name is 1 to 80 characters.")) }
}

fn every_of(every: Option<i64>) -> Checked<Option<i64>> {
    match every {
        Some(d) if !(7..=365).contains(&d) => Err(bad("every_days", "Catch up every 7 to 365 days, or leave it empty.")),
        e => Ok(e),
    }
}

fn circle_of(circle: Option<&str>) -> Checked<Option<String>> {
    match circle.map(str::trim) {
        None => Ok(None),
        Some(c) if CIRCLES.contains(&c) => Ok(Some(c.to_string())),
        Some(_) => Err(bad("circle", "Pick family, close friends, friends, work or other.")),
    }
}

fn note_of(note: Option<&str>) -> Checked<Option<String>> {
    match note.map(str::trim) {
        Some(n) if n.chars().count() > 400 => Err(bad("note", "A note is at most 400 characters.")),
        n => Ok(n.map(str::to_string)),
    }
}

/// A person's fields, checked: (name, every_days, circle, note).
type PersonFields = (String, Option<i64>, Option<String>, Option<String>);

fn person_of(name: &str, every: Option<i64>, circle: Option<&str>, note: Option<&str>) -> Checked<PersonFields> {
    Ok((name_of(name)?, every_of(every)?, circle_of(circle)?, note_of(note)?))
}

/// How a catch-up went, checked: (kind, cost in paise, note).
fn how_of(b: &CaughtUpBody) -> Checked<(Option<String>, Option<i64>, String)> {
    let kind = match b.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        None => None,
        Some(k) if CATCH_UP_KINDS.contains(&k) => Some(k.to_string()),
        Some(_) => return Err(bad("kind", "Pick a call, a message, met up, a visit, coffee or a meal, or other.")),
    };
    let cost = match b.cost.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        None => None,
        Some(c) => Some(paise_from_text(c).and_then(positive_amount).map_err(|m| bad("cost", &m))?),
    };
    let note = note_of(b.note.as_deref())?.unwrap_or_default();
    Ok((kind, cost, note))
}

fn text_of(text: &str) -> Checked<String> {
    let text = text.trim();
    if (1..=400).contains(&text.chars().count()) { Ok(text.to_string()) } else { Err(bad("text", "Write 1 to 400 characters.")) }
}

fn day_of(field: &str, s: &str) -> Checked<Date> {
    parse_ymd(s).ok_or_else(|| bad(field, "Use a day like 2026-12-14."))
}

struct CheckedDate {
    kind: DateKind,
    label: String,
    month: i64,
    day: i64,
    year: Option<i64>,
    remind_days: i64,
}

fn date_of(kind: &str, label: &Option<String>, month: i64, day: i64, year: Option<i64>, remind_days: Option<i64>) -> Checked<CheckedDate> {
    let kind = DateKind::parse(kind).ok_or_else(|| bad("kind", "Pick a birthday, anniversary, remembrance or other."))?;
    let label = label.as_deref().unwrap_or("").trim().to_string();
    if label.chars().count() > 80 {
        return Err(bad("label", "A label is at most 80 characters."));
    }
    let ok_day = u8::try_from(month).ok().zip(u8::try_from(day).ok()).is_some_and(|(m, d)| possible_day(m, d));
    if !ok_day {
        return Err(bad("day", "That day is not on the calendar."));
    }
    if year.is_some_and(|y| !(1900..=2100).contains(&y)) {
        return Err(bad("year", "Use a year from 1900 to 2100, or leave it empty."));
    }
    let remind_days = remind_days.unwrap_or(7);
    if !(0..=60).contains(&remind_days) {
        return Err(bad("remind_days", "Remind 0 to 60 days ahead."));
    }
    Ok(CheckedDate { kind, label, month, day, year, remind_days })
}

fn kind_str(k: DateKind) -> &'static str {
    match k {
        DateKind::Birthday => "birthday",
        DateKind::Anniversary => "anniversary",
        DateKind::Remembrance => "remembrance",
        DateKind::Other => "other",
    }
}

impl CheckedDate {
    fn write(&self) -> db::DateWrite<'_> {
        db::DateWrite { kind: kind_str(self.kind), label: &self.label, month: self.month, day: self.day, year: self.year, remind_days: self.remind_days }
    }
}

async fn list(state: &AppState, user_id: &str) -> Result<PeopleOut, AppError> {
    let mut conn = state.db.acquire().await?;
    let offset = state.utc_offset_minutes;
    let people = db::people(&mut conn, user_id, offset).await?;
    let dates = db::dates(&mut conn, user_id).await?;
    let followups = db::followups(&mut conn, user_id).await?;
    Ok(people_out(&people, &dates, &followups, state.today()))
}

async fn page(state: &AppState, user_id: &str, person_id: &str) -> Result<Response, AppError> {
    let mut conn = state.db.acquire().await?;
    let out: Option<PersonOut> = db::person_out(&mut conn, user_id, person_id, state.today(), state.utc_offset_minutes).await?;
    Ok(Json(out.ok_or_else(|| not_found(NOT_FOUND))?).into_response())
}

pub async fn people_list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<PeopleOut>, AppError> {
    Ok(Json(list(&state, &user_id).await?))
}

pub async fn person(State(state): State<AppState>, Extension((user_id, _)): User, Path(id): Path<String>) -> Result<Response, AppError> {
    page(&state, &user_id, &id).await
}

pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<PersonBody>) -> Result<Response, AppError> {
    let (name, every_days, circle, note) = match person_of(&b.name, b.every_days, b.circle.as_deref(), b.note.as_deref()) {
        Ok(v) => v,
        Err(r) => return Ok(*r),
    };
    let p = db::PersonWrite { name: &name, every_days, circle: circle.as_deref(), note: note.as_deref() };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    db::create_person(&mut tx, &user_id, &nanoid!(), &p, state.now()).await?;
    tx.commit().await?;
    Ok(Json(list(&state, &user_id).await?).into_response())
}

pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<PersonUpdateBody>) -> Result<Response, AppError> {
    let (name, every_days, circle, note) = match person_of(&b.name, b.every_days, b.circle.as_deref(), b.note.as_deref()) {
        Ok(v) => v,
        Err(r) => return Ok(*r),
    };
    let p = db::PersonWrite { name: &name, every_days, circle: circle.as_deref(), note: note.as_deref() };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::update_person(&mut tx, &user_id, &b.person_id, &p).await? {
        return Err(not_found(NOT_FOUND));
    }
    tx.commit().await?;
    Ok(Json(list(&state, &user_id).await?).into_response())
}

async fn archive_to(state: &AppState, user_id: &str, id: &str, archived: bool) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::set_archived(&mut tx, user_id, id, archived).await? {
        return Err(not_found(NOT_FOUND));
    }
    tx.commit().await?;
    Ok(Json(list(state, user_id).await?).into_response())
}

pub async fn archive(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<PersonIdBody>) -> Result<Response, AppError> {
    archive_to(&state, &user_id, &b.person_id, true).await
}

pub async fn unarchive(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<PersonIdBody>) -> Result<Response, AppError> {
    archive_to(&state, &user_id, &b.person_id, false).await
}

pub async fn caught_up(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<CaughtUpBody>) -> Result<Response, AppError> {
    let today = state.today();
    let on = match b.on.as_deref().map(|s| day_of("on", s)).transpose() {
        Ok(on) => on.unwrap_or(today),
        Err(r) => return Ok(*r),
    };
    if on > today {
        return Ok(invalid_field("on", "A catch-up can't be in the future."));
    }
    let (kind, cost_paise, note) = match how_of(&b) {
        Ok(v) => v,
        Err(r) => return Ok(*r),
    };
    let how = db::CatchUpWrite { kind: kind.as_deref(), cost_paise, note: &note };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::owns_person(&mut tx, &user_id, &b.person_id).await? {
        return Err(not_found(NOT_FOUND));
    }
    db::add_catch_up(&mut tx, &user_id, &b.person_id, &nanoid!(), on, &how, state.now()).await?;
    tx.commit().await?;
    Ok(Json(list(&state, &user_id).await?).into_response())
}

pub async fn undo_caught_up(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<UndoCatchUpBody>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    db::remove_catch_up(&mut tx, &user_id, &b.catch_up_id).await?.ok_or_else(|| not_found("No such catch-up"))?;
    tx.commit().await?;
    Ok(Json(list(&state, &user_id).await?).into_response())
}

pub async fn date_create(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<DateBody>) -> Result<Response, AppError> {
    let d = match date_of(&b.kind, &b.label, b.month, b.day, b.year, b.remind_days) {
        Ok(d) => d,
        Err(r) => return Ok(*r),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::owns_person(&mut tx, &user_id, &b.person_id).await? {
        return Err(not_found(NOT_FOUND));
    }
    db::add_date(&mut tx, &user_id, &b.person_id, &nanoid!(), &d.write(), state.now()).await?;
    tx.commit().await?;
    page(&state, &user_id, &b.person_id).await
}

pub async fn date_update(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<DateUpdateBody>) -> Result<Response, AppError> {
    let d = match date_of(&b.kind, &b.label, b.month, b.day, b.year, b.remind_days) {
        Ok(d) => d,
        Err(r) => return Ok(*r),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let person = db::update_date(&mut tx, &user_id, &b.date_id, &d.write()).await?.ok_or_else(|| not_found("No such date"))?;
    tx.commit().await?;
    page(&state, &user_id, &person).await
}

pub async fn date_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<DateIdBody>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let person = db::delete_date(&mut tx, &user_id, &b.date_id).await?.ok_or_else(|| not_found("No such date"))?;
    tx.commit().await?;
    page(&state, &user_id, &person).await
}

pub async fn fact_create(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FactBody>) -> Result<Response, AppError> {
    let text = match text_of(&b.text) {
        Ok(t) => t,
        Err(r) => return Ok(*r),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::owns_person(&mut tx, &user_id, &b.person_id).await? {
        return Err(not_found(NOT_FOUND));
    }
    db::add_fact(&mut tx, &user_id, &b.person_id, &nanoid!(), &text, state.now()).await?;
    tx.commit().await?;
    page(&state, &user_id, &b.person_id).await
}

pub async fn fact_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FactIdBody>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let person = db::delete_fact(&mut tx, &user_id, &b.fact_id).await?.ok_or_else(|| not_found("No such fact"))?;
    tx.commit().await?;
    page(&state, &user_id, &person).await
}

pub async fn followup_create(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FollowupBody>) -> Result<Response, AppError> {
    let checked = text_of(&b.text).and_then(|t| b.due_on.as_deref().map(|s| day_of("due_on", s)).transpose().map(|d| (t, d)));
    let (text, due) = match checked {
        Ok(v) => v,
        Err(r) => return Ok(*r),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !db::owns_person(&mut tx, &user_id, &b.person_id).await? {
        return Err(not_found(NOT_FOUND));
    }
    db::add_followup(&mut tx, &user_id, &b.person_id, &nanoid!(), &text, due, state.now()).await?;
    tx.commit().await?;
    page(&state, &user_id, &b.person_id).await
}

async fn followup_done_to(state: &AppState, user_id: &str, id: &str, on: Option<Date>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let person = db::set_followup_done(&mut tx, user_id, id, on).await?.ok_or_else(|| not_found("No such follow-up"))?;
    tx.commit().await?;
    page(state, user_id, &person).await
}

pub async fn followup_done(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FollowupIdBody>) -> Result<Response, AppError> {
    followup_done_to(&state, &user_id, &b.followup_id, Some(state.today())).await
}

pub async fn followup_undo(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FollowupIdBody>) -> Result<Response, AppError> {
    followup_done_to(&state, &user_id, &b.followup_id, None).await
}

pub async fn followup_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<FollowupIdBody>) -> Result<Response, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let person = db::delete_followup(&mut tx, &user_id, &b.followup_id).await?.ok_or_else(|| not_found("No such follow-up"))?;
    tx.commit().await?;
    page(&state, &user_id, &person).await
}

/// The people routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/people", get(people_list))
            .route("/api/people/{id}", get(person))
            .route("/api/people/create", post(create))
            .route("/api/people/update", post(update))
            .route("/api/people/archive", post(archive))
            .route("/api/people/unarchive", post(unarchive))
            .route("/api/people/caught-up", post(caught_up))
            .route("/api/people/caught-up/undo", post(undo_caught_up))
            .route("/api/people/dates/create", post(date_create))
            .route("/api/people/dates/update", post(date_update))
            .route("/api/people/dates/delete", post(date_delete))
            .route("/api/people/facts/create", post(fact_create))
            .route("/api/people/facts/delete", post(fact_delete))
            .route("/api/people/followups/create", post(followup_create))
            .route("/api/people/followups/done", post(followup_done))
            .route("/api/people/followups/undo", post(followup_undo))
            .route("/api/people/followups/delete", post(followup_delete))
            .with_state(state.clone()),
    )
}

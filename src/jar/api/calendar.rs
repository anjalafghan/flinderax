//! The Calendar: a month of dates, kept and still to come, and the next few whatever their month.
//! Read-only. The year in review is its own page (`year.rs`).
//!
//! `GET /calendar/{month}` (`2026-12`); the SPA page is `/joy/calendar`.

use axum::{
    extract::{Path, State},
    Extension, Json,
};
use serde::Serialize;

use crate::{
    http::error::AppError,
    jar::common::{not_found, User},
    rules::dates::{month_key_of_index, parse_year_month},
    state::AppState,
};

/// One date, or one night at a regular place.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CalendarDate {
    /// `YYYY-MM-DD`, the local day.
    pub day: String,
    pub title: String,
    /// `planned` (still to come), `kept`, or `night` (a regular's night out).
    #[ts(type = "\"planned\" | \"kept\" | \"night\"")]
    pub state: &'static str,
    /// What it cost, or the guess while it is to come: "₹1,500". Empty when unknown.
    pub cost: String,
    /// 0 when not rated.
    pub rating: i64,
    /// SPA path.
    pub href: String,
}

/// `GET /calendar/{month}`
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CalendarOut {
    /// `YYYY-MM`.
    pub month: String,
    pub today: String,
    /// The month's dates, by day.
    pub dates: Vec<CalendarDate>,
    /// The next dates still to come, soonest first, whatever their month.
    pub coming: Vec<CalendarDate>,
}

/// How many dates to come are listed.
const COMING: i64 = 5;

type Row = (String, String, String, i64, i64, i64);

/// A surprise not opened yet is only ever in its planner's calendar.
const DATES: &str = "
    SELECT date(COALESCE(h.planned_at, h.picked_at) + ?1 * 60, 'unixepoch') AS day, a.title AS title,
           CASE WHEN COALESCE(h.planned_at, h.picked_at) > ?4 THEN 'planned' ELSE 'kept' END AS state,
           COALESCE(h.actual_cost, CASE WHEN COALESCE(h.planned_at, h.picked_at) > ?4 THEN COALESCE(h.est_cost, a.est_cost) END, 0) AS cost,
           COALESCE(h.rating, 0) AS rating, h.id AS id
      FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id
     WHERE h.couple_id = ?2 AND h.outcome = 'did_it' AND (h.surprise = 0 OR h.revealed = 1 OR h.drawn_by = ?3)";

pub async fn page(State(s): State<AppState>, Extension((user_id, _)): User, Path(month): Path<String>) -> Result<Json<CalendarOut>, AppError> {
    let index = parse_year_month(&month).filter(|_| month.len() == 7).ok_or_else(|| not_found("No such month"))?;
    let month = month_key_of_index(index);
    let j = super::joy(&s, &user_id).await?;
    let (couple, ctx) = (j.couple.as_str(), &j.ctx);
    let who = j.who as i64;
    let out = |(day, title, state, cost, rating, id): Row| CalendarDate {
        day,
        title: ctx.personalize(&title),
        state: match state.as_str() {
            "planned" => "planned",
            "night" => "night",
            _ => "kept",
        },
        cost: if cost > 0 { ctx.money(cost) } else { String::new() },
        rating,
        href: if state == "night" { format!("/joy/regulars/{id}") } else { format!("/joy/kept#k{id}") },
    };
    let dates: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT * FROM ({DATES}) WHERE strftime('%Y-%m', day) = ?5
         UNION ALL
         SELECT v.day, r.title, 'night', v.amount, 0, r.id FROM joy_regular_visits v JOIN joy_regulars r ON r.id = v.regular_id
          WHERE r.couple_id = ?2 AND v.status = 'went' AND v.history_id IS NULL AND strftime('%Y-%m', v.day) = ?5
         ORDER BY 1, 6"
    )))
    .bind(s.utc_offset_minutes)
    .bind(couple)
    .bind(who)
    .bind(s.now().unix_timestamp())
    .bind(&month)
    .fetch_all(&s.db)
    .await?;
    let coming: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT * FROM ({DATES}) WHERE state = 'planned' ORDER BY day, id LIMIT ?5")))
        .bind(s.utc_offset_minutes)
        .bind(couple)
        .bind(who)
        .bind(s.now().unix_timestamp())
        .bind(COMING)
        .fetch_all(&s.db)
        .await?;
    Ok(Json(CalendarOut { month, today: s.today().to_string(), dates: dates.into_iter().map(out).collect(), coming: coming.into_iter().map(out).collect() }))
}

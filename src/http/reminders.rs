//! The reminders calendar feed (the old `handlers/reminders.rs`, same paths; P23, S2-R2).
//!
//! * `GET /api/reminders/link` → `{url}`: the person's private feed URL, made on first use.
//! * `POST /api/reminders/link/reset` → `{url}`: a new token; the old URL stops working at once.
//! * `GET /api/public/reminders/{token}.ics`: no login, keyed only by the unguessable token. A known
//!   token gets the person's calendar (`rules::reminders`: people's dates without names, card bills,
//!   the weekly check); anything else is 404. Links imported from the old app keep working.

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use rand::RngCore;
use serde::Serialize;

use crate::{
    db::reminders as db,
    http::{
        auth::{protected, User},
        error::AppError,
    },
    jar::common::hex,
    rules::reminders as rules,
    state::AppState,
    time::to_rfc3339,
};

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct LinkOut {
    pub url: String,
}

/// 32 random bytes as 64 lowercase hex characters.
fn new_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex(&bytes)
}

/// Feed tokens are 64 lowercase hex characters.
fn is_token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The token in a feed file name (`<token>.ics`).
fn token_from_file(file: &str) -> Option<&str> {
    file.strip_suffix(".ics").filter(|t| is_token(t))
}

fn feed_url(state: &AppState, token: &str) -> String {
    format!("{}/api/public/reminders/{token}.ics", state.public_url.trim_end_matches('/'))
}


/// `GET /api/reminders/link`.
async fn link(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<LinkOut>, AppError> {
    let mut conn = state.db.acquire().await?;
    let token = db::token_for(&mut conn, &user_id, &new_token(), &to_rfc3339(state.now())).await?;
    Ok(Json(LinkOut { url: feed_url(&state, &token) }))
}

/// `POST /api/reminders/link/reset`.
async fn reset(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<LinkOut>, AppError> {
    let token = new_token();
    let mut conn = state.db.acquire().await?;
    db::replace_token(&mut conn, &user_id, &token, &to_rfc3339(state.now())).await?;
    Ok(Json(LinkOut { url: feed_url(&state, &token) }))
}

/// `GET /api/public/reminders/{file}`.
async fn feed(State(state): State<AppState>, Path(file): Path<String>) -> Result<Response, AppError> {
    let Some(token) = token_from_file(&file) else { return Ok(StatusCode::NOT_FOUND.into_response()) };
    let mut conn = state.db.acquire().await?;
    let Some(user_id) = db::owner_of(&mut conn, token).await? else { return Ok(StatusCode::NOT_FOUND.into_response()) };
    let dates = db::person_dates(&mut conn, &user_id).await?;
    let cards = db::card_dues(&mut conn, &user_id).await?;
    let week_start = crate::db::week::settings(&mut conn, &user_id).await?.week_start;
    let events = rules::events(state.today(), week_start, &dates, &cards, state.public_url.trim_end_matches('/'));
    let now = state.now().to_offset(time::UtcOffset::UTC);
    let stamp = format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", now.year(), u8::from(now.month()), now.day(), now.hour(), now.minute(), now.second());
    Ok(([(header::CONTENT_TYPE, "text/calendar; charset=utf-8"), (header::CACHE_CONTROL, "private, no-store")], rules::render(&events, &stamp)).into_response())
}

/// The link (signed in) and the feed (public).
pub fn routes(state: &AppState) -> Router {
    Router::new()
        .merge(protected(
            state,
            Router::new().route("/api/reminders/link", get(link)).route("/api/reminders/link/reset", post(reset)).with_state(state.clone()),
        ))
        .merge(Router::new().route("/api/public/reminders/{file}", get(feed)).with_state(state.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_64_lowercase_hex_and_files_end_in_ics() {
        let t = new_token();
        assert!(is_token(&t));
        assert_ne!(t, new_token());
        assert_eq!(token_from_file(&format!("{t}.ics")), Some(t.as_str()));
        assert_eq!(token_from_file(&t), None, "suffix required");
        assert_eq!(token_from_file(&format!("{}.ics", t.to_uppercase())), None);
        assert_eq!(token_from_file("short.ics"), None);
    }
}

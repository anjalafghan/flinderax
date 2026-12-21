//! Scoped API tokens for the Claude connector (money-first cutover Task 5; ported from the old
//! `handlers/api_tokens.rs`). A token is `joy_` + 48 characters, shown once when made and stored
//! only as its SHA-256 hash. Which routes a token reaches is `scopes::required_scopes`; the check
//! and the audit of writes are in `http::auth::require_session`.
//!
//! * `GET /api/tokens` → `[TokenView]`, `POST /api/tokens` (`CreateToken`) → 201 `CreatedToken`,
//!   `POST /api/tokens/{id}/revoke` → `{ok: true}`, `GET /api/tokens/audit` → `[AuditView]`:
//!   a signed-in session only (a token is refused before it gets here, and again in the handler).
//! * `GET /api/token-info` → `TokenInfo`: a token only (the connector checks itself with it).

pub mod scopes;

use std::collections::HashSet;

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use time::Duration;

use crate::{
    db::tokens as db,
    http::{
        auth::{AuthContext, User, protected},
        error::{AppError, bad_request, internal, not_found},
        idempotency::NoReplay,
    },
    state::AppState,
    time::to_rfc3339,
};

#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct CreateToken {
    /// 1 to 80 characters, trimmed.
    pub name: String,
    /// One or more of `scopes::ALLOWED_SCOPES`, each once.
    pub scopes: Vec<String>,
    /// Days until it stops working, 1 to 365; none means never.
    #[serde(default)]
    #[ts(optional)]
    pub expires_in_days: Option<i64>,
}

/// A token as its owner sees it (never the token or its hash). Times are `…Z`.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct TokenView {
    pub id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
}

/// A new token: the only time `token` is ever shown.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CreatedToken {
    pub token: String,
    pub id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub created_at: String,
    pub expires_at: Option<String>,
}

/// One audited write by a token: the route template, never the real path.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct AuditView {
    pub id: i64,
    pub token_id: String,
    pub method: String,
    pub route: String,
    /// The answer's status; 0 while the write is still running (its row is written first).
    pub status: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct TokenInfo {
    pub id: String,
    pub scopes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Done {
    pub ok: bool,
}

fn session_only(auth: &AuthContext) -> Result<(), AppError> {
    if auth.token_id.is_some() {
        return Err(AppError(StatusCode::FORBIDDEN, "API tokens cannot manage API tokens.".into()));
    }
    Ok(())
}

fn scopes_of(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// What is wrong with a `CreateToken`, if anything; else its trimmed name.
fn check(body: &CreateToken) -> Result<&str, AppError> {
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(bad_request("Name must be 1 to 80 characters."));
    }
    if body.scopes.is_empty() || body.scopes.iter().any(|s| !scopes::ALLOWED_SCOPES.contains(&s.as_str())) {
        return Err(bad_request("Choose one or more supported scopes."));
    }
    if body.scopes.iter().collect::<HashSet<_>>().len() != body.scopes.len() {
        return Err(bad_request("Scopes must be unique."));
    }
    if body.expires_in_days.is_some_and(|d| !(1..=365).contains(&d)) {
        return Err(bad_request("Expiry must be between 1 and 365 days."));
    }
    Ok(name)
}

/// `POST /api/tokens`. Marked `NoReplay`: a repeat of its `Idempotency-Key` answers 409 and never
/// hands the secret out again.
async fn create(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<CreateToken>,
) -> Result<(StatusCode, Extension<NoReplay>, Json<CreatedToken>), AppError> {
    session_only(&auth)?;
    let name = check(&body)?.to_string();
    let id = nanoid::nanoid!(16);
    let token = format!("joy_{}", nanoid::nanoid!(48));
    let now = state.now();
    let created_at = to_rfc3339(now);
    let expires_at = body.expires_in_days.map(|d| to_rfc3339(now + Duration::days(d)));
    let scopes_json = serde_json::to_string(&body.scopes).map_err(internal)?;
    db::insert(
        &state.db,
        &db::NewToken { id: &id, user_id: &user_id, name: &name, hash: &db::hash_token(&token), scopes_json: &scopes_json, created_at: &created_at, expires_at: expires_at.as_deref() },
    )
    .await?;
    Ok((StatusCode::CREATED, Extension(NoReplay), Json(CreatedToken { token, id, name, scopes: body.scopes, created_at, expires_at })))
}

/// `GET /api/tokens`.
async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Extension(auth): Extension<AuthContext>) -> Result<Json<Vec<TokenView>>, AppError> {
    session_only(&auth)?;
    let rows = db::list(&state.db, &user_id).await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, scopes, created_at, last_used_at, expires_at, revoked_at)| TokenView { id, name, scopes: scopes_of(&scopes), created_at, last_used_at, expires_at, revoked_at })
            .collect(),
    ))
}

/// `POST /api/tokens/{id}/revoke`: 404 when it is not the caller's live token.
async fn revoke(State(state): State<AppState>, Extension((user_id, _)): User, Extension(auth): Extension<AuthContext>, Path(id): Path<String>) -> Result<Json<Done>, AppError> {
    session_only(&auth)?;
    if !db::revoke(&state.db, &user_id, &id, &to_rfc3339(state.now())).await? {
        return Err(not_found("Token not found."));
    }
    Ok(Json(Done { ok: true }))
}

/// `GET /api/tokens/audit`: the newest 200 audited writes.
async fn audit(State(state): State<AppState>, Extension((user_id, _)): User, Extension(auth): Extension<AuthContext>) -> Result<Json<Vec<AuditView>>, AppError> {
    session_only(&auth)?;
    let rows = db::audit_list(&state.db, &user_id).await?;
    Ok(Json(rows.into_iter().map(|(id, token_id, method, route, status, created_at)| AuditView { id, token_id, method, route, status, created_at }).collect()))
}

/// `GET /api/token-info`: the calling token's id and scopes.
async fn token_info(Extension(auth): Extension<AuthContext>) -> Result<Json<TokenInfo>, AppError> {
    let id = auth.token_id.ok_or_else(|| AppError(StatusCode::FORBIDDEN, "A scoped API token is required.".into()))?;
    Ok(Json(TokenInfo { id, scopes: auth.scopes }))
}

/// The token routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/tokens", get(list).post(create))
            .route("/api/tokens/audit", get(audit))
            .route("/api/tokens/{id}/revoke", post(revoke))
            .route("/api/token-info", get(token_info))
            .with_state(state.clone()),
    )
}

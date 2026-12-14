//! `/api/internal`: called by scheduled jobs, never by people (ported from the old app's
//! `src/routes/internal.rs`, `src/handlers/backup.rs` and `server_errors::list`, money-first
//! cutover D11), so `scripts/pull-backup.sh` keeps working:
//!
//! - `POST /api/internal/backup/run`: a fresh snapshot of the database, streamed (`backup.rs`);
//! - `POST /api/internal/backup/photos`: every photo file's name and size;
//! - `POST /api/internal/backup/photos/{name}`: one photo file, by a name the list gave;
//! - `POST /api/internal/errors?days=7`: 5xx counts per day and route template.
//!
//! Each checks `Authorization: Bearer <BACKUP_RUN_TOKEN>` itself (compared in constant time); none
//! is behind the session layer, so a session or a scoped API token is never enough (and
//! `/api/internal` is on `tokens::scopes::TOKEN_DENIED`). Unset secret: 404, as if the routes did
//! not exist; a wrong one: 401.

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::post,
};
use serde::{Deserialize, Serialize};
use tokio_util::io::ReaderStream;

use crate::{
    http::{
        auth::same,
        error::{AppError, internal, not_found},
    },
    state::AppState,
};

/// Days of error counts that can be asked for.
const MAX_ERROR_DAYS: i64 = 30;

/// 404 when no secret is set, 401 unless the bearer is the secret.
fn authorized(state: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    let secret = state.backup_run_token.as_deref().ok_or_else(|| not_found("Not found"))?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim);
    match given {
        Some(given) if same(given.as_bytes(), secret.as_bytes()) => Ok(()),
        _ => Err(AppError(StatusCode::UNAUTHORIZED, "Not allowed".into())),
    }
}

fn file_response(file: tokio::fs::File) -> impl IntoResponse {
    let body = Body::from_stream(ReaderStream::new(file));
    ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")], body)
}

async fn backup_run(State(state): State<AppState>, headers: HeaderMap) -> Result<impl IntoResponse, AppError> {
    authorized(&state, &headers)?;
    let dir = state.backup_dir.as_deref().map(std::path::Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
    let file = crate::backup::snapshot_file(&state.db, &dir).await.map_err(|e| internal(format!("on-demand backup failed: {e}")))?;
    Ok(file_response(file))
}

#[derive(Serialize)]
struct PhotoFile {
    name: String,
    size: u64,
}

/// The files directly in the photos folder whose names `jar::photos::date_path` accepts, by name.
async fn photo_list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<PhotoFile>>, AppError> {
    authorized(&state, &headers)?;
    let dir = &*state.photos_dir;
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Json(out)),
        Err(e) => return Err(internal(format!("photo backup list failed: {e}"))),
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(meta) = entry.metadata().await else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        if meta.is_file() && crate::jar::photos::date_path(dir, &name).is_some() {
            out.push(PhotoFile { name, size: meta.len() });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(out))
}

/// One photo file, by a bare name (no `/`, `\` or leading `.`, as `date_path` checks).
async fn photo_get(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<impl IntoResponse, AppError> {
    authorized(&state, &headers)?;
    let path = crate::jar::photos::date_path(&state.photos_dir, &name).ok_or_else(|| not_found("Not found"))?;
    let file = tokio::fs::File::open(&path).await.map_err(|_| not_found("Not found"))?;
    if !file.metadata().await.is_ok_and(|m| m.is_file()) {
        return Err(not_found("Not found"));
    }
    Ok(file_response(file))
}

#[derive(Deserialize)]
struct ErrorDays {
    days: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
struct ErrorCount {
    day: String,
    route: String,
    status: i64,
    count: i64,
}

/// The counts of the last `days` local days (default 7, at most 30), today included, newest first.
async fn errors(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<ErrorDays>) -> Result<Json<Vec<ErrorCount>>, AppError> {
    authorized(&state, &headers)?;
    let days = q.days.and_then(|d| d.parse().ok()).filter(|d| (1..=MAX_ERROR_DAYS).contains(d)).unwrap_or(7);
    let from = state.today() - time::Duration::days(days - 1);
    let rows = sqlx::query_as::<_, ErrorCount>("SELECT day, route, status, count FROM server_errors WHERE day >= ? ORDER BY day DESC, count DESC, route")
        .bind(from.to_string())
        .fetch_all(&state.db)
        .await?;
    Ok(Json(rows))
}

pub fn routes(state: &AppState) -> Router {
    Router::new()
        .route("/api/internal/backup/run", post(backup_run))
        .route("/api/internal/backup/photos", post(photo_list))
        .route("/api/internal/backup/photos/{name}", post(photo_get))
        .route("/api/internal/errors", post(errors))
        .with_state(state.clone())
}

//! `/api/internal`: called by scheduled jobs, never by people (ported from the old app's
//! `src/routes/internal.rs`, `src/handlers/backup.rs` and `server_errors::list`, money-first
//! cutover D11), for `next/scripts/pull-backup.sh` (the old `scripts/pull-backup.sh` works too):
//!
//! - `POST /api/internal/backup/run`: a fresh snapshot of the database, streamed (`backup.rs`);
//! - `POST /api/internal/backup/photos`: every photo file's flat name (`<couple>~<file>`) and size;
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

/// Photos live one folder per couple (`<photos>/<couple id>/<file>`). The puller keeps them in one
/// flat folder, so each is named `<couple id>~<file>`: couple ids are nanoids (letters, digits,
/// `_`, `-`), so the first `~` splits the name back. A file directly in the photos folder keeps
/// its bare name.
const SEP: char = '~';

fn is_couple_id(part: &str) -> bool {
    !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A photo file name as `jar::photos::date_path` accepts it, and without the separator.
fn is_file_name(part: &str) -> bool {
    !part.contains(SEP) && crate::jar::photos::date_path(std::path::Path::new(""), part).is_some() && part != ".."
}

/// The flat name back to `(couple folder or None, file)`, or `None` for a name no listed photo has.
fn split_name(name: &str) -> Option<(Option<&str>, &str)> {
    match name.split_once(SEP) {
        Some((couple, file)) => (is_couple_id(couple) && is_file_name(file)).then_some((Some(couple), file)),
        None => is_file_name(name).then_some((None, name)),
    }
}

/// The regular files in `dir` (links and folders skipped), as `(file name, size)`.
async fn files_in(dir: &std::path::Path) -> std::io::Result<Vec<(String, u64)>> {
    let mut out = Vec::new();
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        // `DirEntry::metadata` does not follow links: a link is neither a file nor a folder here.
        let meta = entry.metadata().await?;
        if let Some(name) = entry.file_name().to_str()
            && meta.is_file()
            && is_file_name(name)
        {
            out.push((name.to_string(), meta.len()));
        }
    }
    Ok(out)
}

async fn list_photos(root: &std::path::Path) -> std::io::Result<Vec<PhotoFile>> {
    let mut out: Vec<PhotoFile> = files_in(root).await?.into_iter().map(|(name, size)| PhotoFile { name, size }).collect();
    let mut entries = tokio::fs::read_dir(root).await?;
    while let Some(entry) = entries.next_entry().await? {
        let meta = entry.metadata().await?;
        let Some(couple) = entry.file_name().to_str().map(str::to_string) else { continue };
        if meta.is_dir() && is_couple_id(&couple) {
            out.extend(files_in(&entry.path()).await?.into_iter().map(|(file, size)| PhotoFile { name: format!("{couple}{SEP}{file}"), size }));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Every photo file, loose or in a couple folder, by its flat name. Links are never listed.
async fn photo_list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<PhotoFile>>, AppError> {
    authorized(&state, &headers)?;
    match list_photos(&state.photos_dir).await {
        Ok(out) => Ok(Json(out)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Json(Vec::new())),
        Err(e) => Err(internal(format!("photo backup list failed: {e}"))),
    }
}

/// One photo file, by a name `photo_list` gave. Both parts are checked, and the couple folder and
/// the file must be a real folder and a regular file, never links (the file through
/// [`open_regular`]).
async fn photo_get(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<impl IntoResponse, AppError> {
    authorized(&state, &headers)?;
    let gone = || not_found("Not found");
    let (couple, file) = split_name(&name).ok_or_else(gone)?;
    let mut path = state.photos_dir.to_path_buf();
    if let Some(couple) = couple {
        path.push(couple);
        if !tokio::fs::symlink_metadata(&path).await.is_ok_and(|m| m.file_type().is_dir()) {
            return Err(gone());
        }
    }
    path.push(file);
    let file = open_regular(&path).await.ok_or_else(gone)?;
    Ok(file_response(file))
}

/// `path` opened for reading only when it is a regular file. A link is refused by the open itself
/// (`O_NOFOLLOW`) and the kind is read from the open handle, so nothing can be swapped in between a
/// check and the open. `O_NONBLOCK` keeps a FIFO from holding the open (it changes nothing for a
/// regular file).
async fn open_regular(path: &std::path::Path) -> Option<tokio::fs::File> {
    let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
    let file = tokio::fs::OpenOptions::new().read(true).custom_flags(flags).open(path).await.ok()?;
    file.metadata().await.ok().filter(std::fs::Metadata::is_file).map(|_| file)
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

#[cfg(test)]
mod tests {
    use super::{open_regular, split_name};

    #[tokio::test]
    async fn only_a_regular_file_opens_never_a_link_or_a_folder() {
        let dir = std::env::temp_dir().join(format!("joy-open-{}", nanoid::nanoid!(8)));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.jpg"), b"jpg").unwrap();
        std::os::unix::fs::symlink(dir.join("a.jpg"), dir.join("link.jpg")).unwrap();
        assert!(open_regular(&dir.join("a.jpg")).await.is_some());
        // Refused by the open itself (O_NOFOLLOW), with no check before it to race.
        assert!(open_regular(&dir.join("link.jpg")).await.is_none());
        assert!(open_regular(&dir.join("sub")).await.is_none());
        assert!(open_regular(&dir.join("none.jpg")).await.is_none());
        // A FIFO is not a photo, and opening it does not wait for a writer.
        assert!(std::process::Command::new("mkfifo").arg(dir.join("pipe.jpg")).status().unwrap().success());
        assert!(open_regular(&dir.join("pipe.jpg")).await.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn flat_names_split_back_or_not_at_all() {
        assert_eq!(split_name("Cpl_1-a~12-ab.jpg"), Some((Some("Cpl_1-a"), "12-ab.jpg")));
        assert_eq!(split_name("12-ab.jpg"), Some((None, "12-ab.jpg")));
        for bad in ["", "~x.jpg", "c~", "c~..", "..~x.jpg", "c.d~x.jpg", "c~a~b.jpg", "c~a/b.jpg", "c/d~x.jpg", "c~.x", "/etc/passwd", "a\\b", ".."] {
            assert_eq!(split_name(bad), None, "{bad}");
        }
    }
}

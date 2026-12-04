//! `POST /api/internal/backup/run`: a scheduled job pulls a fresh snapshot of the database off the
//! Fly volume. Same secret as the push round (`BACKUP_RUN_TOKEN`, else `PUSH_RUN_TOKEN`), sent as
//! `Authorization: Bearer ...`; without either set the route answers 404.
//!
//! Photos are pulled incrementally: `POST /api/internal/backup/photos` lists every file in the photos
//! folder with its size, and `POST /api/internal/backup/photos/{name}` returns one. The puller
//! (`scripts/pull-backup.sh`) fetches only names it does not have yet: photo names are never reused.

use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
};
use tokio_util::io::ReaderStream;

use crate::{handlers::common::AppError, handlers::push::same, models::AppState};

/// 404 when no backup secret is set (the routes don't exist), 401 for a wrong one.
pub(crate) fn authorized(headers: &HeaderMap) -> Result<(), AppError> {
    let token = ["BACKUP_RUN_TOKEN", "PUSH_RUN_TOKEN"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|t| t.len() >= 8))
        .ok_or_else(|| AppError(StatusCode::NOT_FOUND, "Not found".into()))?;
    let given = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if !same(given.as_bytes(), token.as_bytes()) {
        return Err(AppError(StatusCode::UNAUTHORIZED, "Not allowed".into()));
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct PhotoFile {
    name: String,
    size: u64,
}

/// Every file in the photos folder (flat: names are validated by `photos::date_path`).
pub async fn photo_list(headers: HeaderMap) -> Result<axum::Json<Vec<PhotoFile>>, AppError> {
    authorized(&headers)?;
    let dir = crate::joy::photos::photos_root();
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(&dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(axum::Json(out)),
        Err(e) => {
            tracing::error!("photo backup list failed: {e}");
            return Err(AppError(StatusCode::INTERNAL_SERVER_ERROR, "Backup failed".into()));
        }
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(meta) = entry.metadata().await else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_string) else { continue };
        if meta.is_file() && crate::joy::photos::date_path(&dir, &name).is_some() {
            out.push(PhotoFile { name, size: meta.len() });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(axum::Json(out))
}

/// One photo file, by the bare name `photo_list` gave.
pub async fn photo_get(headers: HeaderMap, axum::extract::Path(name): axum::extract::Path<String>) -> Result<impl IntoResponse, AppError> {
    authorized(&headers)?;
    let path = crate::joy::photos::date_path(&crate::joy::photos::photos_root(), &name)
        .ok_or_else(|| AppError(StatusCode::NOT_FOUND, "Not found".into()))?;
    let file = tokio::fs::File::open(&path).await.map_err(|_| AppError(StatusCode::NOT_FOUND, "Not found".into()))?;
    let body = Body::from_stream(ReaderStream::new(file));
    Ok(([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")], body))
}

pub async fn run(State(state): State<AppState>, headers: HeaderMap) -> Result<impl IntoResponse, AppError> {
    authorized(&headers)?;
    let file = crate::backup::snapshot_file(&state.db).await.map_err(|e| {
        tracing::error!("on-demand backup failed: {e}");
        AppError(StatusCode::INTERNAL_SERVER_ERROR, "Backup failed".into())
    })?;
    let body = Body::from_stream(ReaderStream::new(file));
    Ok(([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "no-store")], body))
}

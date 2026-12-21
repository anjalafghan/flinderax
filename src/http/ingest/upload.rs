//! The statement routes: the JSON form (CSV text in the body), a file upload with an optional
//! column mapping that can be saved by its header, and a preview for mapping the columns.

use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Multipart, State, multipart::MultipartError},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use super::statement::{Layout, StatementInput, StatementResult, import_and_catch_up};
use crate::{
    db::ingest::statement as store,
    http::{
        auth::User,
        error::{AppError, bad_request, internal},
    },
    rules::statement::{self as parser, Mapping},
    state::AppState,
};

/// The first bytes of an Excel (OLE2) file. Only the delimited text export can be read.
const OLE2_MAGIC: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];
const EXCEL_MESSAGE: &str = "This is the Excel export. Download the Delimited (.txt) format instead.";

#[derive(Deserialize)]
pub struct StatementPayload {
    /// The CSV text of a bank or card statement export.
    pub csv: String,
    /// The bank account or card the statement belongs to (optional; sets last 4 and the balance).
    pub account_id: Option<String>,
    pub card_id: Option<String>,
}

/// `POST /api/ingest/statement`: the JSON form of the import (the body carries the CSV text).
pub async fn statement(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<StatementPayload>) -> Result<Json<StatementResult>, AppError> {
    let input = StatementInput { csv: p.csv, account_id: p.account_id, card_id: p.card_id, mapping: None };
    Ok(Json(import_and_catch_up(&state.db, &user_id, input, super::received(&state), None).await?))
}

fn multipart_error(e: MultipartError) -> AppError {
    AppError(e.status(), e.body_text())
}

/// The fields of a statement upload or preview, read in one pass.
#[derive(Default)]
struct StatementForm {
    file: Option<Bytes>,
    account_id: Option<String>,
    card_id: Option<String>,
    /// The mapping as JSON (`statement::Mapping`), when the user chose one.
    mapping: Option<String>,
    save_profile: bool,
    label: String,
}

async fn read_statement_form(mut multipart: Multipart) -> Result<StatementForm, AppError> {
    let mut form = StatementForm::default();
    while let Some(field) = multipart.next_field().await.map_err(multipart_error)? {
        match field.name().unwrap_or_default() {
            "file" => form.file = Some(field.bytes().await.map_err(multipart_error)?),
            "account_id" => form.account_id = Some(field.text().await.map_err(multipart_error)?),
            "card_id" => form.card_id = Some(field.text().await.map_err(multipart_error)?),
            "mapping" => form.mapping = Some(field.text().await.map_err(multipart_error)?),
            "save_profile" => form.save_profile = matches!(field.text().await.map_err(multipart_error)?.trim(), "true" | "1" | "on"),
            "label" => form.label = field.text().await.map_err(multipart_error)?,
            // A card statement's summary box (`card_summary`) waits for card bills in Stage 2.
            _ => {}
        }
    }
    Ok(form)
}

/// The file's text, or 400 when there is no file or it is an Excel export.
fn statement_text(file: Option<Bytes>) -> Result<String, AppError> {
    let bytes = file.ok_or_else(|| bad_request("Choose a statement file to upload."))?;
    if bytes.starts_with(&OLE2_MAGIC) {
        return Err(bad_request(EXCEL_MESSAGE));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_card(card_id: Option<&str>) -> bool {
    card_id.is_some_and(|s| !s.trim().is_empty())
}

/// The saved layout whose header this file has, with the header row it has here. A saved layout
/// that reads no rows from this file does not count.
async fn saved_layout(db: &sqlx::SqlitePool, user_id: &str, csv: &str) -> Result<Option<Mapping>, AppError> {
    let candidates = parser::header_signatures(csv);
    if candidates.is_empty() {
        return Ok(None);
    }
    let saved = store::layouts(db, user_id).await?;
    for (row, sig) in candidates {
        let Some((_, json)) = saved.iter().find(|(s, _)| *s == sig) else { continue };
        let Ok(mut mapping) = serde_json::from_str::<Mapping>(json) else { continue };
        mapping.header_row = row;
        if !parser::parse_with(csv, &mapping).rows.is_empty() {
            return Ok(Some(mapping));
        }
    }
    Ok(None)
}

/// A layout to keep under its header signature (replacing any saved one for it), with its label.
fn layout(signature: String, mapping: &Mapping, label: &str) -> Result<Layout, AppError> {
    let mapping_json = serde_json::to_string(mapping).map_err(internal)?;
    let label: String = label.trim().chars().take(60).collect();
    let label = if label.is_empty() { "Statement layout".to_string() } else { label };
    Ok(Layout { signature, mapping_json, label })
}

/// `POST /api/ingest/statement/upload`: multipart with `file`, optional `account_id` or `card_id`,
/// and optionally a `mapping` (JSON) with `save_profile` and `label`. Without a mapping, a layout
/// saved for this header is used, else auto-detection. A file neither reads is a 422 with
/// `{ error: "needs_mapping", preview }`. The file is read into memory, imported and dropped. It is
/// never written to disk.
pub async fn statement_upload(State(state): State<AppState>, Extension((user_id, _)): User, multipart: Multipart) -> Result<Response, AppError> {
    let form = read_statement_form(multipart).await?;
    let card = is_card(form.card_id.as_deref());
    let csv = statement_text(form.file)?;

    let explicit = match form.mapping.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(serde_json::from_str::<Mapping>(raw).map_err(|_| bad_request("The column mapping isn't valid."))?),
        None => None,
    };
    let mapping = match &explicit {
        Some(_) => explicit.clone(),
        None => saved_layout(&state.db, &user_id, &csv).await?,
    };
    if mapping.is_none() && parser::parse_for(&csv, card).is_none() {
        let preview = parser::preview_for(&csv, card);
        let body = serde_json::json!({ "error": "needs_mapping", "preview": preview });
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response());
    }

    // Only a mapping the user sent is kept as a layout; the signature comes from this file's header.
    // It is kept with the import, in one transaction: a failed import keeps no layout (R19).
    let to_save = match explicit.filter(|_| form.save_profile) {
        Some(m) => Some(layout(parser::signature(&csv, m.header_row), &m, &form.label)?),
        None => None,
    };
    let input = StatementInput { csv, account_id: form.account_id, card_id: form.card_id, mapping };
    let result = import_and_catch_up(&state.db, &user_id, input, super::received(&state), to_save).await?;
    Ok(Json(result).into_response())
}

#[derive(Serialize)]
pub struct StatementPreview {
    pub preview: parser::Preview,
    /// The header's signature: what a saved layout is found by.
    pub signature: String,
    /// Whether a layout is already saved for this file's header.
    pub known_profile: bool,
}

/// `POST /api/ingest/statement/preview`: the file's header and first rows, for mapping its columns.
/// Nothing is stored and the file is not imported.
pub async fn statement_preview(State(state): State<AppState>, Extension((user_id, _)): User, multipart: Multipart) -> Result<Json<StatementPreview>, AppError> {
    let form = read_statement_form(multipart).await?;
    let card = is_card(form.card_id.as_deref());
    let csv = statement_text(form.file)?;
    let preview = parser::preview_for(&csv, card);
    let signature = parser::signature(&csv, preview.header_row);
    let known_profile = saved_layout(&state.db, &user_id, &csv).await?.is_some();
    Ok(Json(StatementPreview { preview, signature, known_profile }))
}

use axum::{
    extract::DefaultBodyLimit,
    routing::{get, post},
    Router,
};
use crate::handlers::{ingest, payees, reconcile};
use crate::models::AppState;

/// The whole statement file is held in memory for the import, so the upload is capped at 5 MB.
const STATEMENT_LIMIT: usize = 5 * 1024 * 1024;

pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/parse", post(ingest::parse))
        .route("/statement", post(ingest::statement))
        .route("/statement/upload", post(ingest::statement_upload).layer(DefaultBodyLimit::max(STATEMENT_LIMIT)))
        .route("/statement/preview", post(ingest::statement_preview).layer(DefaultBodyLimit::max(STATEMENT_LIMIT)))
        .route("/holder-names", get(ingest::holder_names).post(ingest::set_holder_names))
        .route("/recategorize", post(ingest::recategorize))
        .route("/transactions", get(ingest::list))
        .route("/transactions/create", post(ingest::create))
        .route("/transactions/update", post(ingest::update))
        .route("/transactions/delete", post(ingest::delete))
        .route("/transactions/unlock", post(ingest::unlock))
        .route("/unrecognized", get(ingest::unrecognized))
        .route("/unrecognized/dismiss", post(ingest::unrecognized_dismiss))
        .route("/summary", get(ingest::summary))
        .route("/reconcile", get(reconcile::report))
        .route("/rules", get(ingest::rules))
        .route("/rules/delete", post(ingest::rule_delete))
        .route("/rules/clear", post(ingest::rules_clear))
        .route("/statement/layouts/clear", post(ingest::layouts_clear))
        .route("/payees", get(payees::list))
        .route("/payees/categorize", post(payees::categorize))
        .route("/key/status", get(ingest::key_status))
        .route("/key/rotate", post(ingest::key_rotate))
        .with_state(state)
}

/// Authenticated by `X-Ingest-Key`, not a bearer token.
pub fn hook_routes(state: AppState) -> Router {
    // A bank alert is a few hundred bytes; refuse anything big before it is parsed.
    Router::new()
        .route("/ingest", post(ingest::hook))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(state)
}

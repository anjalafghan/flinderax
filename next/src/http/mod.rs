//! The router: the API, `/healthz`, a JSON 404 for unknown API paths, and the built web app.

pub mod auth;
pub mod error;
pub mod headers;
pub mod idempotency;
pub mod ingest;
pub mod jar;
pub mod ratelimit;

use std::path::Path;

use axum::{
    Router,
    extract::{MatchedPath, State},
    middleware,
    http::{Request, StatusCode, Uri},
    response::{Html, IntoResponse, Response},
    routing::{any, get},
};
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::{CompressionLayer, CompressionLevel},
    services::ServeDir,
    timeout::TimeoutLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, error};

use crate::state::AppState;
use error::{AppError, not_found};

/// Logs each request by method and route TEMPLATE, never the real path or query: paths will carry
/// tokens and signatures, and the host keeps the logs.
fn request_span(req: &Request<axum::body::Body>) -> tracing::Span {
    let route = req.extensions().get::<MatchedPath>().map_or("unmatched", |m| m.as_str());
    tracing::info_span!("request", method = %req.method(), route)
}

/// Liveness: 200 only when the database answers, so a machine whose migrations failed or whose
/// volume is unreadable is never sent traffic.
async fn healthz(State(state): State<AppState>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => StatusCode::OK,
        Err(e) => {
            error!("healthz: database check failed: {e}");
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

async fn api_not_found() -> AppError {
    not_found("Not found")
}

/// Paths that look like a file 404; anything else is a page of the SPA and gets `index.html`.
fn spa_fallback(index: &Path) -> impl Fn(Uri) -> std::future::Ready<Response> + Clone + Send + Sync + 'static {
    let html: std::sync::Arc<str> = std::fs::read_to_string(index).unwrap_or_default().into();
    move |uri: Uri| {
        let last = uri.path().rsplit('/').next().unwrap_or("");
        let is_file = last.contains('.') && !last.ends_with(".html");
        std::future::ready(if is_file { StatusCode::NOT_FOUND.into_response() } else { Html(html.to_string()).into_response() })
    }
}

pub fn build_router(state: AppState) -> Router {
    build_router_with(state, Router::new())
}

/// The API routes. Signed-in groups go through `auth::protected` (see `jar::routes`).
fn api(state: &AppState) -> Router {
    Router::new().merge(auth::routes(state)).merge(jar::routes(state)).merge(ingest::routes(state))
}

/// `build_router` with `extra` routes beside the API (tests mount probe routes this way), under the
/// same layers and headers.
pub fn build_router_with(state: AppState, extra: Router) -> Router {
    let dir = state.static_dir.clone();
    let index = dir.join("index.html");
    Router::new()
        .route("/healthz", get(healthz))
        // Unknown API paths must 404 as JSON instead of falling through to the SPA's index.html.
        .route("/api/{*rest}", any(api_not_found))
        .with_state(state.clone())
        .merge(api(&state))
        .merge(extra)
        // A route layer runs after routing, so the span can name the matched template.
        .route_layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span as fn(&Request<axum::body::Body>) -> tracing::Span)
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        // Static files come from the fallback. It must be set before the layers below:
        // `Router::layer` only wraps what exists when it is called.
        // `<file>.br` / `<file>.gz` are served when present, so those aren't compressed on the fly.
        .fallback_service(
            ServeDir::new(&dir)
                .precompressed_br()
                .precompressed_gzip()
                .fallback(axum::handler::HandlerWithoutStateExt::into_service(spa_fallback(&index))),
        )
        .layer(middleware::from_fn(headers::security_headers))
        // Level 4, not brotli's 11: dynamic JSON is compressed on every request on a shared CPU.
        .layer(CompressionLayer::new().quality(CompressionLevel::Precise(4)))
        // A stuck handler answers 504 instead of holding a connection (and a pool slot) forever.
        .layer(TimeoutLayer::with_status_code(StatusCode::GATEWAY_TIMEOUT, std::time::Duration::from_secs(60)))
        // A panic in one request answers 500 instead of taking the server down.
        .layer(CatchPanicLayer::new())
}

//! The router: the API, `/healthz`, `/mcp` (the Claude connector), a JSON 404 for unknown API
//! paths, and the built web app.

pub mod accounts;
pub mod auth;
pub mod error;
pub mod export;
pub mod headers;
pub mod health;
pub mod housekeeping;
pub mod idempotency;
pub mod ingest;
pub mod internal;
pub mod jar;
pub mod mcp_proxy;
pub mod money;
pub mod people;
pub mod ratelimit;
pub mod reminders;
pub mod review;
pub mod server_errors;
pub mod tokens;
pub mod push;
pub mod treats;
pub mod today;
pub mod week;

use std::path::Path;

use axum::{
    Router,
    extract::{MatchedPath, State},
    middleware,
    http::{Request, StatusCode, Uri},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{any, get},
};
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::{CompressionLayer, CompressionLevel},
    services::ServeDir,
    timeout::TimeoutLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, error, warn};

use crate::state::AppState;
use error::{AppError, not_found};

/// Logs each request by method and route TEMPLATE, never the real path or query: paths carry
/// tokens and signatures, and the host keeps the logs. It is a route layer, so it only sees matched
/// routes, each with its `MatchedPath`; static files and SPA pages come from the fallback and are not
/// logged, on purpose.
fn request_span(req: &Request<axum::body::Body>) -> tracing::Span {
    let route = req.extensions().get::<MatchedPath>().map(MatchedPath::as_str);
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

/// `index.html`, or empty (with a warning, so a missing build is never a silent blank page).
fn read_index(index: &Path) -> String {
    std::fs::read_to_string(index).unwrap_or_else(|e| {
        warn!("{} is missing ({e}): pages will be blank until the web app is built (bun run --cwd next/web build)", index.display());
        String::new()
    })
}

/// Paths that look like a file 404; anything else is a page of the SPA and gets `index.html`.
/// Release builds read it once; debug builds read it per page, so a web rebuild during `next:dev`
/// is picked up without restarting the server.
fn spa_fallback(index: &Path) -> impl Fn(Uri) -> std::future::Ready<Response> + Clone + Send + Sync + 'static {
    let html: std::sync::Arc<str> = read_index(index).into();
    let index = std::sync::Arc::new(index.to_path_buf());
    move |uri: Uri| {
        let last = uri.path().rsplit('/').next().unwrap_or("");
        let is_file = last.contains('.') && !last.ends_with(".html");
        let page = || if cfg!(debug_assertions) { std::fs::read_to_string(&*index).unwrap_or_default() } else { html.to_string() };
        std::future::ready(if is_file { StatusCode::NOT_FOUND.into_response() } else { Html(page()).into_response() })
    }
}

/// `GET /e/{token}`: envelope links sent before the Jar moved under `/joy` go to `/joy/e/{token}`
/// for good. Only a plausible token (letters, digits, `-`, `_`) is redirected; anything else 404s.
async fn old_joy_envelope(axum::extract::Path(token): axum::extract::Path<String>) -> Response {
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return StatusCode::NOT_FOUND.into_response();
    }
    Redirect::permanent(&format!("/joy/e/{token}")).into_response()
}

pub fn build_router(state: AppState) -> Router {
    build_router_with(state, Router::new())
}

/// The API routes. Signed-in groups go through `auth::protected` (see `jar::routes`).
fn api(state: &AppState) -> Router {
    Router::new().merge(auth::routes(state)).merge(jar::routes(state)).merge(ingest::routes(state)).merge(export::routes(state)).merge(accounts::routes(state)).merge(money::routes(state)).merge(reminders::routes(state)).merge(week::routes(state)).merge(people::routes(state)).merge(health::routes(state)).merge(today::routes(state)).merge(review::routes(state)).merge(treats::routes(state)).merge(push::routes(state)).merge(push::internal_routes(state)).merge(tokens::routes(state)).merge(internal::routes(state))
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
        .route("/e/{token}", get(old_joy_envelope))
        // The Claude connector (a Bun child on loopback); a 404 unless `JOY_MCP_ENTRY` is set.
        // Bun checks the scoped Bearer token itself, against `/api/token-info`.
        .route("/mcp", any(mcp_proxy::proxy))
        .with_state(state.clone())
        .merge(api(&state))
        .merge(extra)
        // Inside the counter, so a panic becomes a 500 the counter sees (the outer CatchPanicLayer
        // below only catches what escapes the router). 504s from the outer timeout are not counted:
        // that layer wraps the whole router, and a counted timeout would need its own inner layer.
        .route_layer(CatchPanicLayer::new())
        .route_layer(middleware::from_fn_with_state(state.clone(), server_errors::layer))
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

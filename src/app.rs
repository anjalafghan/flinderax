use crate::handlers::common::AppError;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::any,
};
use rusty_paseto::{
    core::{Local, V4},
    prelude::{PasetoParser, PasetoSymmetricKey},
};
use std::sync::Arc;
use time::OffsetDateTime;
use tower_http::compression::{CompressionLayer, CompressionLevel};
use tower_http::services::ServeDir;
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::{Level, error};

use crate::models::AppState;
use crate::routes;

/// Directory holding the built web app (`bun run build` output). One server serves both
/// the API and the SPA, so there is nothing else to run.
pub fn static_dir() -> String {
    std::env::var("STATIC_DIR").unwrap_or_else(|_| "web/dist".to_string())
}

/// Logs each request by method and route TEMPLATE ("/api/public/reminders/{file}"), never the real
/// path or query: those carry calendar-feed tokens, envelope tokens and photo signatures, and Fly
/// keeps the logs.
fn request_span(req: &axum::http::Request<axum::body::Body>) -> tracing::Span {
    let route = req.extensions().get::<axum::extract::MatchedPath>().map_or("unmatched", |m| m.as_str());
    tracing::info_span!("request", method = %req.method(), route)
}

type MakeSpan = fn(&axum::http::Request<axum::body::Body>) -> tracing::Span;
type Trace = TraceLayer<
    tower_http::classify::SharedClassifier<tower_http::classify::ServerErrorsAsFailures>,
    MakeSpan,
    tower_http::trace::DefaultOnRequest,
    DefaultOnResponse,
>;

fn trace_layer() -> Trace {
    TraceLayer::new_for_http()
        .make_span_with(request_span as MakeSpan)
        .on_response(DefaultOnResponse::new().level(Level::INFO))
}

/// `router` behind the PASETO token check.
fn protected(state: &AppState, router: Router) -> Router {
    router
        // A panic becomes a 500 here, inside the counter, so panics are counted too.
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
        .layer(middleware::from_fn_with_state(state.clone(), crate::server_errors::layer))
        .layer(trace_layer())
        // Inside the auth layer, so it knows whose key it is.
        .layer(middleware::from_fn_with_state(state.clone(), crate::idempotency::layer))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            token_validator_middleware,
        ))
}

/// Liveness for Fly: answers 200 only when the database can be queried, so a machine whose
/// migrations failed or whose volume is unreadable is never sent traffic.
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
    AppError(StatusCode::NOT_FOUND, "Not found".to_string())
}

pub fn build_router(state: AppState) -> Router {
    let dir = static_dir();
    let index = format!("{dir}/index.html");

    Router::new()
        .nest(
            "/api/common",
            routes::common::routes(state.clone()).layer(trace_layer()),
        )
        .nest("/api/card", protected(&state, routes::card::routes(state.clone())))
        .nest("/api/account", protected(&state, routes::account::routes(state.clone())))
        .nest("/api/plan", protected(&state, routes::plan::routes(state.clone())))
        .nest("/api/dashboard", protected(&state, routes::dashboard::routes(state.clone())))
        .nest("/api/moves", protected(&state, routes::moves::routes(state.clone())))
        .nest("/api/ingest", protected(&state, routes::ingest::routes(state.clone())))
        .nest("/api/joy", protected(&state, routes::joy::routes(state.clone())))
        .nest("/api/couple", protected(&state, routes::couple::routes(state.clone())))
        .nest("/api/dates", protected(&state, routes::dates::routes(state.clone())))
        .nest("/api/public/dates", routes::dates::public_routes(state.clone()).layer(trace_layer()))
        .nest("/api/bills", protected(&state, routes::bills::routes(state.clone())))
        .nest("/api/year", protected(&state, routes::year::routes(state.clone())))
        .nest(
            "/api/decisions",
            protected(&state, Router::new().route("/", axum::routing::get(crate::handlers::decisions::get)).with_state(state.clone())),
        )
        .nest("/api/checkin", protected(&state, routes::checkin::routes(state.clone())))
        .nest("/api/diet", protected(&state, routes::diet::routes(state.clone())))
        .nest("/api/people", protected(&state, routes::people::routes(state.clone())))
        .nest("/api/analyses", protected(&state, routes::analyses::routes(state.clone())))
        .nest("/api/work", protected(&state, routes::work::routes(state.clone())))
        .nest("/api/reminders", protected(&state, routes::reminders::routes(state.clone())))
        .nest("/api/public/reminders", routes::reminders::public_routes(state.clone()).layer(trace_layer()))
        .nest("/api/goals", protected(&state, routes::goals::routes(state.clone())))
        .nest("/api/activity", protected(&state, routes::activity::routes(state.clone())))
        .nest("/api/rewards", protected(&state, routes::rewards::routes(state.clone())))
        .nest("/api/tokens", protected(&state, routes::api_tokens::routes(state.clone())))
        .nest("/api/brief", protected(&state, Router::new().route("/", axum::routing::get(crate::handlers::brief::get)).with_state(state.clone())))
        .route("/api/token-info", axum::routing::get(crate::handlers::api_tokens::token_info).with_state(state.clone()).layer(trace_layer()).layer(middleware::from_fn_with_state(state.clone(), token_validator_middleware)))
        .nest(
            "/api/export",
            protected(&state, Router::new().route("/", axum::routing::get(crate::handlers::export::export)).with_state(state.clone())),
        )
        .nest(
            "/api/import",
            protected(
                &state,
                Router::new()
                    .route("/", axum::routing::post(crate::handlers::import::import).layer(axum::extract::DefaultBodyLimit::max(20 * 1024 * 1024)))
                    .with_state(state.clone()),
            ),
        )
        .nest(
            "/api/couple-goals",
            protected(
                &state,
                Router::new()
                    .route("/", axum::routing::get(crate::handlers::couple_goals::list).post(crate::handlers::couple_goals::create))
                    .route("/{id}/contribute", axum::routing::post(crate::handlers::couple_goals::contribute))
                    .route("/{id}/contributions/{cid}/delete", axum::routing::post(crate::handlers::couple_goals::delete_contribution))
                    .route("/{id}/archive", axum::routing::post(crate::handlers::couple_goals::archive))
                    .route("/{id}/budget", axum::routing::get(crate::handlers::wedding::budget))
                    .route("/{id}/items", axum::routing::post(crate::handlers::wedding::create_item))
                    .route("/{id}/items/{item_id}", axum::routing::post(crate::handlers::wedding::update_item))
                    .route("/{id}/items/{item_id}/delete", axum::routing::post(crate::handlers::wedding::delete_item))
                    .route("/{id}/items/{item_id}/milestones", axum::routing::post(crate::handlers::wedding::create_milestone))
                    .route("/{id}/milestones/{mid}", axum::routing::post(crate::handlers::wedding::update_milestone))
                    .route("/{id}/milestones/{mid}/delete", axum::routing::post(crate::handlers::wedding::delete_milestone))
                    .route("/{id}/milestones/{mid}/pay", axum::routing::post(crate::handlers::wedding::pay))
                    .route("/{id}/milestones/{mid}/unpay", axum::routing::post(crate::handlers::wedding::unpay))
                    .with_state(state.clone()),
            ),
        )
        .nest(
            "/api/push",
            protected(
                &state,
                Router::new()
                    .route("/", axum::routing::get(crate::handlers::push::status))
                    .route("/subscribe", axum::routing::post(crate::handlers::push::subscribe))
                    .route("/unsubscribe", axum::routing::post(crate::handlers::push::unsubscribe))
                    .with_state(state.clone()),
            ),
        )
        // Not a session route: a scheduled job proves itself with a secret instead.
        .route("/api/internal/push/run", axum::routing::post(crate::handlers::push::run_round).with_state(state.clone()))
        .route("/api/internal/backup/run", axum::routing::post(crate::handlers::backup::run).with_state(state.clone()))
        .route("/api/internal/errors", axum::routing::post(crate::server_errors::list).with_state(state.clone()))
        .route("/api/internal/backup/photos", axum::routing::post(crate::handlers::backup::photo_list))
        .route("/api/internal/backup/photos/{name}", axum::routing::post(crate::handlers::backup::photo_get))
        .nest("/api/coming-up", protected(&state, Router::new().route("/", axum::routing::get(crate::handlers::coming::get)).with_state(state.clone())))
        .nest("/api/review", protected(&state, routes::review::routes(state.clone())))
        .nest("/api/hook", routes::ingest::hook_routes(state.clone()).layer(trace_layer()))
        // Unknown API paths must 404 instead of falling through to the SPA's index.html.
        .route("/api/{*rest}", any(api_not_found))
        // Remote MCP for Claude connectors; the Bun side checks the scoped Bearer token itself.
        .route("/mcp", any(crate::mcp_proxy::proxy).layer(trace_layer()))
        .route("/healthz", axum::routing::get(healthz).with_state(state.clone()))
        // Joy's envelope links were already sent on WhatsApp, so the old /e/{token} address still redirects.
        .route("/e/{token}", axum::routing::get(old_joy_envelope))
        // Static files come from the fallback. It must be set before the layers below: `Router::layer`
        // only wraps what exists when it is called, so headers and compression would skip it.
        // `<file>.br` / `<file>.gz` are served when present, so those aren't compressed on the fly.
        .fallback_service(
            ServeDir::new(&dir)
                .precompressed_br()
                .precompressed_gzip()
                .fallback(axum::handler::HandlerWithoutStateExt::into_service(spa_fallback(&index))),
        )
        .layer(middleware::from_fn(crate::headers::security_headers))
        // Level 4 instead of brotli's default (11): dynamic JSON gets compressed on every request, and
        // on a shared CPU the default costs far more than the few percent of size it saves.
        .layer(CompressionLayer::new().quality(CompressionLevel::Precise(4)))
        // A stuck handler answers 504 instead of holding a connection (and a pool slot) forever.
        // 60 s leaves room for photo and statement uploads on a slow phone connection.
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(
            StatusCode::GATEWAY_TIMEOUT,
            std::time::Duration::from_secs(60),
        ))
        // Safety net: a panic in one request answers 500 instead of taking the server down.
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
}

#[derive(Clone, Debug, Default)]
pub struct AuthContext {
    /// Present only for a scoped API token. Session cookies and PASETO login tokens have none.
    pub token_id: Option<String>,
    pub scopes: Vec<String>,
}

/// A scope set for every request made with a scoped token. Unknown API routes fail closed.
fn required_scopes(path: &str, method: &axum::http::Method) -> Option<&'static [&'static str]> {
    use axum::http::Method;
    const MONEY_READ: &[&str] = &["money:read"];
    const DATES_READ: &[&str] = &["dates:read"];
    const BRIEF_READ: &[&str] = &["money:read", "dates:read"];
    const MONEY_WRITE: &[&str] = &["money:write"];
    const DATES_WRITE: &[&str] = &["dates:write"];
    const INBOX_WRITE: &[&str] = &["inbox:write"];
    const ANALYSIS_WRITE: &[&str] = &["analysis:write"];
    const NO_SCOPE: &[&str] = &[];

    let is_read = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
    // `prefix` itself or anything below it. A group's own root (`GET /api/bills`) is matched as
    // `/api/bills` with no trailing slash, so a plain `starts_with("/api/bills/")` would miss it.
    let under = |prefix: &str| path.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if path == "/api/token-info" {
        return Some(NO_SCOPE);
    }
    if under("/api/brief") || under("/api/export") {
        return Some(BRIEF_READ);
    }
    // Bulk restore, push registration, token management and couple membership are account-level
    // actions, not assistant actions. An API token must never replace the account or alter its link.
    if under("/api/import") || under("/api/push") || under("/api/tokens")
        || matches!(path, "/api/couple/create" | "/api/couple/invite" | "/api/couple/join" | "/api/couple/leave")
    {
        return None;
    }
    if ["/api/dates", "/api/joy", "/api/couple", "/api/couple-goals", "/api/coming-up"].into_iter().any(under) {
        return Some(if is_read { DATES_READ } else { DATES_WRITE });
    }
    if under("/api/ingest/unrecognized") {
        return Some(if is_read { MONEY_READ } else { INBOX_WRITE });
    }
    if under("/api/analyses") {
        return Some(if is_read { MONEY_READ } else { ANALYSIS_WRITE });
    }
    if ["/api/card", "/api/account", "/api/plan", "/api/dashboard", "/api/moves", "/api/ingest", "/api/bills", "/api/year", "/api/decisions", "/api/checkin", "/api/goals", "/api/review", "/api/rewards"]
        .into_iter().any(under)
    {
        return Some(if is_read { MONEY_READ } else { MONEY_WRITE });
    }
    None
}

async fn api_token_auth(token: &str, state: &AppState) -> Result<(String, String, String, Vec<String>), AppError> {
    let hash = crate::handlers::api_tokens::hash_token(token);
    let row: Option<(String, String, String, String)> = sqlx::query_as(
        "SELECT t.id, t.user_id, u.user_role, t.scopes FROM api_tokens t
         JOIN users u ON u.user_id = t.user_id
         WHERE t.token_hash = ? AND t.revoked_at IS NULL
           AND (t.expires_at IS NULL OR t.expires_at > unixepoch())",
    )
    .bind(hash)
    .fetch_optional(&state.db)
    .await?;
    let (id, user_id, role, scopes) = row.ok_or_else(sign_in_again)?;
    sqlx::query("UPDATE api_tokens SET last_used_at = unixepoch() WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await?;
    let scopes = serde_json::from_str(&scopes).unwrap_or_default();
    Ok((id, user_id, role, scopes))
}

async fn audit_write(state: &AppState, token_id: &str, user_id: &str, method: &str, route: &str, status: u16) {
    if let Err(err) = sqlx::query(
        "INSERT INTO audit_log (token_id, user_id, method, route, status) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(token_id)
    .bind(user_id)
    .bind(method)
    .bind(route)
    .bind(i64::from(status))
    .execute(&state.db)
    .await
    {
        tracing::error!("Could not write API-token audit row: {err}");
    }
}

/// Unknown paths: app routes ("/money", "/joy/slips") get index.html so the client router takes over;
/// a missing file ("/chunk-old.js" after a deploy) gets a plain 404. Answering a script request with
/// HTML makes the browser fail with a MIME error instead of letting the app reload itself.
/// index.html is read once at startup: it's tiny, and this keeps the fallback allocation-free.
fn spa_fallback(index: &str) -> impl Fn(axum::http::Uri) -> std::future::Ready<axum::response::Response> + Clone + Send + Sync + 'static {
    let html: std::sync::Arc<str> = std::fs::read_to_string(index).unwrap_or_default().into();
    move |uri: axum::http::Uri| {
        use axum::response::IntoResponse;
        let last = uri.path().rsplit('/').next().unwrap_or("");
        let is_file = last.contains('.') && !last.ends_with(".html");
        std::future::ready(if is_file {
            axum::http::StatusCode::NOT_FOUND.into_response()
        } else {
            axum::response::Html(html.to_string()).into_response()
        })
    }
}

pub async fn token_validator_middleware(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    match get_token(&headers) {
        Some((token, from_cookie)) => {
            // A cookie goes along with any request a page on another site makes to ours, so for
            // anything that changes data it is only trusted when the request also carries a header
            // that only our own page can add (a cross-site request cannot, without our consent).
            if from_cookie && !matches!(*request.method(), axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS) && !headers.contains_key("x-joy") {
                return Err(AppError(StatusCode::FORBIDDEN, "Missing request header.".to_string()));
            }
            if !from_cookie && token.starts_with("joy_") {
                let (token_id, user_id, role, scopes) = api_token_auth(token, &state).await?;
                let matched_path = request.extensions().get::<axum::extract::MatchedPath>().map(|m| m.as_str());
                // `Router::nest` strips its prefix from the URI before inner layers run. Prefer
                // Axum's matched route template so both scope selection and audit use the full,
                // parameter-free route; retain the URI path for the unmatched-route fallback.
                let path = matched_path.unwrap_or_else(|| request.uri().path());
                let route = matched_path.unwrap_or("unmatched").to_string();
                let method = request.method().to_string();
                let required = required_scopes(path, request.method());
                let Some(required) = required else {
                    if request.method() != axum::http::Method::GET && request.method() != axum::http::Method::HEAD && request.method() != axum::http::Method::OPTIONS {
                        audit_write(&state, &token_id, &user_id, &method, &route, StatusCode::FORBIDDEN.as_u16()).await;
                    }
                    return Err(AppError(StatusCode::FORBIDDEN, "This route is not available to API tokens.".into()));
                };
                if required.iter().any(|s| !scopes.iter().any(|granted| granted == s)) {
                    if request.method() != axum::http::Method::GET && request.method() != axum::http::Method::HEAD && request.method() != axum::http::Method::OPTIONS {
                        audit_write(&state, &token_id, &user_id, &method, &route, StatusCode::FORBIDDEN.as_u16()).await;
                    }
                    return Err(AppError(StatusCode::FORBIDDEN, "This token does not have the required scope.".into()));
                }
                request.extensions_mut().insert((user_id.clone(), role.clone()));
                request.extensions_mut().insert(AuthContext { token_id: Some(token_id.clone()), scopes });
                let response = next.run(request).await;
                if method != "GET" && method != "HEAD" && method != "OPTIONS" {
                    audit_write(&state, &token_id, &user_id, &method, &route, response.status().as_u16()).await;
                }
                return Ok(response);
            }
            let (user_id, role, version) = authenticate(token, &state).await?;
            // Renew a session that is past its halfway point; the client swaps the token in.
            let renewal = renewal(token, &user_id, &role, version, &state);
            request.extensions_mut().insert((user_id, role));
            request.extensions_mut().insert(AuthContext::default());
            let mut response = next.run(request).await;
            if let Some((new_token, expires_at)) = renewal {
                if from_cookie {
                    // The web app lives on the cookie: renew that, and keep the token out of reach of scripts.
                    if let Ok(c) = crate::handlers::common::session_cookie(&new_token, crate::handlers::common::is_https(&headers)).parse() {
                        response.headers_mut().append(axum::http::header::SET_COOKIE, c);
                    }
                } else if let (Ok(t), Ok(e)) = (new_token.parse(), expires_at.to_string().parse()) {
                    response.headers_mut().insert("x-refreshed-token", t);
                    response.headers_mut().insert("x-token-expires-at", e);
                }
            }
            Ok(response)
        }
        _ => Err(AppError(StatusCode::UNAUTHORIZED, "error".to_string())),
    }
}

fn sign_in_again() -> AppError {
    AppError(StatusCode::UNAUTHORIZED, "Please sign in again.".to_string())
}

/// A valid token whose user still exists and whose version is still current. Password changes,
/// "sign out everywhere" and account deletion all end older tokens this way. The role comes from
/// the database, so a demotion applies at once.
async fn authenticate(token: &str, state: &AppState) -> Result<(String, String, i64), AppError> {
    let (user_id, _token_role, version) = parse_token(token, &state.paseto_key)?;
    let row: Option<(String, i64)> = sqlx::query_as("SELECT user_role, token_version FROM users WHERE user_id = ?")
        .bind(&user_id)
        .fetch_optional(&state.db)
        .await?;
    match row {
        Some((role, current)) if version == Some(current) => Ok((user_id, role, current)),
        _ => Err(sign_in_again()),
    }
}

/// A new token and its expiry (unix seconds) when `token` has less than half its life left.
fn renewal(token: &str, user_id: &str, role: &str, version: i64, state: &AppState) -> Option<(String, i64)> {
    let left = token_expiry(token, &state.paseto_key)? - OffsetDateTime::now_utc();
    if left >= crate::handlers::common::SESSION_LIFETIME / 2 {
        return None;
    }
    let expiry = OffsetDateTime::now_utc() + crate::handlers::common::SESSION_LIFETIME;
    let new = crate::handlers::common::get_paseto_token(user_id, role.to_string(), version, &state.paseto_key, expiry).ok()?;
    Some((new, expiry.unix_timestamp()))
}

fn token_expiry(token: &str, key: &Arc<PasetoSymmetricKey<V4, Local>>) -> Option<OffsetDateTime> {
    let claims = PasetoParser::<V4, Local>::default().parse(token, key).ok()?;
    OffsetDateTime::parse(claims["exp"].as_str()?, &time::format_description::well_known::Rfc3339).ok()
}

/// The session token and whether it came from the cookie (as opposed to an Authorization header).
fn get_token(headers: &HeaderMap) -> Option<(&str, bool)> {
    if let Some(v) = headers.get("Authorization") {
        let header_value = v.to_str().ok()?;
        return Some((header_value.strip_prefix("Bearer ").map(|t| t.trim()).unwrap_or(header_value), false));
    }
    let cookies = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .filter_map(|c| c.trim().split_once('='))
        .find(|(name, _)| *name == crate::handlers::common::SESSION_COOKIE)
        .map(|(_, v)| (v, true))
}

fn parse_token(
    token: &str,
    key: &Arc<PasetoSymmetricKey<V4, Local>>,
) -> Result<(String, String, Option<i64>), AppError> {
    match PasetoParser::<V4, Local>::default()
        .check_claim(rusty_paseto::prelude::ExpirationClaim::default())
        .parse(token, key)
    {
        Ok(json_value) => {
            let user_id = json_value["sub"]
                .as_str()
                .ok_or_else(|| {
                    AppError(
                        StatusCode::UNAUTHORIZED,
                        "Missing user_id in token".to_string(),
                    )
                })?
                .to_string();
            let role = json_value["role"]
                .as_str()
                .ok_or_else(|| {
                    AppError(
                        StatusCode::UNAUTHORIZED,
                        "Missing role in token".to_string(),
                    )
                })?
                .to_string();
            // Tokens issued before versions existed have none and no longer pass.
            let version = json_value["tv"].as_i64();
            Ok((user_id, role, version))
        }
        Err(err) => {
            error!("Error parsing token {}", err);
            // The library's reason stays in the log; the client only learns to sign in again.
            Err(AppError(StatusCode::UNAUTHORIZED, "Please sign in again.".to_string()))
        }
    }
}

/// `/e/{token}` (Joy's envelope links) → `/joy/e/{token}`. Tokens are URL-safe; anything else 404s.
async fn old_joy_envelope(axum::extract::Path(token): axum::extract::Path<String>) -> axum::response::Response {
    use axum::response::IntoResponse;
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }
    axum::response::Redirect::permanent(&format!("/joy/e/{token}")).into_response()
}

#[cfg(test)]
mod api_token_scope_tests {
    use super::required_scopes;
    use axum::http::Method;

    #[test]
    fn sensitive_routes_require_their_scopes() {
        assert_eq!(required_scopes("/api/dates/jar", &Method::GET), Some(&["dates:read"][..]));
        assert_eq!(required_scopes("/api/dates/budget", &Method::POST), Some(&["dates:write"][..]));
        assert_eq!(required_scopes("/api/ingest/unrecognized/42", &Method::DELETE), Some(&["inbox:write"][..]));
        assert_eq!(required_scopes("/api/analyses", &Method::GET), Some(&["money:read"][..]));
        assert_eq!(required_scopes("/api/analyses", &Method::POST), Some(&["analysis:write"][..]));
        assert_eq!(required_scopes("/api/coming-up/", &Method::GET), Some(&["dates:read"][..]));
        assert_eq!(required_scopes("/api/brief", &Method::GET), Some(&["money:read", "dates:read"][..]));
        assert_eq!(required_scopes("/api/export", &Method::GET), Some(&["money:read", "dates:read"][..]));
        assert_eq!(required_scopes("/api/tokens", &Method::GET), None);
        assert_eq!(required_scopes("/api/import/", &Method::POST), None);
        assert_eq!(required_scopes("/api/couple/leave", &Method::POST), None);
        assert_eq!(required_scopes("/api/people/", &Method::GET), None);
        assert_eq!(required_scopes("/not-api", &Method::GET), None);
    }

    /// Prefixes a scoped API token deliberately cannot reach (personal records, account-level
    /// actions), or that never see a token at all (sign-in, public links, the bank-text hook).
    const TOKEN_DENIED: &[&str] = &[
        "/api/activity", "/api/diet", "/api/people", "/api/work", "/api/reminders", // personal, not money or dates
        "/api/import", "/api/push", "/api/tokens", // account-level actions
        "/api/common", "/api/hook", "/api/public/dates", "/api/public/reminders", // no token auth
    ];

    /// Every `/api` prefix nested in `build_router` must have a scope in `required_scopes` or be on
    /// `TOKEN_DENIED`. Without this, a new route group silently 403s for every token (fail closed,
    /// but nobody decided it).
    #[test]
    fn every_api_prefix_has_a_token_decision() {
        let src = include_str!("app.rs");
        let body = &src[src.find("pub fn build_router").unwrap()..src.find("pub struct AuthContext").unwrap()];
        let mut prefixes = Vec::new();
        let mut rest = body;
        while let Some(i) = rest.find(".nest(") {
            rest = &rest[i + 6..];
            let start = rest.find('"').unwrap() + 1;
            let end = start + rest[start..].find('"').unwrap();
            prefixes.push(&rest[start..end]);
        }
        assert!(prefixes.len() > 20, "parsed too few prefixes: {prefixes:?}");
        for p in prefixes {
            let scoped = required_scopes(&format!("{p}/"), &Method::GET).is_some();
            // The group's root (`GET /api/bills`) is matched without a trailing slash: same decision.
            assert_eq!(scoped, required_scopes(p, &Method::GET).is_some(), "{p}: the root and its sub-paths disagree");
            let denied = TOKEN_DENIED.contains(&p);
            assert!(scoped ^ denied, "{p}: give it a scope in required_scopes or add it to TOKEN_DENIED (scoped={scoped}, denied={denied})");
        }
    }
}

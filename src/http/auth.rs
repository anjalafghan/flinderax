//! Sign-in, sign-up, sign-out and the session check (ported from `/src/handlers/common.rs` and
//! `/src/app.rs`, behaviour unchanged).
//!
//! A session is a PASETO v4 local token with claims `sub`, `role`, `tv` (the user's token version)
//! and `exp` (RFC 3339), sealed with `PASETO_KEY`. The web app carries it in the HttpOnly
//! `joy_session` cookie; scripts send it as `Authorization: Bearer …`.
//!
//! A bearer starting `joy_` is a scoped API token instead (the Claude connector; `http::tokens`):
//! looked up by its hash, never renewed, no `X-Joy` needed. Its route must be allowed for its
//! scopes (`tokens::scopes::required_scopes`, decided on the route template), else 403. Every write
//! it makes, and every write refused, is a row in `audit_log` with the route template (never the
//! real path); a write whose row can't be written is refused (503) before it runs. Reads only
//! touch `last_used_at`.

use std::sync::{Arc, OnceLock};

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, MatchedPath, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rusty_paseto::prelude::*;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tracing::error;

use crate::{
    db::{tokens as token_db, users},
    http::{
        error::{AppError, bad_request, internal},
        housekeeping, idempotency,
        ratelimit::client_key,
        tokens::scopes::{is_read_method, required_scopes},
    },
    state::AppState,
    time::to_rfc3339,
};

/// The key that seals session tokens.
pub type SessionKey = PasetoSymmetricKey<V4, Local>;

pub fn key_from_bytes(bytes: [u8; 32]) -> Arc<SessionKey> {
    Arc::new(SessionKey::from(Key::from(bytes)))
}

/// The signed-in person as the session layer leaves them: (user id, role), as in the old app.
pub type User = Extension<(String, String)>;

/// How long a sign-in lasts. A session that is being used renews itself (see [`renewal`]), so
/// someone who opens the app every few weeks never signs in again.
pub const SESSION_LIFETIME: Duration = Duration::days(30);

/// The cookie that carries a web session. HttpOnly, so scripts on the page cannot read it, and
/// SameSite=Strict, so other sites cannot send it. `Secure` is added when the request came in over
/// https (Fly terminates TLS and says so); plain http is only local development.
pub const SESSION_COOKIE: &str = "joy_session";

/// Failed sign-ins per username per minute, from everywhere together. A try is counted before the
/// password is checked and given back when it was right, so guesses sent all at once can't slip past
/// and right passwords never use the limit up. Past it, that name waits out the minute.
const LOGIN_ATTEMPTS_PER_MINUTE: u32 = 10;
const REGISTRATIONS_PER_MINUTE: u32 = 5;
/// Wrong sign-up codes per minute, from everywhere together: more addresses don't buy more guesses.
const WRONG_CODES_PER_MINUTE: u32 = 20;
/// The biggest body the open routes read (a name, a password, a code): anyone can send one, and the
/// machine has 256 MB, so axum's 2 MB default is too much to hold for a stranger.
const OPEN_BODY_LIMIT: usize = 8 * 1024;
/// Longest username we ever store (see `validate_credentials`); anything longer can't exist.
const MAX_USERNAME: usize = 32;
/// Longest password we accept; longer ones are refused before Argon2 runs.
const MAX_PASSWORD: usize = 128;

// ---------- tokens ----------

/// A session token for `user_id` expiring at `exp` (the old `get_paseto_token`).
pub fn mint(user_id: &str, role: &str, token_version: i64, exp: OffsetDateTime, key: &SessionKey) -> Result<String, AppError> {
    let role_claim = CustomClaim::try_from(("role", role)).map_err(internal)?;
    let version_claim = CustomClaim::try_from(("tv", token_version)).map_err(internal)?;
    let expires = exp.format(&Rfc3339).map_err(internal)?;
    let expiration_claim = ExpirationClaim::try_from(expires).map_err(internal)?;
    PasetoBuilder::<V4, Local>::default()
        .set_claim(SubjectClaim::from(user_id))
        .set_claim(role_claim)
        .set_claim(version_claim)
        .set_claim(expiration_claim)
        .build(key)
        .map_err(internal)
}

struct Claims {
    user_id: String,
    version: Option<i64>,
    exp: Option<OffsetDateTime>,
}

fn sign_in_again() -> AppError {
    AppError(StatusCode::UNAUTHORIZED, "Please sign in again.".to_string())
}

/// An unexpired token sealed with `key`, at `now` (the app's clock; the library also checks its
/// expiry against the system clock). The library's reason stays in the log; the client only learns
/// to sign in again.
fn parse_token(token: &str, key: &SessionKey, now: OffsetDateTime) -> Result<Claims, AppError> {
    // The default parser checks `exp` (and `nbf`) against the wall clock itself; the app's own clock
    // is checked below. Never add `.check_claim(ExpirationClaim::default())`: since rusty_paseto
    // 0.10.2 that demands exp == 2019-01-01 and refuses every real token.
    let claims = PasetoParser::<V4, Local>::default().parse(token, key).map_err(|err| {
        error!("Error parsing token {err}");
        sign_in_again()
    })?;
    let claim = |name: &str, missing: &str| claims[name].as_str().map(str::to_string).ok_or_else(|| AppError(StatusCode::UNAUTHORIZED, missing.to_string()));
    let user_id = claim("sub", "Missing user_id in token")?;
    // The token's role is required but not used: the database's role applies (see `authenticate`).
    claim("role", "Missing role in token")?;
    // Tokens issued before versions existed have none and no longer pass.
    let version = claims["tv"].as_i64();
    let exp = claims["exp"].as_str().and_then(|e| OffsetDateTime::parse(e, &Rfc3339).ok());
    if exp.is_some_and(|e| e <= now) {
        return Err(sign_in_again());
    }
    Ok(Claims { user_id, version, exp })
}

/// A valid token whose user still exists and whose version is still current. Password changes,
/// "sign out everywhere" and account deletion all end older tokens this way. The role comes from
/// the database, so a demotion applies at once.
async fn authenticate(token: &str, state: &AppState) -> Result<(String, String, i64, Option<OffsetDateTime>), AppError> {
    let Claims { user_id, version, exp } = parse_token(token, &state.paseto_key, state.now())?;
    match users::role_and_version(&state.db, &user_id).await? {
        Some((role, current)) if version == Some(current) => Ok((user_id, role, current, exp)),
        _ => Err(sign_in_again()),
    }
}

/// A new token and its expiry (unix seconds) when the token expiring at `exp` has less than half
/// its life left at `now`.
fn renewal(now: OffsetDateTime, exp: Option<OffsetDateTime>, user_id: &str, role: &str, version: i64, key: &SessionKey) -> Option<(String, i64)> {
    let left = exp? - now;
    if left >= SESSION_LIFETIME / 2 {
        return None;
    }
    let expiry = now + SESSION_LIFETIME;
    let new = mint(user_id, role, version, expiry, key).ok()?;
    Some((new, expiry.unix_timestamp()))
}

/// The session token and whether it came from the cookie (as opposed to an Authorization header).
fn get_token(headers: &HeaderMap) -> Option<(&str, bool)> {
    if let Some(v) = headers.get(header::AUTHORIZATION) {
        let value = v.to_str().ok()?;
        return Some((value.strip_prefix("Bearer ").map(str::trim).unwrap_or(value), false));
    }
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').filter_map(|c| c.trim().split_once('=')).find(|(name, _)| *name == SESSION_COOKIE).map(|(_, v)| (v, true))
}

/// Who is calling, beside `(user_id, role)`: on every signed-in request. `token_id` is set only for
/// a scoped API token, with the scopes it holds; a session has neither.
#[derive(Clone, Debug, Default)]
pub struct AuthContext {
    pub token_id: Option<String>,
    pub scopes: Vec<String>,
}

/// A request made with a scoped API token: checked against the route's scopes and, when it writes,
/// audited by route template with the answer's status (a refused write is audited as 403).
async fn token_request(state: &AppState, token: &str, mut request: Request, next: Next) -> Result<Response, AppError> {
    let now = to_rfc3339(state.now());
    let (token_id, user_id, role, scopes) = token_db::live(&state.db, &token_db::hash_token(token), &now).await?.ok_or_else(sign_in_again)?;
    token_db::touch(&state.db, &token_id, &now).await?;
    housekeeping::spawn_if_due(state);
    let scopes: Vec<String> = serde_json::from_str(&scopes).unwrap_or_default();
    let method = request.method().clone();
    let matched = request.extensions().get::<MatchedPath>().map(|m| m.as_str().to_string());
    // The decision may fall back to the path; the audit never records one (preflight M9).
    let path = matched.clone().unwrap_or_else(|| request.uri().path().to_string());
    let route = matched.unwrap_or_else(|| "unmatched".to_string());
    let write = !is_read_method(&method);
    let audit = async |status: u16| {
        let row = token_db::AuditRow { token_id: &token_id, user_id: &user_id, method: method.as_str(), route: &route, status, created_at: &to_rfc3339(state.now()) };
        token_db::audit(&state.db, &row).await.inspect_err(|e| error!("Could not write the API-token audit row: {e}"))
    };
    let refusal = match required_scopes(&path, &method) {
        None => Some("This route is not available to API tokens."),
        Some(needed) if needed.iter().any(|n| !scopes.iter().any(|s| s == n)) => Some("This token does not have the required scope."),
        Some(_) => None,
    };
    if let Some(message) = refusal {
        if write {
            // Refused either way; a failed audit row is only logged.
            let _ = audit(StatusCode::FORBIDDEN.as_u16()).await;
        }
        return Err(AppError(StatusCode::FORBIDDEN, message.into()));
    }
    // Every write is audited, so a write whose row can't be written is refused before it runs
    // (fail closed, ruling T5-m2). The row is written first with status 0, then given the answer's.
    let audit_id = if write {
        let Ok(id) = audit(0).await else {
            return Err(AppError(StatusCode::SERVICE_UNAVAILABLE, "Could not record this write, so it was not made. Try again.".into()));
        };
        Some(id)
    } else {
        None
    };
    request.extensions_mut().insert((user_id.clone(), role));
    request.extensions_mut().insert(AuthContext { token_id: Some(token_id.clone()), scopes });
    let response = next.run(request).await;
    if let Some(id) = audit_id
        && let Err(e) = token_db::audit_status(&state.db, id, response.status().as_u16()).await
    {
        error!("Could not record the API-token write's status: {e}");
    }
    Ok(response)
}

// ---------- the session layer ----------

/// The session check in front of every signed-in route. Puts `(user_id, role)` in the request and
/// renews a session past its halfway point: in its cookie for the web app, in `x-refreshed-token` /
/// `x-token-expires-at` for a bearer.
pub async fn require_session(State(state): State<AppState>, headers: HeaderMap, mut request: Request, next: Next) -> Result<Response, AppError> {
    let Some((token, from_cookie)) = get_token(&headers) else {
        return Err(AppError(StatusCode::UNAUTHORIZED, "Please sign in.".to_string()));
    };
    // A cookie goes along with any request a page on another site makes to ours, so for anything
    // that changes data it is only trusted when the request also carries a header that only our
    // own page can add (a cross-site request cannot, without our consent).
    if from_cookie && !is_read_method(request.method()) && !headers.contains_key("x-joy") {
        return Err(AppError(StatusCode::FORBIDDEN, "Missing request header.".to_string()));
    }
    if !from_cookie && token.starts_with("joy_") {
        return token_request(&state, token, request, next).await;
    }
    let (user_id, role, version, exp) = authenticate(token, &state).await?;
    // The first signed-in request of the day starts the daily clean-ups, in the background.
    housekeeping::spawn_if_due(&state);
    let renewed = renewal(state.now(), exp, &user_id, &role, version, &state.paseto_key);
    request.extensions_mut().insert((user_id, role));
    request.extensions_mut().insert(AuthContext::default());
    let mut response = next.run(request).await;
    if let Some((new_token, expires_at)) = renewed {
        if from_cookie {
            // The web app lives on the cookie: renew that, and keep the token out of reach of scripts.
            if let Ok(c) = session_cookie(&new_token, is_https(&headers)).parse() {
                response.headers_mut().append(header::SET_COOKIE, c);
            }
        } else if let (Ok(t), Ok(e)) = (new_token.parse(), expires_at.to_string().parse()) {
            response.headers_mut().insert("x-refreshed-token", t);
            response.headers_mut().insert("x-token-expires-at", e);
        }
    }
    Ok(response)
}

/// `router` behind the session check, with `Idempotency-Key` honoured on its POSTs. Every signed-in
/// route group is mounted through this (`.nest("/api/x", protected(&state, x::routes(state)))`).
pub fn protected(state: &AppState, router: Router) -> Router {
    router
        // A panic becomes a 500 here, inside the idempotency layer, so its key is freed.
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
        // Inside the session layer, so it knows whose key it is.
        .layer(middleware::from_fn_with_state(state.clone(), idempotency::layer))
        .layer(middleware::from_fn_with_state(state.clone(), require_session))
}

// ---------- cookies ----------

pub fn is_https(headers: &HeaderMap) -> bool {
    headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    format!("{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{}", SESSION_LIFETIME.whole_seconds(), if secure { "; Secure" } else { "" })
}

pub fn cleared_cookie(secure: bool) -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0{}", if secure { "; Secure" } else { "" })
}

#[derive(Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub expires_at: i64,
    /// The same token is also in an HttpOnly cookie; the web app should rely on that and not keep this.
    pub cookie: bool,
}

/// A sign-in answer: the token in the body (for scripts) and in the session cookie (for the web app).
pub fn login_response(headers: &HeaderMap, token: String, expiration: OffsetDateTime) -> Response {
    let cookie = session_cookie(&token, is_https(headers));
    let body = LoginResponse { access_token: token, expires_at: expiration.unix_timestamp(), cookie: true };
    ([(header::SET_COOKIE, cookie)], Json(body)).into_response()
}

// ---------- passwords ----------

fn invalid_login() -> AppError {
    AppError(StatusCode::UNAUTHORIZED, "Invalid username or password".into())
}

fn too_many() -> AppError {
    AppError(StatusCode::TOO_MANY_REQUESTS, "Too many attempts, try again in a minute".into())
}

/// Equal without stopping at the first difference: for comparing secrets.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn hash_password(password: &str) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(hasher().hash_password(password.as_bytes(), &salt).map_err(internal)?.to_string())
}

/// Argon2 with its default (production) cost. Test builds (the `test-support` feature, debug only)
/// hash with the smallest cost instead: every API test signs people up, and the default cost was a
/// third of the suite's CPU. Verifying reads the cost from the stored hash, so hashes made either
/// way check the same. The deployed build is optimised and never has the feature.
fn hasher() -> Argon2<'static> {
    if cfg!(all(feature = "test-support", debug_assertions)) {
        Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, argon2::Params::new(8, 1, 1, None).expect("valid Argon2 params"))
    } else {
        Argon2::default()
    }
}

pub fn verify_password(hash: &str, password: &str) -> Result<(), AppError> {
    let parsed = PasswordHash::new(hash).map_err(internal)?;
    hasher().verify_password(password.as_bytes(), &parsed).map_err(|_| invalid_login())
}

/// Argon2 takes tens of milliseconds of CPU on purpose. Run on the async worker it stalls every
/// other request on a one-CPU machine, so handlers use these, which move it to the blocking pool.
///
/// Each Argon2 run holds ~19 MiB, and the machine has 256 MB, so at most [`ARGON_CONCURRENCY`] run
/// at once in the whole process; the rest wait for a permit. Every hash and verify goes through here.
pub async fn hash_password_async(password: String) -> Result<String, AppError> {
    let permit = argon_gate().acquire_owned().await.map_err(internal)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        hash_password(&password)
    })
    .await
    .map_err(internal)?
}

pub async fn verify_password_async(hash: String, password: String) -> Result<(), AppError> {
    let permit = argon_gate().acquire_owned().await.map_err(internal)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        verify_password(&hash, &password)
    })
    .await
    .map_err(internal)?
}

/// The same timing as a real verify against the dummy hash (see [`dummy_hash`]), for a name that
/// doesn't exist. Counts against the same cap.
async fn verify_dummy_async(password: String) {
    let Ok(permit) = argon_gate().acquire_owned().await else { return };
    let _ = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        verify_password(dummy_hash(), &password)
    })
    .await;
}

/// How many Argon2 hashes or verifies may run at the same time, process-wide.
pub const ARGON_CONCURRENCY: usize = 2;

/// An `Arc`, so a permit is owned and moves into the blocking closure: it is released when the
/// Argon2 work ends, not when a dropped request future stops waiting for it.
fn argon_gate() -> Arc<tokio::sync::Semaphore> {
    static GATE: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    GATE.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(ARGON_CONCURRENCY))).clone()
}

/// A real Argon2 hash of a random password, checked when the username doesn't exist so that a
/// wrong name takes as long as a wrong password and the timing doesn't say which names are real.
/// Made once, on a blocking thread: `serve` warms it at startup, and the login that needs it first
/// makes it inside its own blocking task, never on the async worker.
pub fn dummy_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| hash_password(&nanoid::nanoid!(32)).unwrap_or_default())
}

pub fn validate_credentials(user_name: &str, user_password: &str) -> Result<(), AppError> {
    let name_len = user_name.chars().count();
    if !(3..=32).contains(&name_len) || !user_name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
        return Err(bad_request("Username must be 3-32 characters: letters, digits, '_', '-' or '.'"));
    }
    validate_password(user_password)
}

pub fn validate_password(user_password: &str) -> Result<(), AppError> {
    if !(8..=128).contains(&user_password.chars().count()) {
        return Err(bad_request("Password must be 8-128 characters"));
    }
    Ok(())
}

// ---------- handlers ----------

#[derive(Deserialize)]
pub struct LoginPayload {
    pub user_name: String,
    pub user_password: String,
}

#[derive(Deserialize)]
pub struct CreateUserPayload {
    pub user_name: String,
    pub user_password: String,
    /// Ignored: self-registration always creates a plain `user`. Kept so older clients still parse.
    #[serde(default)]
    pub user_role: String,
    /// Must match `SIGNUP_CODE`. With no code set, sign-ups are closed.
    #[serde(default)]
    pub signup_code: String,
}

/// `POST /api/common/login`.
pub async fn login(State(state): State<AppState>, headers: HeaderMap, Json(payload): Json<LoginPayload>) -> Result<Response, AppError> {
    let limiter = &state.limiter;
    if !limiter.allow(&format!("login-ip:{}", client_key(&headers)), LOGIN_ATTEMPTS_PER_MINUTE * 3) {
        return Err(too_many());
    }
    // Nothing longer than a real username or password reaches the limiter's map or Argon2.
    if payload.user_name.chars().count() > MAX_USERNAME || payload.user_password.chars().count() > MAX_PASSWORD {
        return Err(invalid_login());
    }
    let name_key = format!("login-user:{}", payload.user_name.to_lowercase());
    if !limiter.take(&name_key, LOGIN_ATTEMPTS_PER_MINUTE) {
        return Err(too_many());
    }
    let Some(user) = users::by_name(&state.db, &payload.user_name).await? else {
        verify_dummy_async(payload.user_password).await;
        return Err(invalid_login());
    };
    verify_password_async(user.password_hash, payload.user_password).await?;
    limiter.give_back(&name_key);
    let expiration = state.now() + SESSION_LIFETIME;
    let token = mint(&user.user_id, &user.role, user.token_version, expiration, &state.paseto_key)?;
    Ok(login_response(&headers, token, expiration))
}

/// `POST /api/common/logout`: ends the session on this device. Needs no valid session, so it works
/// when the cookie is already stale. (Other devices stay signed in.)
pub async fn logout(headers: HeaderMap) -> Response {
    ([(header::SET_COOKIE, cleared_cookie(is_https(&headers)))], Json(serde_json::json!({ "status": true }))).into_response()
}

#[derive(Deserialize)]
pub struct PasswordPayload {
    pub current_password: String,
    pub new_password: String,
}

/// `POST /api/common/password`: checks the current password (wrong ones count against the same
/// per-person limit as sign-in), stores the new one, ends every older session and answers with a
/// fresh session for this device, set as login does.
pub async fn change_password(State(state): State<AppState>, headers: HeaderMap, Extension((user_id, _)): User, Json(payload): Json<PasswordPayload>) -> Result<Response, AppError> {
    let limiter = &state.limiter;
    if !limiter.allow(&format!("password-ip:{}", client_key(&headers)), LOGIN_ATTEMPTS_PER_MINUTE * 3) {
        return Err(too_many());
    }
    let key = format!("password-user:{user_id}");
    validate_password(&payload.new_password)?;
    if !limiter.take(&key, LOGIN_ATTEMPTS_PER_MINUTE) {
        return Err(too_many());
    }
    if payload.current_password.chars().count() > MAX_PASSWORD {
        return Err(invalid_login());
    }
    let user = users::by_id(&state.db, &user_id).await?.ok_or_else(sign_in_again)?;
    verify_password_async(user.password_hash, payload.current_password).await?;
    limiter.give_back(&key);
    let new_hash = hash_password_async(payload.new_password).await?;
    let version = users::set_password(&state.db, &user_id, &new_hash, &to_rfc3339(state.now())).await?.ok_or_else(sign_in_again)?;
    let expiration = state.now() + SESSION_LIFETIME;
    let token = mint(&user_id, &user.role, version, expiration, &state.paseto_key)?;
    // `NoReplay`: the answer holds the new session token, which an Idempotency-Key must never store.
    let mut res = login_response(&headers, token, expiration);
    res.extensions_mut().insert(idempotency::NoReplay);
    Ok(res)
}

/// `POST /api/common/sign-out-everywhere`: ends every session of this person, this device's too,
/// turns off their connector tokens and stops notifications to every device of theirs.
pub async fn sign_out_everywhere(State(state): State<AppState>, headers: HeaderMap, Extension((user_id, _)): User) -> Result<Response, AppError> {
    users::bump_token_version(&state.db, &user_id, &to_rfc3339(state.now())).await?.ok_or_else(sign_in_again)?;
    Ok(([(header::SET_COOKIE, cleared_cookie(is_https(&headers)))], Json(serde_json::json!({ "status": true }))).into_response())
}

/// `POST /api/common/register`. joy is for a couple, not the internet: a new account needs the
/// `SIGNUP_CODE`, and with no code set nobody can sign up.
pub async fn register(State(state): State<AppState>, headers: HeaderMap, Json(payload): Json<CreateUserPayload>) -> Result<Json<serde_json::Value>, AppError> {
    if !state.limiter.allow(&format!("register-ip:{}", client_key(&headers)), REGISTRATIONS_PER_MINUTE) {
        return Err(too_many());
    }
    // The client-supplied role is ignored: admins are promoted in the database, never self-assigned.
    let CreateUserPayload { user_name, user_password, signup_code, .. } = payload;
    let expected = state.signup_code.trim();
    if expected.is_empty() {
        return Err(AppError(StatusCode::FORBIDDEN, "Sign-ups are closed. Ask the owner for a sign-up code.".into()));
    }
    const WRONG_CODES: &str = "register-code";
    if !state.limiter.take(WRONG_CODES, WRONG_CODES_PER_MINUTE) {
        return Err(too_many());
    }
    if !same(signup_code.trim().as_bytes(), expected.as_bytes()) {
        return Err(AppError(StatusCode::FORBIDDEN, "That sign-up code isn't right.".into()));
    }
    state.limiter.give_back(WRONG_CODES);
    validate_credentials(&user_name, &user_password)?;
    let password_hash = hash_password_async(user_password).await?;
    users::insert(&state.db, &nanoid::nanoid!(), &user_name, &password_hash, "user").await.map_err(|e| match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => AppError(StatusCode::CONFLICT, "Username is already taken".into()),
        e => internal(format!("Failed to insert user: {e}")),
    })?;
    Ok(Json(serde_json::json!({ "status": true })))
}

/// `GET /api/me`: who this session belongs to.
pub async fn me(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<serde_json::Value>, AppError> {
    let (user_name, user_role) = users::profile(&state.db, &user_id).await?.ok_or_else(sign_in_again)?;
    Ok(Json(serde_json::json!({ "user_id": user_id, "user_name": user_name, "user_role": user_role })))
}

/// The sign-in routes (open) and `GET /api/me` (signed in), at the old app's paths.
pub fn routes(state: &AppState) -> Router {
    let open = Router::new()
        .route("/api/common/login", post(login))
        .route("/api/common/logout", post(logout))
        .route("/api/common/register", post(register))
        .layer(DefaultBodyLimit::max(OPEN_BODY_LIMIT))
        .with_state(state.clone());
    let signed_in = protected(state, Router::new()
            .route("/api/me", get(me))
            .route("/api/common/password", post(change_password))
            .route("/api/common/sign-out-everywhere", post(sign_out_everywhere))
            .with_state(state.clone()));
    open.merge(signed_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Arc<SessionKey> {
        key_from_bytes([7; 32])
    }

    #[test]
    fn a_minted_token_parses_back() {
        let exp = OffsetDateTime::now_utc() + Duration::days(1);
        let t = mint("u1", "user", 3, exp, &key()).ok().unwrap();
        assert!(t.starts_with("v4.local."));
        let now = OffsetDateTime::now_utc();
        let c = parse_token(&t, &key(), now).ok().unwrap();
        assert_eq!((c.user_id.as_str(), c.version), ("u1", Some(3)));
        assert_eq!(c.exp.unwrap().unix_timestamp(), exp.unix_timestamp());
        assert!(parse_token(&t, &key_from_bytes([8; 32]), now).is_err(), "another key can't open it");
        assert!(parse_token(&t, &key(), exp + Duration::seconds(1)).is_err(), "expired by the app's clock");
    }

    #[test]
    fn an_expired_token_is_refused() {
        let t = mint("u1", "user", 0, OffsetDateTime::now_utc() - Duration::minutes(1), &key()).ok().unwrap();
        assert!(parse_token(&t, &key(), OffsetDateTime::now_utc() - Duration::hours(1)).is_err(), "the library checks the system clock too");
    }

    #[test]
    fn renewal_comes_after_halfway() {
        let now = OffsetDateTime::now_utc();
        assert!(renewal(now, Some(now + Duration::days(16)), "u", "user", 0, &key()).is_none());
        let (t, at) = renewal(now, Some(now + Duration::days(14)), "u", "user", 0, &key()).unwrap();
        assert!(parse_token(&t, &key(), now).is_ok());
        assert!((at - (now + SESSION_LIFETIME).unix_timestamp()).abs() < 5);
        assert!(renewal(now, None, "u", "user", 0, &key()).is_none());
    }

    #[test]
    fn the_bearer_header_wins_over_the_cookie() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, "a=1; joy_session=from-cookie".parse().unwrap());
        assert_eq!(get_token(&h), Some(("from-cookie", true)));
        h.insert(header::AUTHORIZATION, "Bearer  from-header ".parse().unwrap());
        assert_eq!(get_token(&h), Some(("from-header", false)));
        assert_eq!(get_token(&HeaderMap::new()), None);
    }

    #[test]
    fn at_most_two_argon2_runs_at_once() {
        assert_eq!(ARGON_CONCURRENCY, 2);
        // Other tests may hold permits meanwhile; however many are free, never more than the cap.
        let held: Vec<_> = (0..ARGON_CONCURRENCY + 5).filter_map(|_| argon_gate().try_acquire_owned().ok()).collect();
        assert!(held.len() <= ARGON_CONCURRENCY);
    }

    #[test]
    fn passwords_hash_and_verify() {
        let h = hash_password("correct horse").ok().unwrap();
        assert!(verify_password(&h, "correct horse").is_ok());
        assert!(verify_password(&h, "wrong horse").is_err());
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
    }
}

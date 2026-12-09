use crate::ratelimit;
use crate::models::{AppState, CreateUserPayload, CreateUserResponse, LoginPayload, LoginResponse};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use nanoid::nanoid;
use rusty_paseto::prelude::*;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use tracing::error;

pub struct AppError(pub StatusCode, pub String);

/// The signed-in person as the auth layer leaves them: (user id, role).
pub type User = axum::Extension<(String, String)>;

/// A short, stable word for an error's status, so clients can decide what to do without reading prose.
pub fn error_code(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "bad_request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        409 => "conflict",
        413 => "too_large",
        422 => "invalid",
        429 => "too_many_requests",
        s if s >= 500 => "internal",
        _ => "error",
    }
}

impl IntoResponse for AppError {
    /// `{"code": "not_found", "message": "No such slip", "field": null}`. `field` is for a message
    /// that is about one input of a form (none of the generic ones are yet).
    fn into_response(self) -> Response {
        // Internal details (SQL errors etc.) stay in the logs, never in the response body.
        let message = if self.0.is_server_error() {
            error!("{}: {}", self.0, self.1);
            "Internal server error".to_string()
        } else {
            self.1
        };
        (self.0, Json(serde_json::json!({ "code": error_code(self.0), "message": message, "field": null }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        error!("database error: {}", e);
        AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

pub fn bad_request(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::BAD_REQUEST, msg.into())
}

/// A 422: the request was understood but its values can't be used.
pub fn unprocessable(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::UNPROCESSABLE_ENTITY, msg.into())
}

pub fn not_found(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::NOT_FOUND, msg.into())
}

/// A server fault: the detail goes to the log (see `into_response`), never to the client.
pub fn internal(e: impl std::fmt::Display) -> AppError {
    AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

/// Today's date for planning. Bank cycles are local, so the offset is configurable
/// (`JOY_UTC_OFFSET_MINUTES`, default +330 = IST; the old `FLINDERAX_UTC_OFFSET_MINUTES` still works).
pub fn utc_offset_minutes() -> i64 {
    ["JOY_UTC_OFFSET_MINUTES", "FLINDERAX_UTC_OFFSET_MINUTES"]
        .iter()
        .find_map(|k| std::env::var(k).ok().and_then(|v| v.parse().ok()))
        .unwrap_or(330)
}

/// Minutes SQLite's `'localtime'` is ahead of UTC (the container's `TZ`), rounded to 15.
pub async fn sqlite_offset_minutes(db: &sqlx::SqlitePool) -> sqlx::Result<i64> {
    let m: f64 = sqlx::query_scalar("SELECT (julianday('now', 'localtime') - julianday('now')) * 1440.0").fetch_one(db).await?;
    Ok(((m / 15.0).round() as i64) * 15)
}

/// The two clocks (O5): Dates' SQL reads days with `'localtime'` (the process `TZ`), money uses
/// `JOY_UTC_OFFSET_MINUTES`. When they disagree, "today" differs between the two halves of the
/// app around midnight. `Some((sqlite, configured))` when they do.
pub async fn clocks_disagree(db: &sqlx::SqlitePool) -> sqlx::Result<Option<(i64, i64)>> {
    let (sqlite, configured) = (sqlite_offset_minutes(db).await?, utc_offset_minutes());
    Ok((sqlite != configured).then_some((sqlite, configured)))
}

/// The local time of day now, "HH:MM".
fn now_local() -> OffsetDateTime {
    OffsetDateTime::now_utc() + Duration::minutes(utc_offset_minutes())
}

pub fn now_local_hm() -> String {
    let t = now_local().time();
    format!("{:02}:{:02}", t.hour(), t.minute())
}

/// The day a user's week starts on (0 = Sunday), Monday unless they changed it.
pub async fn week_start_setting(db: &sqlx::SqlitePool, user_id: &str) -> Result<i64, AppError> {
    let ws: Option<i64> = sqlx::query_scalar("SELECT week_start FROM user_settings WHERE user_id = ?")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(ws.unwrap_or(1))
}

pub fn today_local() -> time::Date {
    now_local().date()
}

/// The local day of a stored UTC timestamp ("2026-07-04 20:00:00" is the 5th in India). A bare
/// date is taken as already local.
pub fn local_date_of(ts: &str) -> Option<time::Date> {
    let day = crate::planner::dates::parse_ymd_prefix(ts)?;
    let Some((h, m)) = ts.get(11..16).and_then(|hm| Some((hm.get(..2)?.parse::<i64>().ok()?, hm.get(3..)?.parse::<i64>().ok()?))) else {
        return Some(day);
    };
    let minutes = h * 60 + m + utc_offset_minutes();
    Some(day + Duration::days(minutes.div_euclid(24 * 60)))
}

pub fn validate_day(day: i64, what: &str) -> Result<(), AppError> {
    if (1..=31).contains(&day) {
        Ok(())
    } else {
        Err(bad_request(format!("{what} must be between 1 and 31")))
    }
}

pub fn validate_year_month(v: &Option<String>, what: &str) -> Result<(), AppError> {
    match v {
        Some(s) if crate::planner::parse_year_month(s).is_none() => {
            Err(bad_request(format!("{what} must look like 2026-12")))
        }
        _ => Ok(()),
    }
}

/// Failed sign-ins per username per minute. Only failures count, so nobody can lock a user out by
/// hammering their name, and a correct password always gets through while under the limit.
const LOGIN_ATTEMPTS_PER_MINUTE: u32 = 10;
/// Longest username we ever store (see `validate_credentials`); anything longer can't exist.
const MAX_USERNAME: usize = 32;
/// Longest password we accept; longer ones are refused before Argon2 runs.
const MAX_PASSWORD: usize = 128;

fn invalid_login() -> AppError {
    AppError(StatusCode::UNAUTHORIZED, "Invalid username or password".into())
}

/// A real Argon2 hash of a random password, checked when the username doesn't exist so that a
/// wrong name takes as long as a wrong password and the timing doesn't say which names are real.
fn dummy_hash() -> &'static str {
    static H: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    H.get_or_init(|| get_password_hash(nanoid!(32)).unwrap_or_default())
}

/// Lowercase hex of `bytes`: how tokens, hashes and signatures are written out.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// Whether the request's `Authorization: Bearer …` is exactly `secret`, compared in constant time.
pub(crate) fn bearer_is(headers: &axum::http::HeaderMap, secret: &str) -> bool {
    let given = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    same(given.as_bytes(), secret.as_bytes())
}

/// Equal without stopping at the first difference: for comparing secrets.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
const REGISTRATIONS_PER_MINUTE: u32 = 5;

fn too_many() -> AppError {
    AppError(StatusCode::TOO_MANY_REQUESTS, "Too many attempts, try again in a minute".into())
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(login_payload): Json<LoginPayload>,
) -> Result<Response, AppError> {
    let ip_key = format!("login-ip:{}", ratelimit::client_key(&headers));
    if !ratelimit::allow(&ip_key, LOGIN_ATTEMPTS_PER_MINUTE * 3) {
        return Err(too_many());
    }
    // Nothing longer than a real username or password reaches the limiter's map or Argon2.
    if login_payload.user_name.chars().count() > MAX_USERNAME || login_payload.user_password.chars().count() > MAX_PASSWORD {
        return Err(invalid_login());
    }
    let name_key = format!("login-user:{}", login_payload.user_name.to_lowercase());
    if !ratelimit::under(&name_key, LOGIN_ATTEMPTS_PER_MINUTE) {
        return Err(too_many());
    }

    let user = sqlx::query!(
        "SELECT user_id, user_name, user_password, user_role FROM users WHERE user_name = ? ",
        login_payload.user_name
    )
    .fetch_optional(&state.db)
    .await?;

    let Some(user) = user else {
        let _ = verify_user_async(dummy_hash().to_string(), login_payload.user_password).await;
        ratelimit::hit(&name_key);
        return Err(invalid_login());
    };

    if let Err(e) = verify_user_async(user.user_password, login_payload.user_password).await {
        ratelimit::hit(&name_key);
        return Err(e);
    }

    let user_id = user.user_id.ok_or_else(|| internal("Error getting user id"))?;

    let expiration = OffsetDateTime::now_utc() + SESSION_LIFETIME;
    let version: i64 = sqlx::query_scalar("SELECT token_version FROM users WHERE user_id = ?")
        .bind(&user_id)
        .fetch_one(&state.db)
        .await?;
    let token = get_paseto_token(&user_id, user.user_role, version, &state.paseto_key, expiration)?;

    Ok(login_response(&headers, token, expiration))
}
/// How long a sign-in lasts. A session that is being used renews itself (see the token middleware),
/// so someone who opens the app every few weeks never signs in again.
pub const SESSION_LIFETIME: Duration = Duration::days(30);

/// The cookie that carries a web session. HttpOnly, so scripts on the page cannot read it, and
/// SameSite=Strict, so other sites cannot send it. `Secure` is added when the request came in over
/// https (Fly terminates TLS and says so); plain http is only local development.
pub const SESSION_COOKIE: &str = "joy_session";

pub fn is_https(headers: &HeaderMap) -> bool {
    headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{}",
        SESSION_LIFETIME.whole_seconds(),
        if secure { "; Secure" } else { "" }
    )
}

pub fn cleared_cookie(secure: bool) -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0{}", if secure { "; Secure" } else { "" })
}

/// A sign-in answer: the token in the body (for scripts) and in the session cookie (for the web app).
pub fn login_response(headers: &HeaderMap, token: String, expiration: OffsetDateTime) -> Response {
    let cookie = session_cookie(&token, is_https(headers));
    let body = LoginResponse { access_token: token, expires_at: expiration.unix_timestamp(), cookie: true };
    ([(axum::http::header::SET_COOKIE, cookie)], Json(body)).into_response()
}

/// `POST /api/common/logout`: ends the session on this device. Needs no valid session, so it works
/// when the cookie is already stale. (Other devices stay signed in; see logout-everywhere.)
pub async fn logout(headers: HeaderMap) -> Response {
    ([(axum::http::header::SET_COOKIE, cleared_cookie(is_https(&headers)))], Json(serde_json::json!({ "status": true }))).into_response()
}

pub fn verify_user(database_password: String, user_input_password: String) -> Result<(), AppError> {
    let parsed_hash = PasswordHash::new(&database_password).map_err(internal)?;
    Argon2::default()
        .verify_password(user_input_password.as_bytes(), &parsed_hash)
        .map_err(|_| invalid_login())
}

pub fn get_paseto_token(
    user_id: &str,
    user_role: String,
    token_version: i64,
    key: &Arc<PasetoSymmetricKey<V4, Local>>,
    expiration: OffsetDateTime,
) -> Result<String, AppError> {
    let role_claim = CustomClaim::try_from(("role", user_role.as_str())).map_err(internal)?;
    let version_claim = CustomClaim::try_from(("tv", token_version)).map_err(internal)?;
    let expires = expiration.format(&time::format_description::well_known::Rfc3339).map_err(internal)?;
    let expiration_claim = ExpirationClaim::try_from(expires).map_err(internal)?;

    PasetoBuilder::<V4, Local>::default()
        .set_claim(SubjectClaim::from(user_id))
        .set_claim(role_claim)
        .set_claim(version_claim)
        .set_claim(expiration_claim)
        .build(key)
        .map_err(internal)
}

pub fn validate_credentials(user_name: &str, user_password: &str) -> Result<(), AppError> {
    let name_len = user_name.chars().count();
    if !(3..=32).contains(&name_len)
        || !user_name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(bad_request(
            "Username must be 3-32 characters: letters, digits, '_', '-' or '.'",
        ));
    }
    validate_password(user_password)
}

pub fn validate_password(user_password: &str) -> Result<(), AppError> {
    if !(8..=128).contains(&user_password.chars().count()) {
        return Err(bad_request("Password must be 8-128 characters"));
    }
    Ok(())
}

pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(create_user): Json<CreateUserPayload>,
) -> Result<Json<CreateUserResponse>, AppError> {
    if !ratelimit::allow(
        &format!("register-ip:{}", ratelimit::client_key(&headers)),
        REGISTRATIONS_PER_MINUTE,
    ) {
        return Err(too_many());
    }
    let user_id = nanoid!();

    // The client-supplied role is ignored: admins are promoted in the database, never self-assigned.
    let CreateUserPayload {
        user_name,
        user_password,
        signup_code,
        ..
    } = create_user;
    // joy is for a couple, not the internet: a new account needs the code from the `SIGNUP_CODE`
    // secret, and with no secret set nobody can sign up.
    let expected = std::env::var("SIGNUP_CODE").unwrap_or_default();
    if expected.trim().is_empty() {
        return Err(AppError(StatusCode::FORBIDDEN, "Sign-ups are closed. Ask the owner for a sign-up code.".into()));
    }
    if !same(signup_code.trim().as_bytes(), expected.trim().as_bytes()) {
        return Err(AppError(StatusCode::FORBIDDEN, "That sign-up code isn't right.".into()));
    }
    let user_role = "user";
    validate_credentials(&user_name, &user_password)?;

    let password_hash = get_password_hash_async(user_password).await?;

    sqlx::query!(
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES (?, ?, ?, ?)",
        user_id,
        user_name,
        password_hash,
        user_role
    )
    .execute(&state.db)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref d) if d.is_unique_violation() => {
            AppError(StatusCode::CONFLICT, "Username is already taken".into())
        }
        e => {
            error!("Failed to insert user {}", e);
            AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
        }
    })?;

    Ok(Json(CreateUserResponse { status: true }))
}

/// Argon2 takes tens of milliseconds of CPU on purpose. Run on the async worker it stalls every other
/// request on a one-CPU machine, so handlers use these, which move the work to the blocking pool.
pub async fn verify_user_async(database_password: String, user_input_password: String) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || verify_user(database_password, user_input_password))
        .await.map_err(internal)?
}

pub async fn get_password_hash_async(user_password: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || get_password_hash(user_password))
        .await.map_err(internal)?
}

pub fn get_password_hash(user_password: String) -> Result<String, AppError> {
    let argon2 = Argon2::default();
    let salt = SaltString::generate(&mut OsRng);
    let password_hash = argon2.hash_password(user_password.as_bytes(), &salt).map_err(|e| {
        error!("Error hashing password {}", e);
        internal(e)
    })?;
    Ok(password_hash.to_string())
}

#[cfg(test)]
mod local_date_tests {
    use time::macros::date;

    #[test]
    fn a_utc_time_after_six_thirty_pm_is_the_next_local_day() {
        // Default offset +05:30.
        assert_eq!(super::local_date_of("2026-07-04 20:00:00"), Some(date!(2026 - 07 - 05)));
        assert_eq!(super::local_date_of("2026-07-04 10:00:00"), Some(date!(2026 - 07 - 04)));
        assert_eq!(super::local_date_of("2026-07-04"), Some(date!(2026 - 07 - 04)));
    }
}

#[cfg(test)]
mod clock_tests {
    #[tokio::test]
    async fn sqlite_reads_a_real_utc_offset() {
        let db = crate::test_support::db().await;
        let m = super::sqlite_offset_minutes(&db).await.unwrap();
        assert!(m % 15 == 0 && (-14 * 60..=14 * 60).contains(&m), "{m}");
    }
}

//! Sign-in, sessions, the X-Joy rule, idempotent POSTs, rate limits and the security headers.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Json, Router,
    http::{Method, StatusCode},
    routing::{get, post},
};
use base64::Engine;
use joy::{
    http::{
        auth::{self, User},
        error::unprocessable,
        headers::CSP,
    },
    state::AppState,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;

use crate::common::{PASSWORD, Res, SIGNUP_CODE, Session, TestApp, app, app_with};

/// The key the fixture token was minted under (bytes 0x00..=0x1f), by the OLD crate's
/// `handlers::common::get_paseto_token("u1", "user", 0, key, 2099-01-01T00:00:00Z)`.
const OLD_KEY_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OLD_TOKEN: &str = include_str!("../fixtures/old_token.txt");

fn hex32(s: &str) -> [u8; 32] {
    core::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
}

fn set_cookies(res: &Res) -> Vec<String> {
    res.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap().to_string()).collect()
}

/// A protected test route that answers who is asking and how many times it has run.
fn counting(state: &AppState, runs: Arc<AtomicUsize>) -> Router {
    let route = Router::new()
        .route(
            "/echo",
            post(move |user: User| {
                let runs = runs.clone();
                async move {
                    let n = runs.fetch_add(1, Ordering::SeqCst) + 1;
                    Json(json!({"user": user.0.0, "run": n}))
                }
            }),
        )
        .route("/refuse", post(|| async { Err::<Json<Value>, _>(unprocessable("No")) }))
        .route("/read", get(|user: User| async move { Json(json!({"user": user.0.0})) }));
    Router::new().nest("/api/test", auth::protected(state, route))
}

async fn counting_app() -> (TestApp, Arc<AtomicUsize>) {
    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    (app_with(|s| s, move |s| counting(s, r)).await, runs)
}

#[tokio::test]
async fn old_token_still_verifies() {
    let key = auth::key_from_bytes(hex32(OLD_KEY_HEX));
    let app = app_with(move |s| AppState { paseto_key: key, ..s }, |_| Router::new()).await;
    app.exec("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u1', 'asha', 'x', 'user')").await;
    let token = OLD_TOKEN.trim();
    let bearer = format!("Bearer {token}");
    let res = app.call(Method::GET, "/api/me", &[("authorization", &bearer)], None).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!((res.json["user_id"].as_str(), res.json["user_role"].as_str()), (Some("u1"), Some("user")));
    assert!(res.headers.get("x-refreshed-token").is_none(), "a token good until 2099 is not renewed");
    let cookie = format!("joy_session={token}");
    assert_eq!(app.call(Method::GET, "/api/me", &[("cookie", &cookie)], None).await.status, StatusCode::OK);
    // The token says version 0: bumping the user's version ends it.
    app.exec("UPDATE users SET token_version = 1").await;
    assert_eq!(app.call(Method::GET, "/api/me", &[("authorization", &bearer)], None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_token_under_another_key_is_refused() {
    let app = app().await;
    app.exec("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u1', 'asha', 'x', 'user')").await;
    let bearer = format!("Bearer {}", OLD_TOKEN.trim());
    let res = app.call(Method::GET, "/api/me", &[("authorization", &bearer)], None).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert_eq!(res.json["message"], "Please sign in again.");
}

#[tokio::test]
async fn cookie_login_sets_joy_session() {
    let app = app().await;
    assert_eq!(app.register("asha", PASSWORD).await.json, json!({"status": true}));
    let res = app.login("asha", PASSWORD).await;
    assert_eq!(res.status, StatusCode::OK);
    let token = res.json["access_token"].as_str().unwrap();
    assert_eq!(res.json["cookie"], true);
    let expires = res.json["expires_at"].as_i64().unwrap();
    let want = (OffsetDateTime::now_utc() + Duration::days(30)).unix_timestamp();
    assert!((want - expires).abs() < 5, "expires in 30 days");
    let cookies = set_cookies(&res);
    assert_eq!(cookies, [format!("joy_session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000")]);

    let cookie = format!("joy_session={token}");
    let me = app.call(Method::GET, "/api/me", &[("cookie", &cookie)], None).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!((me.json["user_name"].as_str(), me.json["user_role"].as_str()), (Some("asha"), Some("user")));

    // Over https (Fly says so) the cookie is Secure too.
    let body = json!({"user_name": "asha", "user_password": PASSWORD});
    let res = app.call(Method::POST, "/api/common/login", &[("x-forwarded-proto", "https")], Some(body)).await;
    assert!(set_cookies(&res)[0].ends_with("; Max-Age=2592000; Secure"));
}

#[tokio::test]
async fn logout_clears_the_cookie_without_a_session() {
    let app = app().await;
    let res = app.post("/api/common/logout", json!({})).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json, json!({"status": true}));
    assert_eq!(set_cookies(&res), ["joy_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"]);
}

#[tokio::test]
async fn wrong_password_and_unknown_user_answer_the_same() {
    let app = app().await;
    app.register("asha", PASSWORD).await;
    for (name, pass) in [("asha", "wrong password"), ("nobody", PASSWORD)] {
        let res = app.login(name, pass).await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
        assert_eq!(res.json["message"], "Invalid username or password");
    }
}

#[tokio::test]
async fn register_keeps_the_old_rules() {
    let app = app().await;
    let reg = |name: &str, pass: &str, code: &str| json!({"user_name": name, "user_password": pass, "signup_code": code, "user_role": "admin"});
    let res = app.post("/api/common/register", reg("asha", PASSWORD, "nope")).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::FORBIDDEN, Some("That sign-up code isn't right.")));
    let res = app.post("/api/common/register", reg("a b", PASSWORD, SIGNUP_CODE)).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    assert_eq!(res.json["message"], "Username must be 3-32 characters: letters, digits, '_', '-' or '.'");
    let res = app.post("/api/common/register", reg("asha", "short", SIGNUP_CODE)).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::BAD_REQUEST, Some("Password must be 8-128 characters")));
    // The code is compared trimmed; the client's role is ignored.
    assert_eq!(app.post("/api/common/register", reg("asha", PASSWORD, &format!(" {SIGNUP_CODE} "))).await.status, StatusCode::OK);
    assert_eq!(app.scalar("SELECT COUNT(*) FROM users WHERE user_role = 'user'").await, 1);
    let res = app.post("/api/common/register", reg("asha", PASSWORD, SIGNUP_CODE)).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::CONFLICT, Some("Username is already taken")));
}

#[tokio::test]
async fn without_a_signup_code_sign_ups_are_closed() {
    let app = app_with(|s| AppState { signup_code: "  ".into(), ..s }, |_| Router::new()).await;
    let res = app.post("/api/common/register", json!({"user_name": "asha", "user_password": PASSWORD})).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_eq!(res.json["message"], "Sign-ups are closed. Ask the owner for a sign-up code.");
}

#[tokio::test]
async fn no_token_and_unknown_api_tokens_are_401() {
    let app = app().await;
    let res = app.get("/api/me").await;
    assert_eq!((res.status, res.json["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("unauthorized")));
    // An unknown scoped token is told to sign in again, as a revoked one is (preflight F-I8).
    let res = app.call(Method::GET, "/api/me", &[("authorization", "Bearer joy_abcdef")], None).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
    let res = app.call(Method::GET, "/api/me", &[("authorization", "Bearer not-a-token")], None).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
}

#[tokio::test]
async fn a_valid_api_token_cannot_read_me() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let token = "joy_MeExampleToken0123456789abcdefghijklmnopqrstuvwx";
    let hash: String = { use sha2::Digest; sha2::Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() };
    app.exec(&format!("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at) VALUES ('t1', '{}', 'x', '{hash}', '[\"money:read\",\"dates:read\"]', '2026-12-01T00:00:00Z')", s.user_id)).await;
    let res = app.call(Method::GET, "/api/me", &[("authorization", &format!("Bearer {token}"))], None).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::FORBIDDEN, Some("This route is not available to API tokens.")));
}

#[tokio::test]
async fn unsafe_cookie_request_without_x_joy_is_403() {
    let (app, runs) = counting_app().await;
    let s = app.sign_up("asha").await;
    let res = app.call(Method::POST, "/api/test/echo", &[("cookie", &s.cookie)], Some(json!({}))).await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);
    assert_eq!(res.json["message"], "Missing request header.");
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    // With the header our own page adds, a bearer token, or a read, it goes through.
    let res = app.call(Method::POST, "/api/test/echo", &[("cookie", &s.cookie), ("x-joy", "1")], Some(json!({}))).await;
    assert_eq!((res.status, res.json["user"].as_str()), (StatusCode::OK, Some(s.user_id.as_str())));
    assert_eq!(app.call(Method::POST, "/api/test/echo", &[("authorization", &s.bearer())], Some(json!({}))).await.status, StatusCode::OK);
    assert_eq!(app.call(Method::GET, "/api/test/read", &[("cookie", &s.cookie)], None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn bumped_token_version_signs_out() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    assert_eq!(app.call(Method::GET, "/api/me", &[("cookie", &s.cookie)], None).await.status, StatusCode::OK);
    app.exec("UPDATE users SET token_version = token_version + 1").await;
    for h in [("cookie", s.cookie.clone()), ("authorization", s.bearer())] {
        let res = app.call(Method::GET, "/api/me", &[(h.0, &h.1)], None).await;
        assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
    }
    // A new sign-in carries the new version.
    let res = app.login("asha", PASSWORD).await;
    let bearer = format!("Bearer {}", res.json["access_token"].as_str().unwrap());
    assert_eq!(app.call(Method::GET, "/api/me", &[("authorization", &bearer)], None).await.status, StatusCode::OK);
    // A deleted user's token ends too.
    app.exec("DELETE FROM users").await;
    assert_eq!(app.call(Method::GET, "/api/me", &[("authorization", &bearer)], None).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_role_comes_from_the_database() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    app.exec("UPDATE users SET user_role = 'admin'").await;
    let res = app.call(Method::GET, "/api/me", &[("authorization", &s.bearer())], None).await;
    assert_eq!(res.json["user_role"], "admin");
}

#[tokio::test]
async fn a_session_past_halfway_is_renewed() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let state_key = auth::key_from_bytes(joy::state::TEST_PASETO_KEY);
    let mint = |days: i64| auth::mint(&s.user_id, "user", 0, OffsetDateTime::now_utc() + Duration::days(days), &state_key).ok().unwrap();

    let young = mint(20);
    let res = app.call(Method::GET, "/api/me", &[("authorization", &format!("Bearer {young}"))], None).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.headers.get("x-refreshed-token").is_none() && set_cookies(&res).is_empty());

    let old = mint(10);
    let res = app.call(Method::GET, "/api/me", &[("authorization", &format!("Bearer {old}"))], None).await;
    let fresh = res.headers.get("x-refreshed-token").expect("a bearer gets a new token").to_str().unwrap().to_string();
    let expires: i64 = res.headers["x-token-expires-at"].to_str().unwrap().parse().unwrap();
    assert!((expires - (OffsetDateTime::now_utc() + Duration::days(30)).unix_timestamp()).abs() < 5);
    assert_eq!(app.call(Method::GET, "/api/me", &[("authorization", &format!("Bearer {fresh}"))], None).await.status, StatusCode::OK);

    let res = app.call(Method::GET, "/api/me", &[("cookie", &format!("joy_session={old}"))], None).await;
    assert!(res.headers.get("x-refreshed-token").is_none(), "a cookie login never shows its token to scripts");
    let cookies = set_cookies(&res);
    assert_eq!(cookies.len(), 1);
    assert!(cookies[0].starts_with("joy_session=v4.local.") && cookies[0].ends_with("; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000"));
}

#[tokio::test]
async fn idempotent_post_replays_success() {
    let (app, runs) = counting_app().await;
    let s = app.sign_up("asha").await;
    let post = |key: &'static str, path: &'static str| {
        let (app, bearer) = (app.clone(), s.bearer());
        async move { app.call(Method::POST, path, &[("authorization", &bearer), ("idempotency-key", key)], Some(json!({}))).await }
    };
    let first = post("k1", "/api/test/echo").await;
    let again = post("k1", "/api/test/echo").await;
    assert_eq!((first.status, again.status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(first.text, again.text);
    assert_eq!(again.headers["idempotent-replay"], "true");
    assert!(first.headers.get("idempotent-replay").is_none());
    assert_eq!(runs.load(Ordering::SeqCst), 1, "the handler ran once");
    assert_eq!(post("k2", "/api/test/echo").await.json["run"], 2, "another key runs again");

    // A refusal is not remembered: the key is free again.
    assert_eq!(post("k3", "/api/test/refuse").await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.scalar("SELECT COUNT(*) FROM idempotency_keys WHERE key = 'k3'").await, 0);
    assert_eq!(post("k3", "/api/test/echo").await.json["run"], 3);

    // Keys are per person.
    let other = app.sign_up("partner").await;
    let res = app.call(Method::POST, "/api/test/echo", &[("authorization", &other.bearer()), ("idempotency-key", "k1")], Some(json!({}))).await;
    assert_eq!(res.json["run"], 4);

    let long = "x".repeat(101);
    let res = app.call(Method::POST, "/api/test/echo", &[("authorization", &s.bearer()), ("idempotency-key", &long)], Some(json!({}))).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::BAD_REQUEST, Some("Idempotency-Key is too long")));
}

#[tokio::test]
async fn request_still_running_answers_409() {
    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (st, rel) = (started.clone(), release.clone());
    let app = app_with(
        |s| s,
        move |state| {
            let route = Router::new().route(
                "/slow",
                post(move || {
                    let (st, rel) = (st.clone(), rel.clone());
                    async move {
                        st.notify_one();
                        rel.notified().await;
                        Json(json!({"done": true}))
                    }
                }),
            );
            Router::new().nest("/api/test", auth::protected(state, route))
        },
    )
    .await;
    let s = app.sign_up("asha").await;
    let headers = [("authorization".to_string(), s.bearer()), ("idempotency-key".to_string(), "slow-1".to_string())];
    let send = |app: TestApp| {
        let headers = headers.clone();
        async move {
            let h: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            app.call(Method::POST, "/api/test/slow", &h, Some(json!({}))).await
        }
    };
    let first = tokio::spawn(send(app.clone()));
    started.notified().await;
    let second = send(app.clone()).await;
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.json["message"], "That request is still being handled. Try again in a moment.");
    release.notify_one();
    let first = first.await.unwrap();
    assert_eq!(first.json, json!({"done": true}));
    let third = send(app.clone()).await;
    assert_eq!((third.text, third.headers["idempotent-replay"].to_str().unwrap()), (first.text, "true"));
}

#[tokio::test]
async fn login_is_rate_limited() {
    let app = app().await;
    app.register("asha", PASSWORD).await;
    // Ten failures per name per minute; then even the right password waits.
    for _ in 0..10 {
        assert_eq!(app.login("asha", "wrong password").await.status, StatusCode::UNAUTHORIZED);
    }
    let res = app.login("asha", PASSWORD).await;
    assert_eq!((res.status, res.json["message"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("Too many attempts, try again in a minute")));
    assert_eq!(app.login("Asha", PASSWORD).await.status, StatusCode::TOO_MANY_REQUESTS, "names count case-blind");

    // Thirty attempts per address per minute, whatever the name (over-long names skip Argon2).
    let app = app_with(|s| s, |_| Router::new()).await;
    let long = "n".repeat(33);
    for _ in 0..30 {
        assert_eq!(app.login(&long, PASSWORD).await.status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(app.login(&long, PASSWORD).await.status, StatusCode::TOO_MANY_REQUESTS);
    let elsewhere = json!({"user_name": long, "user_password": PASSWORD});
    let res = app.call(Method::POST, "/api/common/login", &[("fly-client-ip", "10.99.0.2")], Some(elsewhere)).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED, "another address has its own window");
}

#[tokio::test]
async fn registration_is_rate_limited() {
    let app = app().await;
    let wrong = json!({"user_name": "asha", "user_password": PASSWORD, "signup_code": "nope"});
    for _ in 0..5 {
        assert_eq!(app.post("/api/common/register", wrong.clone()).await.status, StatusCode::FORBIDDEN);
    }
    assert_eq!(app.post("/api/common/register", wrong).await.status, StatusCode::TOO_MANY_REQUESTS);
}

/// Guesses sent all at once, each from its own address, count before the password is checked: no
/// more than ten are ever tried, however slow the check is.
#[tokio::test]
async fn guesses_sent_together_cannot_slip_past_the_limit() {
    let app = app().await;
    app.register("asha", PASSWORD).await;
    let mut tries = tokio::task::JoinSet::new();
    for i in 0..40 {
        let app = app.clone();
        tries.spawn(async move {
            let body = json!({"user_name": "asha", "user_password": format!("wrong password {i}")});
            app.call(Method::POST, "/api/common/login", &[("fly-client-ip", &format!("10.98.0.{i}"))], Some(body)).await.status
        });
    }
    let answers = tries.join_all().await;
    assert_eq!(answers.iter().filter(|s| **s == StatusCode::UNAUTHORIZED).count(), 10);
    assert_eq!(answers.iter().filter(|s| **s == StatusCode::TOO_MANY_REQUESTS).count(), 30);
}

#[tokio::test]
async fn right_passwords_never_use_up_the_limit() {
    let app = app().await;
    app.register("asha", PASSWORD).await;
    for _ in 0..15 {
        assert_eq!(app.login("asha", PASSWORD).await.status, StatusCode::OK);
    }
}

/// Wrong sign-up codes are counted for everyone together, so many addresses don't buy more guesses.
#[tokio::test]
async fn wrong_sign_up_codes_are_limited_across_addresses() {
    let app = app().await;
    let send = async |ip: String, name: &str, code: &str| {
        let body = json!({"user_name": name, "user_password": PASSWORD, "signup_code": code});
        app.call(Method::POST, "/api/common/register", &[("fly-client-ip", &ip)], Some(body)).await.status
    };
    for i in 0..30 {
        assert_eq!(send(format!("10.97.0.{i}"), &format!("right{i}"), SIGNUP_CODE).await, StatusCode::OK, "right codes are not counted");
    }
    for i in 0..20 {
        assert_eq!(send(format!("10.97.1.{i}"), "asha", "nope").await, StatusCode::FORBIDDEN);
    }
    assert_eq!(send("10.97.2.1".into(), "asha", "nope").await, StatusCode::TOO_MANY_REQUESTS);
}

/// Anyone can call these, so a big body is refused before it is held in memory.
#[tokio::test]
async fn the_open_routes_refuse_a_big_body() {
    let app = app().await;
    let big = "x".repeat(20 * 1024);
    for path in ["/api/common/login", "/api/common/register"] {
        let res = app.post(path, json!({"user_name": "asha", "user_password": big})).await;
        assert_eq!(res.status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
    }
}

/// The new web app's page (`web/index.html`); the old tree is never read.
fn index_html() -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/index.html")).unwrap()
}

#[tokio::test]
async fn csp_header_present_with_index_hash() {
    let app = app().await;
    for path in ["/healthz", "/api/nope", "/some/page"] {
        let res = app.get(path).await;
        assert_eq!(res.headers["content-security-policy"], CSP, "{path}");
        assert_eq!(res.headers["x-frame-options"], "DENY");
        assert_eq!(res.headers["referrer-policy"], "no-referrer");
        assert_eq!(res.headers["x-content-type-options"], "nosniff");
        assert_eq!(res.headers["cross-origin-opener-policy"], "same-origin");
        assert!(res.headers.get("strict-transport-security").is_none(), "no HSTS over plain http");
    }
    assert_eq!(app.get("/api/nope").await.headers["cache-control"], "no-store");
    assert_eq!(app.get("/some/page").await.headers["cache-control"], "no-cache");
    let res = app.call(Method::GET, "/healthz", &[("x-forwarded-proto", "https")], None).await;
    assert_eq!(res.headers["strict-transport-security"], "max-age=31536000; includeSubDomains");

    // Every inline script in index.html must be allowed by its hash, or the browser refuses it.
    let html = index_html();
    let mut found = 0;
    for chunk in html.split("<script>").skip(1) {
        let body = chunk.split("</script>").next().unwrap();
        let hash = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(body.as_bytes()));
        assert!(CSP.contains(&format!("'sha256-{hash}'")), "add 'sha256-{hash}' to script-src in CSP (src/http/headers.rs)");
        found += 1;
    }
    assert!(found >= 1, "index.html has no inline script any more: drop its hash from CSP");
}

// ---------- password change and sign out everywhere ----------

async fn token_version(app: &TestApp) -> i64 {
    app.scalar("SELECT token_version FROM users WHERE user_name = 'asha'").await
}

async fn with_bearer(app: &TestApp, method: Method, path: &str, bearer: &str, body: Option<Value>) -> Res {
    app.call(method, path, &[("authorization", bearer)], body).await
}

#[tokio::test]
async fn a_wrong_current_password_changes_nothing() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let res = with_bearer(&app, Method::POST, "/api/common/password", &s.bearer(), Some(json!({"current_password": "not my password", "new_password": "a brand new one"}))).await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED, "{}", res.text);
    assert_eq!(res.json["message"], "Invalid username or password");
    assert_eq!(token_version(&app).await, 0);
    assert_eq!(app.login("asha", PASSWORD).await.status, StatusCode::OK, "the old password still works");
    assert_eq!(with_bearer(&app, Method::GET, "/api/me", &s.bearer(), None).await.status, StatusCode::OK, "so does the session");
}

#[tokio::test]
async fn a_short_new_password_is_refused() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let res = with_bearer(&app, Method::POST, "/api/common/password", &s.bearer(), Some(json!({"current_password": PASSWORD, "new_password": "short"}))).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST, "{}", res.text);
    assert_eq!(token_version(&app).await, 0);
}

#[tokio::test]
async fn changing_the_password_ends_other_sessions_and_keeps_this_one() {
    let app = app().await;
    let old = app.sign_up("asha").await;
    let res = app
        .call(Method::POST, "/api/common/password", &[("cookie", &old.cookie), ("x-joy", "1")], Some(json!({"current_password": PASSWORD, "new_password": "a brand new one"})))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(token_version(&app).await, 1);
    let new_token = res.json["access_token"].as_str().unwrap().to_string();
    assert_eq!(set_cookies(&res), [format!("joy_session={new_token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000")]);
    // The token from before is refused; the returned one works.
    assert_eq!(with_bearer(&app, Method::GET, "/api/me", &old.bearer(), None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(with_bearer(&app, Method::GET, "/api/me", &format!("Bearer {new_token}"), None).await.status, StatusCode::OK);
    // The new password signs in; the old one does not.
    assert_eq!(app.login("asha", "a brand new one").await.status, StatusCode::OK);
    assert_eq!(app.login("asha", PASSWORD).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_password_route_is_rate_limited() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    for _ in 0..10 {
        let res = with_bearer(&app, Method::POST, "/api/common/password", &s.bearer(), Some(json!({"current_password": "wrong password", "new_password": "a brand new one"}))).await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    }
    let res = with_bearer(&app, Method::POST, "/api/common/password", &s.bearer(), Some(json!({"current_password": PASSWORD, "new_password": "a brand new one"}))).await;
    assert_eq!(res.status, StatusCode::TOO_MANY_REQUESTS, "{}", res.text);
    assert_eq!(token_version(&app).await, 0);
}

#[tokio::test]
async fn sign_out_everywhere_ends_every_token_and_clears_the_cookie() {
    let app = app().await;
    let a = app.sign_up("asha").await;
    let b = app.login("asha", PASSWORD).await.json["access_token"].as_str().unwrap().to_string();
    let res = app.call(Method::POST, "/api/common/sign-out-everywhere", &[("cookie", &a.cookie), ("x-joy", "1")], Some(json!({}))).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(set_cookies(&res), ["joy_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"]);
    assert_eq!(token_version(&app).await, 1);
    assert_eq!(with_bearer(&app, Method::GET, "/api/me", &a.bearer(), None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(with_bearer(&app, Method::GET, "/api/me", &format!("Bearer {b}"), None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.login("asha", PASSWORD).await.status, StatusCode::OK, "signing in again works");
}

#[tokio::test]
async fn the_cookie_needs_x_joy_to_change_the_password_or_sign_out_everywhere() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    for (path, body) in [("/api/common/password", json!({"current_password": PASSWORD, "new_password": "a brand new one"})), ("/api/common/sign-out-everywhere", json!({}))] {
        let res = app.call(Method::POST, path, &[("cookie", &s.cookie)], Some(body)).await;
        assert_eq!(res.status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(token_version(&app).await, 0);
}

#[tokio::test]
async fn a_scoped_token_cannot_change_the_password_or_sign_out_everywhere() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let made = with_bearer(&app, Method::POST, "/api/tokens", &s.bearer(), Some(json!({"name": "connector", "scopes": ["money:read", "money:write"]}))).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    let api = format!("Bearer {}", made.json["token"].as_str().unwrap());
    for (path, body) in [("/api/common/password", json!({"current_password": PASSWORD, "new_password": "a brand new one"})), ("/api/common/sign-out-everywhere", json!({}))] {
        assert_eq!(with_bearer(&app, Method::POST, path, &api, Some(body)).await.status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(token_version(&app).await, 0);
}

/// A connector token minted for `asha` with her session `s`, as the full `joy_...` bearer.
async fn connector_token(app: &TestApp, s: &Session) -> String {
    let made = with_bearer(app, Method::POST, "/api/tokens", &s.bearer(), Some(json!({"name": "connector", "scopes": ["money:read"]}))).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    format!("Bearer {}", made.json["token"].as_str().unwrap())
}

#[tokio::test]
async fn changing_the_password_turns_off_connector_tokens() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let api = connector_token(&app, &s).await;
    assert_eq!(with_bearer(&app, Method::GET, "/api/accounts", &api, None).await.status, StatusCode::OK);
    let res = with_bearer(&app, Method::POST, "/api/common/password", &s.bearer(), Some(json!({"current_password": PASSWORD, "new_password": "a brand new one"}))).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(with_bearer(&app, Method::GET, "/api/accounts", &api, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.scalar("SELECT COUNT(*) FROM api_tokens WHERE revoked_at IS NULL").await, 0);
}

#[tokio::test]
async fn signing_out_everywhere_turns_off_connector_tokens() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let api = connector_token(&app, &s).await;
    let res = with_bearer(&app, Method::POST, "/api/common/sign-out-everywhere", &s.bearer(), Some(json!({}))).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(with_bearer(&app, Method::GET, "/api/accounts", &api, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.scalar("SELECT COUNT(*) FROM api_tokens WHERE revoked_at IS NULL").await, 0);
}

#[tokio::test]
async fn a_password_change_with_an_idempotency_key_stores_no_token() {
    let app = app().await;
    let s = app.sign_up("asha").await;
    let res = app
        .call(
            Method::POST,
            "/api/common/password",
            &[("authorization", &s.bearer()), ("idempotency-key", "pw1")],
            Some(json!({"current_password": PASSWORD, "new_password": "a brand new one"})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    let token = res.json["access_token"].as_str().unwrap().to_string();
    let stored: String = sqlx::query_scalar("SELECT COALESCE(body, '') FROM idempotency_keys WHERE key = 'pw1'").fetch_one(&app.db).await.unwrap();
    assert!(!stored.contains(&token), "the new session token is kept in the idempotency table");
}

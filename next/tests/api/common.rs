//! Shared harness for the API tests: an in-memory migrated database with the router on top, and
//! JSON request helpers. Every module of the API test binary shares the migrated template.
#![allow(dead_code)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::Value;
use sqlx::SqlitePool;
use tower::ServiceExt;

/// Numbers every sign-up in the binary, so names and client addresses never repeat across modules
/// (the ported Jar tests sign up from `10.88.x.y` addresses built from it).
pub static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// A fresh, fully migrated in-memory database of its own: the lib's one template, copied.
pub async fn db() -> SqlitePool {
    joy_next::test_support::db().await
}

/// A new app over a database of its own.
pub async fn app() -> TestApp {
    app_with(|s| s, |_| Router::new()).await
}

/// A new app whose state `tweak` adjusts, with `extra` routes (built over the final state) mounted
/// in the API beside the real ones, under the same headers and layers.
pub async fn app_with(tweak: impl FnOnce(AppState) -> AppState, extra: impl FnOnce(&AppState) -> Router) -> TestApp {
    let db = db().await;
    let state = tweak(AppState::for_tests(db.clone()));
    let extra = extra(&state);
    TestApp { app: build_router_with(state, extra), db }
}

/// A new app with its clock stopped at `at`: over `db` when given (a second app on a test's
/// database, at another instant), else over a database of its own.
pub async fn app_at(db: Option<SqlitePool>, at: time::OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), Router::new()), db },
    }
}

/// A new person (`prefix` and a number) signed up on `t`'s database under the real clock, by an
/// app of its own: `t`'s clock may be pinned, and a login's token is checked against the real time.
pub async fn real_person(t: &TestApp, prefix: &str) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), Router::new()), db: t.db.clone() };
    real.sign_up(&format!("{prefix}{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

/// The hands of a test clock: [`Hands::set`] moves it, and `None` reads the real time.
#[derive(Clone, Default)]
pub struct Hands(std::sync::Arc<std::sync::Mutex<Option<time::OffsetDateTime>>>);

impl Hands {
    pub fn set(&self, at: Option<time::OffsetDateTime>) {
        *self.0.lock().unwrap() = at;
    }

    pub fn get(&self) -> Option<time::OffsetDateTime> {
        *self.0.lock().unwrap()
    }

    /// Signs `name` up on `t` under the real clock (a login's token is checked against the real
    /// time), then puts the hands back where they were.
    pub async fn sign_up_real(&self, t: &TestApp, name: &str) -> Session {
        let was = self.get();
        self.set(None);
        let s = t.sign_up(name).await;
        self.set(was);
        s
    }
}

/// A new app over a database of its own whose clock stands at `at` until the test moves it with
/// the returned hands. One router for a test that walks through several instants: a debug build
/// takes ~6 ms to build each router, more than the requests of a step.
pub async fn app_moving(at: time::OffsetDateTime) -> (TestApp, Hands) {
    let hands = Hands::default();
    hands.set(Some(at));
    let h = hands.clone();
    let t = app_with(move |mut s| {
        s.clock = std::sync::Arc::new(move || h.get().unwrap_or_else(joy_next::time::now_utc));
        s
    }, |_| Router::new())
    .await;
    (t, hands)
}

/// The sign-up code `AppState::for_tests` expects.
pub const SIGNUP_CODE: &str = "test-signup-code";
pub const PASSWORD: &str = "correct horse battery";

/// A signed-in person: the cookie header value and the same token for `Authorization: Bearer`.
pub struct Session {
    pub user_id: String,
    pub token: String,
    pub cookie: String,
}

impl Session {
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.token)
    }
}

#[derive(Clone)]
pub struct TestApp {
    pub app: Router,
    pub db: SqlitePool,
}

/// What came back from a request.
pub struct Res {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The body as JSON, or `Null` when it isn't JSON.
    pub json: Value,
    pub text: String,
}

impl TestApp {
    /// Send a request with these extra headers. Every call gets a fixed client address unless
    /// `headers` names one (`fly-client-ip`).
    pub async fn call(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> Res {
        let mut req = Request::builder().method(method).uri(path);
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("fly-client-ip")) {
            req = req.header("fly-client-ip", "10.99.0.1");
        }
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let req = match body {
            Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Res { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
    }

    pub async fn get(&self, path: &str) -> Res {
        self.call(Method::GET, path, &[], None).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Res {
        self.call(Method::POST, path, &[], Some(body)).await
    }

    pub async fn register(&self, name: &str, password: &str) -> Res {
        self.post("/api/common/register", serde_json::json!({"user_name": name, "user_password": password, "signup_code": SIGNUP_CODE})).await
    }

    pub async fn login(&self, name: &str, password: &str) -> Res {
        self.post("/api/common/login", serde_json::json!({"user_name": name, "user_password": password})).await
    }

    /// Registers `name` and signs in.
    pub async fn sign_up(&self, name: &str) -> Session {
        assert_eq!(self.register(name, PASSWORD).await.status, StatusCode::OK, "register {name}");
        let res = self.login(name, PASSWORD).await;
        assert_eq!(res.status, StatusCode::OK, "login {name}: {}", res.text);
        let token = res.json["access_token"].as_str().unwrap().to_string();
        let user_id = sqlx::query_scalar("SELECT user_id FROM users WHERE user_name = ?").bind(name).fetch_one(&self.db).await.unwrap();
        Session { user_id, cookie: format!("joy_session={token}"), token }
    }

    pub async fn exec(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&self.db).await.unwrap();
    }

    pub async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }
}

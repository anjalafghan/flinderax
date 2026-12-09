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
use sqlx::{
    SqlitePool,
    sqlite::{SqliteOwnedBuf, SqlitePoolOptions},
};
use tokio::sync::OnceCell;
use tower::ServiceExt;

static TEMPLATE: OnceCell<Vec<u8>> = OnceCell::const_new();

/// Numbers every sign-up in the binary, so names and client addresses never repeat across modules
/// (the ported Jar tests sign up from `10.88.x.y` addresses built from it).
pub static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

static ENV: std::sync::Once = std::sync::Once::new();

/// Process-wide settings the Jar reads per request, set once before any request reads them: the
/// photo folder (`JOY_PHOTOS_DIR`) is a temp dir of this test process.
pub fn init_env() {
    ENV.call_once(|| {
        let photos = std::env::temp_dir().join(format!("joy-next-api-tests-{}", std::process::id()));
        // Safety: set once, before any request reads it; no test writes it again.
        unsafe {
            std::env::set_var("JOY_PHOTOS_DIR", photos);
        }
    });
}

/// A fresh, fully migrated in-memory database of its own. The migrations run once per binary into
/// a template; every connection starts as a copy of it (SQLite serialize/deserialize), far cheaper
/// than migrating per test, and a pool that reconnects never comes back empty.
pub async fn db() -> SqlitePool {
    let bytes: &'static [u8] = TEMPLATE
        .get_or_init(|| async {
            let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
            sqlx::migrate!().run(&pool).await.unwrap();
            let mut conn = pool.acquire().await.unwrap();
            let bytes = conn.serialize(None).await.unwrap().to_vec();
            drop(conn);
            pool.close().await;
            bytes
        })
        .await;
    SqlitePoolOptions::new()
        .max_connections(1)
        .after_connect(move |conn, _| {
            Box::pin(async move { conn.deserialize(None, SqliteOwnedBuf::try_from(bytes).expect("template is not empty"), false).await })
        })
        .connect("sqlite::memory:")
        .await
        .unwrap()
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

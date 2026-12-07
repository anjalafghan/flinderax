//! Shared harness for integration tests: an in-memory migrated app, sign-up/sign-in (bearer token
//! or the web `joy_session` cookie) and JSON request helpers.
//!
//! Every module of the API test binary shares this: the environment, the sign-up counter (client
//! addresses must not repeat, because the rate limiter is process-wide) and the migrated template
//! database. Older modules keep their own request helpers on top of it; new ones should use `TestApp`.
#![allow(dead_code)]

use std::sync::{
    Arc, Once,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use joy::{app::build_router, models::AppState};
use rusty_paseto::prelude::{Key, PasetoSymmetricKey};
use serde_json::{Value, json};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteOwnedBuf, SqlitePoolOptions},
};
use tokio::sync::OnceCell;
use tower::ServiceExt;

pub const SIGNUP_CODE: &str = "test-signup-code";
pub const PASSWORD: &str = "correct horse";

/// Numbers every sign-up in the binary, so names and client addresses never repeat across modules.
pub static COUNTER: AtomicUsize = AtomicUsize::new(1);

static ENV: Once = Once::new();
static TEMPLATE: OnceCell<Vec<u8>> = OnceCell::const_new();

/// Process-wide settings every test relies on, set once before any request reads them.
pub fn init_env() {
    ENV.call_once(|| {
        let photos = std::env::temp_dir().join(format!("joy-api-tests-{}", std::process::id()));
        // Safety: set once, before any request reads them; no test writes these again.
        unsafe {
            std::env::set_var("SIGNUP_CODE", SIGNUP_CODE);
            std::env::set_var("JOY_PHOTOS_DIR", photos);
        }
    });
}

/// A fresh, fully migrated in-memory database. The migrations run once per binary into a template;
/// every connection starts as a copy of it (SQLite serialize/deserialize), which is far cheaper
/// than migrating per test.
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
            Box::pin(async move { conn.deserialize(None, SqliteOwnedBuf::try_from(bytes).expect("template"), false).await })
        })
        .connect("sqlite::memory:")
        .await
        .unwrap()
}

/// A migrated in-memory database with the router on top of it.
pub struct TestApp {
    pub app: Router,
    pub db: SqlitePool,
}

/// What came back from a request.
pub struct Res {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
    pub text: String,
}

/// A signed-in user: both credentials the API accepts.
pub struct Session {
    pub user_name: String,
    /// Bearer token (for scripts).
    pub token: String,
    /// `joy_session=<token>` as a `Cookie` header value (for the web app).
    pub cookie: String,
}

impl TestApp {
    pub async fn new() -> Self {
        init_env();
        let db = db().await;
        let key = PasetoSymmetricKey::from(Key::from(&[7u8; 32]));
        let app = build_router(AppState { db: db.clone(), paseto_key: Arc::new(key) });
        TestApp { app, db }
    }

    /// Send a request; `auth` is a bearer token. Every call gets a fixed client address.
    pub async fn call(&self, method: Method, path: &str, auth: Option<&str>, body: Option<Value>) -> Res {
        let mut req = Request::builder().method(method).uri(path).header("fly-client-ip", "10.99.0.1");
        if let Some(t) = auth {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        self.send(req, body).await
    }

    /// A call with headers of its own and no login (the phone's webhook, say).
    pub async fn call_with_headers(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> Res {
        let mut req = Request::builder().method(method).uri(path).header("fly-client-ip", "10.99.0.1");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        self.send(req, body).await
    }

    /// Like `call`, but authenticated the way the web app is: by cookie, with `X-Joy: 1` so unsafe
    /// methods are accepted.
    pub async fn call_cookie(&self, method: Method, path: &str, cookie: &str, body: Option<Value>) -> Res {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header("fly-client-ip", "10.99.0.1")
            .header("cookie", cookie)
            .header("x-joy", "1");
        self.send(req, body).await
    }

    async fn send(&self, req: axum::http::request::Builder, body: Option<Value>) -> Res {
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

    pub async fn get(&self, path: &str, token: &str) -> Res {
        self.call(Method::GET, path, Some(token), None).await
    }

    pub async fn post(&self, path: &str, token: &str, body: Value) -> Res {
        self.call(Method::POST, path, Some(token), Some(body)).await
    }

    /// Register and sign in a fresh user (each from its own client address: sign-ups are
    /// rate-limited per address).
    pub async fn session(&self, label: &str) -> Session {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let (name, ip) = (format!("{label}{n}"), format!("10.88.{}.{}", n / 250, n % 250));
        let creds = json!({"user_name": name, "user_password": PASSWORD, "signup_code": SIGNUP_CODE});
        let mut token = String::new();
        for path in ["/api/common/register", "/api/common/login"] {
            let req = Request::post(path)
                .header("content-type", "application/json")
                .header("fly-client-ip", &ip)
                .body(Body::from(creds.to_string()))
                .unwrap();
            let res = self.app.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            if path.ends_with("login") {
                let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
                token = serde_json::from_slice::<Value>(&bytes).unwrap()["access_token"].as_str().unwrap().to_string();
            }
        }
        Session { user_name: name, cookie: format!("joy_session={token}"), token }
    }

    /// Just the bearer token of a fresh user.
    pub async fn user(&self, label: &str) -> String {
        self.session(label).await.token
    }

    pub async fn exec(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&self.db).await.unwrap();
    }

    pub async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }

    pub async fn text(&self, sql: &str) -> String {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }
}

//! Shared harness for the API tests: an in-memory migrated database with the router on top, and
//! JSON request helpers. Every module of the API test binary shares the migrated template.
#![allow(dead_code)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use joy_next::{http::build_router, state::AppState};
use serde_json::Value;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteOwnedBuf, SqlitePoolOptions},
};
use tokio::sync::OnceCell;
use tower::ServiceExt;

static TEMPLATE: OnceCell<Vec<u8>> = OnceCell::const_new();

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
    let db = db().await;
    TestApp { app: build_router(AppState::for_tests(db.clone())), db }
}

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
    /// Send a request with these extra headers. Every call gets a fixed client address.
    pub async fn call(&self, method: Method, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> Res {
        let mut req = Request::builder().method(method).uri(path).header("fly-client-ip", "10.99.0.1");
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

    pub async fn exec(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&self.db).await.unwrap();
    }

    pub async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }
}

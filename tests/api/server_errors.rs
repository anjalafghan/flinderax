//! A 5xx is counted per day, route template and status (Stage 5, Task 7). Never the real path.

use axum::{
    Router,
    http::{Method, StatusCode},
    routing::get,
};
use joy::{http::build_router_with, state::AppState};
use time::macros::datetime;

use crate::common::TestApp;

async fn app() -> TestApp {
    let db = joy::test_support::db().await;
    let state = AppState::for_tests(db.clone()).at(datetime!(2026-12-14 20:00:00 UTC)); // 15 Dec in IST
    let probes = Router::new()
        .route("/api/test/boom/{id}", get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
        .route("/api/test/panic/{id}", get(|| async { if true { panic!("probe panic") } StatusCode::OK }))
        .route("/api/test/missing/{id}", get(|| async { StatusCode::NOT_FOUND }));
    TestApp { app: build_router_with(state, probes), db }
}

async fn rows(t: &TestApp) -> Vec<(String, String, i64, i64)> {
    sqlx::query_as("SELECT day, route, status, count FROM server_errors ORDER BY route, status").fetch_all(&t.db).await.unwrap()
}

#[tokio::test]
async fn a_500_is_counted_by_template() {
    let t = app().await;
    assert_eq!(t.call(Method::GET, "/api/test/boom/one", &[], None).await.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(t.call(Method::GET, "/api/test/boom/two", &[], None).await.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(rows(&t).await, vec![("2026-12-15".to_string(), "/api/test/boom/{id}".to_string(), 500, 2)]);
}

#[tokio::test]
async fn a_404_is_not_counted() {
    let t = app().await;
    assert_eq!(t.call(Method::GET, "/api/test/missing/one", &[], None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.call(Method::GET, "/api/nowhere", &[], None).await.status, StatusCode::NOT_FOUND);
    assert!(rows(&t).await.is_empty());
}

#[tokio::test]
async fn the_internal_errors_route_is_gone() {
    let t = app().await;
    assert_eq!(t.call(Method::POST, "/api/internal/errors", &[], None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.call(Method::POST, "/api/internal/backup/run", &[], None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_panic_is_counted_by_template() {
    let t = app().await;
    assert_eq!(t.call(Method::GET, "/api/test/panic/one", &[], None).await.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(rows(&t).await, vec![("2026-12-15".to_string(), "/api/test/panic/{id}".to_string(), 500, 1)]);
}

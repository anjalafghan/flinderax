use axum::http::StatusCode;
use serde_json::json;

use crate::common::app;

#[tokio::test]
async fn healthz_answers_200_after_select_1() {
    let app = app().await;
    let res = app.get("/healthz").await;
    assert_eq!(res.status, StatusCode::OK);
}

#[tokio::test]
async fn healthz_answers_503_when_the_database_is_gone() {
    let app = app().await;
    app.db.close().await;
    assert_eq!(app.get("/healthz").await.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn unknown_api_path_is_json_404() {
    let app = app().await;
    for res in [app.get("/api/nope").await, app.post("/api/nope/deeper", json!({})).await] {
        assert_eq!(res.status, StatusCode::NOT_FOUND);
        assert_eq!(res.json, json!({"code": "not_found", "message": "Not found", "field": null}));
    }
}

#[tokio::test]
async fn each_test_database_is_migrated_and_independent() {
    let (a, b) = (app().await, app().await);
    a.exec("CREATE TABLE only_in_a (x INTEGER)").await;
    let tables = |name: &'static str| format!("SELECT COUNT(*) FROM sqlite_master WHERE name = '{name}'");
    assert_eq!(a.scalar(&tables("only_in_a")).await, 1);
    assert_eq!(b.scalar(&tables("only_in_a")).await, 0);
    let migrations = a.scalar("SELECT COUNT(*) FROM _sqlx_migrations").await;
    assert_eq!(migrations as usize, sqlx::migrate!().iter().count());
    assert_eq!(a.scalar("PRAGMA foreign_keys").await, 1, "foreign keys stay on in a copy");
}

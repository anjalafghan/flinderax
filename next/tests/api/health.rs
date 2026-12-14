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

#[tokio::test]
async fn old_envelope_links_move_to_joy_for_good() {
    let app = app().await;
    let res = app.get("/e/abc_DEF-123").await;
    assert_eq!(res.status, StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers["location"], "/joy/e/abc_DEF-123");
    for bad in ["/e/a.b", "/e/%2F%2Fevil.example", "/e/a%20b"] {
        assert_eq!(app.get(bad).await.status, StatusCode::NOT_FOUND, "{bad}");
    }
}

#[tokio::test]
async fn the_spa_answers_pages_from_index_html_and_404s_missing_files() {
    let dir = std::env::temp_dir().join(format!("joy-next-spa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>joy</title>").unwrap();
    let app = crate::common::app_with(|mut s| { s.static_dir = dir.clone(); s }, |_| axum::Router::new()).await;
    let page = app.get("/joy/slips").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("<title>joy</title>"));
    assert_eq!(app.get("/missing-12345678.js").await.status, StatusCode::NOT_FOUND);
}

/// `/mcp` is the connector's door, and closed unless `JOY_MCP_ENTRY` names the connector
/// (`http/mcp_proxy.rs`): never the web app's page, never a 5xx.
#[tokio::test]
async fn mcp_is_404_without_an_entry() {
    let app = app().await;
    for res in [app.get("/mcp").await, app.post("/mcp", json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await] {
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{}", res.text);
    }
}

//! Scoped API tokens: creating, listing and revoking them, and what a token may not do.
//! Scope checks on other routes, revocation and expiry at use time live in `dates_sealed.rs`.

use crate::common;

use axum::http::{Method, StatusCode};
use common::TestApp;
use serde_json::json;

async fn create(app: &TestApp, owner: &str, body: serde_json::Value) -> common::Res {
    app.post("/api/tokens", owner, body).await
}

#[tokio::test]
async fn create_validates_name_scopes_and_expiry() {
    let app = TestApp::new().await;
    let me = app.user("tok").await;
    let cases = [
        json!({"name": "  ", "scopes": ["money:read"]}),
        json!({"name": "x".repeat(81), "scopes": ["money:read"]}),
        json!({"name": "ok", "scopes": []}),
        json!({"name": "ok", "scopes": ["money:admin"]}),
        json!({"name": "ok", "scopes": ["money:read", "money:read"]}),
        json!({"name": "ok", "scopes": ["money:read"], "expires_in_days": 0}),
        json!({"name": "ok", "scopes": ["money:read"], "expires_in_days": 366}),
    ];
    for body in cases {
        let res = create(&app, &me, body.clone()).await;
        assert_eq!(res.status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(app.scalar("SELECT COUNT(*) FROM api_tokens").await, 0);

    // 80 characters (counted as characters, not bytes) is fine.
    let res = create(&app, &me, json!({"name": "é".repeat(80), "scopes": ["money:read"], "expires_in_days": 365})).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.text);
}

#[tokio::test]
async fn the_secret_is_shown_once_and_only_its_hash_is_stored() {
    let app = TestApp::new().await;
    let me = app.user("tok").await;
    let res = create(&app, &me, json!({"name": "Claude", "scopes": ["money:read"]})).await;
    assert_eq!(res.status, StatusCode::CREATED);
    let secret = res.json["token"].as_str().unwrap().to_string();
    assert!(secret.starts_with("joy_"));
    assert_eq!(res.json["expires_at"], serde_json::Value::Null);

    let stored = app.text("SELECT token_hash FROM api_tokens").await;
    assert_ne!(stored, secret);
    assert_eq!(stored, joy::handlers::api_tokens::hash_token(&secret));

    let list = app.get("/api/tokens", &me).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    assert!(!list.text.contains(&secret), "the list never repeats the secret");
    assert_eq!(list.json[0]["scopes"], json!(["money:read"]));
}

#[tokio::test]
async fn nobody_sees_or_revokes_another_users_tokens() {
    let app = TestApp::new().await;
    let (me, them) = (app.user("tok").await, app.user("tok").await);
    let id = create(&app, &me, json!({"name": "mine", "scopes": ["dates:read"]})).await.json["id"].as_str().unwrap().to_string();

    assert_eq!(app.get("/api/tokens", &them).await.json, json!([]));
    let res = app.call(Method::POST, &format!("/api/tokens/{id}/revoke"), Some(&them), None).await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    assert_eq!(app.scalar("SELECT COUNT(*) FROM api_tokens WHERE revoked_at IS NULL").await, 1);

    // The owner can revoke it once; a second revoke is a 404, not a second timestamp.
    let res = app.call(Method::POST, &format!("/api/tokens/{id}/revoke"), Some(&me), None).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let res = app.call(Method::POST, &format!("/api/tokens/{id}/revoke"), Some(&me), None).await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_token_cannot_manage_tokens_or_read_the_audit_log() {
    let app = TestApp::new().await;
    let me = app.user("tok").await;
    let all = ["money:read", "money:write", "dates:read", "dates:write", "inbox:write", "analysis:write"];
    let secret = create(&app, &me, json!({"name": "everything", "scopes": all})).await.json["token"].as_str().unwrap().to_string();

    for (method, path) in [(Method::GET, "/api/tokens"), (Method::POST, "/api/tokens"), (Method::GET, "/api/tokens/audit")] {
        let body = (method == Method::POST).then(|| json!({"name": "child", "scopes": ["money:read"]}));
        let res = app.call(method.clone(), path, Some(&secret), body).await;
        assert_eq!(res.status, StatusCode::FORBIDDEN, "{method} {path}");
    }
    assert_eq!(app.scalar("SELECT COUNT(*) FROM api_tokens").await, 1, "no token minted by a token");

    // token-info answers only for a scoped token, and the session sees the audit rows.
    let info = app.get("/api/token-info", &secret).await;
    assert_eq!(info.status, StatusCode::OK);
    assert_eq!(info.json["scopes"].as_array().unwrap().len(), all.len());
    assert_eq!(app.get("/api/token-info", &me).await.status, StatusCode::FORBIDDEN);
    let audit = app.get("/api/tokens/audit", &me).await;
    assert_eq!(audit.status, StatusCode::OK);
    assert!(audit.json.as_array().unwrap().iter().any(|r| r["status"] == 403));
}

#[tokio::test]
async fn the_brief_answers_for_a_new_user_with_nothing_set_up() {
    let app = TestApp::new().await;
    let me = app.user("brief").await;
    let res = app.get("/api/brief", &me).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert!(res.json.is_object());
}

#[test]
fn stored_hashes_stay_lowercase_hex_sha256() {
    // Tokens already issued are looked up by this exact string; it must survive crate upgrades.
    assert_eq!(joy::handlers::api_tokens::hash_token("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

/// Every GET the MCP connector makes (`mcp/src/tools.ts` and friends) passes the token scope check.
/// A group's own root (`/api/bills`) once fell through to "not available to API tokens".
#[tokio::test]
async fn every_mcp_read_path_passes_the_scope_check() {
    let app = TestApp::new().await;
    let me = app.user("tok").await;
    let secret = create(&app, &me, json!({"name": "mcp", "scopes": ["money:read", "dates:read"]})).await.json["token"].as_str().unwrap().to_string();
    let paths = [
        "/api/brief", "/api/export", "/api/analyses", "/api/coming-up",
        "/api/dashboard/summary", "/api/dashboard/insights", "/api/dashboard/analytics",
        "/api/plan/forecast", "/api/plan/commitment/list", "/api/plan/income/list",
        "/api/bills", "/api/year", "/api/goals", "/api/checkin", "/api/rewards", "/api/rewards/fund",
        "/api/card/get_all_cards", "/api/review/month",
        "/api/ingest/transactions", "/api/ingest/payees?status=uncategorized", "/api/ingest/reconcile", "/api/ingest/unrecognized",
        "/api/dates/preview-draw?when=2026-12-10", "/api/dates/pending-happened", "/api/dates/jar", "/api/dates/slips",
        "/api/dates/packs", "/api/dates/kept", "/api/dates/regulars", "/api/dates/year", "/api/dates/year/2026/1",
        "/api/dates/custom", "/api/joy/summary", "/api/joy/settle",
    ];
    for path in paths {
        let res = app.get(path, &secret).await;
        // Dates answers 403 "start Dates first" for a user with no couple; that is the handler, not the token.
        let scope_refused = res.text.contains("not available to API tokens") || res.text.contains("required scope");
        assert!(!scope_refused && res.status != StatusCode::NOT_FOUND, "{path}: {} {}", res.status, res.text);
    }
}

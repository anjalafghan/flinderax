//! Scoped API tokens (money-first cutover Task 5, the old app's `required_scopes` and audit): a
//! decision for every API path, the audit of writes, and the session-only token management routes.

use axum::http::{Method, StatusCode};
use joy_next::{
    http::tokens::scopes::{ALLOWED_SCOPES, TOKEN_DENIED, denied, required_scopes},
    state::AppState,
    time::to_rfc3339,
};
use serde_json::{Value, json};
use sha2::Digest;
use time::{Duration, OffsetDateTime};

use crate::{
    common::{COUNTER, Res, Session, TestApp, app, app_with},
    read_routes::{all_routes, route_paths},
};

fn name(base: &str) -> String {
    format!("{base}{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

fn hash(token: &str) -> String {
    sha2::Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A token row written as the importer writes one (scopes as JSON, `…Z` times); the token.
async fn insert_token(t: &TestApp, user_id: &str, scopes: &[&str], expires_at: Option<&str>) -> String {
    let token = format!("joy_{}", nanoid::nanoid!(48));
    sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at, expires_at) VALUES (?, ?, 'test', ?, ?, '2025-11-24T16:00:00Z', ?)")
        .bind(format!("tok-{}", nanoid::nanoid!(8)))
        .bind(user_id)
        .bind(hash(&token))
        .bind(serde_json::to_string(scopes).unwrap())
        .bind(expires_at)
        .execute(&t.db)
        .await
        .unwrap();
    token
}

async fn as_token(t: &TestApp, method: Method, path: &str, token: &str, body: Option<Value>) -> Res {
    t.call(method, path, &[("authorization", &format!("Bearer {token}"))], body).await
}

async fn as_session(t: &TestApp, method: Method, path: &str, s: &Session, body: Option<Value>) -> Res {
    t.call(method, path, &[("authorization", &s.bearer())], body).await
}

/// Two people in Dates together: (planner, partner).
async fn couple(t: &TestApp) -> (Session, Session) {
    let (a, b) = (t.sign_up(&name("tka")).await, t.sign_up(&name("tkb")).await);
    assert!(as_session(t, Method::POST, "/api/couple/create", &a, Some(json!({}))).await.status.is_success());
    let code = as_session(t, Method::POST, "/api/couple/invite", &a, Some(json!({}))).await.json["code"].as_str().unwrap().to_string();
    assert!(as_session(t, Method::POST, "/api/couple/join", &b, Some(json!({"code": code}))).await.status.is_success());
    (a, b)
}

/// A date kept by hand; its history id.
async fn kept_date(t: &TestApp, s: &Session) -> i64 {
    let r = as_session(t, Method::POST, "/api/dates/history/custom", s, Some(json!({"title": "Picnic", "on": "2026-03-14", "cost": "1,200"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["to"].as_str().unwrap().rsplit("#k").next().unwrap().parse().unwrap()
}

#[test]
fn route_paths_reads_chained_methods() {
    let text = r#"Router::new()
        .route("/slips", get(wishlist::page).post(wishlist::create))
        .route("/photo", post(upload).layer(DefaultBodyLimit::max(f(1) + 2)))
        .route("/x/{id}", get(page))"#;
    let got = route_paths(text);
    assert_eq!(
        got,
        vec![
            ("/slips".to_string(), Method::GET),
            ("/slips".to_string(), Method::POST),
            ("/photo".to_string(), Method::POST),
            ("/x/{id}".to_string(), Method::GET),
        ]
    );
}

#[test]
fn every_api_route_has_a_token_decision() {
    let mut routes = all_routes();
    routes.push(("/api/token-info".into(), Method::GET));
    let api: Vec<_> = routes.iter().filter(|(p, _)| p.starts_with("/api/")).collect();
    for must in ["/api/dates/groups", "/api/dates/kept", "/api/tokens", "/api/hook/ingest", "/api/public/dates/e/{token}", "/api/couple", "/api/export"] {
        assert!(api.iter().any(|(p, _)| p == must), "{must} is walked");
    }
    // The walk gives the templates axum matches (and `MatchedPath` reports): a nest's root route
    // is the prefix itself, never the prefix with a trailing slash.
    let slashed: Vec<_> = api.iter().filter(|(p, _)| p.ends_with('/')).collect();
    assert!(slashed.is_empty(), "axum never matches these: {slashed:?}");
    let mut undecided = Vec::new();
    for (path, method) in &api {
        if required_scopes(path, method).is_some() == denied(path) {
            undecided.push(format!("{method} {path}"));
        }
    }
    assert!(undecided.is_empty(), "give these a scope in required_scopes or a TOKEN_DENIED entry: {undecided:?}");
    for p in TOKEN_DENIED {
        for m in [Method::GET, Method::POST] {
            assert_eq!(required_scopes(p, &m), None, "{m} {p} is denied");
            assert_eq!(required_scopes(&format!("{p}/x"), &m), None, "{m} {p}/x is denied");
        }
    }
    // A group's root and its sub-paths agree (the old `under` semantics, preflight M14).
    assert_eq!(required_scopes("/api/couple", &Method::GET), Some(&["dates:read"][..]));
    assert_eq!(required_scopes("/api/couple/state", &Method::GET), Some(&["dates:read"][..]));
}

#[tokio::test]
async fn a_nests_root_is_matched_without_a_trailing_slash() {
    let t = app().await;
    let s = t.sign_up(&name("tkroot")).await;
    let reader = insert_token(&t, &s.user_id, &["dates:read"], None).await;
    assert_eq!(as_token(&t, Method::GET, "/api/couple", &reader, None).await.status, StatusCode::OK);
    assert_eq!(as_token(&t, Method::GET, "/api/couple/", &reader, None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn tokens_never_reach_import_push_tokens_or_couple_membership() {
    for (m, p) in [
        (Method::POST, "/api/import"),
        (Method::POST, "/api/import/"),
        (Method::POST, "/api/push/subscribe"),
        (Method::GET, "/api/tokens"),
        (Method::POST, "/api/tokens"),
        (Method::POST, "/api/tokens/x/revoke"),
        (Method::GET, "/api/tokens/audit"),
        (Method::POST, "/api/couple/create"),
        (Method::POST, "/api/couple/invite"),
        (Method::POST, "/api/couple/join"),
        (Method::POST, "/api/couple/leave"),
        (Method::POST, "/api/ingest/key/rotate"),
        (Method::GET, "/api/ingest/key/status"),
        (Method::GET, "/api/me"),
    ] {
        assert_eq!(required_scopes(p, &m), None, "{m} {p}");
    }
    let t = app().await;
    let s = t.sign_up(&name("tkall")).await;
    let all = insert_token(&t, &s.user_id, ALLOWED_SCOPES, None).await;
    for (m, p, body) in [
        (Method::POST, "/api/couple/join", Some(json!({"code": "x"}))),
        (Method::POST, "/api/couple/create", Some(json!({}))),
        (Method::GET, "/api/tokens", None),
        (Method::GET, "/api/tokens/audit", None),
        (Method::POST, "/api/tokens", Some(json!({"name": "more", "scopes": ["money:read"]}))),
        (Method::POST, "/api/ingest/key/rotate", Some(json!({}))),
        (Method::GET, "/api/me", None),
    ] {
        let r = as_token(&t, m.clone(), p, &all, body).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p}: {}", r.text);
        assert_eq!(r.json["message"], "This route is not available to API tokens.", "{m} {p}");
    }
    assert_eq!(t.scalar("SELECT COUNT(*) FROM api_tokens").await, 1, "a token can't make another");
    assert_eq!(t.scalar("SELECT COUNT(*) FROM couples").await, 0);
}

#[tokio::test]
async fn a_token_reads_with_read_scope_and_is_refused_without() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let reader = insert_token(&t, &a.user_id, &["dates:read"], None).await;
    let r = as_token(&t, Method::GET, "/api/dates/jar", &reader, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = as_token(&t, Method::GET, "/api/dashboard/summary", &reader, None).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::FORBIDDEN, Some("This token does not have the required scope.")));
    // A token is never renewed and leaves the session headers alone.
    assert!(!r.headers.contains_key("x-refreshed-token"));
    let used: Option<String> = sqlx::query_scalar("SELECT last_used_at FROM api_tokens").fetch_one(&t.db).await.unwrap();
    assert!(used.is_some_and(|u| u.ends_with('Z')), "reads touch last_used_at");
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log").await, 0, "reads are not audited");
}

/// A card's page reads through POSTs that change nothing; a read-scoped connector must be able to
/// read cards without `money:write` (preflight T5-m3), and still never change one.
#[tokio::test]
async fn a_money_read_token_reads_cards_but_cannot_change_them() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let card = json!({"card_name": "Example Card", "card_bank": "Example Bank", "card_primary_color": [0, 0, 0], "card_secondary_color": [255, 255, 255], "statement_day": 20, "due_day": 8});
    let created = as_session(&t, Method::POST, "/api/card/create", &a, Some(card)).await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let card_id = created.json["card_id"].as_str().unwrap().to_string();
    let reader = insert_token(&t, &a.user_id, &["money:read"], None).await;
    let r = as_token(&t, Method::GET, "/api/card/get_all_cards", &reader, None).await;
    assert_eq!((r.status, r.json["cards"][0]["card_id"].as_str()), (StatusCode::OK, Some(card_id.as_str())), "{}", r.text);
    for path in ["/api/card/get_card", "/api/card/history", "/api/card/breakdown"] {
        let r = as_token(&t, Method::POST, path, &reader, Some(json!({"card_id": card_id}))).await;
        assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    }
    let r = as_token(&t, Method::POST, "/api/card/snapshot", &reader, Some(json!({"card_id": card_id, "total_due_paise": 100000, "outstanding_paise": 100000}))).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::FORBIDDEN, Some("This token does not have the required scope.")));
    assert_eq!(t.scalar("SELECT COUNT(*) FROM card_snapshots").await, 0);
}

#[tokio::test]
async fn a_token_write_is_audited_with_the_route_template() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let hid = kept_date(&t, &a).await;
    let writer = insert_token(&t, &a.user_id, &["dates:write"], None).await;
    let r = as_token(&t, Method::POST, &format!("/api/dates/history/{hid}/cost"), &writer, Some(json!({"actual": "1500"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let row: (String, String, String, i64, String, String) =
        sqlx::query_as("SELECT l.token_id, l.user_id, l.method, l.status, l.route, l.created_at FROM audit_log l").fetch_one(&t.db).await.unwrap();
    let token_id: String = sqlx::query_scalar("SELECT id FROM api_tokens").fetch_one(&t.db).await.unwrap();
    assert_eq!((row.0, row.1, row.2.as_str(), row.3, row.4.as_str()), (token_id, a.user_id.clone(), "POST", 200, "/api/dates/history/{id}/cost"));
    assert!(row.5.ends_with('Z'));
    // The owner sees it in the audit list.
    let list = as_session(&t, Method::GET, "/api/tokens/audit", &a, None).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json[0]["route"], "/api/dates/history/{id}/cost");
    assert_eq!(list.json[0]["status"], 200);
}

#[tokio::test]
async fn a_refused_write_is_audited_as_403() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let hid = kept_date(&t, &a).await;
    let reader = insert_token(&t, &a.user_id, &["dates:read"], None).await;
    let r = as_token(&t, Method::POST, &format!("/api/dates/history/{hid}/cost"), &reader, Some(json!({"actual": "1"}))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
    let (route, status): (String, i64) = sqlx::query_as("SELECT route, status FROM audit_log").fetch_one(&t.db).await.unwrap();
    assert_eq!((route.as_str(), status), ("/api/dates/history/{id}/cost", 403));
    // A denied route is audited by its template too, never the real path.
    let r = as_token(&t, Method::POST, "/api/couple/leave", &reader, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let route: String = sqlx::query_scalar("SELECT route FROM audit_log ORDER BY id DESC LIMIT 1").fetch_one(&t.db).await.unwrap();
    assert_eq!(route, "/api/couple/leave");
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log WHERE status = 403").await, 2);
}

// "Every use is audited" (ruling T5-m2): a write whose audit row cannot be written is refused before
// it runs, so nothing changes unrecorded. The connector can send it again.
#[tokio::test]
async fn a_token_write_whose_audit_fails_is_refused_and_changes_nothing() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let hid = kept_date(&t, &a).await;
    let writer = insert_token(&t, &a.user_id, &["dates:write"], None).await;
    let cost = format!("SELECT COALESCE(actual_cost, -1) FROM joy_history WHERE id = {hid}");
    let before = t.scalar(&cost).await;
    sqlx::query("CREATE TRIGGER audit_down BEFORE INSERT ON audit_log BEGIN SELECT RAISE(ABORT, 'audit down'); END").execute(&t.db).await.unwrap();
    let r = as_token(&t, Method::POST, &format!("/api/dates/history/{hid}/cost"), &writer, Some(json!({"actual": "1500"}))).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{}", r.text);
    assert_eq!(t.scalar(&cost).await, before, "the write did not run");
    sqlx::query("DROP TRIGGER audit_down").execute(&t.db).await.unwrap();
    let r = as_token(&t, Method::POST, &format!("/api/dates/history/{hid}/cost"), &writer, Some(json!({"actual": "1500"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log WHERE status = 200").await, 1);
}

#[tokio::test]
async fn a_refused_read_leaves_no_audit_row() {
    let t = app().await;
    let s = t.sign_up(&name("tkread")).await;
    let reader = insert_token(&t, &s.user_id, &["dates:read"], None).await;
    assert_eq!(as_token(&t, Method::GET, "/api/goals", &reader, None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(as_token(&t, Method::GET, "/api/tokens", &reader, None).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log").await, 0);
}

#[tokio::test]
async fn revoked_and_expired_tokens_are_401() {
    let at = OffsetDateTime::from_unix_timestamp(OffsetDateTime::now_utc().unix_timestamp()).unwrap();
    let t = app_with(|s: AppState| s.at(at), |_| axum::Router::new()).await;
    let s = t.sign_up(&name("tkexp")).await;
    let gone = insert_token(&t, &s.user_id, &["money:read"], Some(&to_rfc3339(at - Duration::seconds(1)))).await;
    let r = as_token(&t, Method::GET, "/api/token-info", &gone, None).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
    let soon = insert_token(&t, &s.user_id, &["money:read"], Some(&to_rfc3339(at + Duration::seconds(1)))).await;
    assert_eq!(as_token(&t, Method::GET, "/api/token-info", &soon, None).await.status, StatusCode::OK);

    // Made and revoked through the routes.
    let made = as_session(&t, Method::POST, "/api/tokens", &s, Some(json!({"name": "connector", "scopes": ["money:read"], "expires_in_days": 30}))).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    assert_eq!(made.json["expires_at"], to_rfc3339(at + Duration::days(30)));
    let (token, id) = (made.json["token"].as_str().unwrap().to_string(), made.json["id"].as_str().unwrap().to_string());
    assert_eq!(as_token(&t, Method::GET, "/api/token-info", &token, None).await.status, StatusCode::OK);
    let other = t.sign_up(&name("tkother")).await;
    let r = as_session(&t, Method::POST, &format!("/api/tokens/{id}/revoke"), &other, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "not theirs");
    let r = as_session(&t, Method::POST, &format!("/api/tokens/{id}/revoke"), &s, Some(json!({}))).await;
    assert_eq!((r.status, r.json["ok"].as_bool()), (StatusCode::OK, Some(true)));
    let r = as_token(&t, Method::GET, "/api/token-info", &token, None).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
    let list = as_session(&t, Method::GET, "/api/tokens", &s, None).await;
    let row = list.json.as_array().unwrap().iter().find(|v| v["id"] == id.as_str()).unwrap().clone();
    assert_eq!(row["revoked_at"], to_rfc3339(at));
    assert_eq!(as_session(&t, Method::POST, &format!("/api/tokens/{id}/revoke"), &s, Some(json!({}))).await.status, StatusCode::NOT_FOUND, "already revoked");
}

#[tokio::test]
async fn an_imported_token_keeps_working() {
    let t = app().await;
    let s = t.sign_up(&name("tkimp")).await;
    let token = "joy_ImportedExampleToken0123456789abcdefghijklmnopqr";
    t.exec(&format!(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at, last_used_at, expires_at) \
         VALUES ('tok1', '{}', 'claude', '{}', '[\"dates:read\"]', '2025-11-24T16:00:00Z', '2025-12-01T14:40:00Z', '2099-01-01T00:00:00Z')",
        s.user_id,
        hash(token)
    ))
    .await;
    let r = as_token(&t, Method::GET, "/api/token-info", token, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json, json!({"id": "tok1", "scopes": ["dates:read"]}));
    // An unknown token is the same 401 as a revoked one; the old refusal is gone.
    let r = as_token(&t, Method::GET, "/api/token-info", "joy_unknown", None).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNAUTHORIZED, Some("Please sign in again.")));
}

#[tokio::test]
async fn token_info_answers_scopes_for_a_token_and_403_for_a_session() {
    let t = app().await;
    let s = t.sign_up(&name("tkinfo")).await;
    let token = insert_token(&t, &s.user_id, &["money:read", "inbox:write"], None).await;
    let r = as_token(&t, Method::GET, "/api/token-info", &token, None).await;
    assert_eq!(r.json["scopes"], json!(["money:read", "inbox:write"]));
    let r = as_session(&t, Method::GET, "/api/token-info", &s, None).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::FORBIDDEN, Some("A scoped API token is required.")));
}

#[tokio::test]
async fn create_shows_the_token_once_and_list_never_does() {
    let t = app().await;
    let s = t.sign_up(&name("tkmake")).await;
    let body = json!({"name": "  Claude  ", "scopes": ["money:read", "dates:read"]});
    let headers = [("authorization", s.bearer()), ("idempotency-key", "make-1".to_string())];
    let headers: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let made = t.call(Method::POST, "/api/tokens", &headers, Some(body.clone())).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    let token = made.json["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("joy_") && token.len() >= 52, "{token}");
    assert_eq!(made.json["name"], "Claude");
    assert_eq!(made.json["scopes"], json!(["money:read", "dates:read"]));
    assert_eq!(made.json["expires_at"], Value::Null);
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM api_tokens").fetch_one(&t.db).await.unwrap();
    assert_eq!(stored, hash(&token), "only the hash is kept");

    let list = as_session(&t, Method::GET, "/api/tokens", &s, None).await;
    assert_eq!(list.status, StatusCode::OK);
    assert!(!list.text.contains(&token) && !list.text.contains(&stored), "{}", list.text);
    assert_eq!(list.json[0]["name"], "Claude");
    assert_eq!(list.json[0]["last_used_at"], Value::Null);

    // A replay of the same key never hands the secret out again, and makes nothing.
    let again = t.call(Method::POST, "/api/tokens", &headers, Some(body)).await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.text);
    assert!(!again.text.contains(&token));
    assert_eq!(t.scalar("SELECT COUNT(*) FROM api_tokens").await, 1);
    // Another person's list is empty.
    let other = t.sign_up(&name("tkmake")).await;
    assert_eq!(as_session(&t, Method::GET, "/api/tokens", &other, None).await.json, json!([]));
}

#[tokio::test]
async fn create_refuses_bad_input() {
    let t = app().await;
    let s = t.sign_up(&name("tkbad")).await;
    for (body, why) in [
        (json!({"name": " ", "scopes": ["money:read"]}), "Name must be 1 to 80 characters."),
        (json!({"name": "x".repeat(81), "scopes": ["money:read"]}), "Name must be 1 to 80 characters."),
        (json!({"name": "x", "scopes": []}), "Choose one or more supported scopes."),
        (json!({"name": "x", "scopes": ["analysis:write"]}), "Choose one or more supported scopes."),
        (json!({"name": "x", "scopes": ["money:read", "money:read"]}), "Scopes must be unique."),
        (json!({"name": "x", "scopes": ["money:read"], "expires_in_days": 0}), "Expiry must be between 1 and 365 days."),
        (json!({"name": "x", "scopes": ["money:read"], "expires_in_days": 366}), "Expiry must be between 1 and 365 days."),
    ] {
        let r = as_session(&t, Method::POST, "/api/tokens", &s, Some(body)).await;
        assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::BAD_REQUEST, Some(why)));
    }
    assert_eq!(t.scalar("SELECT COUNT(*) FROM api_tokens").await, 0);
}

#[tokio::test]
async fn a_token_post_needs_no_x_joy_header() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let writer = insert_token(&t, &a.user_id, &["dates:write"], None).await;
    let r = as_token(&t, Method::POST, "/api/dates/budget", &writer, Some(json!({"amount": "1200"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log WHERE route = '/api/dates/budget' AND status = 200").await, 1);
}

/// The restored connector tools' routes (batch C): get_brief reads Today with both reads, the month
/// review with money:read; neither can be written. Adding, fixing and tagging transactions take
/// money:write, and each write (refused or done) is an audit row by its route template.
#[tokio::test]
async fn the_restored_connector_routes_take_their_scopes_and_writes_are_audited() {
    let t = app().await;
    let (a, _b) = couple(&t).await;
    let money = insert_token(&t, &a.user_id, &["money:read"], None).await;
    let both = insert_token(&t, &a.user_id, &["money:read", "dates:read"], None).await;
    let writer = insert_token(&t, &a.user_id, &["money:read", "money:write"], None).await;
    assert_eq!(as_token(&t, Method::GET, "/api/today", &money, None).await.status, StatusCode::FORBIDDEN);
    let r = as_token(&t, Method::GET, "/api/today", &both, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // No pay yet: the review answers 404, past the scope check.
    assert_eq!(as_token(&t, Method::GET, "/api/review/month", &money, None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(as_token(&t, Method::GET, "/api/ingest/payees", &money, None).await.status, StatusCode::OK);
    let r = as_token(&t, Method::POST, "/api/ingest/payees/categorize", &money, Some(json!({"payee": "X", "category": "food"}))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role) VALUES ('cashc', ?, 'Cash', 'cash', 100000, 100000, 'spending')")
        .bind(&a.user_id)
        .execute(&t.db)
        .await
        .unwrap();
    let day = joy_next::rules::dates::fmt_ymd(AppState::for_tests(t.db.clone()).today());
    let r = as_token(&t, Method::POST, "/api/ingest/transactions/create", &writer, Some(json!({"occurred_on": day, "direction": "debit", "amount": "250", "category": "food", "merchant": "Tea"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json["txn_id"].as_str().unwrap().to_string();
    let r = as_token(&t, Method::POST, "/api/ingest/transactions/update", &writer, Some(json!({"txn_id": id, "amount_paise": 30000, "merchant": "Chai"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = as_token(&t, Method::POST, "/api/ingest/payees/categorize", &writer, Some(json!({"payee": "Nobody", "category": "food"}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let routes: Vec<(String, i64)> = sqlx::query_as("SELECT route, status FROM audit_log ORDER BY id").fetch_all(&t.db).await.unwrap();
    assert_eq!(
        routes,
        [
            ("/api/ingest/payees/categorize".to_string(), 403),
            ("/api/ingest/transactions/create".to_string(), 200),
            ("/api/ingest/transactions/update".to_string(), 200),
            ("/api/ingest/payees/categorize".to_string(), 200),
        ]
    );
}

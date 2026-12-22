//! Dates (Joy) API: a surprise one partner is planning stays sealed on every path that lists or looks
//! up a couple's slips (jar, accept, pick, savings, the slip form), and a partner who leaves cannot
//! hand their unrevealed surprises to whoever takes the empty slot.
#![allow(dead_code)]

use crate::common;
use std::sync::{
        atomic::Ordering,
    };

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use joy::{http::build_router, state::AppState};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;

use crate::common::COUNTER;

struct T {
    app: Router,
    db: SqlitePool,
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    json: Value,
    text: String,
    bytes: Bytes,
}

async fn setup() -> T {
    let db = common::db().await;
    let app = build_router(AppState::for_tests(db.clone()));
    T { app, db }
}

async fn finish(res: axum::response::Response) -> Res {
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Res { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text, bytes }
}

impl T {
    async fn call(&self, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> Res {
        let mut req = Request::builder().method(method).uri(path).header("fly-client-ip", "10.99.0.1");
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        finish(self.app.clone().oneshot(req).await.unwrap()).await
    }

    async fn get(&self, path: &str, token: &str) -> Res {
        self.call(Method::GET, path, Some(token), None).await
    }

    async fn post(&self, path: &str, token: &str, body: Value) -> Res {
        self.call(Method::POST, path, Some(token), Some(body)).await
    }

    /// No login: a signed link on the public side.
    async fn public(&self, path: &str) -> Res {
        self.call(Method::GET, path, None, None).await
    }

    /// A multipart upload with one `photo` field.
    async fn upload(&self, path: &str, token: &str, bytes: &[u8]) -> Res {
        let b = "XBOUNDARYX";
        let mut body =
            format!("--{b}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"p.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n").into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
        let req = Request::post(path)
            .header("fly-client-ip", "10.99.0.1")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", format!("multipart/form-data; boundary={b}"))
            .body(Body::from(body))
            .unwrap();
        finish(self.app.clone().oneshot(req).await.unwrap()).await
    }

    /// A registered, logged-in user; returns their bearer token.
    async fn user(&self, label: &str) -> String {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let (name, ip) = (format!("{label}{n}"), format!("10.88.{}.{}", n / 250, n % 250));
        let creds = json!({"user_name": name, "user_password": "correct horse", "signup_code": "test-signup-code"});
        for (path, expect) in [("/api/common/register", StatusCode::OK), ("/api/common/login", StatusCode::OK)] {
            let req = Request::post(path)
                .header("content-type", "application/json")
                .header("fly-client-ip", &ip)
                .body(Body::from(creds.to_string()))
                .unwrap();
            let res = self.app.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), expect, "{path}");
            if path.ends_with("login") {
                let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
                return serde_json::from_slice::<Value>(&bytes).unwrap()["access_token"].as_str().unwrap().to_string();
            }
        }
        unreachable!()
    }

    /// Two users who are a couple: (rohit's token, neha's token, couple id). Rohit is slot 0.
    async fn couple(&self) -> (String, String, String) {
        let (a, b) = (self.user("rohit").await, self.user("neha").await);
        assert!(self.post("/api/couple/create", &a, json!({})).await.status.is_success());
        let code = self.post("/api/couple/invite", &a, json!({})).await.json["code"].as_str().unwrap().to_string();
        let joined = self.post("/api/couple/join", &b, json!({"code": code})).await;
        assert!(joined.status.is_success(), "{}", joined.text);
        let id = self.text("SELECT couple_id FROM couples ORDER BY created_at DESC, rowid DESC LIMIT 1").await;
        (a, b, id)
    }

    /// Someone in a couple of their own (just themselves).
    async fn loner(&self) -> String {
        let c = self.user("carol").await;
        assert!(self.post("/api/couple/create", &c, json!({})).await.status.is_success());
        c
    }

    async fn exec(&self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&self.db).await.unwrap();
    }

    async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }

    async fn text(&self, sql: &str) -> String {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap()
    }

    async fn api_token(&self, username_prefix: &str, scopes: &[&str], expires_at: Option<&str>, revoked: bool) -> String {
        let user_id: String = sqlx::query_scalar("SELECT user_id FROM users WHERE user_name LIKE ? ORDER BY rowid DESC LIMIT 1")
            .bind(format!("{username_prefix}%"))
            .fetch_one(&self.db).await.unwrap();
        let token = format!("joy_{}{}", "T".repeat(40), COUNTER.fetch_add(1, Ordering::SeqCst));
        sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, expires_at, revoked_at) VALUES (?, ?, 'test', ?, ?, ?, ?)")
            .bind(format!("test-{}", COUNTER.fetch_add(1, Ordering::SeqCst)))
            .bind(user_id)
            .bind({
                use sha2::Digest;
                sha2::Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>()
            })
            .bind(serde_json::to_string(scopes).unwrap())
            .bind(expires_at)
            .bind(revoked.then_some("2026-01-01T00:00:00Z"))
            .execute(&self.db).await.unwrap();
        token
    }

    async fn id_of(&self, couple: &str, title: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM joy_activities WHERE couple_id = ? AND title = ?")
            .bind(couple)
            .bind(title)
            .fetch_one(&self.db)
            .await
            .unwrap()
    }

    /// Keep a slip as `token`'s user; returns the history id.
    async fn keep(&self, couple: &str, token: &str, title: &str, surprise: bool) -> i64 {
        let id = self.id_of(couple, title).await;
        let r = self.post(&format!("/api/dates/accept/{id}"), token, json!({"surprise": surprise})).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        self.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {id}")).await
    }

    /// The Kept page's item for a history id.
    async fn item(&self, token: &str, hid: i64) -> Value {
        let page = self.get("/api/dates/kept", token).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        page.json["months"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|m| m["items"].as_array().unwrap().clone())
            .find(|i| i["id"] == hid)
            .unwrap_or_else(|| panic!("no item {hid} in {}", page.text))
    }
}

#[tokio::test]
async fn scoped_tokens_deny_writes_reject_revoked_and_expired_and_audit_denials() {
    let t = setup().await;
    let (_rohit, _neha, _, slip_id, _) = t.sealed_setup().await;
    let writer = t.api_token("neha", &["dates:write"], None, false).await;
    let saved = t.post("/api/dates/budget", &writer, json!({"amount": "1200", "back": "/joy/kept"})).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log WHERE method = 'POST' AND status = 200").await, 1);

    let read_only = t.api_token("neha", &["dates:read"], None, false).await;
    let forbidden = t.post("/api/dates/budget", &read_only, json!({})).await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN, "{}", forbidden.text);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM audit_log WHERE method = 'POST' AND status = 403").await, 1);
    let route: String = sqlx::query_scalar("SELECT route FROM audit_log ORDER BY id DESC LIMIT 1").fetch_one(&t.db).await.unwrap();
    assert!(route.contains("budget"), "audit route should be a route template: {route}");

    let sealed = t.get(&format!("/api/dates/slips/{slip_id}"), &read_only).await;
    assert_eq!(sealed.status, StatusCode::NOT_FOUND, "{}", sealed.text);
    assert!(!sealed.text.contains("Zanzibar"));

    let expired = t.api_token("neha", &["dates:read"], Some(&joy::time::to_rfc3339(time::OffsetDateTime::now_utc() - time::Duration::seconds(1))), false).await;
    assert_eq!(t.get("/api/dates/jar", &expired).await.status, StatusCode::UNAUTHORIZED);
    let revoked = t.api_token("neha", &["dates:read"], None, true).await;
    assert_eq!(t.get("/api/dates/jar", &revoked).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn preview_draw_does_not_record_a_draw() {
    let t = setup().await;
    let (_rohit, neha, _, _, _) = t.sealed_setup().await;
    let _ = neha;
    let read_only = t.api_token("neha", &["dates:read"], None, false).await;
    let before = t.scalar("SELECT COUNT(*) FROM joy_draws").await;
    let preview = t.get("/api/dates/preview-draw?when=2026-11-28&budget_paise=100000", &read_only).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.text);
    assert_eq!(t.scalar("SELECT COUNT(*) FROM joy_draws").await, before, "preview must not record a draw");
}

const PLAY: &str = "A play at Prithvi Theatre";
const COOK: &str = "Cook together";

const NEEDLE: &str = "Zanzibar";
const SECRET: &str = "Zanzibar sunset picnic";

impl T {
    /// Rohit (slot 0) plans PLAY as a surprise for Neha; returns (rohit, neha, couple, slip id, history id).
    async fn sealed_setup(&self) -> (String, String, String, i64, i64) {
        let (rohit, neha, couple) = self.couple().await;
        let id = self.id_of(&couple, PLAY).await;
        self.exec(&format!("UPDATE joy_activities SET est_cost = 80000, title = '{SECRET}', notes = 'quiet rooftop' WHERE id = {id}")).await;
        let hid = self.keep(&couple, &rohit, SECRET, true).await;
        (rohit, neha, couple, id, hid)
    }
}

fn slip_ids(jar: &Value) -> Vec<i64> {
    jar["slips"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect()
}

#[tokio::test]
async fn the_jar_page_and_match_hide_a_sealed_slip_from_the_partner() {
    let t = setup().await;
    let (rohit, neha, _c, id, _h) = t.sealed_setup().await;
    let theirs = t.get("/api/dates/jar", &neha).await;
    assert_eq!(theirs.status, StatusCode::OK, "{}", theirs.text);
    assert!(!slip_ids(&theirs.json).contains(&id), "{}", theirs.text);
    assert!(!theirs.text.contains(NEEDLE), "{}", theirs.text);
    let mine = t.get("/api/dates/jar", &rohit).await;
    assert!(slip_ids(&mine.json).contains(&id), "the planner still sees their own slip");
    assert_eq!(mine.json["count"].as_i64().unwrap(), theirs.json["count"].as_i64().unwrap() + 1);
    let m = t.post("/api/dates/match", &neha, json!({})).await;
    assert!(!m.json["ids"].as_array().unwrap().iter().any(|i| i == id), "{}", m.text);
}

#[tokio::test]
async fn accepting_a_sealed_slip_is_a_404_alone_or_as_a_pair() {
    let t = setup().await;
    let (_rohit, neha, couple, id, hid) = t.sealed_setup().await;
    let before = t.scalar("SELECT count(*) FROM joy_history").await;
    let r = t.post(&format!("/api/dates/accept/{id}"), &neha, json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert!(!r.text.contains(NEEDLE));
    // As the `with` of another slip it can't ride along either.
    let cook = t.id_of(&couple, COOK).await;
    t.exec(&format!("INSERT INTO joy_pairs (a_id, b_id) VALUES ({cook}, {id})")).await;
    let r = t.post(&format!("/api/dates/accept/{cook}"), &neha, json!({"with": id.to_string()})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["paired"].is_null() && !r.text.contains(NEEDLE), "{}", r.text);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_history").await, before + 1, "only Cook was kept");
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {id}")).await, 1);
    assert_eq!(t.scalar(&format!("SELECT revealed FROM joy_history WHERE id = {hid}")).await, 0);
}

#[tokio::test]
async fn the_draw_never_hands_the_partner_a_sealed_slip_and_reroll_is_404() {
    let t = setup().await;
    let (rohit, neha, _c, id, _h) = t.sealed_setup().await;
    for _ in 0..40 {
        let r = t.post("/api/dates/pick", &neha, json!({})).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        assert!(!r.text.contains(NEEDLE), "{}", r.text);
    }
    for body in [json!({"reroll": "1", "current": id.to_string(), "used": "9"})] {
        let r = t.post("/api/dates/pick", &neha, body).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
        assert!(!r.text.contains(NEEDLE));
    }
    assert_eq!(t.scalar("SELECT count(*) FROM joy_peeks").await, 0, "nothing was put back");
    // The planner can still draw from their own jar.
    assert_eq!(t.post("/api/dates/pick", &rohit, json!({})).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_slip_form_hides_a_sealed_slip_from_pair_options_and_by_id() {
    let t = setup().await;
    let (rohit, neha, couple, id, _h) = t.sealed_setup().await;
    let cook = t.id_of(&couple, COOK).await;
    for path in ["/api/dates/slips/new".to_string(), format!("/api/dates/slips/{cook}")] {
        let r = t.get(&path, &neha).await;
        assert_eq!(r.status, StatusCode::OK, "{path} {}", r.text);
        assert!(!r.text.contains(NEEDLE), "{path} {}", r.text);
        assert!(t.get(&path, &rohit).await.text.contains(NEEDLE), "the planner sees it as a pair option");
    }
    let r = t.get(&format!("/api/dates/slips/{id}"), &neha).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
}

#[tokio::test]
async fn the_money_summary_hides_the_title_and_day_of_a_sealed_surprise() {
    let t = setup().await;
    let (rohit, neha, _c, _id, hid) = t.sealed_setup().await;
    t.exec(&format!("UPDATE joy_history SET actual_cost = 50000 WHERE id = {hid}")).await;
    let find = |r: &Res| r.json["recent"].as_array().unwrap().iter().find(|e| e["kind"] == "date").cloned().unwrap_or_else(|| panic!("{}", r.text));
    let theirs = t.get("/api/joy/summary", &neha).await;
    let e = find(&theirs);
    assert!(!theirs.text.contains(NEEDLE), "{}", theirs.text);
    assert_eq!(e["title"], "A surprise date");
    assert!(e["day"].as_str().unwrap().ends_with("-01"), "only the month survives: {e}");
    assert!(e["amount_paise"].as_i64().unwrap() > 0, "the amount stays so the budget adds up");
    let mine = t.get("/api/joy/summary", &rohit).await;
    assert!(find(&mine)["title"].as_str().unwrap().contains(NEEDLE));
}

/// Rohit (slot 0) plans a surprise and leaves; Neha invites a new person who lands in slot 0.
#[tokio::test]
async fn a_new_partner_in_the_leavers_slot_does_not_inherit_their_surprise() {
    let t = setup().await;
    let (rohit, neha, couple, id, hid) = t.sealed_setup().await;
    assert!(t.post("/api/couple/leave", &rohit, json!({})).await.status.is_success());
    assert_eq!(t.scalar(&format!("SELECT drawn_by IS NULL FROM joy_history WHERE id = {hid}")).await, 1, "no planner now");
    let code = t.post("/api/couple/invite", &neha, json!({})).await.json["code"].as_str().unwrap().to_string();
    let newbie = t.user("sam").await;
    let joined = t.post("/api/couple/join", &newbie, json!({"code": code})).await;
    assert!(joined.status.is_success(), "{}", joined.text);
    assert_eq!(t.scalar(&format!("SELECT user_0 IS NOT NULL FROM couples WHERE couple_id = '{couple}'")).await, 1);

    for who in [&newbie, &neha] {
        let jar = t.get("/api/dates/jar", who).await;
        assert!(!slip_ids(&jar.json).contains(&id) && !jar.text.contains(NEEDLE), "{}", jar.text);
        assert_eq!(t.post(&format!("/api/dates/accept/{id}"), who, json!({})).await.status, StatusCode::NOT_FOUND);
        let kept = t.get("/api/dates/kept", who).await;
        assert!(!kept.text.contains(NEEDLE), "{}", kept.text);
        assert_eq!(t.item(who, hid).await["sealed"], true);
        let r = t.post(&format!("/api/dates/history/{hid}/reveal"), who, json!({})).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text);
        assert_eq!(t.get(&format!("/api/dates/slips/{id}"), who).await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(t.scalar(&format!("SELECT revealed FROM joy_history WHERE id = {hid}")).await, 0);
}

#[tokio::test]
async fn every_slip_by_id_write_is_a_404_for_the_partner_and_changes_nothing() {
    let t = setup().await;
    let (rohit, neha, _couple, id, _h) = t.sealed_setup().await;
    let body = json!({"title": "Hijacked", "est_cost": "1", "setting": "home", "duration": "short", "level": "want", "at": "2026-12-01T19:00"});
    for action in ["", "/archive", "/restore", "/unshare", "/want", "/delete", "/unveto", "/plan", "/dress"] {
        let r = t.post(&format!("/api/dates/slips/{id}{action}"), &neha, body.clone()).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{action}: {}", r.text);
        assert!(!r.text.contains(NEEDLE), "{action}: {}", r.text);
    }
    assert_eq!(t.text(&format!("SELECT title FROM joy_activities WHERE id = {id}")).await, SECRET);
    assert_eq!(t.scalar(&format!("SELECT archived FROM joy_activities WHERE id = {id}")).await, 0);
    assert!(t.get(&format!("/api/dates/slips/{id}"), &rohit).await.status.is_success(), "the planner still reaches it");
}

#[tokio::test]
async fn a_surprise_that_did_not_happen_gives_the_slip_back_to_the_partner() {
    let t = setup().await;
    let (rohit, neha, _couple, id, hid) = t.sealed_setup().await;
    assert!(!slip_ids(&t.get("/api/dates/jar", &neha).await.json).contains(&id), "sealed while it is planned");
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '-1 days') WHERE id = {hid}")).await;
    let r = t.post(&format!("/api/dates/history/{hid}/happened"), &rohit, json!({"happened": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(slip_ids(&t.get("/api/dates/jar", &neha).await.json).contains(&id), "a cancelled surprise seals nothing");
    assert!(t.get(&format!("/api/dates/slips/{id}"), &neha).await.status.is_success());
}

/// The rows of `dates.<key>` in `token`'s export.
async fn exported(t: &T, token: &str, key: &str) -> Vec<Value> {
    let r = t.get("/api/export", token).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["data"]["dates"][key].as_array().unwrap_or_else(|| panic!("no dates.{key} in {}", r.text)).clone()
}

/// The export's explicit column lists still carry every column of the table (but its secrets).
async fn assert_every_column(t: &T, table: &str, row: &Value) {
    let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?) ORDER BY cid").bind(table).fetch_all(&t.db).await.unwrap();
    let mut want: Vec<&str> = cols.iter().map(String::as_str).filter(|c| *c != "share_token").collect();
    let mut got: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
    want.sort();
    got.sort();
    assert_eq!(got, want, "{table}");
}

/// A regular night that became the sealed surprise date still shows (it is the couple's), but not
/// which date it was.
#[tokio::test]
async fn a_regular_night_never_names_a_sealed_date() {
    let t = setup().await;
    let (rohit, neha, couple, _id, hid) = t.sealed_setup().await;
    t.exec(&format!("INSERT INTO joy_regulars (id, couple_id, title, weekdays) VALUES (9201, '{couple}', 'Friday dinner', 'fri')")).await;
    t.exec(&format!("INSERT INTO joy_regular_visits (id, regular_id, day, status, history_id) VALUES (9202, 9201, '2026-11-27', 'went', {hid})")).await;
    t.exec("INSERT INTO joy_regular_visits (id, regular_id, day, status, history_id) VALUES (9203, 9201, '2026-11-20', 'went', NULL)").await;

    let night = |rows: &[Value], id: i64| rows.iter().find(|r| r["id"] == id).cloned().unwrap_or_else(|| panic!("no night {id}"));
    let theirs = exported(&t, &neha, "nights").await;
    assert_eq!(night(&theirs, 9202)["history_id"], Value::Null, "the partner's export names the sealed date");
    assert_eq!(night(&theirs, 9202)["day"], "2026-11-27", "the night itself is still there");
    assert_every_column(&t, "joy_regular_visits", &night(&theirs, 9202)).await;
    let mine = exported(&t, &rohit, "nights").await;
    assert_eq!(night(&mine, 9202)["history_id"], hid, "the planner's export keeps it");
}

/// A date whose plan B is the sealed slip still shows, but not which slip it falls back to.
#[tokio::test]
async fn a_plan_b_never_names_a_sealed_slip() {
    let t = setup().await;
    let (rohit, neha, couple, id, _hid) = t.sealed_setup().await;
    let cook = t.keep(&couple, &neha, COOK, false).await;
    t.exec(&format!("UPDATE joy_history SET plan_b = {id} WHERE id = {cook}")).await;

    let date = |rows: &[Value]| rows.iter().find(|r| r["id"] == cook).cloned().unwrap_or_else(|| panic!("no date {cook}"));
    let theirs = exported(&t, &neha, "dates").await;
    assert_eq!(date(&theirs)["plan_b"], Value::Null, "the partner's export names the sealed slip");
    assert_eq!(date(&theirs)["outcome"], "did_it");
    assert_every_column(&t, "joy_history", &date(&theirs)).await;
    let mine = exported(&t, &rohit, "dates").await;
    assert_eq!(date(&mine)["plan_b"], id, "the planner's export keeps it");
    let r = t.get("/api/export", &neha).await;
    assert!(!r.text.contains(NEEDLE), "{}", r.text);
}

/// The Calendar and the year of habits: the planner sees their surprise on its day; the partner sees
/// neither a title nor that the day holds anything.
#[tokio::test]
async fn a_sealed_surprise_is_on_nobody_elses_calendar() {
    let t = setup().await;
    let (rohit, neha, _c, _id, hid) = t.sealed_setup().await;
    let day: String = sqlx::query_scalar("SELECT date(COALESCE(planned_at, picked_at) + 330 * 60, 'unixepoch') FROM joy_history WHERE id = ?").bind(hid).fetch_one(&t.db).await.unwrap();
    let (month, year) = (day[..7].to_string(), day[..4].to_string());
    let has = |r: &Res, list: &str| r.json[list].as_array().unwrap().iter().any(|d| d["day"] == day.as_str());
    let theirs = t.get(&format!("/api/dates/calendar/{month}"), &neha).await;
    assert_eq!(theirs.status, StatusCode::OK, "{}", theirs.text);
    assert!(!theirs.text.contains(NEEDLE) && !has(&theirs, "dates") && !has(&theirs, "coming"), "{}", theirs.text);
    let mine = t.get(&format!("/api/dates/calendar/{month}"), &rohit).await;
    assert!(mine.text.contains(NEEDLE) && has(&mine, "dates"), "{}", mine.text);
    let theirs = t.get(&format!("/api/week/year/{year}"), &neha).await;
    assert_eq!(theirs.status, StatusCode::OK, "{}", theirs.text);
    assert!(!has(&theirs, "days"), "{}", theirs.text);
    // Opened: it is on both.
    t.exec(&format!("UPDATE joy_history SET revealed = 1 WHERE id = {hid}")).await;
    assert!(has(&t.get(&format!("/api/dates/calendar/{month}"), &neha).await, "dates"));
    // Not a month.
    for bad in ["2026-13", "2026", "x"] {
        assert_eq!(t.get(&format!("/api/dates/calendar/{bad}"), &rohit).await.status, StatusCode::NOT_FOUND, "{bad}");
    }
}

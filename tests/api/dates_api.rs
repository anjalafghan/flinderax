//! Dates (Joy) JSON API, part 1: the jar, the draw, slips and envelopes. Ported from Joy's route
//! tests: surprises stay sealed, peeks are capped on the server, double taps don't double-record,
//! the jar skips what it should, and one couple never sees another's slips.

use crate::common;
use std::sync::{
    Arc,
    atomic::Ordering,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use joy::{app::build_router, models::AppState};
use rusty_paseto::prelude::{Key, PasetoSymmetricKey};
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
}

async fn setup() -> T {
    common::init_env();
    let db = common::db().await;
    let key = PasetoSymmetricKey::from(Key::from(&[7u8; 32]));
    let app = build_router(AppState { db: db.clone(), paseto_key: Arc::new(key) });
    T { app, db }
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
        let res = self.app.clone().oneshot(req).await.unwrap();
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Res { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
    }

    async fn get(&self, path: &str, token: &str) -> Res {
        self.call(Method::GET, path, Some(token), None).await
    }

    async fn post(&self, path: &str, token: &str, body: Value) -> Res {
        self.call(Method::POST, path, Some(token), Some(body)).await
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
    async fn loner(&self) -> (String, String) {
        let c = self.user("carol").await;
        assert!(self.post("/api/couple/create", &c, json!({})).await.status.is_success());
        let id = self.text("SELECT couple_id FROM couples WHERE user_0 = (SELECT user_id FROM users ORDER BY rowid DESC LIMIT 1)")
        .await;
        (c, id)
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

    async fn id_of(&self, couple: &str, title: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM joy_activities WHERE couple_id = ? AND title = ?")
            .bind(couple)
            .bind(title)
            .fetch_one(&self.db)
            .await
            .unwrap()
    }
}

const PLAY: &str = "A play at Prithvi Theatre";

fn ids(v: &Value) -> Vec<i64> {
    v["ids"].as_array().unwrap().iter().map(|i| i.as_i64().unwrap()).collect()
}

fn drawn(card: &Value) -> i64 {
    card["activity"]["id"].as_i64().unwrap_or_else(|| panic!("no slip drawn: {card}"))
}

/// A page's JSON without its list of every slip (slip titles are in the jar by design).
fn without_slips(mut v: Value) -> String {
    v.as_object_mut().unwrap().remove("slips");
    v.to_string()
}

// ── the draw ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_draw_returns_a_slip_and_respects_budget_and_time() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;

    let card = t.post("/api/dates/pick", &rohit, json!({})).await;
    assert_eq!(card.status, StatusCode::OK, "{}", card.text);
    let slip = drawn(&card.json);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE id = {slip} AND couple_id = '{couple}'")).await, 1);
    assert!(card.json["activity"]["title"].as_str().unwrap().len() > 2);
    assert_eq!(card.json["state"]["current"], slip.to_string(), "the card carries where the draw has got to");

    // Free and short only. Numbers work where Joy's form had text.
    for _ in 0..20 {
        let c = t.post("/api/dates/pick", &rohit, json!({"budget": 0, "max_duration": "short"})).await.json;
        let id = drawn(&c);
        let (cost, duration): (i64, String) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT est_cost, duration FROM joy_activities WHERE id = {id}"))).fetch_one(&t.db).await.unwrap();
        assert_eq!((cost, duration.as_str()), (0, "short"), "{c}");
        assert_eq!(c["activity"]["cost"], "Free");
    }
    let free = ids(&t.post("/api/dates/match", &rohit, json!({"budget": "0"})).await.json);
    let some = ids(&t.post("/api/dates/match", &rohit, json!({"budget": "1000"})).await.json);
    let all = t.post("/api/dates/match", &rohit, json!({})).await.json;
    assert!(!free.is_empty() && free.len() < some.len() && some.len() < all["count"].as_u64().unwrap() as usize);
    assert!(all["count"].as_u64() <= all["total"].as_u64(), "closed days and seasons can still rule slips out");
    for id in &free {
        assert_eq!(t.scalar(&format!("SELECT est_cost FROM joy_activities WHERE id = {id}")).await, 0);
    }
    // An empty body is a draw too.
    assert_eq!(t.call(Method::POST, "/api/dates/match", Some(&rohit), None).await.status, StatusCode::OK);
}

#[tokio::test]
async fn something_new_leaves_out_slips_we_have_had_or_booked() {
    let t = setup().await;
    let (rohit, _, _) = t.couple().await;
    let kept = t.scalar("SELECT min(id) FROM joy_activities").await;
    assert_eq!(t.post(&format!("/api/dates/accept/{kept}"), &rohit, json!({})).await.status, StatusCode::OK);

    let any = ids(&t.post("/api/dates/match", &rohit, json!({"when": "any"})).await.json);
    let new = ids(&t.post("/api/dates/match", &rohit, json!({"when": "any", "fresh": "1"})).await.json);
    assert!(any.contains(&kept) && !new.contains(&kept), "a booked slip is not new");
    assert_eq!(new.len(), any.len() - 1);
    for _ in 0..10 {
        let c = t.post("/api/dates/pick", &rohit, json!({"when": "any", "fresh": true})).await.json;
        assert_ne!(drawn(&c), kept);
        assert_eq!(c["state"]["fresh"], "1", "a put-back keeps asking for something new");
    }
}

#[tokio::test]
async fn the_jar_page_carries_its_view_model() {
    let t = setup().await;
    let (rohit, neha, _) = t.couple().await;
    let jar = t.get("/api/dates/jar", &rohit).await;
    assert_eq!(jar.status, StatusCode::OK, "{}", jar.text);
    let j = &jar.json;
    assert!(j["me_name"].as_str().unwrap().starts_with("rohit"));
    assert_eq!(j["count"].as_u64().unwrap() as usize, j["slips"].as_array().unwrap().len());
    assert_eq!(j["budget"]["spent"], "₹0");
    assert_eq!(j["middle"]["both_in"], false);
    assert_eq!(j["regulars"]["show"], false);
    assert_eq!(j["my_turn"], false);
    // Whoever didn't keep the last date draws next, and the page says so.
    let id = t.scalar("SELECT min(id) FROM joy_activities").await;
    assert_eq!(t.post(&format!("/api/dates/accept/{id}"), &rohit, json!({})).await.status, StatusCode::OK);
    assert_eq!(t.get("/api/dates/jar", &neha).await.json["my_turn"], true);
    assert_eq!(t.get("/api/dates/jar", &rohit).await.json["my_turn"], false);
}

#[tokio::test]
async fn nobody_gets_in_without_a_token_or_a_couple() {
    let t = setup().await;
    let lonely = t.user("dave").await;
    for path in ["/api/dates/jar", "/api/dates/slips", "/api/dates/slips/new"] {
        assert_eq!(t.call(Method::GET, path, None, None).await.status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(t.get(path, &lonely).await.status, StatusCode::FORBIDDEN, "{path} needs a couple");
    }
    assert_eq!(t.post("/api/dates/pick", &lonely, json!({})).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn putting_back_is_unlimited_and_never_touches_the_history() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let history_before = t.scalar("SELECT count(*) FROM joy_history").await;
    let mut current = drawn(&t.post("/api/dates/pick", &rohit, json!({})).await.json);
    let mut excluded: Vec<i64> = vec![];
    // Far more put-backs than the old cap of three; each one draws something new.
    for _ in 0..12 {
        let r = t.post("/api/dates/pick", &rohit, json!({"current": current, "reroll": true, "excluded": excluded})).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        excluded.push(current);
        let next = drawn(&r.json);
        assert!(!excluded.contains(&next), "a put-back slip does not come straight back");
        for gone in ["rerolls_left", "max_rerolls", "bonus_peek", "free_putback"] {
            assert!(r.json.get(gone).is_none(), "{gone} no longer exists");
        }
        current = next;
    }
    assert_eq!(t.scalar("SELECT count(*) FROM joy_peeks").await, 12);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_history").await, history_before, "peeks are not dates");
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_peeks WHERE couple_id = '{couple}'")).await, 12);
}

#[tokio::test]
async fn a_put_back_remembers_why_and_only_not_my_thing_teaches_taste() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let a = t.id_of(&couple, "Cook together").await;
    let b = t.id_of(&couple, "Play Pokémon Emerald together").await;
    let tags: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT tags FROM joy_activities WHERE id = {a}"))).fetch_one(&t.db).await.unwrap();
    let tags: Vec<String> = tags.split(',').map(str::to_string).collect();
    let factor = || async { joy::joy::api::learned(&t.db, &couple).await.ok().unwrap().taste.factor_for(&joy::joy::taste::features(&tags, "local", "low", 0)) };
    let untouched = factor().await;
    t.post("/api/dates/pick", &rohit, json!({"current": a, "reroll": true, "reason": "too_pricey"})).await;
    t.post("/api/dates/pick", &rohit, json!({"current": b, "reroll": true, "reason": "bogus"})).await;
    let reasons: Vec<(i64, String)> = sqlx::query_as("SELECT activity_id, reason FROM joy_peeks ORDER BY id").fetch_all(&t.db).await.unwrap();
    assert_eq!(reasons, vec![(a, "too_pricey".to_string()), (b, String::new())], "an unknown reason is stored as none");
    assert!(t.scalar(&format!("SELECT last_skipped_at IS NOT NULL FROM joy_activities WHERE id = {a}")).await == 1, "still damped for a few days");

    // Only "not my thing" counts against the slip's tags: "too pricey" (and a reason we don't know) taught nothing.
    let before = factor().await;
    assert_eq!(before, untouched, "too pricey says nothing about taste");
    t.post("/api/dates/pick", &rohit, json!({"current": a, "reroll": true, "reason": "not_my_thing"})).await;
    let after = factor().await;
    assert!(after < before, "not my thing lowers the tags' taste ({before} -> {after})");
}

#[tokio::test]
async fn nothing_fits_says_why_and_offers_the_smallest_loosening() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    t.exec("UPDATE joy_activities SET archived = 1").await;
    let id = t.id_of(&couple, "Cook together").await;
    t.exec(&format!(
        "UPDATE joy_activities SET archived = 0, est_cost = 150000, closed_days = '', season_from = NULL, season_to = NULL WHERE id = {id}"
    ))
    .await;

    let r = t.post("/api/dates/pick", &rohit, json!({"budget": 300})).await;
    assert!(r.json["activity"].is_null(), "{}", r.text);
    let msg = r.json["message"].as_str().unwrap();
    assert!(msg.contains("Nothing in the jar fits under ₹300") && msg.contains("Cook together") && msg.contains("₹1,500"), "{msg}");
    assert_eq!(r.json["relax_label"], "Stretch to ₹1,500");
    assert_eq!(r.json["relax"]["budget"], "1500");
    let hidden = r.json["relax_hidden"].as_array().unwrap();
    assert!(hidden.iter().any(|h| h["name"] == "budget" && h["value"] == "1500"), "Joy's hidden field is kept too");

    // Taking the offer draws it.
    let again = t.post("/api/dates/pick", &rohit, r.json["relax"].clone()).await;
    assert_eq!(drawn(&again.json), id);

    // Free is its own message, and a time that is too short names the slip's real length.
    let free = t.post("/api/dates/pick", &rohit, json!({"budget": 0})).await;
    assert!(free.json["message"].as_str().unwrap().starts_with("Nothing in the jar is free."), "{}", free.text);

    // Closed every day: the jar says so, with nothing to loosen.
    t.exec(&format!("UPDATE joy_activities SET est_cost = 0, closed_days = 'sun,mon,tue,wed,thu,fri,sat' WHERE id = {id}")).await;
    let closed = t.post("/api/dates/pick", &rohit, json!({})).await;
    assert!(closed.json["message"].as_str().unwrap().contains("closed on"), "{}", closed.text);
    assert_eq!(closed.json["relax_label"], "");
    assert!(closed.json["relax"].is_null());
    assert!(!ids(&t.post("/api/dates/match", &rohit, json!({})).await.json).contains(&id));

    // An empty jar.
    t.exec("UPDATE joy_activities SET archived = 1").await;
    let empty = t.post("/api/dates/pick", &rohit, json!({})).await;
    assert_eq!(empty.json["message"], "The jar is empty. Write the first slip.");
}

#[tokio::test]
async fn not_for_me_takes_a_slip_out_of_every_draw_until_brought_back() {
    let t = setup().await;
    let (_, neha, couple) = t.couple().await;
    let drive = t.id_of(&couple, "Long drive to Lonavala").await;
    assert!(ids(&t.post("/api/dates/match", &neha, json!({})).await.json).contains(&drive));

    let r = t.post("/api/dates/pick", &neha, json!({"veto": true, "current": drive})).await;
    assert_eq!(t.scalar(&format!("SELECT person FROM joy_vetoes WHERE activity_id = {drive}")).await, 1);
    assert_ne!(r.json["activity"]["id"], drive);
    assert!(!ids(&t.post("/api/dates/match", &neha, json!({})).await.json).contains(&drive), "/match skips it");
    for _ in 0..40 {
        assert_ne!(t.post("/api/dates/pick", &neha, json!({})).await.json["activity"]["id"], drive, "/pick skips it");
    }

    let page = t.get("/api/dates/slips", &neha).await.json;
    let item = page["groups"].as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap()).find(|i| i["id"] == drive).unwrap();
    assert!(item["vetoed_by"].as_str().unwrap().starts_with("neha"), "{item}");
    assert_eq!(t.post(&format!("/api/dates/slips/{drive}/unveto"), &neha, json!({})).await.json, json!({"ok": true, "to": "/joy/slips"}));
    assert!(ids(&t.post("/api/dates/match", &neha, json!({})).await.json).contains(&drive), "brought back");
}

// ── keeping a date ────────────────────────────────────────────────────────

#[tokio::test]
async fn accepting_stamps_a_date_once() {
    let t = setup().await;
    let (_, neha, couple) = t.couple().await;
    let id = t.id_of(&couple, "Cook together").await;
    let r = t.post(&format!("/api/dates/accept/{id}"), &neha, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["done"], true);
    let stamp = r.json["stamp_date"].as_str().unwrap();
    assert_eq!(stamp.matches(" · ").count(), 2, "{stamp}");
    assert_eq!(r.json["activity"]["id"], id);
    assert!(r.json["partner"].as_str().unwrap().starts_with("rohit"));
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {id}")).await;
    assert_eq!(r.json["history_ids"], hid.to_string());
    assert_eq!(t.scalar(&format!("SELECT drawn_by FROM joy_history WHERE id = {hid}")).await, 1, "Neha is slot 1");
    // Keeping a date is not doing it: it counts once its day has passed (see the planned-date tests).
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {id} AND outcome = 'did_it'")).await, 1);

    // A double tap records one date. Options also work from the query string.
    t.post(&format!("/api/dates/accept/{id}"), &neha, json!({})).await;
    t.call(Method::POST, &format!("/api/dates/accept/{id}?surprise=1"), Some(&neha), None).await;
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {id} AND outcome = 'did_it'")).await, 1);

    // The share text is an envelope link, not the date spelled out.
    let share = r.json["share_text"].as_str().unwrap();
    assert!(share.starts_with("It's a date! Open the envelope:\n") && share.contains("/joy/e/"), "{share}");
    assert!(r.json["wa_url"].as_str().unwrap().contains("%2Fjoy%2Fe%2F"));
    assert!(!share.contains("Cook"));

    // A pair rides along only if it really pairs with the slip.
    let (a, b) = (t.id_of(&couple, "Dinner at Saltt").await, t.id_of(&couple, "Zoo visit").await);
    t.post(&format!("/api/dates/accept/{a}"), &neha, json!({"with": b})).await;
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {b}")).await, 0, "not a partner of that slip");
}

#[tokio::test]
async fn a_surprise_is_sealed_for_the_partner_but_not_the_planner() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let play = t.id_of(&couple, PLAY).await;
    let r = t.post(&format!("/api/dates/accept/{play}"), &rohit, json!({"surprise": true})).await;
    assert_eq!(r.json["surprise"], true);
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {play}")).await;
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '+1 days') WHERE id = {hid}")).await;

    let neha_jar = without_slips(t.get("/api/dates/jar", &neha).await.json);
    assert!(!neha_jar.contains("Prithvi"), "the jar page (nudges, memories) leaks it: {neha_jar}");
    assert!(neha_jar.contains("a surprise from rohit"), "{neha_jar}");
    let rohit_jar = without_slips(t.get("/api/dates/jar", &rohit).await.json);
    assert!(rohit_jar.contains("Prithvi"), "the planner sees their own surprise");

    // The envelope for Neha holds hints only, until it's revealed.
    let token = t.text(&format!("SELECT share_token FROM joy_history WHERE id = {hid}")).await;
    assert_eq!(token.len(), 24);
    let sealed = t.call(Method::GET, &format!("/api/public/dates/e/{token}"), None, None).await;
    assert_eq!(sealed.status, StatusCode::OK);
    assert_eq!(sealed.json["sealed"], true);
    assert_eq!(sealed.json["kicker"], "A surprise");
    assert_eq!(sealed.json["title"], "Something's planned");
    assert_eq!(sealed.json["to"].as_str().map(|n| n.starts_with("neha")), Some(true));
    assert!(!sealed.text.contains("Prithvi"), "{}", sealed.text);
    assert_eq!(sealed.json["place"], "");
    assert!(sealed.json["maps_url"].is_null());
    t.exec(&format!("UPDATE joy_history SET revealed = 1 WHERE id = {hid}")).await;
    let open = t.call(Method::GET, &format!("/api/public/dates/e/{token}"), None, None).await;
    assert_eq!((open.json["sealed"].as_bool(), open.json["kicker"].as_str()), (Some(false), Some("It's a date")));
    assert!(open.text.contains("Prithvi"));
    assert!(without_slips(t.get("/api/dates/jar", &neha).await.json).contains("Prithvi"), "revealed to everyone");
}

#[tokio::test]
async fn an_envelope_opens_without_logging_in_and_a_bad_token_gets_nothing() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let play = t.id_of(&couple, PLAY).await;

    // A kept date: the link opens for anyone holding it.
    let r = t.post(&format!("/api/dates/accept/{play}"), &neha, json!({})).await;
    assert!(r.json["share_text"].as_str().unwrap().contains("/joy/e/"));
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {play}")).await;
    let token = t.text(&format!("SELECT share_token FROM joy_history WHERE id = {hid}")).await;
    assert_eq!(token.len(), 24);
    assert!(r.json["share_text"].as_str().unwrap().ends_with(&token));
    let page = t.call(Method::GET, &format!("/api/public/dates/e/{token}"), None, None).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.json["kicker"], "It's a date");
    assert!(page.json["title"].as_str().unwrap().contains("Prithvi"));
    assert!(page.json["from"].as_str().unwrap().starts_with("neha") && page.json["to"].as_str().unwrap().starts_with("rohit"));
    assert_eq!(page.json["sealed"], false);
    assert_eq!(page.headers.get("x-robots-tag").unwrap(), "noindex");
    assert_eq!(page.headers.get("referrer-policy").unwrap(), "no-referrer");
    assert!(page.json["meta"].as_str().unwrap().contains(" · "));

    // A slip drawn from the jar goes out as an envelope too.
    let card = t.post("/api/dates/pick", &rohit, json!({})).await;
    let slip = drawn(&card.json);
    let slip_token = t.text(&format!("SELECT share_token FROM joy_activities WHERE id = {slip}")).await;
    assert_eq!(slip_token.len(), 24);
    assert!(card.json["share_text"].as_str().unwrap().ends_with(&format!("/joy/e/{slip_token}")), "{}", card.json["share_text"]);
    let env = t.call(Method::GET, &format!("/api/public/dates/e/{slip_token}"), None, None).await;
    assert_eq!(env.json["kicker"], "What about this?");
    assert_eq!(env.json["sealed"], false);

    // Guessing gets nothing.
    for bad in ["AAAAAAAAAAAAAAAAAAAAAAAA", "short", "%27%3B%20DROP%20TABLE%20users%3B--", "aaaaaaaaaaaaaaaaaaaaaaaaa"] {
        assert_eq!(t.call(Method::GET, &format!("/api/public/dates/e/{bad}"), None, None).await.status, StatusCode::NOT_FOUND, "{bad}");
    }
    // The same token every time it's shared.
    t.post(&format!("/api/dates/accept/{play}"), &neha, json!({})).await;
    assert_eq!(t.text(&format!("SELECT share_token FROM joy_history WHERE id = {hid}")).await, token);
}

// ── meet in the middle ────────────────────────────────────────────────────

#[tokio::test]
async fn meet_in_the_middle_draws_from_the_overlap_and_never_shows_the_others_answers() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let (carol, other) = t.loner().await;

    // Not both in yet: no middle draw, just a note.
    let early = t.post("/api/dates/pick", &rohit, json!({"middle": true})).await;
    assert!(early.json["message"].as_str().unwrap().starts_with("Once you've both checked in"), "{}", early.text);
    assert!(early.json["activity"].is_null());

    let r = t
        .post("/api/dates/middle", &rohit, json!({"energy": "high", "budget": 3000, "max_duration": "full_day", "reach": "far", "vibe": "adventurous"}))
        .await;
    assert_eq!(r.json, json!({"ok": true, "to": "/joy#middle"}));
    t.post("/api/dates/middle", &carol, json!({"energy": "low", "budget": "100", "reach": "home"})).await;

    // Neha sees only that Rohit is in; her own form starts from the defaults, not his answers.
    let neha_jar = t.get("/api/dates/jar", &neha).await.json;
    let m = &neha_jar["middle"];
    assert_eq!((m["partner_in"].as_bool(), m["both_in"].as_bool(), m["mine"].is_null()), (Some(true), Some(false), true));
    let picked = |opts: &Value| -> Vec<String> {
        opts.as_array().unwrap().iter().filter(|o| o["selected"] == true).map(|o| o["value"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(picked(&m["energies"]), ["med"]);
    assert_eq!(picked(&m["budgets"]), ["1500"]);
    assert_eq!(picked(&m["times"]), ["short"]);
    assert_eq!(picked(&m["reaches"]), ["apart"]);
    assert!(picked(&m["vibes"]).is_empty() && m["no_vibe"] == true);
    assert!(!m.to_string().contains("adventurous\",\"selected\":true"));

    // Staying in still means one of us crossing town: half a day, door to door.
    t.post("/api/dates/middle", &neha, json!({"energy": "low", "budget": "500", "max_duration": "half_day", "reach": "home", "vibe": "cozy"})).await;
    let rohit_jar = t.get("/api/dates/jar", &rohit).await.json;
    assert_eq!(rohit_jar["middle"]["both_in"], true);
    assert_eq!(rohit_jar["middle"]["mine"]["energy"], "high", "his own answers are his");
    assert!(!rohit_jar["middle"].to_string().contains("\"cozy\",\"selected\":true"), "not hers");

    let mut current = String::new();
    let mut seen = 0;
    for i in 0..12 {
        let form = if i == 0 { json!({"middle": true}) } else { json!({"middle": true, "reroll": true, "current": current, "used": 0}) };
        let card = t.post("/api/dates/pick", &rohit, form).await.json;
        assert_eq!(card["middle"], true, "{card}");
        let state = card["state"].as_object().cloned().unwrap_or_default();
        for secret in ["budget", "energy", "settings", "max_km", "tag", "max_duration"] {
            assert!(!state.contains_key(secret), "the card carries the merged answers: {card}");
        }
        assert!(!card.to_string().contains("Stretch to"), "a relax hint gives an answer away");
        assert_eq!(card["relax_label"], "");
        let Some(id) = card["activity"]["id"].as_i64() else { break };
        seen += 1;
        current = id.to_string();
        let (setting, energy, cost): (String, String, i64) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT setting, energy, est_cost FROM joy_activities WHERE id = {id}"))).fetch_one(&t.db).await.unwrap();
        assert_eq!(setting, "home", "Neha wants to stay in");
        assert_eq!(energy, "low", "Neha is tired");
        assert!(cost <= 50_000, "Neha's budget");
    }
    assert!(seen > 0, "the middle draw found something cozy at home");

    // Nothing cozy left: the message doesn't say which answer to change.
    t.exec(&format!("UPDATE joy_activities SET archived = 1 WHERE couple_id = '{couple}'")).await;
    let none = t.post("/api/dates/pick", &rohit, json!({"middle": true})).await.json;
    assert!(none["message"].as_str().unwrap().starts_with("The jar is empty") || none["message"].as_str().unwrap().contains("check-in"), "{none}");
    assert!(!none.to_string().contains("500"));

    // Taking a check-in back ends the middle draw, for this couple only.
    t.post("/api/dates/middle", &neha, json!({"energy": "low", "clear": "1"})).await;
    assert_eq!(t.get("/api/dates/jar", &rohit).await.json["middle"]["both_in"], false);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_checkins WHERE couple_id = '{couple}'")).await, 1);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_checkins WHERE couple_id = '{other}'")).await, 1, "another couple's check-in stays");
}

// ── slips ─────────────────────────────────────────────────────────────────

#[tokio::test]
async fn slips_are_listed_edited_archived_and_deleted() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let page = t.get("/api/dates/slips", &rohit).await.json;
    let total = page["total"].as_u64().unwrap();
    assert!(total > 50, "the starter jar");
    assert_eq!(page["groups"].as_array().unwrap().iter().map(|g| g["items"].as_array().unwrap().len() as u64).sum::<u64>(), total);
    assert!(page["groups"][0]["items"][0]["closed_label"].is_string() && page["groups"][0]["key"].is_string());

    let blank = t.get("/api/dates/slips/new", &neha).await.json;
    assert_eq!((blank["id"].is_null(), blank["setting"].is_null()), (true, true));
    assert!(blank["added_by"].is_null() && blank["people"].as_array().unwrap().iter().any(|p| p["selected"] == true && p["label"].as_str().unwrap().starts_with("neha")));
    assert_eq!(blank["settings"].as_array().unwrap().iter().find(|o| o["selected"] == true).unwrap()["value"], "local");

    // Bad hours are caught, with the form handed back.
    let mut body = json!({"title": "Sunset at Carter Road", "est_cost": 300, "setting": "local", "duration": "short", "energy": "low",
                          "location": "19.0700, 72.8230", "hours": "whenever"});
    let bad = t.post("/api/dates/slips", &rohit, body.clone()).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(bad.json["error"].as_str().unwrap().starts_with("Hours should look like"), "{}", bad.text);
    assert_eq!((bad.json["details_open"].as_bool(), bad.json["title"].as_str()), (Some(true), Some("Sunset at Carter Road")));
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Sunset at Carter Road'")).await, 0);
    for (field, value, msg) in [("title", json!("  "), "Give it a name."), ("location", json!("nowhere"), "Location should look like"), ("setting", json!("moon"), "Pick a setting"), ("est_cost", json!("lots"), "whole number")] {
        let mut b = body.clone();
        b["hours"] = json!("");
        b[field] = value;
        let r = t.post("/api/dates/slips", &rohit, b).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
        assert!(r.json["error"].as_str().unwrap().contains(msg), "{field}: {}", r.text);
    }

    body["hours"] = json!("mon-sun 17:00-23:00");
    body["closed"] = json!(["mon"]);
    body["tags"] = json!("romantic, outdoors");
    let ok = t.post("/api/dates/slips", &rohit, body.clone()).await;
    assert_eq!((&ok.json["ok"], &ok.json["to"]), (&json!(true), &json!("/joy/slips")), "{}", ok.text);
    assert!(!ok.json["filled"].as_array().unwrap().is_empty(), "a sunset slip near another gets its blanks filled");
    let id = t.id_of(&couple, "Sunset at Carter Road").await;
    assert_eq!(t.text(&format!("SELECT hours FROM joy_activities WHERE id = {id}")).await, "mon-sun 17:00-23:00");

    let edit = t.get(&format!("/api/dates/slips/{id}"), &neha).await.json;
    assert_eq!((edit["id"].as_i64(), edit["est_cost"].as_str(), edit["location"].as_str()), (Some(id), Some("300"), Some("19.07, 72.823")));
    assert!(edit["closed_opts"].as_array().unwrap().iter().any(|o| o["value"] == "mon" && o["selected"] == true));
    assert!(edit["hours_today"].is_string());

    body["title"] = json!("Sunset at Bandstand");
    body["pairs"] = json!([t.id_of(&couple, "Cook together").await]);
    assert_eq!(t.post(&format!("/api/dates/slips/{id}"), &neha, body).await.status, StatusCode::OK);
    assert_eq!(t.text(&format!("SELECT title FROM joy_activities WHERE id = {id}")).await, "Sunset at Bandstand");
    let after = t.get(&format!("/api/dates/slips/{id}"), &rohit).await.json;
    assert!(after["pair_opts"].as_array().unwrap()[0]["selected"] == true, "current pairs come first");

    let archived = t.post(&format!("/api/dates/slips/{id}/archive"), &rohit, json!({})).await;
    assert_eq!(archived.json, json!({"ok": true, "to": "/joy/slips"}));
    let page = t.get("/api/dates/slips", &rohit).await.json;
    assert_eq!(page["archived"].as_array().unwrap().len(), 1);
    assert_eq!(page["total"].as_u64().unwrap(), total, "one added, one archived");
    t.post(&format!("/api/dates/slips/{id}/restore"), &rohit, json!({})).await;
    assert_eq!(t.get("/api/dates/slips", &rohit).await.json["archived"].as_array().unwrap().len(), 0);
    t.post(&format!("/api/dates/slips/{id}/delete"), &rohit, json!({})).await;
    assert_eq!(t.get(&format!("/api/dates/slips/{id}"), &rohit).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_slip_can_be_planned_for_a_day_and_sent() {
    let t = setup().await;
    let (_, neha, couple) = t.couple().await;
    let id = t.id_of(&couple, "Do a physical jigsaw puzzle together").await;

    let bad = t.post(&format!("/api/dates/slips/{id}/plan"), &neha, json!({"at": ""})).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "a time is needed");
    assert_eq!(t.call(Method::POST, &format!("/api/dates/slips/{id}/plan"), Some(&neha), None).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {id}")).await, 0);

    let r = t.post(&format!("/api/dates/slips/{id}/plan"), &neha, json!({"at": "2065-11-02T19:00"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["label"], "Mon 2 Nov, 7:00 pm");
    assert!(r.json["partner"].as_str().unwrap().starts_with("rohit"));
    let hid = r.json["history_id"].as_i64().unwrap();
    assert_eq!(r.json["to"], format!("/joy/kept#k{hid}"));
    assert_eq!(t.text(&format!("SELECT strftime('%Y-%m-%d %H:%M', planned_at, 'unixepoch', 'localtime') FROM joy_history WHERE id = {hid}")).await, "2065-11-02 19:00");
    // What goes to WhatsApp is an envelope link, not the date spelled out.
    let token = t.text(&format!("SELECT share_token FROM joy_history WHERE id = {hid}")).await;
    let share = r.json["share_text"].as_str().unwrap();
    assert!(share.starts_with("It's a date, Mon 2 Nov, 7:00 pm! Open the envelope:") && share.ends_with(&format!("/joy/e/{token}")), "{share}");
    assert!(!share.contains("jigsaw"));

    // The calendar link is signed for this viewer, and only for them.
    let ics = r.json["ics_url"].as_str().unwrap();
    let (public_path, rest) = ics.split_once("&exp=").unwrap();
    let (exp, sig) = rest.split_once("&sig=").unwrap();
    assert_eq!(public_path, format!("/api/public/dates/history/{hid}/invite.ics?who=1"));
    // The signature covers the protected-style path; the browser fetches the public one.
    let path = &public_path.replace("/api/public/dates/", "/api/dates/");
    let exp: i64 = exp.parse().unwrap();
    assert!(joy::joy::api::verify(path, exp, sig));
    assert!(!joy::joy::api::verify(&path.replace("who=1", "who=0"), exp, sig), "can't pose as the planner");
    assert!(!joy::joy::api::verify(path, exp + 1, sig));
}

#[tokio::test]
async fn keeping_a_scheduled_date_plans_the_day() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    for (k, v) in [
        ("DATE_DAYS", "mon,tue,wed,thu,fri,sat,sun"),
        ("OFFICE", "19.1741, 72.8580"),
        ("OFFICE_NAME", "the office"),
        ("LATEST_A", "22:00"),
        ("LATEST_A_AT", "19.1646, 72.8493"),
        ("LATEST_A_PLACE", "Goregaon station"),
        ("LATEST_B", "23:00"),
    ] {
        sqlx::query("INSERT INTO joy_settings (couple_id, key, value) VALUES (?, ?, ?)").bind(&couple).bind(k).bind(v).execute(&t.db).await.unwrap();
    }
    t.exec(&format!(
        "INSERT INTO joy_activities (couple_id, title, est_cost, setting, venue, area, lat, lng, duration, energy, hours, minutes, booking, book_ahead_days, cover, bring, station)
         VALUES ('{couple}', 'Coffee by the creek', 800, 'local', 'Creek Cafe', 'Versova', 19.135, 72.815, 'short', 'low', 'mon-sun 00:00-23:59', 90, 'always', 1, 'indoor', 'cash, a book', 'Versova')"
    ))
    .await;
    let cafe = t.id_of(&couple, "Coffee by the creek").await;

    let jar = t.get("/api/dates/jar", &neha).await.json;
    let whens = jar["whens"].as_array().unwrap();
    assert!(whens.len() >= 3, "a few dates to choose from: {whens:?}");
    assert_eq!(whens.iter().filter(|w| w["selected"] == true).count(), 1);
    assert_eq!(jar["froms"].as_array().unwrap().last().unwrap()["value"], "office");
    let when = whens.iter().find(|w| w["label"].as_str().unwrap().ends_with("evening")).expect("a weeknight")["value"].as_str().unwrap().to_string();

    let ok = ids(&t.post("/api/dates/match", &neha, json!({"when": when})).await.json);
    assert!(ok.contains(&cafe), "a café near the office fits an evening");
    let any = ids(&t.post("/api/dates/match", &neha, json!({"when": "any"})).await.json);
    assert!(any.len() >= ok.len());

    t.exec(&format!("UPDATE joy_activities SET archived = 1 WHERE couple_id = '{couple}' AND id != {cafe}")).await;
    let card = t.post("/api/dates/pick", &neha, json!({"when": when})).await.json;
    assert_eq!(drawn(&card), cafe);
    assert_eq!(card["when"], when);
    assert!(card["when_label"].as_str().unwrap().ends_with("evening"));
    assert!(!card["plan_line"].as_str().unwrap().is_empty() && !card["route"].as_array().unwrap().is_empty(), "{card}");

    let kept = t.post(&format!("/api/dates/accept/{cafe}"), &neha, json!({"when": when, "start": "office"})).await.json;
    assert_eq!(kept["done"], true);
    let plan = &kept["plan"];
    assert!(plan.is_object(), "a dated plan comes back: {kept}");
    assert_eq!(plan["sealed"], false);
    assert!(plan["ics_url"].as_str().unwrap().contains("invite.ics?who=1&exp="));
    assert!(!plan["steps"].as_array().unwrap().is_empty());
    let hid = kept["history_ids"].as_str().unwrap();
    assert_eq!(t.scalar(&format!("SELECT planned_at IS NOT NULL FROM joy_history WHERE id = {hid}")).await, 1);
    assert_eq!(t.text(&format!("SELECT day_kind FROM joy_history WHERE id = {hid}")).await, "weeknight");
    let tasks = plan["tasks"].as_array().unwrap();
    assert!(tasks.iter().any(|x| x["task"].as_str().unwrap().starts_with("Book ")), "{plan}");
    assert!(tasks.iter().any(|x| x["task"] == "Bring cash"));
    let mine = tasks.iter().filter(|x| x["mine"] == true && x["done"] == false).count();
    assert_eq!(plan["my_open_tasks"].as_u64().unwrap() as usize, mine);

    // Rohit's jar shows the next plan too, with his own side of the jobs. Today's evening slot may
    // already be behind us when the test runs, so make sure the plan is still to come (within the hour).
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch() + 3600 WHERE id = {hid}")).await;
    let r = t.get("/api/dates/jar", &rohit).await.json;
    assert_eq!(r["next_plan"]["history_id"].as_str().map(str::to_owned).unwrap_or_else(|| r["next_plan"]["history_id"].to_string()), hid);
    assert!(r["nudge"].as_str().unwrap().contains(": Coffee by the creek"), "{}", r["nudge"]);

    // A stale date on an old card plans nothing.
    let id2 = t.id_of(&couple, "Cook together").await;
    t.exec("UPDATE joy_activities SET archived = 0").await;
    t.post(&format!("/api/dates/accept/{id2}"), &neha, json!({"when": "2020-01-01"})).await;
    assert_eq!(t.scalar(&format!("SELECT planned_at IS NULL FROM joy_history WHERE activity_id = {id2}")).await, 1);
}

// ── other couples ─────────────────────────────────────────────────────────

#[tokio::test]
async fn another_couple_cannot_see_or_touch_these_slips() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let (carol, other) = t.loner().await;
    let mine = t.id_of(&couple, "Cook together").await;
    let snapshot = |sql: &'static str| async { t.scalar(sql).await };
    let before = (
        snapshot("SELECT count(*) FROM joy_activities").await,
        snapshot("SELECT count(*) FROM joy_history").await,
        snapshot("SELECT count(*) FROM joy_vetoes").await,
    );

    // Their own lists never show ours.
    let page = t.get("/api/dates/slips", &carol).await.json;
    let seen: Vec<i64> = page["groups"].as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap()).map(|i| i["id"].as_i64().unwrap()).collect();
    assert!(!seen.is_empty() && !seen.contains(&mine));
    assert!(!ids(&t.post("/api/dates/match", &carol, json!({})).await.json).contains(&mine));

    // Reading or changing one of ours: not found.
    let body = json!({"title": "Hijacked", "setting": "local", "duration": "short", "energy": "low"});
    assert_eq!(t.get(&format!("/api/dates/slips/{mine}"), &carol).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.post(&format!("/api/dates/slips/{mine}"), &carol, body).await.status, StatusCode::NOT_FOUND);
    for action in ["archive", "restore", "delete", "unveto"] {
        assert_eq!(t.post(&format!("/api/dates/slips/{mine}/{action}"), &carol, json!({})).await.status, StatusCode::NOT_FOUND, "{action}");
    }
    assert_eq!(t.post(&format!("/api/dates/slips/{mine}/plan"), &carol, json!({"at": "2065-11-02T19:00"})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.post(&format!("/api/dates/accept/{mine}"), &carol, json!({})).await.status, StatusCode::NOT_FOUND);

    // A card that names one of our slips as "current" can't put it back, pass on it or pair it.
    for form in [json!({"current": mine, "reroll": true, "used": 0}), json!({"current": mine, "veto": true})] {
        let r = t.post("/api/dates/pick", &carol, form).await;
        assert_eq!(r.status, StatusCode::OK);
        assert_ne!(r.json["activity"]["id"], mine);
    }
    let theirs = t.id_of(&other, "Dinner at Saltt").await;
    t.post(&format!("/api/dates/accept/{theirs}"), &carol, json!({"with": mine})).await;

    let after = (
        snapshot("SELECT count(*) FROM joy_activities").await,
        snapshot("SELECT count(*) FROM joy_history").await,
        snapshot("SELECT count(*) FROM joy_vetoes").await,
    );
    assert_eq!(after.0, before.0, "nothing deleted or added");
    assert_eq!(after.1, before.1 + 1, "only their own accept");
    assert_eq!(after.2, before.2, "no veto reached our slip");
    assert_eq!(t.text(&format!("SELECT title FROM joy_activities WHERE id = {mine}")).await, "Cook together");
    assert_eq!(t.scalar(&format!("SELECT archived FROM joy_activities WHERE id = {mine}")).await, 0);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE activity_id = {mine}")).await, 0);

    // And they still work for us.
    assert_eq!(t.get(&format!("/api/dates/slips/{mine}"), &rohit).await.status, StatusCode::OK);
}

#[tokio::test]
async fn vetoes_archived_slips_and_put_backs_can_all_be_cleared() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let a = t.scalar(&format!("SELECT min(id) FROM joy_activities WHERE couple_id = '{couple}'")).await;
    let b = a + 1;
    t.exec(&format!("INSERT INTO joy_vetoes (activity_id, person) VALUES ({a}, 0), ({a}, 1), ({b}, 1)")).await;
    t.exec(&format!("UPDATE joy_activities SET archived = 1 WHERE id IN ({a}, {b})")).await;
    // Before joy_peeks, putting a slip back wrote a 'skipped' row into the history, and Kept still
    // lists those old rows in its "put back" footer. Nothing writes them any more.
    t.exec(&format!("INSERT INTO joy_history (couple_id, activity_id, outcome) VALUES ('{couple}', {a}, 'skipped'), ('{couple}', {b}, 'skipped')")).await;
    // A put-back made today is a peek: it never reaches that footer.
    let r = t.post("/api/dates/pick", &rohit, json!({"current": a + 2, "reroll": true, "reason": "not_my_thing"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_peeks").await, 1);
    assert_eq!(t.get("/api/dates/kept", &rohit).await.json["skipped"].as_array().map(Vec::len), Some(2), "only the old rows");

    let r = t.post("/api/dates/slips/vetoes/clear", &neha, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_vetoes").await, 0);

    let r = t.post("/api/dates/slips/restore-all", &rohit, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND archived = 1")).await, 0);

    let r = t.post("/api/dates/putbacks/clear", &rohit, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_history WHERE outcome = 'skipped'").await, 0);
    assert_eq!(t.get("/api/dates/kept", &rohit).await.json["skipped"], json!([]));
    // Clearing the footer is not forgetting: the peek (and the taste it taught) stays.
    assert_eq!(t.scalar("SELECT count(*) FROM joy_peeks").await, 1);
}

// ── a planned date has not happened yet ───────────────────────────────────

async fn done_count(t: &T, couple: &str, id: i64) -> (i64, Option<i64>) {
    let a = joy::joy::db::get(&t.db, couple, id).await.unwrap().unwrap();
    (a.times_done, a.last_done_at)
}

#[tokio::test]
async fn a_date_planned_for_later_is_not_done_until_its_day_has_passed() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let id = t.id_of(&couple, "Cook together").await;
    t.post(&format!("/api/dates/accept/{id}"), &rohit, json!({})).await;
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {id}")).await;

    // Planned three weeks out: not done, but booked, so the draw doesn't hand it out again.
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '+21 days') WHERE id = {hid}")).await;
    let (n, last) = done_count(&t, &couple, id).await;
    assert_eq!(n, 0, "it has not happened");
    assert!(last.is_some_and(|l| l > 0), "but it is booked, so the slip counts as just used");

    // It doesn't teach taste either.
    let tags: Vec<String> = joy::joy::db::get(&t.db, &couple, id).await.unwrap().unwrap().tag_list();
    let taste = joy::joy::api::learned(&t.db, &couple).await.ok().unwrap().taste;
    assert!((taste.factor_for(&joy::joy::taste::features(&tags, "local", "low", 0)) - 1.0).abs() < 1e-9, "a planned date is not a liked one");

    // Once the day has passed it is done.
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '-1 days') WHERE id = {hid}")).await;
    assert_eq!(done_count(&t, &couple, id).await.0, 1);
}

#[tokio::test]
async fn saying_it_did_not_happen_cancels_it_everywhere() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let id = t.id_of(&couple, "Cook together").await;
    t.post(&format!("/api/dates/accept/{id}"), &rohit, json!({})).await;
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {id}")).await;
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '-1 days') WHERE id = {hid}")).await;

    // It shows up as a date to close out, for either of them.
    let jar = t.get("/api/dates/jar", &neha).await;
    assert_eq!(jar.json["to_close"]["id"], hid, "{}", jar.text);

    let r = t.post(&format!("/api/dates/history/{hid}/happened"), &neha, json!({"happened": false})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_history WHERE id = {hid} AND outcome = 'cancelled'")).await, 1);
    assert_eq!(done_count(&t, &couple, id).await, (0, None), "the slip is as if it was never kept");
    assert!(t.get("/api/dates/jar", &rohit).await.json["to_close"].is_null());
    assert!(!t.get("/api/dates/kept", &rohit).await.text.contains(&format!("\"id\":{hid},")), "gone from Kept");
}

#[tokio::test]
async fn confirming_a_date_clears_the_question_and_a_future_one_cannot_be_closed() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let id = t.id_of(&couple, "Cook together").await;
    t.post(&format!("/api/dates/accept/{id}"), &rohit, json!({})).await;
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {id}")).await;

    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '+2 days') WHERE id = {hid}")).await;
    assert!(t.get("/api/dates/jar", &rohit).await.json["to_close"].is_null(), "not yet");
    let r = t.post(&format!("/api/dates/history/{hid}/happened"), &rohit, json!({"happened": true})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "it hasn't happened yet");

    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '-4 hours') WHERE id = {hid}")).await;
    assert_eq!(t.get("/api/dates/jar", &rohit).await.json["to_close"]["id"], hid);
    let r = t.post(&format!("/api/dates/history/{hid}/happened"), &rohit, json!({"happened": true})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(t.get("/api/dates/jar", &rohit).await.json["to_close"].is_null());
    assert_eq!(done_count(&t, &couple, id).await.0, 1);
}

// ── a slip must be drawable to be kept (S4) ───────────────────────────────

#[tokio::test]
async fn an_archived_or_passed_on_slip_cannot_be_kept_or_planned() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let cook = t.id_of(&couple, "Cook together").await;
    let drive = t.id_of(&couple, "Long drive to Lonavala").await;
    t.post(&format!("/api/dates/slips/{cook}/archive"), &rohit, json!({})).await;
    t.post("/api/dates/pick", &neha, json!({"veto": true, "current": drive})).await;

    for id in [cook, drive] {
        let before = t.scalar("SELECT count(*) FROM joy_history WHERE outcome = 'did_it'").await;
        assert_eq!(t.post(&format!("/api/dates/accept/{id}"), &rohit, json!({})).await.status, StatusCode::NOT_FOUND, "accept {id}");
        let plan = t.post(&format!("/api/dates/slips/{id}/plan"), &rohit, json!({"at": "2030-01-01T19:00"})).await;
        assert_eq!(plan.status, StatusCode::NOT_FOUND, "plan {id}: {}", plan.text);
        assert_eq!(t.scalar("SELECT count(*) FROM joy_history WHERE outcome = 'did_it'").await, before);
    }
}

// ── one-off slips stay out of the drawer (S7) ─────────────────────────────

#[tokio::test]
async fn a_hand_added_dates_one_off_slip_is_not_in_the_drawer_and_cannot_be_restored() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let r = t.post("/api/dates/history/custom", &rohit, json!({"title": "Sunset walk", "on": "2026-03-14"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let slip = t.id_of(&couple, "Sunset walk").await;
    let page = t.get("/api/dates/slips", &rohit).await.json;
    assert!(page["archived"].as_array().unwrap().iter().all(|a| a["id"] != slip), "not in the drawer");
    let r = t.post(&format!("/api/dates/slips/{slip}/restore"), &rohit, json!({})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(t.scalar(&format!("SELECT archived FROM joy_activities WHERE id = {slip}")).await, 1);
}

// ── server-side limits (S8) ───────────────────────────────────────────────

#[tokio::test]
async fn slip_text_has_limits_and_energy_is_checked() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let ok = json!({"title": "Sunset", "est_cost": 0, "setting": "local", "duration": "short", "energy": "low"});
    let long = |n: usize| "x".repeat(n);
    let tags = (0..13).map(|i| format!("t{i}")).collect::<Vec<_>>().join(",");
    for (field, value, msg) in [
        ("title", json!(long(121)), "name"),
        ("venue", json!(long(121)), "place"),
        ("area", json!(long(121)), "area"),
        ("notes", json!(long(2001)), "notes"),
        ("tags", json!(tags), "tags"),
        ("tags", json!(long(25)), "tags"),
        ("energy", json!("hyper"), "energy"),
    ] {
        let mut b = ok.clone();
        b[field] = value;
        let r = t.post("/api/dates/slips", &rohit, b).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{field}: {}", r.text);
        assert!(r.json["error"].as_str().unwrap().to_lowercase().contains(msg), "{field}: {}", r.text);
    }
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Sunset'")).await, 0);
    let mut b = ok.clone();
    b["title"] = json!(long(120));
    b["tags"] = json!((0..12).map(|i| format!("tag{i}")).collect::<Vec<_>>().join(","));
    assert_eq!(t.post("/api/dates/slips", &rohit, b).await.status, StatusCode::OK, "right at the limits is fine");
}

// ── bringing a slip back only takes back your own pass (S10) ──────────────

#[tokio::test]
async fn bringing_a_slip_back_clears_only_your_own_pass() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let drive = t.id_of(&couple, "Long drive to Lonavala").await;
    t.post("/api/dates/pick", &rohit, json!({"veto": true, "current": drive})).await;
    t.post("/api/dates/pick", &neha, json!({"veto": true, "current": drive})).await;
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_vetoes WHERE activity_id = {drive}")).await, 2);

    t.post(&format!("/api/dates/slips/{drive}/unveto"), &rohit, json!({})).await;
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_vetoes WHERE activity_id = {drive}")).await, 1, "Neha's pass stays");
    assert!(!ids(&t.post("/api/dates/match", &neha, json!({})).await.json).contains(&drive), "still out of the draw");

    t.post(&format!("/api/dates/slips/{drive}/unveto"), &neha, json!({})).await;
    assert!(ids(&t.post("/api/dates/match", &neha, json!({})).await.json).contains(&drive), "back once nobody has passed");
}

// ── the same idea twice (S17) ─────────────────────────────────────────────

#[tokio::test]
async fn writing_the_same_idea_twice_asks_first() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let body = |title: &str| json!({"title": title, "est_cost": 100, "setting": "local", "duration": "short", "energy": "low"});
    assert_eq!(t.post("/api/dates/slips", &rohit, body("Sunset at Carter Road")).await.status, StatusCode::OK);
    // Same words, different case and spacing.
    let r = t.post("/api/dates/slips", &rohit, body("  sunset  at CARTER road ")).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert!(r.json["error"].as_str().unwrap().contains("already in the jar"), "{}", r.text);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND lower(title) = 'sunset at carter road'")).await, 1);

    // Saying "save anyway" saves it.
    let mut again = body("Sunset at Carter Road");
    again["allow_duplicate"] = json!(true);
    assert_eq!(t.post("/api/dates/slips", &rohit, again).await.status, StatusCode::OK);
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND lower(title) = 'sunset at carter road'")).await, 2);

    // Editing a slip does not collide with itself, and an archived one does not count.
    let first = t.scalar(&format!("SELECT min(id) FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Sunset at Carter Road'")).await;
    assert_eq!(t.post(&format!("/api/dates/slips/{first}"), &rohit, body("Sunset at Carter Road")).await.status, StatusCode::UNPROCESSABLE_ENTITY, "the other copy is still there");
    t.post(&format!("/api/dates/slips/{first}/archive"), &rohit, json!({})).await;
    let second = t.scalar(&format!("SELECT max(id) FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Sunset at Carter Road'")).await;
    assert_eq!(t.post(&format!("/api/dates/slips/{second}"), &rohit, body("Sunset at Carter Road")).await.status, StatusCode::OK, "no other active copy");
}

// ── a saved slip fills its own blanks (S16) ───────────────────────────────

#[tokio::test]
async fn saving_a_slip_fills_what_it_can_and_says_so() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let r = t
        .post(
            "/api/dates/slips",
            &rohit,
            json!({"title": "Museum morning", "est_cost": 200, "setting": "local", "duration": "short", "energy": "low",
                   "hours": "wed-sun 09:00-17:30"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let filled = r.json["filled"].as_array().unwrap();
    assert_eq!(filled.len(), 1, "{}", r.text);
    assert_eq!(filled[0], "Closed Mon, Tue (worked out from the hours)");
    assert_eq!(t.text(&format!("SELECT closed_days FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Museum morning'")).await, "mon,tue");

    // What a person typed is never overwritten, and nothing filled means no note.
    let r = t
        .post(
            "/api/dates/slips",
            &rohit,
            json!({"title": "Quiet museum", "est_cost": 200, "setting": "local", "duration": "short", "energy": "low",
                   "hours": "wed-sun 09:00-17:30", "closed": ["fri"]}),
        )
        .await;
    assert!(r.json.get("filled").is_none_or(|f| f.as_array().unwrap().is_empty()), "{}", r.text);
    assert_eq!(t.text(&format!("SELECT closed_days FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Quiet museum'")).await, "fri");
}

#[tokio::test]
async fn the_pick_card_says_why_this_slip() {
    let t = setup().await;
    let (rohit, _, _) = t.couple().await;
    let card = t.post("/api/dates/pick", &rohit, json!({"budget": 100000})).await;
    let why: Vec<&str> = card.json["why"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert!(why.iter().any(|w| w.starts_with("Fits ") || *w == "Free"), "{why:?}");
    assert!(why.contains(&"Never done"), "a fresh jar has never done anything: {why:?}");
}

#[tokio::test]
async fn the_pick_card_shows_the_date_budget_left() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let none = t.post("/api/dates/pick", &rohit, json!({})).await;
    assert_eq!(none.json["budget_note"], "", "no budget set, no note");
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{couple}', 'monthly_budget', '200000')")).await;
    let card = t.post("/api/dates/pick", &rohit, json!({})).await;
    let note = card.json["budget_note"].as_str().unwrap();
    assert!(note.contains("₹2,000 left") || note.contains("over this month"), "{note}");
}

// ── envelope links expire and can be stopped (S9) ─────────────────────────

#[tokio::test]
async fn envelope_links_expire_can_be_stopped_and_do_not_outlive_their_slip() {
    async fn status(t: &T, tok: &str) -> StatusCode {
        t.call(Method::GET, &format!("/api/public/dates/e/{tok}"), None, None).await.status
    }
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    // A slip shared from the draw.
    let card = t.post("/api/dates/pick", &rohit, json!({})).await;
    let slip = drawn(&card.json);
    let tok = t.text(&format!("SELECT share_token FROM joy_activities WHERE id = {slip}")).await;
    let exp = t.scalar(&format!("SELECT share_expires_at FROM joy_activities WHERE id = {slip}")).await;
    let now = t.scalar("SELECT unixepoch()").await;
    assert!((now + 29 * 86_400..=now + 31 * 86_400).contains(&exp), "about 30 days: {}", exp - now);
    assert_eq!(status(&t, &tok).await, StatusCode::OK);

    // Past its date the link is gone; sharing it again brings the same link back to life.
    t.exec(&format!("UPDATE joy_activities SET share_expires_at = unixepoch() - 5 WHERE id = {slip}")).await;
    assert_eq!(status(&t, &tok).await, StatusCode::NOT_FOUND);
    joy::joy::db::slip_token(&t.db, &couple, slip).await.unwrap();
    assert_eq!(status(&t, &tok).await, StatusCode::OK, "sharing again renews it");

    // "Stop sharing" ends it for good; a new share makes a new link.
    let r = t.post(&format!("/api/dates/slips/{slip}/unshare"), &rohit, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(status(&t, &tok).await, StatusCode::NOT_FOUND);
    let fresh = joy::joy::db::slip_token(&t.db, &couple, slip).await.unwrap();
    assert_ne!(fresh, tok);

    // An archived slip's envelope does not open.
    t.post(&format!("/api/dates/slips/{slip}/archive"), &rohit, json!({})).await;
    assert_eq!(status(&t, &fresh).await, StatusCode::NOT_FOUND);

    // A kept date's link lasts until a week after the day.
    let cook = t.id_of(&couple, "Cook together").await;
    t.post(&format!("/api/dates/accept/{cook}"), &rohit, json!({})).await;
    let hid = t.scalar(&format!("SELECT max(id) FROM joy_history WHERE activity_id = {cook}")).await;
    t.exec(&format!("UPDATE joy_history SET planned_at = unixepoch('now', '+2 days') WHERE id = {hid}")).await;
    let dtok = joy::joy::db::date_token(&t.db, &couple, hid).await.unwrap();
    let dexp = t.scalar(&format!("SELECT share_expires_at FROM joy_history WHERE id = {hid}")).await;
    assert!((now + 8 * 86_400..=now + 10 * 86_400).contains(&dexp), "two days out plus a week: {}", dexp - now);
    assert_eq!(status(&t, &dtok).await, StatusCode::OK);
    t.post(&format!("/api/dates/history/{hid}/unshare"), &rohit, json!({})).await;
    assert_eq!(status(&t, &dtok).await, StatusCode::NOT_FOUND);
}

// ── a slip can carry a link, and says when it was last checked (S13) ──────

#[tokio::test]
async fn a_slip_keeps_its_link_and_the_day_it_was_last_checked() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let body = |url: &str| json!({"title": "Pottery class", "est_cost": 900, "setting": "local", "duration": "short", "energy": "low", "url": url});

    for bad in ["javascript:alert(1)", "not a link", "ftp://x.example/menu"] {
        let r = t.post("/api/dates/slips", &rohit, body(bad)).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert!(r.json["error"].as_str().unwrap().contains("link"), "{}", r.text);
    }
    let r = t.post("/api/dates/slips", &rohit, body(&format!("https://example.com/book/{}", "a".repeat(400)))).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "too long");

    let ok = t.post("/api/dates/slips", &rohit, body("  https://example.com/book  ")).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    let id = t.id_of(&couple, "Pottery class").await;
    assert_eq!(t.text(&format!("SELECT url FROM joy_activities WHERE id = {id}")).await, "https://example.com/book");
    let now = t.scalar("SELECT unixepoch()").await;
    let verified = t.scalar(&format!("SELECT verified_at FROM joy_activities WHERE id = {id}")).await;
    assert!((now - 5..=now + 5).contains(&verified), "saving it counts as checking it");

    // The edit form and the list show both.
    let edit = t.get(&format!("/api/dates/slips/{id}"), &rohit).await.json;
    assert_eq!(edit["url"], "https://example.com/book");
    t.exec(&format!("UPDATE joy_activities SET verified_at = unixepoch() - 240 * 86400 WHERE id = {id}")).await;
    let page = t.get("/api/dates/slips", &rohit).await.json;
    let item = page["groups"].as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap()).find(|i| i["id"] == id).unwrap();
    assert_eq!(item["url"], "https://example.com/book");
    assert_eq!(item["checked"], "Checked 8 months ago");
    // Starter slips were never checked by us: no claim either way.
    let seeded = t.id_of(&couple, "Cook together").await;
    let s = page["groups"].as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap()).find(|i| i["id"] == seeded).unwrap();
    assert_eq!(s["checked"], "");
}

// ── quiet "want / fine / no" marks (E2) ───────────────────────────────────

fn slip_item(page: &Value, id: i64) -> Value {
    page["groups"].as_array().unwrap().iter().flat_map(|g| g["items"].as_array().unwrap()).find(|i| i["id"] == id).unwrap().clone()
}

#[tokio::test]
async fn a_quiet_mark_is_only_ever_shown_to_whoever_made_it_until_you_both_want_it() {
    let t = setup().await;
    let (rohit, neha, couple) = t.couple().await;
    let cook = t.id_of(&couple, "Cook together").await;
    let url = format!("/api/dates/slips/{cook}/want");

    // Rohit wants it. Neha sees nothing about that.
    assert_eq!(t.post(&url, &rohit, json!({"level": "want"})).await.status, StatusCode::OK);
    assert_eq!(slip_item(&t.get("/api/dates/slips", &rohit).await.json, cook)["my_want"], "want");
    let hers = slip_item(&t.get("/api/dates/slips", &neha).await.json, cook);
    assert_eq!((hers["my_want"].as_str(), hers["both_want"].as_bool()), (Some(""), Some(false)), "{hers}");

    // Neha says no: Rohit still learns nothing of it, anywhere.
    t.post(&url, &neha, json!({"level": "no"})).await;
    let his = t.get("/api/dates/slips", &rohit).await;
    let item = slip_item(&his.json, cook);
    assert_eq!((item["my_want"].as_str(), item["both_want"].as_bool()), (Some("want"), Some(false)));
    assert!(!his.text.contains("\"no\""), "her no is not in his page");
    let export = t.get("/api/export", &rohit).await;
    let mine: Vec<&Value> = export.json["data"]["dates"]["wants"].as_array().unwrap().iter().collect();
    assert!(mine.iter().all(|w| w["person"] == 0), "his export holds only his own marks: {mine:?}");

    // She changes her mind to want: now it is a mutual want, and both are told so.
    t.post(&url, &neha, json!({"level": "want"})).await;
    for who in [&rohit, &neha] {
        assert_eq!(slip_item(&t.get("/api/dates/slips", who).await.json, cook)["both_want"], true);
    }

    // Taking a mark back, a bad level, and a slip that is not ours.
    assert_eq!(t.post(&url, &neha, json!({"level": ""})).await.status, StatusCode::OK);
    assert_eq!(slip_item(&t.get("/api/dates/slips", &neha).await.json, cook)["my_want"], "");
    assert_eq!(t.post(&url, &neha, json!({"level": "adore"})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let (loner, _) = t.loner().await;
    assert_eq!(t.post(&url, &loner, json!({"level": "want"})).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn tags_are_saved_in_the_jars_own_words() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let r = t
        .post("/api/dates/slips", &rohit, json!({"title": "Pottery night", "est_cost": 800, "setting": "local", "duration": "short", "energy": "low", "tags": "Cosy, Food, pottery, cozy"}))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.text(&format!("SELECT tags FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Pottery night'")).await, "cozy,foodie,pottery");
}

// ── starter packs (S12) ───────────────────────────────────────────────────

#[tokio::test]
async fn a_couple_can_start_empty_and_choose_starter_packs() {
    let t = setup().await;
    let a = t.user("packa").await;
    assert!(t.post("/api/couple/create", &a, json!({"packs": []})).await.status.is_success());
    let couple = t.text("SELECT couple_id FROM couples ORDER BY created_at DESC, rowid DESC LIMIT 1").await;
    let count = || async { t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}'")).await };
    assert_eq!(count().await, 0, "nothing the couple did not choose");

    let packs = t.get("/api/dates/packs", &a).await.json;
    let keys: Vec<&str> = packs.as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["home", "apart", "together", "mumbai"]);
    assert!(packs.as_array().unwrap().iter().all(|p| p["added"] == 0 && p["total"].as_i64().unwrap() > 0));

    let r = t.post("/api/dates/packs/add", &a, json!({"pack": "home"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let added = r.json["added"].as_i64().unwrap();
    assert!(added > 0);
    assert_eq!(count().await, added);
    assert_eq!(t.post("/api/dates/packs/add", &a, json!({"pack": "home"})).await.json["added"], 0, "again adds nothing");
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM joy_activities WHERE couple_id = '{couple}' AND starter = 1")).await, added);
    let after = t.get("/api/dates/packs", &a).await.json;
    assert_eq!(after[0]["added"].as_i64().unwrap(), added);
    assert_eq!(t.post("/api/dates/packs/add", &a, json!({"pack": "moon"})).await.status, StatusCode::NOT_FOUND);

    // Slips the couple writes are not marked as starters; unknown packs at creation are refused.
    t.post("/api/dates/slips", &a, json!({"title": "Our own idea", "est_cost": 0, "setting": "home", "duration": "short", "energy": "low"})).await;
    assert_eq!(t.scalar(&format!("SELECT starter FROM joy_activities WHERE couple_id = '{couple}' AND title = 'Our own idea'")).await, 0);
    let b = t.user("packb").await;
    assert_eq!(t.post("/api/couple/create", &b, json!({"packs": ["nope"]})).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn every_draw_logs_the_chance_the_shown_slip_had() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    assert_eq!(t.scalar("SELECT count(*) FROM joy_draws").await, 0);
    let first = drawn(&t.post("/api/dates/pick", &rohit, json!({})).await.json);
    let rows: Vec<(i64, i64, f64, i64)> = sqlx::query_as("SELECT activity_id, who, probability, pool_size FROM joy_draws WHERE couple_id = ? ORDER BY id")
        .bind(&couple)
        .fetch_all(&t.db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "one row per slip shown");
    let (shown, who, p, pool) = rows[0];
    assert_eq!(shown, first);
    assert!((0..=1).contains(&who));
    assert!(p > 0.0 && p <= 1.0, "{p}");
    assert!(pool >= 1 && p >= 1.0 / (pool as f64) / 20.0, "a chance of {p} in a pool of {pool}");

    // A put-back draws again: the next row is for the new slip, and the pool shrinks by one.
    let r = t.post("/api/dates/pick", &rohit, json!({"current": first, "reroll": true, "excluded": [first]})).await;
    let second = drawn(&r.json);
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT activity_id, pool_size FROM joy_draws WHERE couple_id = ? ORDER BY id").bind(&couple).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].0, second);
    assert_eq!(rows[1].1, pool - 1);
}

#[tokio::test]
async fn a_draw_with_nothing_to_show_logs_nothing() {
    let t = setup().await;
    let (rohit, _, _) = t.couple().await;
    let r = t.post("/api/dates/pick", &rohit, json!({"tag": "zzz-no-such-tag"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(t.scalar("SELECT count(*) FROM joy_draws").await, 0);
}

#[tokio::test]
async fn the_spends_of_a_planned_date_go_with_it_and_the_mornings_do_not() {
    let t = setup().await;
    let (rohit, _, couple) = t.couple().await;
    let id = t.id_of(&couple, PLAY).await;
    let today = joy::handlers::common::today_local();
    let r = t.post(&format!("/api/dates/slips/{id}/plan"), &rohit, json!({"at": format!("{today}T19:00"), "cost": "1200"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let spend = |rs: &str, at: &str, merchant: &str| {
        json!({"text": format!("Spent Rs.{rs} On HDFC Bank Card 1234 At {merchant} On {today}:{at} Not You? Call 18002586161")})
    };
    let txn = |r: Res| r.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    let lunch = txn(t.post("/api/ingest/parse", &rohit, spend("280.00", "13:05:12", "SWIGGY")).await);
    let cab = txn(t.post("/api/ingest/parse", &rohit, spend("240.00", "18:20:00", "UBER INDIA")).await);
    let dinner = txn(t.post("/api/ingest/parse", &rohit, spend("2300.00", "19:52:12", "PRITHVI CAFE")).await);
    let phone = txn(t.post("/api/ingest/parse", &rohit, spend("32999.00", "20:30:00", "CROMA RETAIL")).await);
    let cat = |id: &str| {
        let db = t.db.clone();
        let id = id.to_string();
        async move { sqlx::query_scalar::<_, String>("SELECT category FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&db).await.unwrap() }
    };
    assert_eq!(cat(&lunch).await, "food", "the morning's lunch is personal");
    assert_eq!(cat(&cab).await, "date_travel", "the ride there is date travel");
    assert_eq!(cat(&dinner).await, "dates");
    assert_eq!(cat(&phone).await, "shopping", "a phone bought that evening is not the date");
    assert_eq!(t.scalar(&format!("SELECT actual_cost FROM joy_history WHERE activity_id = {id}")).await, 254_000);
}

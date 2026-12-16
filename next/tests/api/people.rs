//! People through the API (Stage 4 Task 6). The app clock is Wednesday 2026-12-16, 10:00 in India.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

const WED: OffsetDateTime = datetime!(2026-12-16 04:30:00 UTC);

async fn app_at_wed() -> TestApp {
    app_with(|s| s.at(WED), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("people{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = post_as(t, s, path, body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{path} {body}: {}", r.text);
    r.json
}

/// Adds Friend A (every 30 days) and returns the new person's id.
async fn add(t: &TestApp, s: &Session, name: &str, every: Value) -> String {
    let out = ok(t, s, "/api/people/create", json!({"name": name, "every_days": every})).await;
    out["people"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap()["person_id"].as_str().unwrap().to_string()
}

fn row<'a>(list: &'a Value, id: &str) -> &'a Value {
    list["people"].as_array().unwrap().iter().find(|p| p["person_id"] == id).unwrap_or_else(|| panic!("no {id} in {list}"))
}

#[tokio::test]
async fn one_tap_logs_a_catch_up() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    // Added today with a 30-day cadence and no catch-up: due in 30 days, so Ok.
    let list = get_as(&t, &s, "/api/people").await.json;
    assert_eq!(row(&list, &id)["status"], "ok");
    // Backdate the person so they are overdue, then one tap.
    t.exec(&format!("UPDATE people SET created_at = '2026-10-01T00:00:00Z', last_contact_on = '2026-10-01' WHERE person_id = '{id}'")).await;
    let list = get_as(&t, &s, "/api/people").await.json;
    assert_eq!(row(&list, &id)["status"], "overdue");
    let after = ok(&t, &s, "/api/people/caught-up", json!({"person_id": id})).await;
    let r = row(&after, &id);
    assert_eq!((r["status"].as_str(), r["last_contact_on"].as_str(), r["due_in_days"].as_i64()), (Some("ok"), Some("2026-12-16"), Some(30)));
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{id}'")).await, 1);
}

#[tokio::test]
async fn undo_restores_the_last_catch_up() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-01"})).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-10"})).await;
    let detail = get_as(&t, &s, &format!("/api/people/{id}")).await.json;
    assert_eq!(detail["person"]["last_contact_on"], "2026-12-10");
    let newest = detail["catch_ups"].as_array().unwrap().iter().find(|c| c["on_day"] == "2026-12-10").unwrap()["catch_up_id"].clone();
    let after = ok(&t, &s, "/api/people/caught-up/undo", json!({"catch_up_id": newest})).await;
    assert_eq!(row(&after, &id)["last_contact_on"], "2026-12-01");
    // A day in the future is refused.
    let r = post_as(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-17"})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("on")));
}

#[tokio::test]
async fn followup_due_is_a_nudge_until_done() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", Value::Null).await;
    let detail = ok(&t, &s, "/api/people/followups/create", json!({"person_id": id, "text": "send the photos", "due_on": "2026-12-16"})).await;
    let fid = detail["followups"][0]["followup_id"].as_str().unwrap().to_string();
    let list = get_as(&t, &s, "/api/people").await.json;
    assert_eq!(list["nudge"]["text"], "Follow up with Friend A: send the photos");
    assert_eq!(list["counts"]["followups_due"], 1);
    ok(&t, &s, "/api/people/followups/done", json!({"followup_id": fid})).await;
    assert_eq!(get_as(&t, &s, "/api/people").await.json["nudge"], Value::Null);
    let back = ok(&t, &s, "/api/people/followups/undo", json!({"followup_id": fid})).await;
    assert_eq!(back["followups"][0]["done_on"], Value::Null);
    ok(&t, &s, "/api/people/followups/delete", json!({"followup_id": fid})).await;
    assert_eq!(get_as(&t, &s, &format!("/api/people/{id}")).await.json["followups"], json!([]));
}

#[tokio::test]
async fn impossible_day_is_422() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", Value::Null).await;
    let r = post_as(&t, &s, "/api/people/dates/create", json!({"person_id": id, "kind": "birthday", "month": 2, "day": 30})).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("day")));
    let r = post_as(&t, &s, "/api/people/dates/create", json!({"person_id": id, "kind": "birthday", "month": 2, "day": 29})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["dates"][0]["next_on"], "2027-02-28");
}

#[tokio::test]
async fn names_and_cadence_are_checked() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    for (body, field) in [
        (json!({"name": "", "every_days": null}), "name"),
        (json!({"name": "x".repeat(81), "every_days": null}), "name"),
        (json!({"name": "Friend A", "every_days": 6}), "every_days"),
        (json!({"name": "Friend A", "every_days": 366}), "every_days"),
    ] {
        let r = post_as(&t, &s, "/api/people/create", body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}");
    }
}

#[tokio::test]
async fn facts_and_archive() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    let d = ok(&t, &s, "/api/people/facts/create", json!({"person_id": id, "text": "likes tea"})).await;
    let fid = d["facts"][0]["fact_id"].clone();
    ok(&t, &s, "/api/people/facts/delete", json!({"fact_id": fid})).await;
    assert_eq!(get_as(&t, &s, &format!("/api/people/{id}")).await.json["facts"], json!([]));
    let l = ok(&t, &s, "/api/people/archive", json!({"person_id": id})).await;
    assert_eq!(row(&l, &id)["archived"], true);
    let l = ok(&t, &s, "/api/people/unarchive", json!({"person_id": id})).await;
    assert_eq!(row(&l, &id)["archived"], false);
    let l = ok(&t, &s, "/api/people/update", json!({"person_id": id, "name": "Friend B", "every_days": 14})).await;
    assert_eq!((row(&l, &id)["name"].as_str(), row(&l, &id)["every_days"].as_i64()), (Some("Friend B"), Some(14)));
}

#[tokio::test]
async fn partner_sees_none_of_it() {
    let t = app_at_wed().await;
    let a = person(&t).await;
    let b = person(&t).await;
    let id = add(&t, &a, "Friend A", json!(30)).await;
    ok(&t, &a, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-10"})).await;
    ok(&t, &a, "/api/people/dates/create", json!({"person_id": id, "kind": "birthday", "month": 3, "day": 4})).await;
    ok(&t, &a, "/api/people/facts/create", json!({"person_id": id, "text": "likes tea"})).await;
    ok(&t, &a, "/api/people/followups/create", json!({"person_id": id, "text": "send the photos"})).await;
    let one = |sql: String| {
        let db = t.db.clone();
        async move { sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql)).fetch_one(&db).await.unwrap() }
    };
    let catch_up_id = one(format!("SELECT catch_up_id FROM catch_ups WHERE person_id = '{id}'")).await;
    let date_id = one(format!("SELECT date_id FROM person_dates WHERE person_id = '{id}'")).await;
    let fact_id = one(format!("SELECT fact_id FROM person_facts WHERE person_id = '{id}'")).await;
    let followup_id = one(format!("SELECT followup_id FROM followups WHERE person_id = '{id}'")).await;
    // A's follow-up is done, so its undo has something to undo.
    ok(&t, &a, "/api/people/followups/done", json!({"followup_id": followup_id})).await;
    let before = [
        t.scalar(&format!("SELECT COUNT(*) FROM people WHERE person_id = '{id}' AND name = 'Friend A' AND every_days = 30 AND archived = 0")).await,
        t.scalar("SELECT COUNT(*) FROM catch_ups").await,
        t.scalar("SELECT COUNT(*) FROM person_dates WHERE month = 3 AND day = 4").await,
        t.scalar("SELECT COUNT(*) FROM person_facts").await,
        t.scalar("SELECT COUNT(*) FROM followups WHERE done_on IS NOT NULL").await,
    ];
    assert_eq!(get_as(&t, &b, "/api/people").await.json["people"], json!([]));
    assert_eq!(get_as(&t, &b, &format!("/api/people/{id}")).await.status, StatusCode::NOT_FOUND);
    for (path, body) in [
        ("/api/people/update", json!({"person_id": id, "name": "X", "every_days": null})),
        ("/api/people/archive", json!({"person_id": id})),
        ("/api/people/unarchive", json!({"person_id": id})),
        ("/api/people/caught-up", json!({"person_id": id})),
        ("/api/people/caught-up/undo", json!({"catch_up_id": catch_up_id})),
        ("/api/people/dates/create", json!({"person_id": id, "kind": "birthday", "month": 1, "day": 1})),
        ("/api/people/dates/update", json!({"date_id": date_id, "kind": "birthday", "month": 1, "day": 1})),
        ("/api/people/dates/delete", json!({"date_id": date_id})),
        ("/api/people/facts/create", json!({"person_id": id, "text": "x"})),
        ("/api/people/facts/delete", json!({"fact_id": fact_id})),
        ("/api/people/followups/create", json!({"person_id": id, "text": "x"})),
        ("/api/people/followups/done", json!({"followup_id": followup_id})),
        ("/api/people/followups/undo", json!({"followup_id": followup_id})),
        ("/api/people/followups/delete", json!({"followup_id": followup_id})),
    ] {
        let r = post_as(&t, &b, path, body).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{path}: {}", r.text);
    }
    // Nothing of A's changed.
    let after = [
        t.scalar(&format!("SELECT COUNT(*) FROM people WHERE person_id = '{id}' AND name = 'Friend A' AND every_days = 30 AND archived = 0")).await,
        t.scalar("SELECT COUNT(*) FROM catch_ups").await,
        t.scalar("SELECT COUNT(*) FROM person_dates WHERE month = 3 AND day = 4").await,
        t.scalar("SELECT COUNT(*) FROM person_facts").await,
        t.scalar("SELECT COUNT(*) FROM followups WHERE done_on IS NOT NULL").await,
    ];
    assert_eq!(before, after);
    assert_eq!(before, [1, 1, 1, 1, 1]);
}

#[tokio::test]
async fn same_catch_up_twice_with_one_key_is_one() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    for _ in 0..2 {
        let r = t.call(Method::POST, "/api/people/caught-up", &[("authorization", &s.bearer()), ("idempotency-key", "tap-1")], Some(json!({"person_id": id}))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    }
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{id}'")).await, 1);
}

/// Production already ran the import, so a migration gives every person with a last_contact_on a
/// catch-up row for it: then an undo, which recomputes from the rows, keeps the imported day.
#[tokio::test]
async fn an_imported_last_contact_survives_an_undo() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    // As the import left it: a day, and no catch-up row behind it.
    t.exec(&format!("UPDATE people SET last_contact_on = '2026-12-03' WHERE person_id = '{id}'")).await;
    sqlx::raw_sql(include_str!("../../migrations/20270101000018_people_last_contact_rows.sql")).execute(&t.db).await.unwrap();
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{id}' AND on_day = '2026-12-03'")).await, 1);
    // Running it again adds nothing.
    sqlx::raw_sql(include_str!("../../migrations/20270101000018_people_last_contact_rows.sql")).execute(&t.db).await.unwrap();
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{id}'")).await, 1);
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-12"})).await;
    let detail = get_as(&t, &s, &format!("/api/people/{id}")).await.json;
    assert_eq!(detail["person"]["last_contact_on"], "2026-12-12");
    let newest = detail["catch_ups"][0]["catch_up_id"].clone();
    let after = ok(&t, &s, "/api/people/caught-up/undo", json!({"catch_up_id": newest})).await;
    assert_eq!(row(&after, &id)["last_contact_on"], "2026-12-03");
    // A person who was never caught up stays that way.
    let other = add(&t, &s, "Friend B", Value::Null).await;
    sqlx::raw_sql(include_str!("../../migrations/20270101000018_people_last_contact_rows.sql")).execute(&t.db).await.unwrap();
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{other}'")).await, 0);
}

/// An earlier catch-up never moves a newer last_contact_on back, and undoing a catch-up that was
/// not the latest leaves it.
#[tokio::test]
async fn last_contact_is_exactly_the_latest_catch_up() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-10"})).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-01"})).await;
    let detail = get_as(&t, &s, &format!("/api/people/{id}")).await.json;
    assert_eq!(detail["person"]["last_contact_on"], "2026-12-10");
    let older = detail["catch_ups"].as_array().unwrap().iter().find(|c| c["on_day"] == "2026-12-01").unwrap()["catch_up_id"].clone();
    let after = ok(&t, &s, "/api/people/caught-up/undo", json!({"catch_up_id": older})).await;
    assert_eq!(row(&after, &id)["last_contact_on"], "2026-12-10");
}

/// A catch-up can say how (a call, a message, met up, a visit, coffee or a meal, other), cost
/// something (rupees typed, kept as paise) and carry a note. The one tap still works without them.
#[tokio::test]
async fn a_catch_up_keeps_its_kind_cost_and_note() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let id = add(&t, &s, "Friend A", json!(30)).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id, "on": "2026-12-12", "kind": "meal", "cost": "₹1,250.50", "note": "  dosa place  "})).await;
    ok(&t, &s, "/api/people/caught-up", json!({"person_id": id})).await;
    let detail = get_as(&t, &s, &format!("/api/people/{id}")).await.json;
    let cs = detail["catch_ups"].as_array().unwrap();
    assert_eq!(cs.len(), 2);
    assert_eq!((cs[0]["on_day"].as_str(), &cs[0]["kind"], &cs[0]["cost_paise"], cs[0]["note"].as_str()), (Some("2026-12-16"), &Value::Null, &Value::Null, Some("")));
    assert_eq!((cs[1]["kind"].as_str(), cs[1]["cost_paise"].as_i64(), cs[1]["note"].as_str()), (Some("meal"), Some(125_050), Some("dosa place")));
    for (body, field) in [
        (json!({"person_id": id, "kind": "telepathy"}), "kind"),
        (json!({"person_id": id, "kind": "call", "cost": "abc"}), "cost"),
        (json!({"person_id": id, "kind": "call", "cost": "0"}), "cost"),
        (json!({"person_id": id, "note": "x".repeat(401)}), "note"),
    ] {
        let r = post_as(&t, &s, "/api/people/caught-up", body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}: {}", r.text);
    }
    assert_eq!(t.scalar(&format!("SELECT COUNT(*) FROM catch_ups WHERE person_id = '{id}'")).await, 2);
}

/// A person has a circle (family, close friends, friends, work, other; other when left out) and a
/// note. An update that leaves them out keeps what was there.
#[tokio::test]
async fn a_person_has_a_circle_and_a_note() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let plain = add(&t, &s, "Friend A", Value::Null).await;
    let l = get_as(&t, &s, "/api/people").await.json;
    assert_eq!((row(&l, &plain)["circle"].as_str(), row(&l, &plain)["note"].as_str()), (Some("other"), Some("")));
    let l = ok(&t, &s, "/api/people/create", json!({"name": "Friend B", "every_days": 30, "circle": "family", "note": "  Mum's side  "})).await;
    let b = l["people"].as_array().unwrap().iter().find(|p| p["name"] == "Friend B").unwrap().clone();
    assert_eq!((b["circle"].as_str(), b["note"].as_str()), (Some("family"), Some("Mum's side")));
    let id = b["person_id"].as_str().unwrap().to_string();
    let l = ok(&t, &s, "/api/people/update", json!({"person_id": id, "name": "Friend B", "every_days": 30, "circle": "work", "note": ""})).await;
    assert_eq!((row(&l, &id)["circle"].as_str(), row(&l, &id)["note"].as_str()), (Some("work"), Some("")));
    let l = ok(&t, &s, "/api/people/update", json!({"person_id": id, "name": "Friend C", "every_days": 30})).await;
    assert_eq!((row(&l, &id)["name"].as_str(), row(&l, &id)["circle"].as_str()), (Some("Friend C"), Some("work")));
    for (path, body, field) in [
        ("/api/people/create", json!({"name": "X", "every_days": null, "circle": "pets"}), "circle"),
        ("/api/people/update", json!({"person_id": id, "name": "X", "every_days": null, "circle": "pets"}), "circle"),
        ("/api/people/create", json!({"name": "X", "every_days": null, "note": "x".repeat(401)}), "note"),
    ] {
        let r = post_as(&t, &s, path, body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}: {}", r.text);
    }
}

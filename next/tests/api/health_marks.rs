//! Health readings through the API (Stage 4 Task 7). The app clock is Wednesday 2026-12-16, 10:00 in India.
//! (`health.rs` is the liveness tests.)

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
    real.sign_up(&format!("health{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

#[tokio::test]
async fn add_and_read_back() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    let first = get_as(&t, &s, "/api/health").await.json;
    assert_eq!(first["due"], "Add your weight and waist to start");
    for (kind, on, value) in [("weight", "2026-09-13", "70.5"), ("weight", "2026-12-01", "69"), ("waist", "2026-12-01", "82.5")] {
        let r = post_as(&t, &s, "/api/health/add", json!({"kind": kind, "measured_on": on, "value": value})).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    }
    let r = post_as(&t, &s, "/api/health/add", json!({"kind": "checkup", "measured_on": "2026-11-02", "note": "all fine"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let h = get_as(&t, &s, "/api/health").await.json;
    assert_eq!(h["weight"], json!([{"mark_id": h["weight"][0]["mark_id"], "on": "2026-09-13", "value_x10": 705}, {"mark_id": h["weight"][1]["mark_id"], "on": "2026-12-01", "value_x10": 690}]));
    assert_eq!(h["waist"], json!([{"mark_id": h["waist"][0]["mark_id"], "on": "2026-12-01", "value_x10": 825}]));
    assert!(h["weight"][0]["mark_id"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(h["last_checkup"], "2026-11-02");
    assert_eq!((h["due"].clone(), h["next_due"].clone()), (Value::Null, json!("2027-03-01")));
    // A reading can be deleted.
    let r = post_as(&t, &s, "/api/health/add", json!({"kind": "weight", "measured_on": "2026-12-10", "value": "68.8"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = get_as(&t, &s, "/api/health").await.json["weight"].as_array().unwrap().iter().find(|p| p["value_x10"] == 688).unwrap()["mark_id"].as_str().unwrap().to_string();
    let r = post_as(&t, &s, "/api/health/delete", json!({"mark_id": id})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["weight"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn value_out_of_range_is_422() {
    let t = app_at_wed().await;
    let s = person(&t).await;
    for (body, field) in [
        (json!({"kind": "weight", "measured_on": "2026-12-01", "value": "19.9"}), "value"),
        (json!({"kind": "weight", "measured_on": "2026-12-01", "value": "300.1"}), "value"),
        (json!({"kind": "waist", "measured_on": "2026-12-01", "value": "39.9"}), "value"),
        (json!({"kind": "waist", "measured_on": "2026-12-01", "value": "200.1"}), "value"),
        (json!({"kind": "weight", "measured_on": "2026-12-01", "value": "seventy"}), "value"),
        (json!({"kind": "weight", "measured_on": "2026-12-01"}), "value"),
        (json!({"kind": "weight", "measured_on": "2026-12-17", "value": "70"}), "measured_on"),
        (json!({"kind": "weight", "measured_on": "yesterday", "value": "70"}), "measured_on"),
        (json!({"kind": "height", "measured_on": "2026-12-01", "value": "70"}), "kind"),
        (json!({"kind": "checkup", "measured_on": "2026-12-01", "value": "70"}), "value"),
    ] {
        let r = post_as(&t, &s, "/api/health/add", body.clone()).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some(field)), "{body}");
    }
    // The limits themselves are fine.
    for (kind, v) in [("weight", "20"), ("weight", "300"), ("waist", "40"), ("waist", "200")] {
        let r = post_as(&t, &s, "/api/health/add", json!({"kind": kind, "measured_on": "2026-12-01", "value": v})).await;
        assert_eq!(r.status, StatusCode::OK, "{kind} {v}: {}", r.text);
    }
}

#[tokio::test]
async fn partner_sees_none_of_it() {
    let t = app_at_wed().await;
    let a = person(&t).await;
    let b = person(&t).await;
    let r = post_as(&t, &a, "/api/health/add", json!({"kind": "weight", "measured_on": "2026-12-01", "value": "70"})).await;
    assert_eq!(r.status, StatusCode::OK);
    let id: String = sqlx::query_scalar("SELECT mark_id FROM health_marks WHERE user_id = ?").bind(&a.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(get_as(&t, &b, "/api/health").await.json["weight"], json!([]));
    assert_eq!(post_as(&t, &b, "/api/health/delete", json!({"mark_id": id})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(get_as(&t, &a, "/api/health").await.json["weight"].as_array().unwrap().len(), 1);
}

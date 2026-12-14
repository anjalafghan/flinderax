//! A card's figures typed in rupees (F-I5): `POST /api/card/snapshot` takes the text as typed
//! (`total_due`, `outstanding`, `unbilled_spent`, `unbilled_credit`) and turns it into paise through
//! `validate::paise_from_text`; the text wins over the old `*_paise` fields, which still work alone.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

async fn setup() -> (TestApp, Session, String) {
    let t = app_with(|s| s.at(datetime!(2026-10-05 04:30:00 UTC)), |_| axum::Router::new()).await;
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    let s = real.sign_up(&format!("cardtext{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await;
    let r = post(&t, &s, "/api/card/create", json!({"card_name": "Everyday", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6]})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let card = r.json["card_id"].as_str().unwrap().to_string();
    (t, s, card)
}

async fn post(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

/// The card's snapshots: (total due, outstanding, unbilled spent, unbilled credit).
async fn snaps(t: &TestApp, card: &str) -> Vec<(i64, i64, Option<i64>, Option<i64>)> {
    sqlx::query_as("SELECT total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise FROM card_snapshots WHERE card_id = ? ORDER BY rowid")
        .bind(card)
        .fetch_all(&t.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn typed_rupees_become_paise_on_the_server() {
    let (t, s, card) = setup().await;
    let r = post(&t, &s, "/api/card/snapshot", json!({"card_id": card, "total_due": "12,345.50", "outstanding": "₹ 7,500", "unbilled_spent": "100.5", "unbilled_credit": ""})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(snaps(&t, &card).await, vec![(1_234_550, 750_000, Some(10_050), None)]);
}

#[tokio::test]
async fn text_and_paise_for_one_figure_is_422_and_paise_alone_still_works() {
    let (t, s, card) = setup().await;
    let r = post(&t, &s, "/api/card/snapshot", json!({"card_id": card, "total_due": "10", "total_due_paise": 99, "outstanding_paise": 2_000})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["field"], "total_due");
    assert_eq!(r.json["message"], "Statement due: send the amount as text or paise, not both.");
    assert!(snaps(&t, &card).await.is_empty(), "nothing saved");
    // A blank text is no amount, so the paise beside it are the figure.
    let r = post(&t, &s, "/api/card/snapshot", json!({"card_id": card, "total_due": " ", "total_due_paise": 300, "outstanding_paise": 400, "unbilled_spent_paise": 5})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(snaps(&t, &card).await, vec![(300, 400, Some(5), None)]);
}

#[tokio::test]
async fn figures_that_cant_be_read_are_422_naming_the_field_and_nothing_is_saved() {
    let (t, s, card) = setup().await;
    let cases = [
        (json!({"total_due": "12.345", "outstanding": "1"}), "total_due", "Statement due: That amount didn't look right."),
        (json!({"total_due": "1", "outstanding": "-5"}), "outstanding", "Outstanding: Amount can't be negative."),
        (json!({"total_due": "1", "outstanding": "1000000000001"}), "outstanding", "Outstanding: That amount is too large."),
        (json!({"total_due": "1", "outstanding": "1", "unbilled_spent": "abc"}), "unbilled_spent", "Spent, not yet billed: That amount didn't look right."),
        (json!({"total_due": "1", "outstanding": "1", "unbilled_credit": "1.999"}), "unbilled_credit", "Credits, not yet billed: That amount didn't look right."),
        (json!({"total_due": "", "outstanding": "1"}), "total_due", "Type the statement due."),
        (json!({"total_due": "1"}), "outstanding", "Type the outstanding."),
        // The paise path names the field as the text path does.
        (json!({"total_due_paise": -1, "outstanding": "1"}), "total_due", "Statement due: Amount can't be negative."),
        (json!({"total_due": "1", "outstanding_paise": 100_000_000_000_001_i64}), "outstanding", "Outstanding: That amount is too large."),
        (json!({"total_due": "1", "outstanding": "1", "unbilled_credit_paise": -3}), "unbilled_credit", "Credits, not yet billed: Amount can't be negative."),
    ];
    for (body, field, message) in cases {
        let mut b = body.clone();
        b["card_id"] = json!(card);
        let r = post(&t, &s, "/api/card/snapshot", b).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}: {}", r.text);
        assert_eq!(r.json["field"], field, "{body}");
        assert_eq!(r.json["message"], message, "{body}");
    }
    // The cap itself is fine.
    let r = post(&t, &s, "/api/card/snapshot", json!({"card_id": card, "total_due": "0", "outstanding": "1000000000000"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(snaps(&t, &card).await, vec![(0, 100_000_000_000_000, None, None)]);
}

#[tokio::test]
async fn someone_elses_card_is_404_with_text_too() {
    let (t, _, card) = setup().await;
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    let other = real.sign_up(&format!("cardtext{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await;
    let r = post(&t, &other, "/api/card/snapshot", json!({"card_id": card, "total_due": "1", "outstanding": "1"})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert!(snaps(&t, &card).await.is_empty());
}

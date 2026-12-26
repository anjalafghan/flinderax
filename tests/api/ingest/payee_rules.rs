//! The payees joy remembers, seen and changed (ruling 2026-12-23-bank-says).

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::{amount_only_text, get_as, person, post_as, today};
use crate::common::{Session, TestApp};

async fn paid(t: &TestApp, s: &Session, rupees: &str, to: &str, n: i64) -> Value {
    let r = post_as(t, s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), rupees, to, &(430_512_346_000 + n).to_string()) })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    r.json["transaction"].clone()
}

async fn file(t: &TestApp, s: &Session, txn: &Value, category: &str) {
    let r = post_as(t, s, "/api/ingest/transactions/update", json!({ "txn_id": txn["txn_id"], "category": category })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

#[tokio::test]
async fn a_rule_can_be_capped_set_to_ask_and_forgotten() {
    let t = super::app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let first = paid(&t, &s, "100.00", "AUTOPAY", 1).await;
    file(&t, &s, &first, "donation").await;
    assert_eq!(get_as(&t, &s, "/api/ingest/rules").await.json, json!([{ "pattern": "autopay", "category": "donation", "max_paise": null }]));
    let set = |category: &str, up_to: &str| json!({ "pattern": "autopay", "category": category, "up_to": up_to });
    assert_eq!(post_as(&t, &other, "/api/ingest/rules/set", set("food", "")).await.status, StatusCode::NOT_FOUND, "never another's");
    assert_eq!(post_as(&t, &s, "/api/ingest/rules/set", set("donation", "abc")).await.json["field"], "up_to");
    assert_eq!(post_as(&t, &s, "/api/ingest/rules/set", set("donation", "200")).await.json["max_paise"], 20_000);
    assert_eq!(paid(&t, &s, "200.00", "AUTOPAY", 2).await["category"], "donation");
    let big = paid(&t, &s, "499.00", "AUTOPAY", 3).await;
    assert_eq!(big["category"], "uncategorized", "past the cap joy asks");
    // Tagging that one leaves the rule as it was set.
    file(&t, &s, &big, "entertainment").await;
    assert_eq!(paid(&t, &s, "50.00", "AUTOPAY", 4).await["category"], "donation");
    // Ask me each time beats the built-in guess too, and tagging one does not undo it.
    let uber = paid(&t, &s, "210.00", "UBER INDIA SYSTEMS", 5).await;
    file(&t, &s, &uber, "date_travel").await;
    let rules = get_as(&t, &s, "/api/ingest/rules").await.json;
    let key = rules.as_array().unwrap().iter().find(|r| r["category"] == "date_travel").unwrap()["pattern"].clone();
    post_as(&t, &s, "/api/ingest/rules/set", json!({ "pattern": key, "category": "uncategorized" })).await;
    let next = paid(&t, &s, "220.00", "UBER INDIA SYSTEMS", 6).await;
    assert_eq!(next["category"], "uncategorized");
    file(&t, &s, &next, "date_travel").await;
    assert_eq!(paid(&t, &s, "230.00", "UBER INDIA SYSTEMS", 7).await["category"], "uncategorized");
    assert_eq!(post_as(&t, &s, "/api/ingest/rules/forget", json!({ "pattern": key })).await.status, StatusCode::OK);
    assert_eq!(paid(&t, &s, "240.00", "UBER INDIA SYSTEMS", 8).await["category"], "travel", "back to the built-in guess");
}

#[tokio::test]
async fn a_first_name_is_not_everyone_who_has_it() {
    let t = super::app().await;
    let s = person(&t).await;
    let first = paid(&t, &s, "50.00", "SANTOSH", 11).await;
    file(&t, &s, &first, "office_travel").await;
    assert_eq!(paid(&t, &s, "50.00", "SANTOSH", 12).await["category"], "office_travel");
    assert_eq!(paid(&t, &s, "900.00", "POOJA SANTOSH", 13).await["category"], "uncategorized");
    assert_eq!(paid(&t, &s, "900.00", "SANTOSHKUMAR TRADERS", 14).await["category"], "uncategorized");
}

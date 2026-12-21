//! The reminders calendar link and its feed. The app clock is Wednesday 2026-12-16, 10:00 in India.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use crate::common::{app_with, real_person, Res, Session, TestApp};

const WED: OffsetDateTime = datetime!(2026-12-16 04:30:00 UTC);

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body.clone())).await;
    assert_eq!(r.status, StatusCode::OK, "{path} {body}: {}", r.text);
    r.json
}

/// The feed at `url`, fetched with no login.
async fn feed(t: &TestApp, url: &str) -> Res {
    let path = &url[url.find("/api/public/").unwrap()..];
    t.call(Method::GET, path, &[], None).await
}

#[tokio::test]
async fn the_feed_has_dates_card_bills_and_the_weekly_check_and_never_a_name() {
    let t = app_with(|s| s.at(WED), |_| axum::Router::new()).await;
    let a = real_person(&t, "rem").await;
    let b = real_person(&t, "rem").await;
    let out = ok(&t, &a, "/api/people/create", json!({"name": "Person A", "every_days": 30, "circle": "family"})).await;
    let id = out["people"][0]["person_id"].as_str().unwrap().to_string();
    ok(&t, &a, "/api/people/dates/create", json!({"person_id": id, "kind": "birthday", "month": 3, "day": 4})).await;
    let gone = ok(&t, &a, "/api/people/create", json!({"name": "Person B", "every_days": 30})).await;
    let gone = gone["people"].as_array().unwrap().iter().find(|p| p["name"] == "Person B").unwrap()["person_id"].as_str().unwrap().to_string();
    ok(&t, &a, "/api/people/dates/create", json!({"person_id": gone, "kind": "anniversary", "month": 1, "day": 5})).await;
    ok(&t, &a, "/api/people/archive", json!({"person_id": gone})).await;
    ok(&t, &a, "/api/card/create", json!({"card_name": "Card A", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "statement_day": 22, "due_day": 12})).await;
    ok(&t, &b, "/api/card/create", json!({"card_name": "Card B", "card_bank": "Bank", "card_primary_color": [1, 2, 3], "card_secondary_color": [4, 5, 6], "statement_day": 1, "due_day": 20})).await;

    let link = get_as(&t, &a, "/api/reminders/link").await;
    assert_eq!(link.status, StatusCode::OK, "{}", link.text);
    let url = link.json["url"].as_str().unwrap().to_string();
    let r = feed(&t, &url).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let ics = r.text.replace("\r\n ", "");
    assert!(ics.contains("SUMMARY:Birthday (family)\r\nDESCRIPTION:") || ics.contains("SUMMARY:Birthday (family)\r\n"), "{ics}");
    assert!(ics.contains("DTSTART;VALUE=DATE:20270304\r\n"), "{ics}");
    assert!(ics.contains("SUMMARY:Card bill due: Card A\r\n") && ics.contains("DTSTART;VALUE=DATE:20270112\r\n"), "{ics}");
    assert!(ics.contains("SUMMARY:Weekly check\r\n") && ics.contains("DTSTART;VALUE=DATE:20261220\r\n"), "{ics}");
    assert!(!ics.contains("Person A") && !ics.contains("Person B") && !ics.contains("Anniversary"), "names and archived people stay out: {ics}");
    assert!(!ics.contains("Card B"), "the partner's card stays out: {ics}");
    assert!(!ics.contains('₹'), "no amounts: {ics}");

    // A new link: the old one stops at once, the new one serves the same feed.
    let fresh = ok(&t, &a, "/api/reminders/link/reset", json!({})).await["url"].as_str().unwrap().to_string();
    assert_ne!(fresh, url);
    assert_eq!(feed(&t, &url).await.status, StatusCode::NOT_FOUND);
    assert!(feed(&t, &fresh).await.text.contains("SUMMARY:Weekly check"));
}

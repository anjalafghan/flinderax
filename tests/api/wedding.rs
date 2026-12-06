//! The wedding budget on a couple goal (`/api/couple-goals/{id}/...`): items, payment milestones and
//! paying them. Money typed as rupees becomes paise; paying a milestone records it once; another
//! couple sees none of it.

use crate::common::{Session, TestApp};
use axum::http::StatusCode;
use serde_json::{Value, json};

async fn couple(t: &TestApp, label: &str) -> (Session, Session) {
    let (a, b) = (t.session(&format!("{label}a")).await, t.session(&format!("{label}b")).await);
    assert!(t.post("/api/couple/create", &a.token, json!({})).await.status.is_success());
    let code = t.post("/api/couple/invite", &a.token, json!({})).await.json["code"].as_str().unwrap().to_string();
    let r = t.post("/api/couple/join", &b.token, json!({"code": code})).await;
    assert!(r.status.is_success(), "{}", r.text);
    (a, b)
}

async fn wedding(t: &TestApp, token: &str) -> String {
    let r = t.post("/api/couple-goals", token, json!({"name": "Wedding", "target_paise": 50_000_000})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["goal_id"].as_str().unwrap().to_string()
}

fn item<'a>(budget: &'a Value, name: &str) -> &'a Value {
    budget["items"].as_array().unwrap().iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no {name} in {budget}"))
}

#[tokio::test]
async fn items_take_rupees_as_typed_and_both_partners_see_the_same_budget() {
    let t = TestApp::new().await;
    let (a, b) = couple(&t, "wed").await;
    let goal = wedding(&t, &a.token).await;

    let r = t.post(&format!("/api/couple-goals/{goal}/items"), &a.token, json!({"name": "Hall", "category": "venue", "estimate": "1,50,000"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let r = t.post(&format!("/api/couple-goals/{goal}/items"), &b.token, json!({"name": "Lunch", "category": "catering", "estimate_paise": 4_000_000, "quote": "45,000.50"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    let mine = t.get(&format!("/api/couple-goals/{goal}/budget"), &a.token).await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    assert_eq!(item(&mine.json, "Hall")["estimate_paise"], 15_000_000);
    assert_eq!(item(&mine.json, "Lunch")["quote_paise"], 4_500_050);
    assert_eq!(mine.json, t.get(&format!("/api/couple-goals/{goal}/budget"), &b.token).await.json, "both partners see one budget");
}

#[tokio::test]
async fn bad_items_are_refused_with_a_plain_reason() {
    let t = TestApp::new().await;
    let (a, _) = couple(&t, "wbad").await;
    let goal = wedding(&t, &a.token).await;
    let path = format!("/api/couple-goals/{goal}/items");
    for (body, why) in [
        (json!({"name": "  "}), "an empty name"),
        (json!({"name": "x".repeat(81)}), "a name over 80 characters"),
        (json!({"name": "Hall", "category": "fireworks"}), "an unknown category"),
        (json!({"name": "Hall", "estimate": "lots"}), "an estimate that is not money"),
        (json!({"name": "Hall", "estimate_paise": -5}), "a negative estimate"),
        (json!({"name": "Hall", "notes": "n".repeat(301)}), "notes over 300 characters"),
    ] {
        let r = t.post(&path, &a.token, body).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{why}: {}", r.text);
    }
    assert_eq!(t.scalar("SELECT COUNT(*) FROM goal_items").await, 0);
}

#[tokio::test]
async fn paying_a_milestone_records_one_contribution_even_when_sent_twice() {
    let t = TestApp::new().await;
    let (a, b) = couple(&t, "wpay").await;
    let goal = wedding(&t, &a.token).await;
    let item_id = t.post(&format!("/api/couple-goals/{goal}/items"), &a.token, json!({"name": "Photos", "category": "photography", "estimate": "60000"})).await.json["item_id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t.post(&format!("/api/couple-goals/{goal}/items/{item_id}/milestones"), &a.token, json!({"amount": "20,000"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let mid = r.json["milestone_id"].as_str().unwrap().to_string();

    let pay = format!("/api/couple-goals/{goal}/milestones/{mid}/pay");
    let first = t.post(&pay, &b.token, json!({"idempotency_key": "pay-photos-1"})).await;
    assert_eq!((first.status, first.json["already"].clone()), (StatusCode::OK, json!(false)), "{}", first.text);
    let again = t.post(&pay, &a.token, json!({})).await;
    assert_eq!(again.json["already"], true, "a milestone is paid once: {}", again.text);

    assert_eq!(t.scalar("SELECT COUNT(*) FROM couple_goal_contributions").await, 1);
    assert_eq!(t.scalar("SELECT amount_paise FROM couple_goal_contributions").await, 2_000_000);
    let budget = t.get(&format!("/api/couple-goals/{goal}/budget"), &a.token).await.json;
    assert_eq!(budget["saved_paise"], 2_000_000, "{budget}");
    assert_eq!(item(&budget, "Photos")["paid_paise"], 2_000_000);

    let future = (joy::handlers::common::today_local() + time::Duration::days(3)).to_string();
    let m2 = t.post(&format!("/api/couple-goals/{goal}/items/{item_id}/milestones"), &a.token, json!({"amount_paise": 100})).await.json["milestone_id"].as_str().unwrap().to_string();
    let r = t.post(&format!("/api/couple-goals/{goal}/milestones/{m2}/pay"), &a.token, json!({"paid_on": future})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "no payments dated in the future: {}", r.text);
}

#[tokio::test]
async fn another_couple_gets_404_for_every_part_of_the_budget() {
    let t = TestApp::new().await;
    let (a, _) = couple(&t, "wown").await;
    let (x, _) = couple(&t, "wout").await;
    let solo = t.session("wsolo").await;
    let goal = wedding(&t, &a.token).await;
    let item_id = t.post(&format!("/api/couple-goals/{goal}/items"), &a.token, json!({"name": "Rings", "category": "jewellery"})).await.json["item_id"]
        .as_str()
        .unwrap()
        .to_string();
    let mid = t.post(&format!("/api/couple-goals/{goal}/items/{item_id}/milestones"), &a.token, json!({"amount_paise": 500})).await.json["milestone_id"]
        .as_str()
        .unwrap()
        .to_string();

    assert_eq!(t.get(&format!("/api/couple-goals/{goal}/budget"), &x.token).await.status, StatusCode::NOT_FOUND);
    for (path, body) in [
        (format!("/api/couple-goals/{goal}/items"), json!({"name": "Mine now"})),
        (format!("/api/couple-goals/{goal}/items/{item_id}"), json!({"name": "Renamed"})),
        (format!("/api/couple-goals/{goal}/items/{item_id}/delete"), json!({})),
        (format!("/api/couple-goals/{goal}/items/{item_id}/milestones"), json!({"amount_paise": 1})),
        (format!("/api/couple-goals/{goal}/milestones/{mid}/pay"), json!({})),
        (format!("/api/couple-goals/{goal}/milestones/{mid}/delete"), json!({})),
    ] {
        assert_eq!(t.post(&path, &x.token, body).await.status, StatusCode::NOT_FOUND, "{path}");
    }
    // Someone in no couple at all is refused too, and nothing changed.
    assert!(t.get(&format!("/api/couple-goals/{goal}/budget"), &solo.token).await.status.is_client_error());
    assert_eq!(t.text("SELECT name FROM goal_items").await, "Rings");
    assert_eq!(t.scalar("SELECT COUNT(*) FROM goal_milestones WHERE paid_on IS NULL").await, 1);
}

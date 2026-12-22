//! Budget months from the 1st (ruling 2026-12-22-one-label): the period running goes on to the
//! month's end, pay that comes before the 1st waits for it, and skips move with their months.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use time::{macros::datetime, OffsetDateTime};

use crate::common::{app_moving, Hands, Session, TestApp};

async fn call(t: &TestApp, s: &Session, method: Method, path: &str, body: Option<Value>) -> Value {
    let r = t.call(method, path, &[("authorization", &s.bearer())], body).await;
    assert_eq!(r.status, StatusCode::OK, "{path}: {}", r.text);
    r.json
}

async fn at(t: &TestApp, hands: &Hands, s: &Session, now: OffsetDateTime) -> Value {
    hands.set(Some(now));
    call(t, s, Method::GET, "/api/dashboard/summary", None).await
}

async fn months(t: &TestApp, s: &Session, on: bool) {
    let mut p = call(t, s, Method::GET, "/api/plan/settings/get", None).await;
    p["calendar_months"] = json!(on);
    call(t, s, Method::POST, "/api/plan/settings/update", Some(p)).await;
    assert_eq!(call(t, s, Method::GET, "/api/plan/settings/get", None).await["calendar_months"] == true, on);
}

#[tokio::test]
async fn the_month_runs_from_the_first_once_turned_on() {
    let (t, hands) = app_moving(datetime!(2026-12-22 04:30:00 UTC)).await;
    let s = hands.sign_up_real(&t, "months").await;
    let u = &s.user_id;
    t.exec(&format!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source, last_4_digits) VALUES
         ('mo-h', '{u}', 'HDFC', 'bank', 400000, 400000, 'spending', '2026-12-21T04:00:00Z', 'typed', '1234'),
         ('mo-k', '{u}', 'Kotak', 'bank', 5000000, 5000000, 'reserve', '2026-12-21T04:00:00Z', 'typed', '9876')"
    ))
    .await;
    t.exec(&format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('mo-i', '{u}', 'Salary', 7486700, 30, 'mo-h', '2026-01-01T00:00:00Z')")).await;
    t.exec(&format!("INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket, target_date) VALUES ('mo-g', '{u}', 'Perfume', 'custom', 400000, 1, '2026-01-01T00:00:00Z', 'wants', '2027-09-10')")).await;
    t.exec("INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES ('mo-g', '2026-11-30', '2026-12-01T00:00:00Z'), ('mo-g', '2026-12-30', '2026-12-01T00:00:00Z'), ('mo-g', '2027-02-28', '2026-12-01T00:00:00Z')").await;
    let keys = async || -> Vec<String> { sqlx::query_scalar("SELECT period_key FROM goal_skips WHERE goal_id = 'mo-g' ORDER BY 1").fetch_all(&t.db).await.unwrap() };
    let period = |p: &Value| (p["period"]["start"].as_str().unwrap().to_string(), p["period"]["until"].as_str().unwrap().to_string());
    let old = at(&t, &hands, &s, datetime!(2026-12-22 05:00:00 UTC)).await;
    assert_eq!(period(&old), ("2026-11-30".into(), "2026-12-30".into()));

    months(&t, &s, true).await;
    assert_eq!(keys().await, ["2026-11-30", "2027-01-01", "2027-03-01"], "each skip stays with its month");
    let now = at(&t, &hands, &s, datetime!(2026-12-22 06:00:00 UTC)).await;
    assert_eq!(period(&now), ("2026-11-30".into(), "2027-01-01".into()), "December goes on to its end");

    // Pay on the 30th, a bit more than usual: in the bank, but January's.
    hands.set(Some(datetime!(2026-12-30 05:00:00 UTC)));
    call(&t, &s, Method::POST, "/api/ingest/parse", Some(json!({"text": "Credit Alert! Rs.80000.00 credited to HDFC Bank A/c XX1234 on 30-12-26 from VPA office@bank (UPI 612345670001)"}))).await;
    let eve = at(&t, &hands, &s, datetime!(2026-12-31 05:00:00 UTC)).await;
    assert_eq!(period(&eve).0, "2026-11-30");
    assert!(eve["safe_to_spend"]["paise"].as_i64().unwrap() <= 400_000, "{}", eve["safe_to_spend"]);

    let first = at(&t, &hands, &s, datetime!(2027-01-01 05:00:00 UTC)).await;
    assert_eq!(period(&first), ("2027-01-01".into(), "2027-02-01".into()));
    assert!(first["pay_waiting_text"].is_null(), "it came on the 30th");
    assert!(first["safe_to_spend"]["paise"].as_i64().unwrap() > 400_000);
    let perfume = first["wants"]["envelopes"].as_array().unwrap().iter().find(|e| e["id"] == "mo-g").unwrap().clone();
    assert_eq!(perfume["status"], "paused", "{perfume}");

    hands.set(Some(datetime!(2026-12-22 07:00:00 UTC)));
    months(&t, &s, false).await;
    assert_eq!(keys().await, ["2026-11-30", "2026-12-30", "2027-02-28"], "and back again");
}

#[tokio::test]
async fn groceries_stay_ordinary_spending() {
    let (t, hands) = app_moving(datetime!(2026-12-22 04:30:00 UTC)).await;
    let s = hands.sign_up_real(&t, "months2").await;
    t.exec(&format!("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source) VALUES ('mg-h', '{}', 'HDFC', 'bank', 400000, 400000, 'spending', '2026-12-21T04:00:00Z', 'typed')", s.user_id)).await;
    t.exec(&format!("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('mg-i', '{}', 'Salary', 7486700, 30, 'mg-h', '2026-01-01T00:00:00Z')", s.user_id)).await;
    t.exec(&format!("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES ('mg-t', '{}', '2026-12-10', 'debit', 57000, 'SULTAN', 'groceries', 'mg-h', 'manual', 'mg-t')", s.user_id)).await;
    let spent = async || call(&t, &s, Method::GET, "/api/dashboard/summary", None).await["spending"].clone();
    let before = spent().await;
    months(&t, &s, true).await;
    let after = spent().await;
    assert_eq!((after["spent_paise"].clone(), after["personal_left_paise"].clone()), (before["spent_paise"].clone(), before["personal_left_paise"].clone()));
}

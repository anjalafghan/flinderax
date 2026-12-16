//! `GET /api/today`: the alerts, the week's ticks and the life line. Counts must be exactly what
//! their own routes list for that person, the partner's are their own, and a brand-new account
//! reads a fresh week.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{json, Value};
use time::macros::datetime;

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

async fn app() -> TestApp {
    // 10 Dec 2026, 10:00 in India.
    app_with(|s| s.at(datetime!(2026-12-10 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("today{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn today(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/today").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

fn alert<'a>(today: &'a Value, kind: &str) -> Option<&'a Value> {
    today["alerts"].as_array().unwrap().iter().find(|a| a["kind"] == kind)
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC and a Kotak reserve holding goal money, with two debits out of Kotak that nobody has
/// explained (the questions fixture of `money/questions.rs`, trimmed).
async fn seed_reserve(t: &TestApp, s: &Session) -> String {
    let p = format!("t{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 2046400, 2046400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{p}gift', '{u}', '2026-12-08', 'debit', 238000, 'Merchant A', 'uncategorized', '{p}kotak', 'sms', '{p}k1'),
        ('{p}gold', '{u}', '2026-12-09', 'debit', 3187000, 'Merchant B', 'uncategorized', '{p}kotak', 'sms', '{p}k2')").await;
    p
}

/// Two people who are a couple; `a` is slot 0. Returns the couple id.
async fn couple(t: &TestApp, a: &Session, b: &Session) -> String {
    assert!(post_as(t, a, "/api/couple/create", json!({})).await.status.is_success());
    let code = post_as(t, a, "/api/couple/invite", json!({})).await.json["code"].as_str().unwrap().to_string();
    let joined = post_as(t, b, "/api/couple/join", json!({"code": code})).await;
    assert!(joined.status.is_success(), "{}", joined.text);
    sqlx::query_scalar("SELECT couple_id FROM couples ORDER BY created_at DESC, rowid DESC LIMIT 1").fetch_one(&t.db).await.unwrap()
}

/// A kept date in the past that nobody has confirmed; with `sealed` it is a surprise slot 0 drew.
async fn kept_date(t: &TestApp, couple: &str, title: &str, sealed: bool) {
    t.exec(&format!("INSERT INTO joy_activities (couple_id, title, setting, duration) VALUES ('{couple}', '{title}', 'out', '2h')")).await;
    t.exec(&format!(
        "INSERT INTO joy_history (couple_id, activity_id, picked_at, outcome, drawn_by, surprise, revealed)
         VALUES ('{couple}', (SELECT max(id) FROM joy_activities), 1700000000, 'did_it', 0, {}, 0)",
        i32::from(sealed)
    ))
    .await;
}

#[tokio::test]
async fn today_counts_match_their_routes() {
    let t = app().await;
    let (owner, partner) = (person(&t).await, person(&t).await);
    let p = seed_reserve(&t, &owner).await;
    exec(&t, &owner, &p, "INSERT INTO unrecognized_alerts (alert_id, user_id, text, received_at) VALUES ('{p}ua', '{u}', 'odd text', '2026-12-09T05:00:00Z')").await;
    let c = couple(&t, &owner, &partner).await;
    kept_date(&t, &c, "Walk A", false).await;
    kept_date(&t, &c, "Surprise B", true).await;

    let got = today(&t, &owner).await;
    let questions = get_as(&t, &owner, "/api/money/questions").await.json;
    let open = questions.as_array().unwrap().iter().filter(|q| q["answered_paise"].as_i64() < q["amount_paise"].as_i64()).count();
    assert_eq!(open, 2);
    assert_eq!(alert(&got, "question").unwrap()["count"], 2, "{got}");
    assert_eq!(alert(&got, "question").unwrap()["text"], "2 withdrawals from Kotak to explain");
    let texts = get_as(&t, &owner, "/api/ingest/unrecognized").await.json["items"].as_array().unwrap().len();
    assert_eq!((texts, alert(&got, "texts").unwrap()["count"].as_u64()), (1, Some(1)));

    // Each partner is told what their own list holds, less a surprise sealed for them (it is on
    // the partner's list as a sealed card, but never in Today's count).
    for who in [&owner, &partner] {
        // A surprise sealed for the caller is not "to confirm": it has not been revealed to them.
        let listed = get_as(&t, who, "/api/dates/pending-happened").await.json.as_array().unwrap().iter().filter(|d| d["sealed"] != true).count();
        let got = today(&t, who).await;
        assert_eq!(alert(&got, "did_it_happen").map_or(0, |a| a["count"].as_u64().unwrap() as usize), listed, "{got}");
        let said = alert(&got, "did_it_happen").map_or(String::new(), |a| a["text"].to_string());
        assert!(!said.contains("Surprise B"), "{said}");
    }
    assert_eq!(get_as(&t, &owner, "/api/dates/pending-happened").await.json.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn partner_today_is_their_own() {
    let t = app().await;
    let (owner, partner) = (person(&t).await, person(&t).await);
    seed_reserve(&t, &owner).await;
    couple(&t, &owner, &partner).await;
    // The owner ticked the gym today (Thursday).
    let tick = post_as(&t, &owner, "/api/week/tick", json!({"day": "2026-12-10", "habit": "gym", "done": true})).await;
    assert_eq!(tick.status, StatusCode::OK, "{}", tick.text);
    let mine = today(&t, &owner).await;
    assert!(alert(&mine, "question").is_some());
    assert_eq!(mine["week"]["gym_days"], 1);

    let theirs = today(&t, &partner).await;
    assert!(alert(&theirs, "question").is_none() && alert(&theirs, "gap").is_none(), "{theirs}");
    assert_eq!(theirs["week"]["gym_days"], 0);
    assert_eq!(theirs["life_line"], "A fresh week.");
}

#[tokio::test]
async fn new_account_today_reads_a_fresh_week() {
    let t = app().await;
    let s = person(&t).await;
    let got = today(&t, &s).await;
    assert_eq!(got["alerts"], json!([]));
    assert_eq!(got["life_line"], "A fresh week.");
    assert!(got["treat_jar_paise"].is_null() && got["people_nudge"].is_null());
}

/// A reserve short only by what its own withdrawal dipped out of goals (no earmark gap) still gets
/// the reserve's alert: a withdrawal answered "from savings" dips Emergency and Kotak is short by that alone.
#[tokio::test]
async fn a_reserve_short_only_by_a_dip_gets_the_alert() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed_reserve(&t, &s).await;
    exec(&t, &s, &p, "DELETE FROM transactions WHERE user_id = '{u}'").await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 1800000, base_paise = 1800000 WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{p}old', '{u}', '2026-12-09', 'debit', 238000, 'Merchant A', 'uncategorized', '{p}kotak', 'sms', '{p}k9')").await;
    let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}old"), "parts": [{"kind": "want_from_savings", "amount_paise": 238000}]})).await;
    assert!(r.status.is_success(), "{}", r.text);
    let got = today(&t, &s).await;
    let a = alert(&got, "gap").expect("a gap alert");
    assert_eq!(a["text"], "Kotak is ₹2,000 short, back on track by January", "{a}");
}

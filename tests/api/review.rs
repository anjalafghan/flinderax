//! `GET /api/review/month`: the last finished pay period said in money in and out. It is the money
//! engine's plan as at the period's last day, read-only, and a person only ever sees their own.

use axum::http::{Method, StatusCode};
use joy::{db::money::load_input, rules::money::plan};
use serde_json::json;
use time::macros::{date, datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER, real_person};

/// 10 Dec 2026, 10:00 in India: the pay period running is 30 Nov to 29 Dec, the one finished is
/// 30 Oct to 29 Nov.
async fn app() -> TestApp {
    app_with(|s| s.at(datetime!(2026-12-10 04:30:00 UTC)), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "review").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: serde_json::Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// A spending account, pay on the 30th, a goal, and spending in three pay periods (`scale` makes
/// two people's figures differ).
async fn seed(t: &TestApp, s: &Session, scale: i64) {
    let p = format!("r{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'),
        ('{p}em', 500000, '2026-11-02', '2026-11-02T00:00:00Z'),
        ('{p}em', 700000, '2026-12-02', '2026-12-02T00:00:00Z')").await;
    let (a, b, c, d) = (150_000 * scale, 50_000 * scale, 7_777 * scale, 4_000 * scale);
    exec(t, s, &p, &format!("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key) VALUES
        ('{{p}}t1', '{{u}}', '2026-10-05', 'debit', {d}, 'Merchant A', 'food', '{{p}}hdfc', 'sms', '{{p}}k1'),
        ('{{p}}t2', '{{u}}', '2026-11-05', 'debit', {a}, 'Merchant B', 'food', '{{p}}hdfc', 'sms', '{{p}}k2'),
        ('{{p}}t3', '{{u}}', '2026-11-10', 'debit', {b}, 'Merchant C', 'shopping', '{{p}}hdfc', 'sms', '{{p}}k3'),
        ('{{p}}t4', '{{u}}', '2026-12-03', 'debit', {c}, 'Merchant D', 'food', '{{p}}hdfc', 'sms', '{{p}}k4')")).await;
}

/// The engine's spending as at `day`, straight from the loader.
async fn engine_spent(t: &TestApp, s: &Session, day: time::Date) -> i64 {
    let mut conn = t.db.acquire().await.unwrap();
    let input = load_input(&mut conn, &s.user_id, day, 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    plan(&input).spending.spent_paise
}

#[tokio::test]
async fn last_finished_period_by_default() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    let r = get_as(&t, &s, "/api/review/month").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["start"].as_str(), r.json["end"].as_str()), (Some("2026-10-30"), Some("2026-11-29")));
    let spent = r.json["spent_paise"].as_i64().unwrap();
    assert_eq!(spent, engine_spent(&t, &s, date!(2026 - 11 - 29)).await, "the engine's figure as at the last day");
    assert_eq!(spent, 200_000, "the two November debits, not October's or December's");
    assert!(r.json["next"].is_null(), "the latest finished period has no next");
    assert_eq!(r.json["previous"], "2026-09-30");
    assert_eq!(r.json["goals"][0]["name"], "Emergency");
    assert_eq!(r.json["goals"][0]["added_paise"], 500_000, "only what went in during the period");
    assert_eq!(r.json["goals"][0]["saved_paise"], 2_500_000, "as at its last day, not December's");
    assert_eq!(r.json["top"][0]["category"], "Food");
    assert_eq!(r.json["top"][0]["paise"], 150_000);
    assert!(r.json["sentences"][0].as_str().unwrap().starts_with("You spent ₹2,000 of your "), "{}", r.text);
    // The period before reads its own days.
    let before = get_as(&t, &s, "/api/review/month?start=2026-09-30").await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert_eq!(before.json["spent_paise"], 4_000);
    assert_eq!(before.json["next"], "2026-10-30");
    assert!(before.json["previous"].is_null(), "nothing is recorded before it");
}

#[tokio::test]
async fn not_a_period_start_is_422() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    for bad in ["2026-11-15", "nonsense"] {
        let r = get_as(&t, &s, &format!("/api/review/month?start={bad}")).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {}", r.text);
    }
}

#[tokio::test]
async fn future_period_is_404() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    for future in ["2026-12-30", "2026-11-30"] {
        let r = get_as(&t, &s, &format!("/api/review/month?start={future}")).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{future}: {}", r.text);
    }
}

#[tokio::test]
async fn a_new_account_has_nothing_to_review() {
    let t = app().await;
    let s = person(&t).await;
    assert_eq!(get_as(&t, &s, "/api/review/month").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn partner_sees_their_own() {
    let t = app().await;
    let (a, b) = (person(&t).await, person(&t).await);
    seed(&t, &a, 1).await;
    seed(&t, &b, 3).await;
    let (ra, rb) = (get_as(&t, &a, "/api/review/month").await, get_as(&t, &b, "/api/review/month").await);
    assert_eq!((ra.json["spent_paise"].as_i64(), rb.json["spent_paise"].as_i64()), (Some(200_000), Some(600_000)));
}

#[tokio::test]
async fn review_writes_nothing() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    let tables: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").fetch_all(&t.db).await.unwrap();
    let counts = |t: &TestApp| {
        let (t, tables) = (t.clone(), tables.clone());
        async move {
            let mut out = Vec::new();
            for name in tables {
                out.push((name.clone(), t.scalar(&format!("SELECT count(*) FROM \"{name}\"")).await));
            }
            out
        }
    };
    let before = counts(&t).await;
    for path in ["/api/review/month", "/api/review/month?start=2026-09-30"] {
        assert_eq!(get_as(&t, &s, path).await.status, StatusCode::OK);
    }
    assert_eq!(counts(&t).await, before);
}

#[tokio::test]
async fn came_in_is_what_actually_arrived() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    // Pay came late (the 3rd) and short, with an extra credit; a refund and an own-money move are not income.
    exec(&t, &s, "ci", "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key)
        SELECT 'ci1', '{u}', '2026-11-03', 'credit', 9000000, 'Salary', 'income', account_id, 'sms', 'ci1' FROM accounts WHERE user_id = '{u}'
        UNION ALL SELECT 'ci2', '{u}', '2026-11-15', 'credit', 100000, 'Gift', 'income', account_id, 'sms', 'ci2' FROM accounts WHERE user_id = '{u}'
        UNION ALL SELECT 'ci3', '{u}', '2026-11-16', 'credit', 50000, 'Shop', 'refund', account_id, 'sms', 'ci3' FROM accounts WHERE user_id = '{u}'
        UNION ALL SELECT 'ci4', '{u}', '2026-11-30', 'credit', 9500000, 'Salary', 'income', account_id, 'sms', 'ci4' FROM accounts WHERE user_id = '{u}'").await;
    let r = get_as(&t, &s, "/api/review/month").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["income_paise"], 9_100_000, "what arrived in the period, not the plan");
    assert_eq!(r.json["planned_income_paise"], 9_500_000);
}

/// A couple: the two reviews are each person's own, and a surprise sealed for one of them is
/// counted in Dates but never named to that person.
#[tokio::test]
async fn a_couple_reviews_stay_their_own_and_a_sealed_surprise_stays_sealed() {
    let t = app().await;
    let (a, b) = (person(&t).await, person(&t).await);
    seed(&t, &a, 1).await;
    seed(&t, &b, 3).await;
    assert!(post_as(&t, &a, "/api/couple/create", json!({})).await.status.is_success());
    let code = post_as(&t, &a, "/api/couple/invite", json!({})).await.json["code"].as_str().unwrap().to_string();
    assert!(post_as(&t, &b, "/api/couple/join", json!({"code": code})).await.status.is_success());
    let c: String = sqlx::query_scalar("SELECT couple_id FROM couples ORDER BY created_at DESC, rowid DESC LIMIT 1").fetch_one(&t.db).await.unwrap();
    t.exec(&format!("INSERT INTO joy_settings (couple_id, key, value) VALUES ('{c}', 'monthly_budget', '1600000')")).await;
    t.exec(&format!("INSERT INTO joy_activities (couple_id, title, setting, duration) VALUES ('{c}', 'Walk A', 'out', '2h'), ('{c}', 'Hidden Gem', 'out', '2h')")).await;
    t.exec(&format!(
        "INSERT INTO joy_history (couple_id, activity_id, picked_at, outcome, drawn_by, surprise, revealed, actual_cost) VALUES
           ('{c}', (SELECT id FROM joy_activities WHERE title = 'Walk A'), 1794470400, 'did_it', 0, 0, 0, 20000),
           ('{c}', (SELECT id FROM joy_activities WHERE title = 'Hidden Gem'), 1794470400, 'did_it', 0, 1, 0, 90000)"
    ))
    .await;
    let (ra, rb) = (get_as(&t, &a, "/api/review/month").await, get_as(&t, &b, "/api/review/month").await);
    assert_eq!((ra.status, rb.status), (StatusCode::OK, StatusCode::OK), "{} {}", ra.text, rb.text);
    // Each reads their own spending and categories only.
    assert_eq!((ra.json["spent_paise"].as_i64(), rb.json["spent_paise"].as_i64()), (Some(200_000), Some(600_000)));
    assert_eq!((ra.json["top"][0]["paise"].as_i64(), rb.json["top"][0]["paise"].as_i64()), (Some(150_000), Some(450_000)));
    // The Dates month counts the surprise's cost for both (the budget adds up); only its name stays hidden.
    assert_eq!(ra.json["dates_spent_paise"], 110_000, "{}", ra.text);
    assert_eq!(rb.json["dates_spent_paise"], 110_000, "{}", rb.text);
    assert!(!rb.text.contains("Hidden Gem") && !rb.text.contains("surprise"), "{}", rb.text);
}

/// What changed is set against the period before, its own days only; the first period has nothing before it.
#[tokio::test]
async fn a_period_carries_the_figures_of_the_one_before() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    let r = get_as(&t, &s, "/api/review/month").await;
    assert_eq!(r.json["before"]["spent_paise"], 4_000, "{}", r.text);
    assert_eq!(r.json["before"]["income_paise"], 0, "{}", r.text);
    let first = get_as(&t, &s, "/api/review/month?start=2026-09-30").await;
    assert!(first.json["before"].is_null(), "{}", first.text);
}

/// Spending so far is set against the same day of the last period, never the whole of it.
#[tokio::test]
async fn spending_so_far_is_compared_with_the_same_day_last_period() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    // 10 December is day 10 of the period from 30 November: 9 November of the one before, so the
    // debit of the 5th counts and the one of the 10th does not.
    let r = get_as(&t, &s, "/api/ingest/spending").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["out_paise"], 7_777, "{}", r.text);
    assert_eq!(r.json["before"]["by"], "2026-11-09", "{}", r.text);
    assert_eq!(r.json["before"]["paise"], 150_000, "{}", r.text);
    assert!(r.json["before"]["average_paise"].is_null(), "fewer than three periods on record: {}", r.text);
    assert_eq!(r.json["groups"][0]["before_paise"], 150_000, "{}", r.text);
}

/// A look back at a finished period reads the cards as they were then: a card read only later, and a
/// reading taken later, say nothing about it (a December bill was once counted in November).
#[tokio::test]
async fn a_card_reading_taken_later_is_not_spending_of_an_earlier_period() {
    let t = app().await;
    let s = person(&t).await;
    seed(&t, &s, 1).await;
    let spent = async || get_as(&t, &s, "/api/review/month").await.json["spent_paise"].as_i64().unwrap();
    assert_eq!(spent().await, 200_000);
    for (card, readings) in [("late", vec![("2026-12-05T06:00:00Z", 11_900, 1), ("2026-12-08T06:00:00Z", 645_214, 0)]), ("old", vec![("2026-10-30T06:00:00Z", 10_000, 1), ("2026-11-20T06:00:00Z", 40_000, 0), ("2026-12-09T06:00:00Z", 900_000, 0)])] {
        let id = format!("{card}{}", s.user_id);
        t.exec(&format!("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, created_at) VALUES ('{id}', '{}', '{card}', 'HDFC', '[0,0,0]', '[0,0,0]', '{}')", s.user_id, readings[0].0)).await;
        for (i, (at, owed, starting)) in readings.iter().enumerate() {
            t.exec(&format!("INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, created_at, is_starting) VALUES ('{id}{i}', '{id}', 0, {owed}, '{at}', {starting})")).await;
        }
    }
    // Only what the old card's November reading added: ₹300.
    assert_eq!(spent().await, 230_000);
}

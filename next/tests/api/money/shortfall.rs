//! Stage 2 carry-over (S2-R50) for the reserve's answers and gaps: same-day answers replay by the
//! withdrawal's instant, never by id; a shortfall that appeared after the question window started
//! is not asked as money that went before it; and the figure history (`balance_figures`) keeps the
//! app clock's `created_at` and an `at` in the `…Z` form.

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);

async fn app_at(at: OffsetDateTime) -> TestApp {
    app_with(|s| s.at(at), |_| axum::Router::new()).await
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("short{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn ok(t: &TestApp, s: &Session, path: &str, body: Value) -> Value {
    let r = t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body.clone())).await;
    assert!(r.status.is_success(), "{path} {body}: {} {}", r.status, r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

fn kotak(plan: &Value) -> &Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["name"] == "Kotak").unwrap()
}

fn before_questions(plan: &Value) -> Vec<Value> {
    plan["questions"].as_array().unwrap().iter().filter(|q| q["txn_id"].as_str().unwrap().starts_with("before:")).cloned().collect()
}

/// S2-R50 (a), the reviewer's probe: Kotak ₹1,000, all of it Emergency's; ₹300 leaves at 10:00
/// and ₹200 at 11:00 on 9 Dec, both answered "invested". With the 11:00 one's id sorting first,
/// and then last, Emergency ends at ₹500, Kotak has no gap and nothing is asked as money from before.
#[tokio::test]
async fn same_day_answers_do_not_depend_on_ids() {
    for (a, b) in [("zz1", "aa2"), ("aa1", "zz2")] {
        let t = app_at(NOW).await;
        let s = person(&t).await;
        let p = format!("o{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
            ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed'),
            ('{p}kotak', '{u}', 'Kotak', 'bank', 50000, 100000, 'reserve', 0, '2026-12-08T00:00:00Z', 'typed')").await;
        exec(&t, &s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
        exec(&t, &s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES ('{p}em', '{u}', 'Emergency', 'emergency', 10000000, 1, '2026-01-01T00:00:00Z', 'needs')").await;
        exec(&t, &s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}em', 100000, '2026-12-01', '2026-12-01T00:00:00Z')").await;
        let sql = format!("INSERT INTO transactions (txn_id, user_id, occurred_on, occurred_time, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at) VALUES
            ('{{p}}{a}', '{{u}}', '2026-12-09', '10:00', 'debit', 30000, 'M1', 'uncategorized', '{{p}}kotak', 'sms', '{{p}}d1', '2026-12-09T04:30:00Z'),
            ('{{p}}{b}', '{{u}}', '2026-12-09', '11:00', 'debit', 20000, 'M2', 'uncategorized', '{{p}}kotak', 'sms', '{{p}}d2', '2026-12-09T05:30:00Z')");
        exec(&t, &s, &p, &sql).await;
        let sql = format!("INSERT INTO balance_moves (move_id, account_id, at, amount_paise, txn_id) VALUES
            ('{{p}}m1', '{{p}}kotak', '2026-12-09T04:30:00Z', -30000, '{{p}}{a}'), ('{{p}}m2', '{{p}}kotak', '2026-12-09T05:30:00Z', -20000, '{{p}}{b}')");
        exec(&t, &s, &p, &sql).await;
        for (id, amount) in [(a, 30000), (b, 20000)] {
            ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}{id}"), "parts": [{"kind": "invested", "amount_paise": amount}]})).await;
        }
        let plan = summary(&t, &s).await;
        let em = plan["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == format!("{p}em")).unwrap();
        assert_eq!(em["saved_paise"].as_i64(), Some(50000), "ids {a}/{b}: {em}");
        assert!(kotak(&plan)["gap"].is_null(), "ids {a}/{b}: {}", kotak(&plan));
        assert!(before_questions(&plan).is_empty(), "ids {a}/{b}: {:?}", before_questions(&plan));
    }
}

/// Kotak known at ₹10,000 since 1 Dec, no withdrawal at all, and Emergency given ₹11,000 on
/// `given`. Returns the plan.
async fn short_by_a_thousand(given: &str) -> Value {
    let t = app_at(NOW).await;
    let s = person(&t).await;
    let p = format!("r{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 1000000, 1000000, 'reserve', 0, '2026-12-01T00:00:00Z', 'typed')").await;
    exec(&t, &s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES ('{p}em', '{u}', 'Emergency', 'emergency', 10000000, 1, '2026-01-01T00:00:00Z', 'needs')").await;
    exec(&t, &s, &p, &format!("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{{p}}em', 1100000, '{given}', '{given}T00:00:00Z')")).await;
    summary(&t, &s).await
}

/// S2-R50 minor: the ₹1,000 Kotak is short of its goals appeared after the window started (the
/// goal money came on 5 Dec): the gap says Kotak holds less than its goals are promised, and no
/// question offers to count it as money that went before. Given before the window, it still is.
#[tokio::test]
async fn a_recent_shortfall_is_not_called_before() {
    let plan = short_by_a_thousand("2026-12-05").await;
    let gap = &kotak(&plan)["gap"];
    assert_eq!(gap["paise"].as_i64(), Some(100000), "{gap}");
    assert_eq!(gap["text"], "Kotak holds ₹1,000 less than its goals are promised");
    assert_eq!(gap["recent_paise"].as_i64(), Some(100000), "{gap}");
    assert!(before_questions(&plan).is_empty(), "{:?}", before_questions(&plan));

    // S2-R12 still holds for money short since before the window.
    let old = short_by_a_thousand("2026-10-01").await;
    let asked = before_questions(&old);
    assert_eq!(asked.len(), 1, "{:?}", old["questions"]);
    assert_eq!(asked[0]["amount_paise"].as_i64(), Some(100000));
}

/// S2-R50 minor: a figure joy keeps carries `created_at` from the app clock, and `at` must be a
/// `…Z` instant.
#[tokio::test]
async fn balance_figures_carry_the_app_clock_and_a_z_instant() {
    let at = datetime!(2026-12-10 05:15:07 UTC);
    let t = app_at(at).await;
    let s = person(&t).await;
    let p = format!("f{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}kotak', '{u}', 'Kotak', 'bank', 1000000, 1000000, 'reserve', 0, '2026-12-01T00:00:00Z', 'typed')").await;
    ok(&t, &s, "/api/account/update_balance", json!({"account_id": format!("{p}kotak"), "balance": "9000"})).await;
    let rows: Vec<(String, i64, String)> =
        sqlx::query_as("SELECT at, paise, created_at FROM balance_figures WHERE account_id = ? ORDER BY figure_id").bind(format!("{p}kotak")).fetch_all(&t.db).await.unwrap();
    let typed = rows.last().unwrap();
    assert_eq!((typed.1, typed.2.as_str()), (900000, "2026-12-10T05:15:07Z"), "{rows:?}");
    for (at, _, created) in &rows {
        assert!(at.ends_with('Z') && created.ends_with('Z'), "{rows:?}");
    }
    let bad = sqlx::query("INSERT INTO balance_figures (account_id, at, paise, source, created_at) VALUES (?, '2026-12-10 05:00', 1, 'typed', '2026-12-10T05:15:07Z')")
        .bind(format!("{p}kotak"))
        .execute(&t.db)
        .await;
    assert!(bad.is_err(), "an `at` that is not a …Z instant is refused");
    let no_clock = sqlx::query("INSERT INTO balance_figures (account_id, at, paise, source) VALUES (?, '2026-12-10T05:00:00Z', 1, 'typed')").bind(format!("{p}kotak")).execute(&t.db).await;
    assert!(no_clock.is_err(), "created_at has no default");
}

/// S3-R2 (fix round 1, M-1), the reviewer's `probe_fungible_split`: ₹10,000 short since before the
/// window, answered as money from before; the owner then types Kotak up to ₹20,000 (nothing short:
/// the answer's floor goes to 0), and later today down to ₹15,000. The ₹5,000 appeared after the
/// shortfall had been 0 inside the window: it is not money from before, and the gap says so.
#[tokio::test]
async fn a_loss_after_the_shortfall_was_zero_is_not_called_before() {
    let t = app_at(NOW).await;
    let s = person(&t).await;
    let p = format!("f{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source, last_4_digits) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed', '1111'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 1000000, 1000000, 'reserve', 0, '2026-10-01T00:00:00Z', 'typed', '2222')").await;
    exec(&t, &s, &p, "INSERT INTO balance_figures (account_id, at, paise, source, created_at) VALUES ('{p}kotak', '2026-10-01T00:00:00Z', 1000000, 'typed', '2026-10-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(&t, &s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES ('{p}em', '{u}', 'Emergency', 'emergency', 10000000, 1, '2026-01-01T00:00:00Z', 'needs')").await;
    exec(&t, &s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES ('{p}em', 2000000, '2026-09-01', '2026-09-01T00:00:00Z')").await;
    let before = format!("before:{p}kotak");
    let asked = before_questions(&summary(&t, &s).await);
    assert_eq!(asked.first().and_then(|q| q["amount_paise"].as_i64()), Some(1_000_000), "{asked:?}");
    ok(&t, &s, "/api/money/questions/answer", json!({"txn_id": before, "parts": [{"kind": "invested", "amount_paise": 1_000_000}]})).await;
    ok(&t, &s, "/api/account/update_balance", json!({"account_id": format!("{p}kotak"), "balance": "20000"})).await;
    let up = summary(&t, &s).await;
    assert!(kotak(&up)["gap"].is_null(), "{}", kotak(&up));
    let later = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()).at(datetime!(2026-12-10 08:30:00 UTC)), axum::Router::new()), db: t.db.clone() };
    ok(&later, &s, "/api/account/update_balance", json!({"account_id": format!("{p}kotak"), "balance": "15000"})).await;
    let plan = summary(&later, &s).await;
    let gap = &kotak(&plan)["gap"];
    assert_eq!(gap["paise"].as_i64(), Some(500_000), "{gap}");
    assert_eq!(gap["text"], "Kotak holds ₹5,000 less than its goals are promised");
    for q in before_questions(&plan) {
        assert_eq!(q["amount_paise"].as_i64(), q["answered_paise"].as_i64(), "nothing open is called before: {q}");
    }
    let em = plan["budget"]["goals"].as_array().unwrap().iter().find(|g| g["id"] == format!("{p}em")).unwrap();
    assert_eq!(em["saved_paise"].as_i64(), Some(2_000_000), "no goal pays for it: {em}");
}

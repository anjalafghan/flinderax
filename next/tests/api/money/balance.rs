//! A typed balance (S2-R32): `POST /api/account/update_balance` (the old app's path, called by the
//! old web and the MCP's `money_set_balance`) makes the typed figure the account's real figure,
//! checks it against what joy expected like a statement does (agreeing clears an open check, a
//! difference records one, S2-R21/R24) and lowers a before-answer's undated amount in its own
//! transaction (S2-R25).

use axum::http::{Method, StatusCode};
use joy_next::{http::build_router_with, state::AppState};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{app_with, Res, Session, TestApp, COUNTER};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);

async fn app_at(db: Option<sqlx::SqlitePool>, at: OffsetDateTime) -> TestApp {
    match db {
        None => app_with(|s| s.at(at), |_| axum::Router::new()).await,
        Some(db) => TestApp { app: build_router_with(AppState::for_tests(db.clone()).at(at), axum::Router::new()), db },
    }
}

async fn person(t: &TestApp) -> Session {
    let real = TestApp { app: build_router_with(AppState::for_tests(t.db.clone()), axum::Router::new()), db: t.db.clone() };
    real.sign_up(&format!("typer{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value, key: Option<&str>) -> Res {
    let auth = s.bearer();
    let mut headers = vec![("authorization", auth.as_str())];
    if let Some(k) = key {
        headers.push(("idempotency-key", k));
    }
    t.call(Method::POST, path, &headers, Some(body)).await
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = t.call(Method::GET, "/api/dashboard/summary", &[("authorization", &s.bearer())], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC ₹35,000 and Kotak ₹20,464, both known at midnight UTC; Kotak holds Emergency ₹20,000 and
/// Backup ₹6,345, so Kotak is short with no debit row to show for it.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("t{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 3500000, 3500000, 'spending', 0, '2026-12-10T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 2046400, 2046400, 'reserve', 0, '2026-12-10T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 9500000, 30, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    exec(t, s, &p, "INSERT INTO user_settings (user_id, spending_paise, allocation_day) VALUES ('{u}', 1900000, 2)").await;
    exec(t, s, &p, "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, priority, created_at, bucket) VALUES
        ('{p}em', '{u}', 'Emergency', 'emergency', 3000000, 1, '2026-01-01T00:00:00Z', 'needs'),
        ('{p}bk', '{u}', 'Backup', 'emergency', 10000000, 2, '2026-01-01T00:00:00Z', 'needs')").await;
    exec(t, s, &p, "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, created_at) VALUES
        ('{p}em', 2000000, '2026-08-01', '2026-08-01T00:00:00Z'), ('{p}bk', 634500, '2026-08-01', '2026-08-01T00:00:00Z')").await;
    p
}

fn account<'a>(plan: &'a Value, id: &str) -> &'a Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == id).unwrap_or_else(|| panic!("no {id}: {plan}"))
}

async fn checks(t: &TestApp, account: &str) -> Vec<(i64, i64)> {
    sqlx::query_as("SELECT expected_paise, bank_paise FROM balance_checks WHERE account_id = ? ORDER BY at, created_at").bind(account).fetch_all(&t.db).await.unwrap()
}

fn typed(account: &str, balance: &str) -> Value {
    json!({ "account_id": account, "balance": balance })
}

#[tokio::test]
async fn a_typed_figure_that_disagrees_records_a_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    let r = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,564"), Some("typed-1")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["balance_paise"], 2_056_400, "{}", r.text);
    assert_eq!(checks(&t, &kotak).await, [(2_046_400, 2_056_400)]);
    let source: String = sqlx::query_scalar("SELECT balance_source FROM accounts WHERE account_id = ?").bind(&kotak).fetch_one(&t.db).await.unwrap();
    assert_eq!(source, "typed");
    let check = account(&summary(&t, &s).await, &kotak)["bank_check"].clone();
    assert_eq!((check["expected_paise"].as_i64(), check["bank_paise"].as_i64(), check["diff_paise"].as_i64()), (Some(2_046_400), Some(2_056_400), Some(10_000)), "{check}");
    // The same key is the same write: replayed, not typed twice.
    let again = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,564"), Some("typed-1")).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(checks(&t, &kotak).await.len(), 1);
}

#[tokio::test]
async fn a_typed_figure_that_agrees_clears_the_open_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    // An open check: the bank's text said ₹100 more than joy knew (its figure is Kotak's real one).
    exec(&t, &s, &p, "UPDATE accounts SET balance_source = 'bank_text' WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO balance_checks (check_id, account_id, txn_id, at, expected_paise, bank_paise, created_at)
        VALUES ('{p}c1', '{p}kotak', NULL, '2026-12-10T00:00:00Z', 2036400, 2046400, '2026-12-10T00:00:00Z')").await;
    assert_eq!(account(&summary(&t, &s).await, &kotak)["bank_check"]["diff_paise"], 10_000);
    let r = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20464"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(account(&summary(&t, &s).await, &kotak)["bank_check"].is_null(), "agreeing clears it");
    assert_eq!(checks(&t, &kotak).await.last(), Some(&(2_046_400, 2_046_400)));
}

#[tokio::test]
async fn retyping_at_the_same_instant_replaces_the_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,564"), None).await;
    // A typo fixed in the same instant: still checked against what joy expected before either.
    let r = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,464"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(account(&summary(&t, &s).await, &kotak)["bank_check"].is_null());
    assert_eq!(checks(&t, &kotak).await, [(2_046_400, 2_046_400)]);
}

#[tokio::test]
async fn a_typed_balance_is_checked_and_owned() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let r = post_as(&t, &s, "/api/account/update_balance", typed(&format!("{p}kotak"), "lots"), None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("balance")), "{}", r.text);
    // The old body (integer paise) still works.
    let r = post_as(&t, &s, "/api/account/update_balance", json!({"account_id": format!("{p}hdfc"), "balance_paise": 3_400_000}), None).await;
    assert_eq!((r.status, r.json["balance_paise"].as_i64()), (StatusCode::OK, Some(3_400_000)), "{}", r.text);
    let other = person(&t).await;
    let r = post_as(&t, &other, "/api/account/update_balance", typed(&format!("{p}kotak"), "1"), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
}

/// S2-R25: the typed figure that closes a reserve gap lowers a before-answer's undated amount in
/// its own transaction, with no look at the plan between; a later loss is then asked.
#[tokio::test]
async fn a_typed_figure_closing_the_gap_lowers_the_before_answer() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    let before = format!("before:{kotak}");
    let plan = summary(&t, &s).await;
    let gap = account(&plan, &kotak)["gap"]["paise"].as_i64().expect("a gap");
    let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": before, "parts": [{"kind": "invested", "amount_paise": gap}]}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let stored = || async { t.scalar(&format!("SELECT undated_paise FROM reserve_before_answers WHERE user_id = '{}'", s.user_id)).await };
    assert_eq!(stored().await, gap);
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 06:30:00 UTC)).await;
    let up = 2_046_400 + gap;
    let r = post_as(&later, &s, "/api/account/update_balance", json!({"account_id": kotak, "balance_paise": up}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(stored().await, 0, "lowered by the typed figure's own write");
    let last = app_at(Some(t.db.clone()), datetime!(2026-12-10 07:30:00 UTC)).await;
    let r = post_as(&last, &s, "/api/account/update_balance", json!({"account_id": kotak, "balance_paise": up - 300_000}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = summary(&last, &s).await;
    // S3-R2: nothing was short after the typed figure inside the window, so the later ₹3,000 is not
    // money from before (the old answer never takes it): the gap says Kotak holds less.
    let q = plan["questions"].as_array().unwrap().iter().find(|q| q["txn_id"] == before).cloned().expect("listed with its answer");
    assert_eq!(q["amount_paise"].as_i64().unwrap() - q["answered_paise"].as_i64().unwrap(), 0, "{q}");
    let k = account(&plan, &kotak);
    assert_eq!(k["gap"]["paise"].as_i64(), Some(300_000), "{k}");
    assert_eq!(k["gap"]["text"], "Kotak holds ₹3,000 less than its goals are promised");
    assert_eq!(stored().await, 0, "never raised");
}

/// `POST /api/account/create` (the old path the old web calls): a new account, its typed balance
/// the real figure from now; values that can't be used are 422.
#[tokio::test]
async fn an_account_is_created_with_its_typed_balance() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "Kotak", "kind": "bank", "role": "reserve", "last_4_digits": "2222", "balance": "20,464"}), Some("acct-1")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json["account_id"].as_str().unwrap().to_string();
    let row: (i64, i64, String, String, String) = sqlx::query_as("SELECT balance_paise, base_paise, balance_as_of, balance_source, role FROM accounts WHERE account_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (2_046_400, 2_046_400, "2026-12-10T04:30:00Z".to_string(), "typed".to_string(), "reserve".to_string()));
    assert!(checks(&t, &id).await.is_empty(), "nothing to check a first figure against");
    let r = t.call(Method::GET, "/api/accounts", &[("authorization", &s.bearer())], None).await;
    assert_eq!(r.json.as_array().unwrap().len(), 1, "{}", r.text);
    // Without a balance it has no real figure yet.
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "Wallet", "kind": "cash"}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    for bad in [json!({"name": " ", "kind": "bank"}), json!({"name": "X", "kind": "gold"}), json!({"name": "X", "kind": "bank", "role": "boss"}), json!({"name": "X", "kind": "bank", "last_4_digits": "12a4"})] {
        let r = post_as(&t, &s, "/api/account/create", bad.clone(), None).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {}", r.text);
    }
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "X", "kind": "bank", "balance": "abc"}), None).await;
    assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("balance")), "{}", r.text);
}

/// A figure older than the bank's latest is refused, changes nothing, and frees its key.
#[tokio::test]
async fn a_typed_figure_older_than_the_banks_is_refused() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    t.exec(&format!("UPDATE accounts SET balance_as_of = '2026-12-10T05:00:00Z', balance_source = 'bank_text' WHERE account_id = '{kotak}'")).await;
    let snaps_before = t.scalar("SELECT COUNT(*) FROM balance_snapshots").await;
    let r = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "1"), Some("k409")).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert!(checks(&t, &kotak).await.is_empty());
    assert_eq!(t.scalar("SELECT COUNT(*) FROM balance_snapshots").await, snaps_before);
    assert_eq!(t.scalar(&format!("SELECT balance_paise FROM accounts WHERE account_id = '{kotak}'")).await, 2_046_400);
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 06:00:00 UTC)).await;
    let r = post_as(&later, &s, "/api/account/update_balance", typed(&kotak, "1"), Some("k409")).await;
    assert_eq!(r.status, StatusCode::OK, "the refused key is free again: {}", r.text);
}

/// S2-R37: a typo fixed a minute later is checked against what the typo was checked against; the
/// typo's check leaves the chain. Agreeing clears; differing records against that expectation.
#[tokio::test]
async fn a_typo_fixed_a_minute_later_is_checked_against_the_earlier_expectation() {
    for (fix, want) in [("20,464", None), ("19,000", Some((2_046_400, 1_900_000)))] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        let kotak = format!("{p}kotak");
        let r = post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,564"), None).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 04:31:00 UTC)).await;
        let r = post_as(&later, &s, "/api/account/update_balance", typed(&kotak, fix), None).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        let check = account(&summary(&later, &s).await, &kotak)["bank_check"].clone();
        match want {
            None => assert!(check.is_null(), "{fix}: {check}"),
            Some((expected, bank)) => assert_eq!((check["expected_paise"].as_i64(), check["bank_paise"].as_i64()), (Some(expected), Some(bank)), "{fix}: {check}"),
        }
        let left = checks(&t, &kotak).await;
        assert_eq!(left.len(), 1, "the typo's check is gone: {left:?}");
    }
}

/// S2-R37: money that moved between the typo and its fix still counts in what joy expected.
#[tokio::test]
async fn a_typo_fix_counts_the_moves_since_the_typo() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    post_as(&t, &s, "/api/account/update_balance", typed(&kotak, "20,564"), None).await;
    exec(&t, &s, &p, "INSERT INTO balance_moves (move_id, account_id, at, amount_paise, txn_id, created_at) VALUES ('{p}mv', '{p}kotak', '2026-12-10T04:30:30Z', -10000, NULL, '2026-12-10T04:30:30Z')").await;
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 04:31:00 UTC)).await;
    post_as(&later, &s, "/api/account/update_balance", typed(&kotak, "20,364"), None).await;
    assert!(account(&summary(&later, &s).await, &kotak)["bank_check"].is_null(), "₹20,464 then ₹100 out: ₹20,364 agrees");
}

#[tokio::test]
async fn a_negative_balance_is_refused_on_both_bodies() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let hdfc = format!("{p}hdfc");
    for body in [typed(&hdfc, "-500"), json!({"account_id": hdfc, "balance_paise": -50_000})] {
        let r = post_as(&t, &s, "/api/account/update_balance", body.clone(), None).await;
        assert_eq!((r.status, r.json["field"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("balance")), "{body}: {}", r.text);
    }
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "X", "kind": "bank", "balance_paise": -1}), None).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
}

/// An account keeps every old field, checked as the old app did; an RD kept for Dates counts as Dates.
#[tokio::test]
async fn an_account_keeps_its_deposit_fields_and_purpose() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "Trips RD", "kind": "rd", "purpose": "dates", "balance": "2,000",
        "maturity_date": "2027-03-31", "interest_bps": 725, "renewal": "renew_all", "payout_account_id": format!("{p}hdfc")}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json["account_id"].as_str().unwrap().to_string();
    let row: (Option<String>, Option<String>, Option<i64>, String, Option<String>, bool) =
        sqlx::query_as("SELECT purpose, maturity_date, interest_bps, renewal, payout_account_id, locked FROM accounts WHERE account_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (Some("dates".into()), Some("2027-03-31".into()), Some(725), "renew_all".into(), Some(format!("{p}hdfc")), true));
    let plan = summary(&t, &s).await;
    assert!(account(&plan, &id)["earmarks"].as_array().unwrap().iter().any(|e| e["kind"] == "dates"), "{}", account(&plan, &id));
    // The old checks, now 422s; someone else's payout account is 400.
    for bad in [
        json!({"name": "X", "kind": "bank", "purpose": "dates"}),
        json!({"name": "X", "kind": "rd", "purpose": "trips"}),
        json!({"name": "X", "kind": "rd", "renewal": "forever"}),
        json!({"name": "X", "kind": "rd", "maturity_date": "31/03/2027"}),
    ] {
        let r = post_as(&t, &s, "/api/account/create", bad.clone(), None).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {}", r.text);
    }
    let other = person(&t).await;
    let r = post_as(&t, &other, "/api/account/create", json!({"name": "X", "kind": "rd", "payout_account_id": format!("{p}hdfc")}), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    // A debit card's own digits may follow the account's (the old rule).
    let r = post_as(&t, &s, "/api/account/create", json!({"name": "Y", "kind": "bank", "last_4_digits": "4821, 5310"}), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

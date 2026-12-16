//! Sort by payee (restore A9): `GET /api/ingest/payees` lists the payees behind the uncategorised
//! debits of the last year (count, money, last day, a suggested category), and
//! `POST /api/ingest/payees/categorize` files every one of a payee's uncategorised rows at once, by
//! hand (locked), optionally remembering the payee for the next texts and statements.

use axum::http::StatusCode;
use serde_json::json;
use time::Duration;

use super::{account, get_as, person, post_as, today};
use crate::common::{COUNTER, Session, TestApp};

const LIST: &str = "/api/ingest/payees";
const CATEGORIZE: &str = "/api/ingest/payees/categorize";

#[allow(clippy::too_many_arguments)]
async fn row(t: &TestApp, s: &Session, acct: &str, payee: Option<&str>, paise: i64, category: &str, direction: &str, locked: bool, days_ago: i64) -> String {
    let id = format!("py{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, category_locked)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'sms', ?, ?)",
    )
    .bind(&id)
    .bind(&s.user_id)
    .bind((today() - Duration::days(days_ago)).to_string())
    .bind(direction)
    .bind(paise)
    .bind(payee)
    .bind(category)
    .bind(acct)
    .bind(format!("py:{id}"))
    .bind(locked)
    .execute(&t.db)
    .await
    .unwrap();
    id
}

async fn category_of(t: &TestApp, id: &str) -> (String, bool) {
    sqlx::query_as("SELECT category, category_locked FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn payees_list_then_file_every_row_of_one() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 0, None).await;
    let r1 = row(&t, &s, &acct, Some("RAVI KUMAR"), 60_000, "uncategorized", "debit", false, 3).await;
    let r2 = row(&t, &s, &acct, Some("ravi  kumar"), 50_000, "uncategorized", "debit", false, 9).await;
    row(&t, &s, &acct, Some("ZQX EXAMPLE"), 20_000, "uncategorized", "debit", false, 2).await;
    // Not counted: filed, locked, a credit, over a year old.
    let filed = row(&t, &s, &acct, Some("RAVI KUMAR"), 99_000, "food", "debit", false, 1).await;
    let locked = row(&t, &s, &acct, Some("RAVI KUMAR"), 70_000, "uncategorized", "debit", true, 1).await;
    let credit = row(&t, &s, &acct, Some("RAVI KUMAR"), 40_000, "uncategorized", "credit", false, 1).await;
    let old = row(&t, &s, &acct, Some("RAVI KUMAR"), 900_000, "uncategorized", "debit", false, 400).await;
    // Someone else's row of the same payee is never seen or filed.
    let other = person(&t).await;
    let theirs_acct = account(&t, &other, 0, None).await;
    let theirs = row(&t, &other, &theirs_acct, Some("RAVI KUMAR"), 500_000, "uncategorized", "debit", false, 1).await;

    let l = get_as(&t, &s, LIST).await;
    assert_eq!(l.status, StatusCode::OK, "{}", l.text);
    assert_eq!(l.json["total_uncategorized_paise"], 130_000, "{}", l.text);
    let p = &l.json["payees"][0];
    assert_eq!((p["payee"].as_str(), p["count"].as_i64(), p["paise"].as_i64()), (Some("RAVI KUMAR"), Some(2), Some(110_000)), "{}", l.text);
    assert_eq!(p["suggestion"], "people");
    assert_eq!(p["last_on"], (today() - Duration::days(3)).to_string());
    assert_eq!(l.json["payees"][1]["payee"], "ZQX EXAMPLE");

    let r = post_as(&t, &s, CATEGORIZE, json!({ "payee": " ravi KUMAR ", "category": "people", "remember": true })).await;
    assert_eq!((r.status, r.json["updated"].as_i64()), (StatusCode::OK, Some(2)), "{}", r.text);
    assert_eq!(category_of(&t, &r1).await, ("people".into(), true), "filed by hand: locked");
    assert_eq!(category_of(&t, &r2).await, ("people".into(), true));
    for (id, was) in [(&filed, "food"), (&locked, "uncategorized"), (&credit, "uncategorized"), (&old, "uncategorized"), (&theirs, "uncategorized")] {
        assert_eq!(category_of(&t, id).await.0, was, "{id}");
    }
    // Remembered: the payee's next rows come in filed.
    let rule: Option<String> = sqlx::query_scalar("SELECT category FROM merchant_rules WHERE user_id = ? AND pattern = 'ravi kumar'").bind(&s.user_id).fetch_optional(&t.db).await.unwrap();
    assert_eq!(rule.as_deref(), Some("people"));
    let l = get_as(&t, &s, LIST).await;
    assert_eq!(l.json["payees"].as_array().map(Vec::len), Some(1), "{}", l.text);
}

#[tokio::test]
async fn categorize_refuses_an_unknown_category_or_no_payee() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 0, None).await;
    let r1 = row(&t, &s, &acct, Some("RAVI KUMAR"), 60_000, "uncategorized", "debit", false, 3).await;
    for body in [json!({ "payee": "RAVI KUMAR", "category": "yachts" }), json!({ "payee": "  ", "category": "food" })] {
        let r = post_as(&t, &s, CATEGORIZE, body.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body} -> {}", r.text);
    }
    assert_eq!(category_of(&t, &r1).await, ("uncategorized".into(), false));
    // Without remember, no payee-wide rule is kept.
    let r = post_as(&t, &s, CATEGORIZE, json!({ "payee": "RAVI KUMAR", "category": "people" })).await;
    assert_eq!(r.json["updated"], 1, "{}", r.text);
    let rules: i64 = sqlx::query_scalar("SELECT count(*) FROM merchant_rules WHERE user_id = ? AND pattern = 'ravi kumar'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rules, 0);
}

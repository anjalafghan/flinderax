//! Money › Spending's breakdown (restore A7): `GET /api/ingest/spending` sums the pay period's
//! spending per category and payee, money in and out, and six months of both, in Rust; the page only
//! shows them. Another person's rows are never counted.

use axum::http::StatusCode;
use time::Duration;

use super::{account, get_as, person, today};
use crate::common::{COUNTER, Session, TestApp};

#[allow(clippy::too_many_arguments)]
async fn row(t: &TestApp, s: &Session, acct: &str, direction: &str, paise: i64, category: &str, payee: &str, days_ago: i64) {
    let id = format!("sp{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'sms', ?)",
    )
    .bind(&id)
    .bind(&s.user_id)
    .bind((today() - Duration::days(days_ago)).to_string())
    .bind(direction)
    .bind(paise)
    .bind(payee)
    .bind(category)
    .bind(acct)
    .bind(format!("sp:{id}"))
    .execute(&t.db)
    .await
    .unwrap();
}

#[tokio::test]
async fn the_breakdown_is_summed_on_the_server() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 0, None).await;
    t.exec(&format!("UPDATE accounts SET role = 'spending' WHERE account_id = '{acct}'")).await;
    // No pay yet: the period is the plan's (from today).
    row(&t, &s, &acct, "debit", 40_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &acct, "debit", 20_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &acct, "debit", 1_000_000, "transfer", "KOTAK", 0).await;
    row(&t, &s, &acct, "credit", 5_000_000, "income", "DEMO CORP", 0).await;
    let other = person(&t).await;
    let theirs = account(&t, &other, 0, None).await;
    row(&t, &other, &theirs, "debit", 999_000, "food", "CAFE EXAMPLE", 0).await;

    let r = get_as(&t, &s, "/api/ingest/spending").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let plan = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(r.json["start"], plan["period"]["start"], "{}", r.text);
    assert_eq!((r.json["in_paise"].as_i64(), r.json["out_paise"].as_i64()), (Some(5_000_000), Some(60_000)), "{}", r.text);
    assert_eq!(r.json["categories"][0]["category"], "food");
    assert_eq!(r.json["categories"][0]["paise"], 60_000);
    assert_eq!(r.json["payees"][0]["payee"], "CAFE EXAMPLE");
    assert_eq!(r.json["payees"][0]["count"], 2);
    assert_eq!(r.json["months"].as_array().map(Vec::len), Some(6));
    assert_eq!(r.json["months"][5]["out_paise"], 60_000);
}

/// Batch A fix round 1: "Spent" is the plan's own spending (what the allowance is counted against),
/// so the breakdown and the plan never disagree: a debit from the reserve, a fixed payment the plan
/// holds and a transfer are not spent; the categories add up to it.
#[tokio::test]
async fn spent_is_the_plans_spending() {
    let t = super::app().await;
    let s = person(&t).await;
    let hdfc = account(&t, &s, 0, None).await;
    let kotak = account(&t, &s, 0, None).await;
    t.exec(&format!("UPDATE accounts SET role = 'spending' WHERE account_id = '{hdfc}'")).await;
    t.exec(&format!("UPDATE accounts SET role = 'reserve' WHERE account_id = '{kotak}'")).await;
    row(&t, &s, &hdfc, "debit", 40_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &hdfc, "debit", 25_000, "shopping", "SHOP EXAMPLE", 0).await;
    row(&t, &s, &hdfc, "debit", 2_200_000, "rent", "LANDLORD", 0).await;
    row(&t, &s, &hdfc, "debit", 1_000_000, "transfer", "KOTAK", 0).await;
    row(&t, &s, &kotak, "debit", 70_000, "food", "BIG DINNER", 0).await;

    let plan = get_as(&t, &s, "/api/dashboard/summary").await;
    assert_eq!(plan.status, StatusCode::OK, "{}", plan.text);
    let spent = plan.json["spending"]["spent_paise"].as_i64().unwrap();
    assert_eq!(spent, 65_000, "the plan's own figure");
    let r = get_as(&t, &s, "/api/ingest/spending").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["out_paise"].as_i64(), Some(spent), "{}", r.text);
    let by: i64 = r.json["categories"].as_array().unwrap().iter().map(|c| c["paise"].as_i64().unwrap()).sum();
    assert_eq!(by, spent, "{}", r.text);
    assert_eq!(r.json["categories"][0]["category"], "food");
    assert_eq!(r.json["categories"][0]["paise"], 40_000);
}

/// S7-T1: office travel is a need with its own budget, never the allowance's, but what went on it is
/// still spending here (the rickshaw and the fares, never a top-up): Spent is the allowance's spending
/// plus it, and the categories still add up to Spent exactly.
#[tokio::test]
async fn office_travel_is_shown_as_spent_beside_the_allowance() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 0, None).await;
    t.exec(&format!("UPDATE accounts SET role = 'spending' WHERE account_id = '{acct}'")).await;
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, spread, created_at)
         VALUES (?, ?, 'Office travel', 54000, 1, ?, 'office_travel', 'needs', 'monthly', 1, '2026-01-01T00:00:00Z')",
    )
    .bind(format!("office-{}", s.user_id))
    .bind(&s.user_id)
    .bind(&acct)
    .execute(&t.db)
    .await
    .unwrap();
    row(&t, &s, &acct, "debit", 4_000, "office_travel", "RICKSHAW", 0).await;
    row(&t, &s, &acct, "debit", 10_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &acct, "debit", 30_000, "transfer", "RWALLET TOP UP", 0).await;

    let plan = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(plan["spending"]["spent_paise"], 10_000, "the allowance never sees office travel");
    let r = get_as(&t, &s, "/api/ingest/spending").await;
    assert_eq!(r.json["out_paise"], 14_000, "{}", r.text);
    let cats: Vec<(String, i64)> = r.json["categories"].as_array().unwrap().iter().map(|c| (c["category"].as_str().unwrap().to_string(), c["paise"].as_i64().unwrap())).collect();
    assert_eq!(cats, [("food".to_string(), 10_000), ("office_travel".to_string(), 4_000)]);
}

/// Several payments filed at once: all of them, locked as filed by hand, or none.
#[tokio::test]
async fn several_payments_are_filed_together_or_not_at_all() {
    let t = super::app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let acct = account(&t, &s, 0, None).await;
    let theirs = account(&t, &other, 0, None).await;
    for payee in ["TEA ONE", "TEA TWO"] {
        row(&t, &s, &acct, "debit", 1_000, "uncategorized", payee, 0).await;
    }
    row(&t, &other, &theirs, "debit", 1_000, "uncategorized", "NOT YOURS", 0).await;
    let ids = async |who: &Session| -> Vec<String> { sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ?").bind(&who.user_id).fetch_all(&t.db).await.unwrap() };
    let filed = async || t.scalar(&format!("SELECT COUNT(*) FROM transactions WHERE user_id = '{}' AND category = 'food' AND category_locked = 1", s.user_id)).await;
    let file = async |txn_ids: Vec<String>, category: &str| {
        t.call(axum::http::Method::POST, "/api/ingest/transactions/file", &[("authorization", &s.bearer())], Some(serde_json::json!({"txn_ids": txn_ids, "category": category}))).await
    };
    let mine = ids(&s).await;
    let with_theirs = [mine.clone(), ids(&other).await].concat();
    assert_eq!(file(with_theirs, "food").await.status, StatusCode::NOT_FOUND);
    assert_eq!(filed().await, 0, "none of it when one is refused");
    assert_eq!(file(vec![], "food").await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(file(mine.clone(), "no-such").await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = file(mine, "food").await;
    assert_eq!((r.status, r.json["recategorized"].as_i64()), (StatusCode::OK, Some(2)), "{}", r.text);
    assert_eq!(filed().await, 2);
}

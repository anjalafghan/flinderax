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

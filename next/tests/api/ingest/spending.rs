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
    // No pay yet: the period is the calendar month.
    row(&t, &s, &acct, "debit", 40_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &acct, "debit", 20_000, "food", "CAFE EXAMPLE", 0).await;
    row(&t, &s, &acct, "debit", 1_000_000, "transfer", "KOTAK", 0).await;
    row(&t, &s, &acct, "credit", 5_000_000, "income", "DEMO CORP", 0).await;
    let other = person(&t).await;
    let theirs = account(&t, &other, 0, None).await;
    row(&t, &other, &theirs, "debit", 999_000, "food", "CAFE EXAMPLE", 0).await;

    let r = get_as(&t, &s, "/api/ingest/spending").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let month_start = format!("{}-01", &today().to_string()[..7]);
    assert_eq!(r.json["start"], month_start.as_str(), "{}", r.text);
    assert_eq!((r.json["in_paise"].as_i64(), r.json["out_paise"].as_i64()), (Some(5_000_000), Some(60_000)), "{}", r.text);
    assert_eq!(r.json["categories"][0]["category"], "food");
    assert_eq!(r.json["categories"][0]["paise"], 60_000);
    assert_eq!(r.json["payees"][0]["payee"], "CAFE EXAMPLE");
    assert_eq!(r.json["payees"][0]["count"], 2);
    assert_eq!(r.json["months"].as_array().map(Vec::len), Some(6));
    assert_eq!(r.json["months"][5]["out_paise"], 60_000);
}

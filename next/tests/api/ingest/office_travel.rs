//! Office travel (owner test feedback O-5): its own category, everyday spending unless a spread
//! fixed payment of that category takes it. A commute payee (metro, train, bus, UTS) is only
//! *suggested* as office travel on the Transactions page, and only once there is an office travel
//! fixed payment: nothing refiles a row by itself, a locked row is never offered it, and neither a
//! tap on the suggestion nor a statement's re-check moves an older row into it.

use axum::http::StatusCode;
use serde_json::{Value, json};
use time::Duration;

use super::{account, get_as, person, post_as, today};
use crate::common::{COUNTER, Session, TestApp};

async fn row(t: &TestApp, s: &Session, acct: &str, payee: &str, category: &str, locked: bool, days_ago: i64) -> String {
    let id = format!("ot{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, category_locked)
         VALUES (?, ?, ?, 'debit', 30000, ?, ?, ?, 'sms', ?, ?)",
    )
    .bind(&id)
    .bind(&s.user_id)
    .bind((today() - Duration::days(days_ago)).to_string())
    .bind(payee)
    .bind(category)
    .bind(acct)
    .bind(format!("ot:{id}"))
    .bind(locked)
    .execute(&t.db)
    .await
    .unwrap();
    id
}

async fn office_travel_commitment(t: &TestApp, s: &Session, acct: &str) {
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, spread, created_at)
         VALUES (?, ?, 'office travel', 100000, 1, ?, 'office_travel', 'needs', 'monthly', 1, '2026-01-01T00:00:00Z')",
    )
    .bind(format!("c{}", s.user_id))
    .bind(&s.user_id)
    .bind(acct)
    .execute(&t.db)
    .await
    .unwrap();
}

async fn listed(t: &TestApp, s: &Session) -> Vec<Value> {
    let month = &today().to_string()[..7];
    let r = get_as(t, s, &format!("/api/ingest/transactions?month={month}")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().clone()
}

fn suggestion(rows: &[Value], id: &str) -> Value {
    rows.iter().find(|r| r["txn_id"] == id).unwrap()["suggested_category"].clone()
}

async fn category(t: &TestApp, id: &str) -> (String, bool) {
    sqlx::query_as("SELECT category, category_locked FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn commute_payees_are_suggested_only_with_an_office_travel_payment() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 1_000_000, None).await;
    let uts = row(&t, &s, &acct, "Indian Railways UTS", "transport", false, 0).await;
    let metro = row(&t, &s, &acct, "MUMBAI METRO ONE", "uncategorized", false, 0).await;
    let bus = row(&t, &s, &acct, "NMMT TURBE C3125", "transport", true, 0).await;
    let cafe = row(&t, &s, &acct, "Cafe Example", "food", false, 0).await;
    let cab = row(&t, &s, &acct, "Uber", "transport", false, 0).await;

    // No office travel payment: nothing is offered.
    let rows = listed(&t, &s).await;
    assert!(rows.iter().all(|r| r["suggested_category"].is_null()), "{rows:?}");

    office_travel_commitment(&t, &s, &acct).await;
    let rows = listed(&t, &s).await;
    assert_eq!(suggestion(&rows, &uts), "office_travel");
    assert_eq!(suggestion(&rows, &metro), "office_travel");
    assert!(suggestion(&rows, &bus).is_null(), "locked by hand: the owner's word");
    assert!(suggestion(&rows, &cafe).is_null());
    assert!(suggestion(&rows, &cab).is_null(), "a cab is not the commute");
    // Only a suggestion: the rows are as they were.
    assert_eq!(category(&t, &uts).await, ("transport".into(), false));
    assert_eq!(category(&t, &metro).await, ("uncategorized".into(), false));
}

#[tokio::test]
async fn taking_the_suggestion_files_that_row_and_no_older_one() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 1_000_000, None).await;
    office_travel_commitment(&t, &s, &acct).await;
    let older = row(&t, &s, &acct, "MUMBAI METRO ONE", "uncategorized", false, 20).await;
    let now = row(&t, &s, &acct, "MUMBAI METRO ONE", "uncategorized", false, 0).await;
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": now, "category": "office_travel", "remember": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["recategorized"], 0, "{}", r.text);
    assert_eq!(category(&t, &now).await, ("office_travel".into(), true));
    assert_eq!(category(&t, &older).await, ("uncategorized".into(), false), "an older row is never refiled");
}

const HEADER: &str = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";

fn statement(day: time::Date, payee: &str, reference: &str) -> String {
    let d = format!("{:02}/{:02}/{:02}", day.day(), day.month() as u8, day.year() % 100);
    format!("{HEADER}{d},UPI-{payee}-pay.example@okbank-EXMP0000001-{reference}-PAY,{d},300.00,,0000{reference},5000.00")
}

#[tokio::test]
async fn a_statement_recheck_never_moves_an_older_row_into_office_travel() {
    let t = super::app().await;
    let s = person(&t).await;
    let typed = joy_next::time::to_rfc3339(super::pinned() - Duration::days(30));
    let acct = account(&t, &s, 1_000_000, Some((&typed, "typed"))).await;
    let first = statement(today() - Duration::days(20), "INDIAN RAILWAYS UTS", "612345678901");
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": first, "account_id": acct })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let (id, before): (String, String) = sqlx::query_as("SELECT txn_id, category FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_ne!(before, "office_travel");
    // The payee is now remembered as office travel (as a tap elsewhere would remember it).
    sqlx::query("INSERT INTO merchant_rules (user_id, pattern, category) VALUES (?, 'indian railways uts', 'office_travel')").bind(&s.user_id).execute(&t.db).await.unwrap();
    let second = statement(today() - Duration::days(3), "INDIAN RAILWAYS UTS", "612345678902");
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": second, "account_id": acct })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(category(&t, &id).await.0, before, "the older row stays as it was");
    // The new row follows the payee's rule.
    let new: String = sqlx::query_scalar("SELECT category FROM transactions WHERE user_id = ? AND txn_id <> ?").bind(&s.user_id).bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(new, "office_travel");
}

async fn listed_in(t: &TestApp, s: &Session, day: time::Date) -> Vec<Value> {
    let month = &day.to_string()[..7];
    let r = get_as(t, s, &format!("/api/ingest/transactions?month={month}")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().clone()
}

/// Minor 5: "Office travel?" is offered only in this pay period, which is what the fixed payment
/// pays down; a commute row from before payday is left as it is.
#[tokio::test]
async fn suggestion_only_in_this_pay_period() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 1_000_000, None).await;
    office_travel_commitment(&t, &s, &acct).await;
    // Payday is today: this pay period starts today.
    sqlx::query("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES (?, ?, 'Salary', 9500000, ?, ?, '2026-01-01T00:00:00Z')")
        .bind(format!("i{}", s.user_id))
        .bind(&s.user_id)
        .bind(i64::from(today().day()))
        .bind(&acct)
        .execute(&t.db)
        .await
        .unwrap();
    let old = row(&t, &s, &acct, "MUMBAI METRO ONE", "transport", false, 1).await;
    let now = row(&t, &s, &acct, "MUMBAI METRO ONE", "transport", false, 0).await;
    assert!(suggestion(&listed_in(&t, &s, today() - Duration::days(1)).await, &old).is_null(), "before this pay period");
    assert_eq!(suggestion(&listed(&t, &s).await, &now), "office_travel");
}

/// Minor 6: the commute words match whole words only.
#[tokio::test]
async fn metropolis_is_not_the_metro() {
    let t = super::app().await;
    let s = person(&t).await;
    let acct = account(&t, &s, 1_000_000, None).await;
    office_travel_commitment(&t, &s, &acct).await;
    let metro = row(&t, &s, &acct, "METRO", "uncategorized", false, 0).await;
    let one = row(&t, &s, &acct, "Mumbai Metro One", "transport", false, 0).await;
    let lab = row(&t, &s, &acct, "Metropolis labs", "uncategorized", false, 0).await;
    let rows = listed(&t, &s).await;
    assert_eq!(suggestion(&rows, &metro), "office_travel");
    assert_eq!(suggestion(&rows, &one), "office_travel");
    assert!(suggestion(&rows, &lab).is_null(), "a diagnostics lab is not the commute");
}

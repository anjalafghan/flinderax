//! Bank texts and statements into the ledger: the hook, a paste, the unread inbox, statements,
//! the category a correction teaches, and how fresh each balance is. The parser's own fixtures are
//! the ported modules below.

mod manual;
mod office_travel;
mod spending;
mod sms_fixtures;
mod sms_parse_golden;
mod tags;
mod statement_notes;
mod wallet;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::{Date, Duration, OffsetDateTime};

use crate::common::{self, COUNTER, Res, Session, TestApp};

async fn person(t: &TestApp) -> Session {
    t.sign_up(&format!("ingest{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn hook(t: &TestApp, key: &str, text: &str) -> Res {
    t.call(Method::POST, "/api/hook/ingest", &[("x-ingest-key", key)], Some(json!({ "text": text }))).await
}

/// A new hook key for `s`.
async fn hook_key(t: &TestApp, s: &Session) -> String {
    let r = post_as(t, s, "/api/ingest/key/rotate", json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["key"].as_str().unwrap().to_string()
}

/// A bank account ending 1234 for `s`, with a balance set at `as_of` (or none yet).
async fn account(t: &TestApp, s: &Session, balance: i64, as_of: Option<(&str, &str)>) -> String {
    let id = format!("acct{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, last_4_digits, balance_as_of, balance_source)
         VALUES (?, ?, 'HDFC', 'bank', ?, ?, '1234', ?, ?)",
    )
    .bind(&id)
    .bind(&s.user_id)
    .bind(balance)
    .bind(balance)
    .bind(as_of.map(|a| a.0))
    .bind(as_of.map(|a| a.1))
    .execute(&t.db)
    .await
    .unwrap();
    id
}

async fn balance(t: &TestApp, id: &str) -> (i64, Option<String>, Option<String>) {
    sqlx::query_as("SELECT balance_paise, balance_as_of, balance_source FROM accounts WHERE account_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

/// The instant every test here runs at: noon (IST) of the day the binary started. The server's
/// clock is pinned to it, so "today" never turns over between a test and the server (no midnight
/// flake), and stays within hours of SQLite's own `'now'`.
fn pinned() -> OffsetDateTime {
    static AT: std::sync::OnceLock<OffsetDateTime> = std::sync::OnceLock::new();
    *AT.get_or_init(|| joy_next::time::local_instant(joy_next::time::today_local(330), "12:00", 330).unwrap())
}

/// An app whose clock is stopped at [`pinned`].
async fn app() -> TestApp {
    common::app_with(|s| s.at(pinned()), |_| axum::Router::new()).await
}

fn today() -> Date {
    joy_next::time::local_date(pinned(), 330)
}

/// `DD-MM-YY`, as the banks print it.
fn dmy(d: Date) -> String {
    format!("{:02}-{:02}-{:02}", d.day(), d.month() as u8, d.year() % 100)
}

fn now_z() -> String {
    joy_next::time::to_rfc3339(pinned())
}

/// A credit with "Avl Bal" and the bank's time of day.
fn timed_balance_text(day: Date, hms: &str, avl: &str) -> String {
    format!("INR 52,000.00 credited to A/c no. XX1234 on {} {hms} SALARY Cr from DEMO CORP. Avl Bal INR {avl} - Axis Bank", dmy(day))
}

/// A withdrawal with "Avl bal" and no time of day.
fn untimed_balance_text(day: Date, avl: &str) -> String {
    format!("Rs.10,000.00 withdrawn from HDFC Bank ATM XXXX1234 on {}. Avl bal Rs {avl}", dmy(day))
}

/// A UPI payment with no balance in it.
fn amount_only_text(day: Date, rs: &str, payee: &str, reference: &str) -> String {
    format!("Sent Rs.{rs} From HDFC Bank A/C *1234 To {payee} On {:02}/{:02}/{:02} Ref {reference} Not You?", day.day(), day.month() as u8, day.year() % 100)
}

#[tokio::test]
async fn same_alert_twice_is_one_row() {
    let t = app().await;
    let s = person(&t).await;
    let key = hook_key(&t, &s).await;
    let text = amount_only_text(today(), "250.00", "RAJU STORE", "430512345678");
    let first = hook(&t, &key, &text).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.json["status"], "created", "{}", first.text);
    assert_eq!(first.json["transaction"]["source"], "sms");
    // The same text pasted (or forwarded by email) is the same transaction.
    let again = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(again.json["status"], "duplicate", "{}", again.text);
    let by_email = t.call(Method::POST, "/api/hook/ingest", &[("x-ingest-key", &key)], Some(json!({"text": text, "source": "email"}))).await;
    assert_eq!(by_email.json["status"], "duplicate", "{}", by_email.text);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rows, 1);
    // The dedupe key is the old one: the bank reference and the direction.
    let key: String = sqlx::query_scalar("SELECT dedupe_key FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(key, "ref:430512345678:debit");
    // The key's last use is recorded as a Z instant.
    let used: String = sqlx::query_scalar("SELECT last_used_at FROM ingest_keys WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert!(used.ends_with('Z') && used.len() == 20, "{used}");
    let status = get_as(&t, &s, "/api/ingest/key/status").await;
    assert_eq!(status.json["has_key"], true, "{}", status.text);
}

#[tokio::test]
async fn avl_bal_text_sets_balance_and_freshness() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, None).await;
    // With the bank's own time: that moment (IST) as UTC.
    let yesterday = today() - Duration::days(1);
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": timed_balance_text(yesterday, "05:00:00", "60,000.00") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(r.json["balance_updated"]["balance_paise"], 6_000_000, "{}", r.text);
    let want = joy_next::time::to_rfc3339(joy_next::time::local_instant(yesterday, "05:00", 330).unwrap());
    assert_eq!(balance(&t, &id).await, (6_000_000, Some(want), Some("bank_text".into())));

    // Without a time: when it arrived.
    let before = now_z();
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": untimed_balance_text(today(), "40,000.50") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    let (paise, as_of, source) = balance(&t, &id).await;
    assert_eq!((paise, source.as_deref()), (4_000_050, Some("bank_text")));
    let as_of = as_of.unwrap();
    assert!(as_of >= before && as_of <= now_z(), "{as_of} is the receipt time");
    // The bank's figure is kept as a snapshot of the day, as before.
    let snaps: i64 = sqlx::query_scalar("SELECT count(*) FROM balance_snapshots WHERE account_id = ? AND source = 'alert'").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(snaps, 2);
}

#[tokio::test]
async fn amount_only_text_moves_estimate() {
    let t = app().await;
    let s = person(&t).await;
    let typed_at = joy_next::time::to_rfc3339(pinned() - Duration::hours(2));
    let id = account(&t, &s, 1_000_000, Some((&typed_at, "typed"))).await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "500.00", "RAJU STORE", "430512345601") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(r.json["balance_updated"]["balance_paise"], 950_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await, (950_000, Some(typed_at), Some("typed".into())), "moved; the real figure is still the typed one");
    assert_eq!(shown(&t, &s, &id).await["moves_since"], 1);

    // An account that never had a real figure moves too, and still has none.
    let s2 = person(&t).await;
    let fresh = account(&t, &s2, 0, None).await;
    let r = post_as(&t, &s2, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "100.00", "RAJU STORE", "430512345602") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(balance(&t, &fresh).await, (-10_000, None, None));
    assert_eq!(shown(&t, &s2, &fresh).await["moves_since"], 1);
}

#[tokio::test]
async fn older_text_never_overwrites_newer_balance() {
    let t = app().await;
    let s = person(&t).await;
    let typed_at = now_z();
    let id = account(&t, &s, 777_700, Some((&typed_at, "typed"))).await;
    let yesterday = today() - Duration::days(1);
    // Yesterday's "Avl Bal", with or without the time, is older than the balance typed just now.
    for text in [timed_balance_text(yesterday, "21:00:00", "1,000.00"), untimed_balance_text(yesterday, "2,000.00")] {
        let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
        assert_eq!(r.json["status"], "created", "{}", r.text);
        assert!(r.json["balance_updated"].is_null(), "{}", r.text);
    }
    // Nor does an older text without a balance move it: the typed balance already counts it.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(yesterday, "300.00", "RAJU STORE", "430512345603") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(balance(&t, &id).await, (777_700, Some(typed_at), Some("typed".into())));
    // A newer one does.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": untimed_balance_text(today(), "3,000.00") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 300_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await.2.as_deref(), Some("bank_text"));
}

#[tokio::test]
async fn unreadable_text_is_kept() {
    let t = app().await;
    let s = person(&t).await;
    let key = hook_key(&t, &s).await;
    for (id, age) in [("old", "-31 days"), ("recent", "-29 days")] {
        sqlx::query("INSERT INTO unrecognized_alerts (alert_id, user_id, text, received_at) VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%SZ','now', ?))")
            .bind(format!("{id}-{}", s.user_id))
            .bind(&s.user_id)
            .bind(format!("an {id} unread text"))
            .bind(age)
            .execute(&t.db)
            .await
            .unwrap();
    }
    let text = "HDFC Bank: there is a new entry on your A/c XX1234. Check NetBanking for details.";
    let r = hook(&t, &key, text).await;
    assert_eq!(r.json["status"], "unrecognized", "{}", r.text);
    // Kept as received, a Z instant; the one past 30 days is gone.
    let kept: Vec<(String, String, String)> =
        sqlx::query_as("SELECT text, source, received_at FROM unrecognized_alerts WHERE user_id = ? ORDER BY received_at").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!((kept[1].0.as_str(), kept[1].1.as_str()), (text, "sms"));
    assert!(kept[1].2.ends_with('Z'));
    let inbox = get_as(&t, &s, "/api/ingest/unrecognized").await;
    assert_eq!(inbox.status, StatusCode::OK, "{}", inbox.text);
    assert_eq!(inbox.json["count"], 2, "{}", inbox.text);
    assert_eq!(inbox.json["items"][0]["text"], text, "newest first");
    assert_eq!(inbox.json["by_bank"][0]["bank"], "HDFC", "{}", inbox.text);
    // A paste is answered on the spot and not kept; an OTP is never kept.
    post_as(&t, &s, "/api/ingest/parse", json!({ "text": "Another unreadable bank thing" })).await;
    hook(&t, &key, "123456 is your OTP for the payment. Do not share it.").await;
    assert_eq!(get_as(&t, &s, "/api/ingest/unrecognized").await.json["count"], 2);
    // Dismissed, it is gone.
    let first = inbox.json["items"][0]["alert_id"].as_str().unwrap().to_string();
    let r = post_as(&t, &s, "/api/ingest/unrecognized/dismiss", json!({ "alert_id": first })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(get_as(&t, &s, "/api/ingest/unrecognized").await.json["count"], 1);
}

const HEADER: &str = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";
const R1: &str = "01/11/26,UPI-RAVI KUMAR-RAVIK123@OKAXIS-SBIN0001234-612345678901-PAID VIA CRED,01/11/26,250.00,,612345678901,9750.00";
const R2: &str = "02/11/26,UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI,02/11/26,120.50,,612345678902,9629.50";

#[tokio::test]
async fn statement_import_adds_rows_and_balance() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, Some(("2026-10-01T10:00:00Z", "typed"))).await;
    let csv = format!("{HEADER}{R1}\r\n{R2}");
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": id })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["added"].as_i64(), r.json["chain_ok"].as_bool()), (Some(2), Some(true)), "{}", r.text);
    assert_eq!(r.json["balance_updated"]["balance_paise"], 962_950, "{}", r.text);
    // The closing balance is as of the end of the statement's last day in India.
    assert_eq!(balance(&t, &id).await, (962_950, Some("2026-11-02T18:29:59Z".into()), Some("statement".into())));
    let rows: Vec<(String, String, i64, i64)> =
        sqlx::query_as("SELECT occurred_on, dedupe_key, amount_paise, on_statement FROM transactions WHERE user_id = ? ORDER BY occurred_on").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "2026-11-01");
    assert!(rows[0].1.starts_with("stmt:2026-11-01:debit:25000:"), "{}", rows[0].1);
    // Again: all duplicates, and a balance typed later than the statement is kept.
    sqlx::query("UPDATE accounts SET balance_paise = 5, base_paise = 5, balance_as_of = ?, balance_source = 'typed' WHERE account_id = ?").bind(now_z()).bind(&id).execute(&t.db).await.unwrap();
    let again = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": id })).await;
    assert_eq!((again.json["added"].as_i64(), again.json["duplicates"].as_i64()), (Some(0), Some(2)), "{}", again.text);
    assert_eq!(again.json["balance_kept"]["balance_paise"], 5, "{}", again.text);
    assert_eq!(balance(&t, &id).await.0, 5);
    let imports: i64 = sqlx::query_scalar("SELECT count(*) FROM statement_imports WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(imports, 2);
}

/// S2-R41: a later statement of the same dates that does not list a row an earlier statement put
/// there counts it as not on the statement (counted only; nothing is deleted).
#[tokio::test]
async fn a_statement_row_a_later_statement_leaves_out_is_not_on_the_statement() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, Some(("2026-10-01T10:00:00Z", "typed"))).await;
    let r2_same_day = "01/11/26,UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI,01/11/26,120.50,,612345678902,9629.50";
    let a = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": format!("{HEADER}{R1}\r\n{r2_same_day}"), "account_id": id })).await;
    assert_eq!((a.json["added"].as_i64(), a.json["not_on_statement"].as_i64()), (Some(2), Some(0)), "{}", a.text);
    let b = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": format!("{HEADER}{R1}"), "account_id": id })).await;
    assert_eq!(b.status, StatusCode::OK, "{}", b.text);
    assert_eq!((b.json["duplicates"].as_i64(), b.json["not_on_statement"].as_i64()), (Some(1), Some(1)), "{}", b.text);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rows, 2, "counted, not deleted");
}

#[tokio::test]
async fn merchant_rule_categorises() {
    let t = app().await;
    let s = person(&t).await;
    let first = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "80.00", "NAVRANG HUB", "430512345611") })).await;
    assert_eq!(first.json["transaction"]["category"], "uncategorized", "{}", first.text);
    let second = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "90.00", "NAVRANG HUB", "430512345612") })).await;
    let txn = first.json["transaction"]["txn_id"].as_str().unwrap();
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "groceries", "remember": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["recategorized"], 1, "the other uncategorised one follows: {}", r.text);
    let other: String = sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(second.json["transaction"]["txn_id"].as_str()).fetch_one(&t.db).await.unwrap();
    assert_eq!(other, "groceries");
    // The next text from the same shop comes in categorised.
    let next = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "70.00", "NAVRANG HUB", "430512345613") })).await;
    assert_eq!(next.json["transaction"]["category"], "groceries", "{}", next.text);
    // The list shows this month's rows, the corrected one locked.
    let month = joy_next::rules::dates::month_key_of(today());
    let list = get_as(&t, &s, &format!("/api/ingest/transactions?month={month}")).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let rows = list.json.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().any(|r| r["txn_id"] == txn && r["category_locked"] == true), "{}", list.text);
    // An unknown category is refused; someone else's row is not found.
    let bad = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "nonsense" })).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    let stranger = person(&t).await;
    let theirs = post_as(&t, &stranger, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "food" })).await;
    assert_eq!(theirs.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hook_with_wrong_key_is_401() {
    let t = app().await;
    let s = person(&t).await;
    let key = hook_key(&t, &s).await;
    let text = amount_only_text(today(), "250.00", "RAJU STORE", "430512345699");
    assert_eq!(hook(&t, "fx_not-the-key", &text).await.status, StatusCode::UNAUTHORIZED);
    let none = t.call(Method::POST, "/api/hook/ingest", &[], Some(json!({ "text": text }))).await;
    assert_eq!(none.status, StatusCode::UNAUTHORIZED);
    // A session is not a hook key either.
    let bearer = t.call(Method::POST, "/api/hook/ingest", &[("authorization", &s.bearer())], Some(json!({ "text": text }))).await;
    assert_eq!(bearer.status, StatusCode::UNAUTHORIZED);
    // A rotated key stops the old one.
    let newer = hook_key(&t, &s).await;
    assert_eq!(hook(&t, &key, &text).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(hook(&t, &newer, &text).await.status, StatusCode::OK);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rows, 1);
}

/// The bank's text turning a card buy into an EMI.
fn emi_text(card: &str) -> String {
    format!(
        "Dear Customer, your request to convert Rs 32,999.00 spent at CROMA RETAIL on HDFC Bank Credit Card {card} into EMI of Rs 5,775.00 for 6 months has been processed. Interest 15% p.a. Processing fee Rs 199 + GST"
    )
}

async fn txn_count(t: &TestApp, s: &Session) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn an_emi_conversion_text_is_never_a_second_spend() {
    let t = app().await;
    let s = person(&t).await;
    let key = hook_key(&t, &s).await;
    // Unknown card: no transaction, through paste or hook; the hooked one waits in the inbox.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": emi_text("7420") })).await;
    assert_eq!(r.json["status"], "unrecognized", "{}", r.text);
    let r = hook(&t, &key, &emi_text("7420")).await;
    assert_eq!(r.json["status"], "unrecognized", "{}", r.text);
    assert_eq!(txn_count(&t, &s).await, 0);
    assert_eq!(get_as(&t, &s, "/api/ingest/unrecognized").await.json["count"], 1);

    // Known card: the buy already recorded is re-filed as an EMI purchase; nothing new is stored.
    sqlx::query("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits) VALUES (?, ?, 'Regalia', 'HDFC', 1, 2, '7420')")
        .bind(format!("card-{}", s.user_id))
        .bind(&s.user_id)
        .execute(&t.db)
        .await
        .unwrap();
    let buy = format!("Spent Rs.32999.00 On HDFC Bank Card 7420 At CROMA RETAIL On {}:20:30:00 Not You? Call 18002586161", today());
    let bought = post_as(&t, &s, "/api/ingest/parse", json!({ "text": buy })).await;
    assert_eq!(bought.json["status"], "created", "{}", bought.text);
    for r in [post_as(&t, &s, "/api/ingest/parse", json!({ "text": emi_text("7420") })).await, hook(&t, &key, &emi_text("7420")).await] {
        assert_eq!(r.json["status"], "created", "{}", r.text);
        assert_eq!(r.json["transaction"]["txn_id"], bought.json["transaction"]["txn_id"], "{}", r.text);
        assert_eq!(r.json["transaction"]["category"], "emi_purchase", "{}", r.text);
        assert!(r.json["hint"].as_str().unwrap().contains("EMI of ₹5,775 a month for 6 months"), "{}", r.text);
    }
    assert_eq!(txn_count(&t, &s).await, 1, "the buy is counted once");
    // The EMI it booked reaches the plan once (S6-R1): a card-paid savings payment, six months.
    type Payment = (i64, String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Payment> =
        sqlx::query_as("SELECT amount_paise, bucket, card_id, start_month, end_month FROM commitments WHERE user_id = ? AND commitment_id IN (SELECT emi_id FROM card_emis)")
            .bind(&s.user_id)
            .fetch_all(&t.db)
            .await
            .unwrap();
    let m = today();
    let (y, mo) = (m.year(), m.month() as i32);
    let end = (y * 12 + mo - 1) + 5;
    assert_eq!(
        rows,
        vec![(577_500, "savings".into(), Some(format!("card-{}", s.user_id)), Some(format!("{y:04}-{mo:02}")), Some(format!("{:04}-{:02}", end / 12, end % 12 + 1)))]
    );
}

#[tokio::test]
async fn a_statement_ending_today_gives_way_to_a_later_text() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, None).await;
    let d = today();
    let day = format!("{:02}/{:02}/{:02}", d.day(), d.month() as u8, d.year() % 100);
    let csv = format!("{HEADER}{day},UPI-RAVI KUMAR-RAVIK123@OKAXIS-SBIN0001234-612345678901-X,{day},250.00,,612345678901,9750.00");
    let before = now_z();
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": id })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 975_000, "{}", r.text);
    let (_, as_of, source) = balance(&t, &id).await;
    let as_of = as_of.unwrap();
    assert!(as_of >= before && as_of <= now_z(), "{as_of} is not in the future");
    assert_eq!(source.as_deref(), Some("statement"));
    // An "Avl Bal" text that arrives after it, today, wins.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": untimed_balance_text(d, "5,000.00") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 500_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await.2.as_deref(), Some("bank_text"));
}

// ---------- one text, one transaction ----------

#[tokio::test]
async fn a_failure_after_the_insert_leaves_nothing_and_a_retry_succeeds() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, None).await;
    // The bank's figure fails to save, after the text's row is written.
    t.exec("CREATE TRIGGER fail_snapshot BEFORE INSERT ON balance_snapshots BEGIN SELECT RAISE(ABORT, 'forced'); END").await;
    let text = untimed_balance_text(today(), "40,000.50");
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", r.text);
    assert_eq!(txn_count(&t, &s).await, 0, "no transaction left behind");
    assert_eq!(balance(&t, &id).await, (100, None, None), "the balance never moved");
    t.exec("DROP TRIGGER fail_snapshot").await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.json["status"], "created", "the retry is not a duplicate: {}", r.text);
    assert_eq!(balance(&t, &id).await.0, 4_000_050);

    // An amount-only text whose balance move fails.
    let s2 = person(&t).await;
    let id2 = account(&t, &s2, 1_000, None).await;
    t.exec("CREATE TRIGGER fail_move BEFORE INSERT ON balance_moves BEGIN SELECT RAISE(ABORT, 'forced'); END").await;
    let text = amount_only_text(today(), "5.00", "RAJU STORE", "430512345640");
    let r = post_as(&t, &s2, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", r.text);
    assert_eq!((txn_count(&t, &s2).await, balance(&t, &id2).await.0), (0, 1_000));
    t.exec("DROP TRIGGER fail_move").await;
    let r = post_as(&t, &s2, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(balance(&t, &id2).await.0, 1_000 - 500);
}

#[tokio::test]
async fn a_correction_that_fails_midway_changes_nothing() {
    let t = app().await;
    let s = person(&t).await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(today(), "80.00", "NAVRANG HUB", "430512345641") })).await;
    let txn = r.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    // Remembering the payee fails, after the category was set.
    t.exec("CREATE TRIGGER fail_rule BEFORE INSERT ON merchant_rules BEGIN SELECT RAISE(ABORT, 'forced'); END").await;
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "groceries", "merchant": "Navrang", "remember": true })).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", r.text);
    let row: (String, String, bool) =
        sqlx::query_as("SELECT category, merchant, category_locked FROM transactions WHERE txn_id = ?").bind(&txn).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, ("uncategorized".into(), "NAVRANG HUB".into(), false));
    t.exec("DROP TRIGGER fail_rule").await;
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "groceries", "remember": true })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

#[tokio::test]
async fn a_statement_that_fails_at_the_end_adds_nothing() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 100, Some(("2026-10-01T10:00:00Z", "typed"))).await;
    t.exec("CREATE TRIGGER fail_import BEFORE INSERT ON statement_imports BEGIN SELECT RAISE(ABORT, 'forced'); END").await;
    let csv = format!("{HEADER}{R1}\r\n{R2}");
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": id })).await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR, "{}", r.text);
    assert_eq!(txn_count(&t, &s).await, 0);
    assert_eq!(balance(&t, &id).await.0, 100);
    t.exec("DROP TRIGGER fail_import").await;
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": id })).await;
    assert_eq!(r.json["added"], 2, "{}", r.text);
}

// ---------- freshness: the real figure and the moves since it (R17) ----------

/// The account as `GET /api/accounts` shows it.
async fn shown(t: &TestApp, s: &Session, id: &str) -> Value {
    let r = get_as(t, s, "/api/accounts").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json.as_array().unwrap().iter().find(|a| a["account_id"] == id).cloned().unwrap_or_else(|| panic!("{id} not in {}", r.text))
}

fn instant(day: Date, hm: &str) -> String {
    joy_next::time::to_rfc3339(joy_next::time::local_instant(day, hm, 330).unwrap())
}

#[tokio::test]
async fn a_late_bank_figure_printed_earlier_than_a_move_keeps_the_move() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 0, None).await;
    let yesterday = today() - Duration::days(1);
    // An amount-only text (yesterday, no time: the end of that day) on an account with no real figure.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(yesterday, "500.00", "RAJU STORE", "430512345650") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], -50_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await, (-50_000, None, None), "a move never dates the balance");
    // Then the bank's figure printed earlier that day arrives: accepted, and the move after it still applies.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": timed_balance_text(yesterday, "08:00:00", "60,000.00") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 6_000_000 - 50_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await, (6_000_000 - 50_000, Some(instant(yesterday, "08:00")), Some("bank_text".into())));
    let a = shown(&t, &s, &id).await;
    assert_eq!((a["balance_paise"].as_i64(), a["balance_source"].as_str(), a["moves_since"].as_i64()), (Some(5_950_000), Some("bank_text"), Some(1)), "{a}");
    assert_eq!(a["balance_as_of"], instant(yesterday, "08:00"));
}

#[tokio::test]
async fn a_newer_bank_figure_supersedes_and_an_older_one_is_refused() {
    let t = app().await;
    let s = person(&t).await;
    let id = account(&t, &s, 0, None).await;
    let yesterday = today() - Duration::days(1);
    post_as(&t, &s, "/api/ingest/parse", json!({ "text": timed_balance_text(yesterday, "08:00:00", "60,000.00") })).await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(yesterday, "500.00", "RAJU STORE", "430512345651") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 5_950_000, "{}", r.text);
    assert_eq!(balance(&t, &id).await.1, Some(instant(yesterday, "08:00")), "the move leaves the real figure's time alone");
    assert_eq!(shown(&t, &s, &id).await["moves_since"], 1);
    // A later figure wins; the move before it is not added again.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": timed_balance_text(today(), "09:00:00", "70,000.00") })).await;
    assert_eq!(r.json["balance_updated"]["balance_paise"], 7_000_000, "{}", r.text);
    let a = shown(&t, &s, &id).await;
    assert_eq!((a["balance_paise"].as_i64(), a["moves_since"].as_i64()), (Some(7_000_000), Some(0)), "{a}");
    // A late figure older than it is refused.
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": timed_balance_text(yesterday, "10:00:00", "1,000.00") })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert!(r.json["balance_updated"].is_null(), "{}", r.text);
    assert_eq!(balance(&t, &id).await, (7_000_000, Some(instant(today(), "09:00")), Some("bank_text".into())));
}

#[tokio::test]
async fn accounts_are_listed_with_their_freshness_and_only_your_own() {
    let t = app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let typed_at = now_z();
    let id = account(&t, &s, 1_000, Some((&typed_at, "typed"))).await;
    let theirs = account(&t, &other, 5, None).await;
    let r = get_as(&t, &s, "/api/accounts").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let list = r.json.as_array().unwrap();
    assert!(list.iter().all(|a| a["account_id"] != theirs.as_str()), "{}", r.text);
    let a = shown(&t, &s, &id).await;
    assert_eq!((a["balance_paise"].as_i64(), a["balance_as_of"].as_str(), a["balance_source"].as_str(), a["moves_since"].as_i64()), (Some(1_000), Some(typed_at.as_str()), Some("typed"), Some(0)));
    assert_eq!(t.get("/api/accounts").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_new_hook_key_is_never_kept_for_a_replay() {
    let t = app().await;
    let s = person(&t).await;
    let bearer = s.bearer();
    let headers = [("authorization", bearer.as_str()), ("idempotency-key", "rot-1")];
    let rotate = || t.call(Method::POST, "/api/ingest/key/rotate", &headers, Some(json!({})));
    let first = rotate().await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let key = first.json["key"].as_str().unwrap().to_string();
    let kept: String = sqlx::query_scalar("SELECT body FROM idempotency_keys WHERE user_id = ? AND key = 'rot-1'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert!(!kept.contains(&key) && !kept.contains("fx_"), "the plain key is not stored: {kept}");
    // The same request again: done once, and the key is not handed out again.
    let again = rotate().await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.text);
    assert!(!again.text.contains("fx_"), "{}", again.text);
    let hash: String = sqlx::query_scalar("SELECT key_hash FROM ingest_keys WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(hash, joy_next::db::ingest::hash_key(&key), "not rotated a second time");
}

/// Untagged spending by payee (restored for the connector): grouped, biggest first, locked rows and
/// credits and other people's rows left out; tagging a payee fills only its untagged, unlocked rows
/// and `remember` keeps a rule for the next text.
#[tokio::test]
async fn untagged_payees_are_listed_and_tagged_together() {
    let t = app().await;
    let (s, other) = (person(&t).await, person(&t).await);
    let today = today();
    let day = |n: i64| (today - Duration::days(n)).to_string();
    let rows = [
        ("pr1", &s, day(10), 80_000, "SPARSH LEELA RESTAUR", "uncategorized", 0, "debit"),
        ("pr2", &s, day(20), 120_000, "SPARSH LEELA RESTAUR", "uncategorized", 0, "debit"),
        ("pp1", &s, day(5), 60_000, "RAVI KUMAR", "uncategorized", 0, "debit"),
        ("pp2", &s, day(7), 50_000, "ravi   kumar", "uncategorized", 0, "debit"),
        ("plock", &s, day(2), 70_000, "RAVI KUMAR", "uncategorized", 1, "debit"),
        ("pdone", &s, day(2), 99_000, "SWIGGY", "food", 0, "debit"),
        ("pcr", &s, day(2), 40_000, "SALARY CO", "uncategorized", 0, "credit"),
        ("pold", &s, day(400), 900_000, "OLD PAYEE", "uncategorized", 0, "debit"),
        ("ptheirs", &other, day(3), 500_000, "RAVI KUMAR", "uncategorized", 0, "debit"),
    ];
    for (id, who, on, paise, merchant, category, locked, direction) in rows {
        sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, category_locked, source, dedupe_key) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'sms', ?)")
            .bind(id).bind(&who.user_id).bind(on).bind(direction).bind(paise).bind(merchant).bind(category).bind(locked).bind(format!("fp:{id}"))
            .execute(&t.db).await.unwrap();
    }
    let r = get_as(&t, &s, "/api/ingest/payees").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["total_uncategorized_paise"], 310_000);
    let names: Vec<(&str, i64)> = r.json["payees"].as_array().unwrap().iter().map(|p| (p["payee"].as_str().unwrap(), p["count"].as_i64().unwrap())).collect();
    assert_eq!(names, [("SPARSH LEELA RESTAUR", 2), ("RAVI KUMAR", 2)]);
    assert_eq!(r.json["payees"][0]["suggestion"], "food");
    assert_eq!(get_as(&t, &s, "/api/ingest/payees?limit=1").await.json["payees"].as_array().unwrap().len(), 1);
    assert_eq!(get_as(&t, &s, "/api/ingest/payees?status=all").await.status, StatusCode::BAD_REQUEST);

    let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "  ravi KUMAR ", "category": "people", "remember": true})).await;
    assert_eq!((r.status, r.json["updated"].as_i64()), (StatusCode::OK, Some(2)), "{}", r.text);
    let cat = |id: &'static str| {
        let db = t.db.clone();
        async move { sqlx::query_scalar::<_, String>("SELECT category FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&db).await.unwrap() }
    };
    assert_eq!((cat("pp1").await, cat("pp2").await, cat("plock").await, cat("ptheirs").await, cat("pr1").await), ("people".into(), "people".into(), "uncategorized".into(), "uncategorized".into(), "uncategorized".into()));
    let rule: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM merchant_rules WHERE user_id = ? AND pattern = 'ravi kumar' AND category = 'people'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rule, 1);
    let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "RAVI KUMAR", "category": "nonsense"})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "  ", "category": "food"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

/// Tagging a payee re-files exactly what the list showed: its untagged debits inside the same
/// `days` window (365 by default). Its credits, its debits older than the window and its locked
/// rows keep their category. Office travel and transfer are refused (O-5: older rows never move into
/// office travel; an ATM row filed as a transfer moves the cash wallet, which only the hand path does).
#[tokio::test]
async fn tagging_a_payee_touches_only_the_listed_rows() {
    let t = app().await;
    let s = person(&t).await;
    let today = today();
    let day = |n: i64| (today - Duration::days(n)).to_string();
    let rows = [
        ("qd1", day(10), "debit", 0),
        ("qd2", day(40), "debit", 0),
        ("qcr", day(5), "credit", 0),
        ("qold", day(400), "debit", 0),
        ("qlock", day(3), "debit", 1),
    ];
    for (id, on, direction, locked) in rows {
        sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, category_locked, source, dedupe_key) VALUES (?, ?, ?, ?, 50000, 'METRO CARD', 'uncategorized', ?, 'sms', ?)")
            .bind(id).bind(&s.user_id).bind(on).bind(direction).bind(locked).bind(format!("fp:{id}"))
            .execute(&t.db).await.unwrap();
    }
    for refused in ["office_travel", "transfer"] {
        let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "METRO CARD", "category": refused})).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{refused}: {}", r.text);
    }
    let listed = get_as(&t, &s, "/api/ingest/payees?days=30").await.json;
    assert_eq!(listed["payees"][0]["count"], 1);
    let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "METRO CARD", "category": "travel", "days": 30})).await;
    assert_eq!((r.status, r.json["updated"].as_i64()), (StatusCode::OK, Some(1)), "{}", r.text);
    let r = post_as(&t, &s, "/api/ingest/payees/categorize", json!({"payee": "METRO CARD", "category": "travel"})).await;
    assert_eq!((r.status, r.json["updated"].as_i64()), (StatusCode::OK, Some(1)), "{}", r.text);
    let cats: Vec<(String, String)> = sqlx::query_as("SELECT txn_id, category FROM transactions WHERE user_id = ? ORDER BY txn_id").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    let want = [("qcr", "uncategorized"), ("qd1", "travel"), ("qd2", "travel"), ("qlock", "uncategorized"), ("qold", "uncategorized")];
    assert_eq!(cats, want.map(|(a, b)| (a.to_string(), b.to_string())));
}

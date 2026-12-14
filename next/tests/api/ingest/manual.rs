//! Transactions typed by hand (money-first cutover, Task 12, D21): `POST /api/ingest/transactions/create`
//! and `/delete`. A hand-typed row is `source = 'manual'` and locked; on a cash account it moves the
//! balance by one amount-only move; on a card it is a record only (card money comes from snapshots).
//! A bank account is refused (preflight F-I6): a statement never matches a hand-typed row, so the
//! same payment would be counted twice.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::Duration;

use super::{account, balance, get_as, now_z, person, post_as, today};
use crate::common::{COUNTER, Res, Session, TestApp};

const CREATE: &str = "/api/ingest/transactions/create";
const DELETE: &str = "/api/ingest/transactions/delete";

fn next_id(prefix: &str) -> String {
    format!("{prefix}{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// A cash wallet for `s` holding `paise`, with no real figure yet (every move counts).
async fn wallet(t: &TestApp, s: &Session, paise: i64) -> String {
    let id = next_id("cash");
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise) VALUES (?, ?, 'Wallet', 'cash', ?, ?)")
        .bind(&id)
        .bind(&s.user_id)
        .bind(paise)
        .bind(paise)
        .execute(&t.db)
        .await
        .unwrap();
    id
}

async fn card(t: &TestApp, s: &Session) -> String {
    let id = next_id("card");
    sqlx::query("INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits) VALUES (?, ?, 'Example Card', 'EXAMPLE', 1, 2, '4321')")
        .bind(&id)
        .bind(&s.user_id)
        .execute(&t.db)
        .await
        .unwrap();
    id
}

fn tea(amount: &str, account_id: Option<&str>) -> Value {
    json!({ "occurred_on": today().to_string(), "direction": "debit", "amount": amount, "merchant": "TEA STALL EXAMPLE", "category": "food", "account_id": account_id })
}

async fn create(t: &TestApp, s: &Session, body: Value) -> Res {
    post_as(t, s, CREATE, body).await
}

async fn created(t: &TestApp, s: &Session, body: Value) -> String {
    let r = create(t, s, body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["txn_id"].as_str().unwrap().to_string()
}

async fn moves_of(t: &TestApp, txn: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM balance_moves WHERE txn_id = ?").bind(txn).fetch_one(&t.db).await.unwrap()
}

async fn rows_of(t: &TestApp, s: &Session) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn a_hand_typed_payment_moves_its_account_once() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 100_000).await;
    let txn = created(&t, &s, tea("250.50", Some(&cash))).await;
    let (source, amount, locked, account, category, created_at): (String, i64, bool, Option<String>, String, String) =
        sqlx::query_as("SELECT source, amount_paise, category_locked, account_id, category, created_at FROM transactions WHERE txn_id = ?").bind(&txn).fetch_one(&t.db).await.unwrap();
    assert_eq!((source.as_str(), amount, locked, account.as_deref(), category.as_str()), ("manual", 25_050, true, Some(cash.as_str()), "food"));
    assert_eq!(created_at, now_z(), "made at the app's clock");
    assert_eq!(balance(&t, &cash).await.0, 100_000 - 25_050);
    assert_eq!(moves_of(&t, &txn).await, 1, "one amount-only move, naming its row");
    // The month's list shows it, typed by hand, with its card-or-account name.
    let list = get_as(&t, &s, &format!("/api/ingest/transactions?month={}", &today().to_string()[..7])).await;
    assert_eq!(list.json[0]["txn_id"], txn.as_str(), "{}", list.text);
    assert_eq!((list.json[0]["source"].as_str(), list.json[0]["source_name"].as_str()), (Some("manual"), Some("Wallet")));
    assert_eq!((list.json[0]["category_locked"].as_bool(), list.json[0]["on_statement"].as_bool()), (Some(true), Some(false)));
    // Money received goes the other way.
    let mut back = tea("50", Some(&cash));
    back["direction"] = json!("credit");
    back["category"] = json!("income");
    created(&t, &s, back).await;
    assert_eq!(balance(&t, &cash).await.0, 100_000 - 25_050 + 5_000);
}

#[tokio::test]
async fn cash_needs_no_account_when_there_is_one_cash_account() {
    let t = super::app().await;
    let s = person(&t).await;
    // No cash account yet: say which.
    let r = create(&t, &s, tea("120", None)).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("Pick an account or card")), "{}", r.text);
    let cash = wallet(&t, &s, 0).await;
    let txn = created(&t, &s, tea("120", None)).await;
    let account: Option<String> = sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = ?").bind(&txn).fetch_one(&t.db).await.unwrap();
    assert_eq!(account.as_deref(), Some(cash.as_str()), "the only cash account");
    assert_eq!(balance(&t, &cash).await.0, -12_000);
    // Two wallets: which one is not a guess.
    wallet(&t, &s, 0).await;
    let r = create(&t, &s, tea("120", None)).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("Pick an account or card")));
}

#[tokio::test]
async fn create_refuses_a_future_day_and_bad_amounts() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 0).await;
    let mut tomorrow = tea("100", Some(&cash));
    tomorrow["occurred_on"] = json!((today() + Duration::days(1)).to_string());
    let mut years_back = tea("100", Some(&cash));
    years_back["occurred_on"] = json!((today() - Duration::days(4 * 366)).to_string());
    let mut not_a_day = tea("100", Some(&cash));
    not_a_day["occurred_on"] = json!("someday");
    let mut sideways = tea("100", Some(&cash));
    sideways["direction"] = json!("sideways");
    let mut unknown = tea("100", Some(&cash));
    unknown["category"] = json!("yachts");
    let mut both = tea("100", Some(&cash));
    both["card_id"] = json!(card(&t, &s).await);
    for body in [tomorrow, years_back, not_a_day, sideways, unknown, both, tea("0", Some(&cash)), tea("12.345", Some(&cash)), tea("abc", Some(&cash)), tea("-5", Some(&cash)), tea("", Some(&cash))] {
        let r = create(&t, &s, body.clone()).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{body} -> {}", r.text);
    }
    assert_eq!(rows_of(&t, &s).await, 0);
    assert_eq!(balance(&t, &cash).await.0, 0);
    // Someone else's account or card is not found.
    let other = person(&t).await;
    let theirs = wallet(&t, &other, 0).await;
    assert_eq!(create(&t, &s, tea("100", Some(&theirs))).await.status, StatusCode::NOT_FOUND);
    let mut their_card = tea("100", None);
    their_card["card_id"] = json!(card(&t, &other).await);
    assert_eq!(create(&t, &s, their_card).await.status, StatusCode::NOT_FOUND);
    // Rupees as people type them are fine.
    created(&t, &s, tea("₹1,200.5", Some(&cash))).await;
    assert_eq!(balance(&t, &cash).await.0, -120_050);
}

/// Preflight F-I6: a statement never matches a hand-typed row, so a hand-typed bank payment would be
/// counted again when its statement line arrives. A bank account is refused; the statement line is
/// then the payment's only row.
#[tokio::test]
async fn a_bank_payment_is_counted_once_when_its_statement_comes() {
    let t = super::app().await;
    let s = person(&t).await;
    let typed = joy_next::time::to_rfc3339(super::pinned() - Duration::days(10));
    let bank = account(&t, &s, 1_000_000, Some((&typed, "typed"))).await;
    let r = create(&t, &s, tea("450", Some(&bank))).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json["message"], "Bank payments arrive by text or statement; add a cash one, or import the statement.");
    assert_eq!((rows_of(&t, &s).await, balance(&t, &bank).await.0), (0, 1_000_000), "nothing written");
    // The statement brings the payment: one row, one debit.
    let d = today() - Duration::days(3);
    let slash = format!("{:02}/{:02}/{:02}", d.day(), d.month() as u8, d.year() % 100);
    let csv = format!(
        "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n{slash},UPI-TEA STALL EXAMPLE-tea.example@okbank-EXMP0000001-612345678999-TEA,{slash},450.00,,0000612345678999,9550.00"
    );
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": bank })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let debits: (i64, i64) = sqlx::query_as("SELECT count(*), COALESCE(SUM(amount_paise), 0) FROM transactions WHERE user_id = ? AND direction = 'debit'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(debits, (1, 45_000), "counted once");
    let list = get_as(&t, &s, &format!("/api/ingest/transactions?month={}", &d.to_string()[..7])).await;
    assert_eq!((list.json[0]["source"].as_str(), list.json[0]["on_statement"].as_bool()), (Some("paste"), Some(true)), "shown as a statement row: {}", list.text);
    // A fixed-deposit or RD account is not a wallet either.
    let rd = next_id("rd");
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind) VALUES (?, ?, 'RD', 'rd')").bind(&rd).bind(&s.user_id).execute(&t.db).await.unwrap();
    assert_eq!(create(&t, &s, tea("450", Some(&rd))).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// D20: card money comes from the bank's figures (snapshots), so a hand-typed card row is a record.
#[tokio::test]
async fn a_card_entry_is_a_record_only() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 0).await;
    let c = card(&t, &s).await;
    let mut body = tea("300", None);
    body["card_id"] = json!(c);
    let txn = created(&t, &s, body).await;
    let (card_id, account_id): (Option<String>, Option<String>) = sqlx::query_as("SELECT card_id, account_id FROM transactions WHERE txn_id = ?").bind(&txn).fetch_one(&t.db).await.unwrap();
    assert_eq!((card_id.as_deref(), account_id), (Some(c.as_str()), None), "on the card, not the wallet");
    assert_eq!(moves_of(&t, &txn).await, 0);
    assert_eq!(balance(&t, &cash).await.0, 0);
    let snaps: i64 = sqlx::query_scalar("SELECT count(*) FROM card_snapshots WHERE card_id = ?").bind(&c).fetch_one(&t.db).await.unwrap();
    assert_eq!(snaps, 0, "no card figure is made up");
    // And it deletes as cleanly.
    let r = post_as(&t, &s, DELETE, json!({ "txn_id": txn })).await;
    assert_eq!((r.status, r.json["status"].as_bool()), (StatusCode::OK, Some(true)), "{}", r.text);
    assert_eq!(rows_of(&t, &s).await, 0);
}

#[tokio::test]
async fn delete_takes_the_balance_change_back() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 100_000).await;
    let txn = created(&t, &s, tea("250", Some(&cash))).await;
    // A fixed amount adds a pair of moves (undo, redo): all of them go with the row.
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "amount_paise": 30_000 })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(balance(&t, &cash).await.0, 70_000);
    assert_eq!(moves_of(&t, &txn).await, 3);
    let r = post_as(&t, &s, DELETE, json!({ "txn_id": txn })).await;
    assert_eq!((r.status, r.json["status"].as_bool()), (StatusCode::OK, Some(true)), "{}", r.text);
    assert_eq!(balance(&t, &cash).await.0, 100_000, "back where it was");
    assert_eq!(t.scalar(&format!("SELECT count(*) FROM balance_moves WHERE account_id = '{cash}'")).await, 0, "no move left behind");
    assert_eq!(rows_of(&t, &s).await, 0);
    // Gone is gone.
    assert_eq!(post_as(&t, &s, DELETE, json!({ "txn_id": txn })).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_hand_typed_rows_can_be_deleted() {
    let t = super::app().await;
    let s = person(&t).await;
    let bank = account(&t, &s, 0, None).await;
    let text = super::amount_only_text(today(), "250.00", "CAFE EXAMPLE", "430512399001");
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    let bank_row = r.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    let r = post_as(&t, &s, DELETE, json!({ "txn_id": bank_row })).await;
    assert_eq!((r.status, r.json["message"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("Only a transaction typed by hand can be deleted")), "{}", r.text);
    assert_eq!(rows_of(&t, &s).await, 1);
    assert_eq!(balance(&t, &bank).await.0, -25_000, "the bank's row and its move stay");
    // Someone else's row is not found, typed by hand or not.
    let other = person(&t).await;
    let cash = wallet(&t, &other, 0).await;
    let theirs = created(&t, &other, tea("80", Some(&cash))).await;
    assert_eq!(post_as(&t, &other, DELETE, json!({ "txn_id": bank_row })).await.status, StatusCode::NOT_FOUND);
    let r = post_as(&t, &s, DELETE, json!({ "txn_id": theirs })).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert_eq!(rows_of(&t, &other).await, 1);
}

#[tokio::test]
async fn a_row_linked_to_a_date_cannot_be_deleted() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 0).await;
    let txn = created(&t, &s, tea("900", Some(&cash))).await;
    let couple = next_id("cp");
    t.exec(&format!("INSERT INTO couples (couple_id) VALUES ('{couple}')")).await;
    let activity: i64 = sqlx::query_scalar("INSERT INTO joy_activities (couple_id, title, setting, duration) VALUES (?, 'Sunset walk', 'outdoor', 'short') RETURNING id")
        .bind(&couple)
        .fetch_one(&t.db)
        .await
        .unwrap();
    let history: i64 = sqlx::query_scalar("INSERT INTO joy_history (couple_id, activity_id, outcome) VALUES (?, ?, 'did_it') RETURNING id").bind(&couple).bind(activity).fetch_one(&t.db).await.unwrap();
    sqlx::query("INSERT INTO joy_history_txns (history_id, txn_id) VALUES (?, ?)").bind(history).bind(&txn).execute(&t.db).await.unwrap();
    let r = post_as(&t, &s, DELETE, json!({ "txn_id": txn })).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
    assert_eq!(r.json["message"], "This payment belongs to a date. Unlink it on Kept first.");
    assert_eq!((rows_of(&t, &s).await, balance(&t, &cash).await.0, moves_of(&t, &txn).await), (1, -90_000, 1), "nothing changed");
}

#[tokio::test]
async fn the_same_key_creates_once() {
    let t = super::app().await;
    let s = person(&t).await;
    let cash = wallet(&t, &s, 0).await;
    let send = async |key: &str| t.call(Method::POST, CREATE, &[("authorization", &s.bearer()), ("idempotency-key", key)], Some(tea("120", Some(&cash)))).await;
    let (first, again) = (send("tea-1").await, send("tea-1").await);
    assert_eq!((first.status, again.status), (StatusCode::OK, StatusCode::OK), "{}", again.text);
    assert_eq!(first.json["txn_id"], again.json["txn_id"], "the replay names the same row");
    assert_eq!((rows_of(&t, &s).await, balance(&t, &cash).await.0), (1, -12_000));
    // A new key is a new payment.
    send("tea-2").await;
    assert_eq!((rows_of(&t, &s).await, balance(&t, &cash).await.0), (2, -24_000));
}

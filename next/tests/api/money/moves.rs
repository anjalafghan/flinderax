//! "I moved", transfer matching and cover taps (`/api/moves/*`, and the bank texts and statements
//! that show a transfer): a tap and its bank rows move each balance once, whichever comes first; an
//! untapped transfer is split card money first, then savings; one tap paid as several credits is
//! covered once; and an ATM withdrawal re-filed later is reversed as of when it moved (R19).

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{Res, Session, TestApp, COUNTER, app_at, real_person};

/// 10 Dec 2026, 10:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 04:30:00 UTC);
const HDFC: i64 = 10_000_000;

async fn app() -> TestApp {
    app_at(None, NOW).await
}

async fn person(t: &TestApp) -> Session {
    real_person(t, "mover").await
}

async fn get_as(t: &TestApp, s: &Session, path: &str) -> Res {
    t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await
}

async fn post_as(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    t.call(Method::POST, path, &[("authorization", &s.bearer())], Some(body)).await
}

async fn exec(t: &TestApp, s: &Session, p: &str, sql: &str) {
    t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", p)).await;
}

/// HDFC (spending, ending 1111) ₹1,00,000 and Kotak (reserve, ending 2222) ₹0, both known on
/// 1 Dec; pay of ₹2,00,000 on the 1st into HDFC. Returns the prefix of the ids.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("m{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, last_4_digits, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 10000000, 10000000, 'spending', '1111', '2026-12-01T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 0, 0, 'reserve', '2222', '2026-12-01T00:00:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 20000000, 1, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    p
}

/// Billed on the 20th, due on the 8th, paid from Kotak; ₹3,000 spent since the last statement.
async fn card_with_spends(t: &TestApp, s: &Session, p: &str) {
    exec(t, s, p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 20, 8, '{p}kotak')").await;
    exec(t, s, p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{p}snap', '{p}visa', 0, 300000, 300000, 0, '2026-12-09T06:00:00Z')").await;
}

fn debit_text(rupees: i64, day: &str, to: &str, reference: u64) -> String {
    format!("Rs.{rupees} debited from A/c X1111 on {day} trf to {to} Refno {reference}.")
}

fn credit_text(rupees: i64, day: &str, reference: u64) -> String {
    format!("Dear User, your A/c X2222-credited by Rs.{rupees} on {day} transfer from ASHA Ref No {reference} -BANK")
}

async fn paste(t: &TestApp, s: &Session, text: &str) -> Value {
    let r = post_as(t, s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["status"], "created", "{text}: {}", r.text);
    r.json
}

async fn balance(t: &TestApp, id: &str) -> i64 {
    sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

/// (kind, amount, source) of every move of the user, cover rows included.
async fn moves(t: &TestApp, s: &Session) -> Vec<(String, i64, String)> {
    sqlx::query_as("SELECT kind, amount_paise, source FROM moves WHERE user_id = ? ORDER BY kind, amount_paise").bind(&s.user_id).fetch_all(&t.db).await.unwrap()
}

async fn categories(t: &TestApp, s: &Session) -> Vec<String> {
    sqlx::query_scalar("SELECT category FROM transactions WHERE user_id = ? ORDER BY rowid").bind(&s.user_id).fetch_all(&t.db).await.unwrap()
}

/// Balance moves of an account: how many.
async fn balance_moves(t: &TestApp, account: &str) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM balance_moves WHERE account_id = ?").bind(account).fetch_one(&t.db).await.unwrap()
}

async fn tap(t: &TestApp, s: &Session, p: &str, kind: &str, key: &str, amount: i64) -> String {
    let r = post_as(t, s, "/api/moves/record", json!({"kind": kind, "key": key, "amount_paise": amount, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["move_id"].as_str().unwrap().to_string()
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

#[tokio::test]
async fn a_transfer_seen_in_both_banks_is_card_money_first_then_savings() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    let alloc = summary(&t, &s).await["budget"]["allocation_paise"].as_i64().unwrap();
    assert!(alloc > 0, "the fixture must plan a savings top-up");
    let rupees = alloc / 100 + 3_000; // fully fund both
    paste(&t, &s, &debit_text(rupees, "10Dec26", "SELF", 430512345601)).await;
    paste(&t, &s, &credit_text(rupees, "10Dec26", 430512345602)).await;

    assert_eq!(categories(&t, &s).await, ["transfer", "transfer"]);
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), alloc, "bank".to_string()), ("card_bill".into(), 300_000, "bank".into())]);
    // Both banks moved, once each.
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - rupees * 100);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, rupees * 100);
    let r = get_as(&t, &s, "/api/moves/transfers?days=60").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json[0]["purpose"].as_str(), r.json[0]["savings_paise"].as_i64(), r.json[0]["tapped"].as_bool()), (Some("mixed"), Some(alloc), Some(false)), "{}", r.text);
}

#[tokio::test]
async fn the_credit_can_come_in_before_the_debit() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    paste(&t, &s, &credit_text(700, "10Dec26", 430512345603)).await;
    assert!(moves(&t, &s).await.is_empty(), "a credit alone is not proof the money was mine");
    paste(&t, &s, &debit_text(700, "10Dec26", "SELF", 430512345604)).await;
    assert_eq!(moves(&t, &s).await.iter().map(|m| m.1).sum::<i64>(), 70_000);
}

/// Live, a pair is split as of the later of its two texts, which is now: a card spend read between
/// the two texts is card money's to take, and the moves are dated when the second text came.
async fn a_pair_is_split_as_of_its_second_text(credit_first: bool) {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
        VALUES ('{p}met', '{u}', 'allocation', '2026-12-01', 100000000, 'already_covered', '{p}hdfc', '{p}kotak', '2026-12-01T09:00:00Z', 'tap')").await;
    exec(&t, &s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 20, 8, '{p}kotak')").await;
    exec(&t, &s, &p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{p}snap0', '{p}visa', 0, 0, 0, 0, '2026-12-09T06:00:00Z')").await;
    let (first, second) = (credit_text(1_000, "10Dec26", 430512345691), debit_text(1_000, "10Dec26", "SELF", 430512345692));
    let (first, second) = if credit_first { (first, second) } else { (second, first) };
    paste(&t, &s, &first).await;
    // ₹3,000 spent on the card after the first text, before the second.
    exec(&t, &s, &p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{p}snap1', '{p}visa', 0, 300000, 300000, 0, '2026-12-10T04:45:00Z')").await;
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 05:00:00 UTC)).await;
    paste(&later, &s, &second).await;
    let own: Vec<(String, i64, String)> =
        sqlx::query_as("SELECT kind, amount_paise, created_at FROM moves WHERE user_id = ? AND source = 'bank'").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(own, [("card_bill".to_string(), 100_000, "2026-12-10T05:00:00Z".to_string())]);
}

#[tokio::test]
async fn a_pair_is_split_as_of_its_second_text_credit_first() {
    a_pair_is_split_as_of_its_second_text(true).await;
}

#[tokio::test]
async fn a_pair_is_split_as_of_its_second_text_debit_first() {
    a_pair_is_split_as_of_its_second_text(false).await;
}

/// The top-up already met, and a Visa billed on the 20th, due on the 8th, paid from Kotak, owing
/// `unbilled` paise on 9 Dec. Returns the next bill's key.
async fn met_with_card(t: &TestApp, s: &Session, p: &str, unbilled: i64) -> String {
    exec(t, s, p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
        VALUES ('{p}met', '{u}', 'allocation', '2026-12-01', 100000000, 'already_covered', '{p}hdfc', '{p}kotak', '2026-12-01T09:00:00Z', 'tap')").await;
    exec(t, s, p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
        VALUES ('{p}visa', '{u}', 'Visa', 'HDFC', 0, 0, 20, 8, '{p}kotak')").await;
    exec(t, s, p, &format!("INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{{p}}snap0', '{{p}}visa', 0, {unbilled}, {unbilled}, 0, '2026-12-09T06:00:00Z')")).await;
    format!("{p}visa:2027-01-08")
}

/// (kind, amount, created_at) of the user's own bank moves (no tap's).
async fn own_moves(t: &TestApp, s: &Session) -> Vec<(String, i64, String)> {
    sqlx::query_as("SELECT kind, amount_paise, created_at FROM moves WHERE user_id = ? AND source = 'bank' AND tap_id IS NULL AND amount_paise > 0 ORDER BY kind")
        .bind(&s.user_id)
        .fetch_all(&t.db)
        .await
        .unwrap()
}

/// C15-R1: a pair worked again later (a tap recorded after it takes part of it) keeps its own
/// instant: its moves stay dated when it came in, and its card money is no more than the card
/// owed then, whatever was spent on the card since.
#[tokio::test]
async fn a_pair_worked_again_later_keeps_its_instant() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    met_with_card(&t, &s, &p, 20_000).await;
    paste(&t, &s, &debit_text(1_000, "10Dec26", "SELF", 430512345693)).await;
    paste(&t, &s, &credit_text(1_000, "10Dec26", 430512345694)).await;
    let t2 = "2026-12-10T04:30:00Z".to_string();
    assert_eq!(own_moves(&t, &s).await, [("allocation".to_string(), 80_000, t2.clone()), ("card_bill".into(), 20_000, t2.clone())]);
    // ₹3,000 spent on the card an hour later; then, at noon, "I moved ₹400" takes part of the pair.
    exec(&t, &s, &p, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
        VALUES ('{p}snap1', '{p}visa', 0, 320000, 320000, 0, '2026-12-10T05:30:00Z')").await;
    let noon = app_at(Some(t.db.clone()), datetime!(2026-12-10 06:30:00 UTC)).await;
    tap(&noon, &s, &p, "allocation", "2026-12-01", 40_000).await;
    assert_eq!(own_moves(&t, &s).await, [("allocation".to_string(), 40_000, t2.clone()), ("card_bill".into(), 20_000, t2)]);
}

/// C15-R2: after "not a transfer of mine" frees a card tap, the tap still covers its bill, so a pair
/// worked again then puts no card money on that bill.
#[tokio::test]
async fn a_pair_never_puts_card_money_on_a_bill_a_tap_covers() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let bill = met_with_card(&t, &s, &p, 100_000).await;
    tap(&t, &s, &p, "card_bill", &bill, 100_000).await;
    let first = paste(&t, &s, &credit_text(1_000, "10Dec26", 430512345696)).await;
    paste(&t, &s, &debit_text(1_500, "10Dec26", "SELF", 430512345697)).await;
    paste(&t, &s, &credit_text(1_500, "10Dec26", 430512345698)).await;
    // The tap took the ₹1,000 credit; the ₹1,500 pair is extra savings (the bill is covered).
    let t2 = "2026-12-10T04:30:00Z".to_string();
    assert_eq!(own_moves(&t, &s).await, [("allocation".to_string(), 150_000, t2.clone())]);
    let txn = first["transaction"]["txn_id"].as_str().unwrap();
    let r = post_as(&t, &s, "/api/moves/purpose", json!({"txn_id": txn, "purpose": "none"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // The tap takes ₹1,000 of the ₹1,500 pair now; the rest is still savings, never card money.
    assert_eq!(own_moves(&t, &s).await, [("allocation".to_string(), 50_000, t2)]);
}

#[tokio::test]
async fn tap_then_bank_texts_move_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    // "I moved ₹5,000": the tap moved both balances, now.
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 500_000, 500_000));
    let at: Vec<(String, i64, Option<String>)> =
        sqlx::query_as("SELECT at, amount_paise, txn_id FROM balance_moves WHERE move_id LIKE ? ORDER BY amount_paise").bind(format!("{id}:%")).fetch_all(&t.db).await.unwrap();
    assert_eq!(at, [("2026-12-10T04:30:00Z".to_string(), -500_000, None), ("2026-12-10T04:30:00Z".into(), 500_000, None)]);
    // Then both banks' amount-only texts: each is the tap's, whose own move gives way to it, so
    // no balance moves twice.
    let hdfc = paste(&t, &s, &debit_text(5000, "10Dec26", "SELF", 430512345606)).await;
    assert_eq!(hdfc["balance_updated"]["balance_paise"], HDFC - 500_000, "{hdfc}");
    paste(&t, &s, &credit_text(5000, "10Dec26", 430512345605)).await;
    let linked: (Option<String>, Option<String>) = sqlx::query_as("SELECT to_txn_id, from_txn_id FROM moves WHERE move_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert!(linked.0.is_some() && linked.1.is_some(), "{linked:?}");
    assert_eq!(moves(&t, &s).await.len(), 1, "no bank move next to the tap");
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 500_000, 500_000));
    assert_eq!(tap_own_moves(&t, &id).await, [0, 0], "the rows speak for the money now");
    assert_eq!(categories(&t, &s).await, ["transfer", "transfer"]);
}

#[tokio::test]
async fn bank_texts_then_tap_move_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // HDFC's text first: its own balance moves. The tap after it takes it and moves only Kotak.
    paste(&t, &s, &debit_text(5000, "10Dec26", "SELF", 430512345607)).await;
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 500_000);
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 500_000, 500_000));
    // Kotak's text later: the tap's too.
    paste(&t, &s, &credit_text(5000, "10Dec26", 430512345608)).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 500_000, 500_000));
    let linked: (Option<String>, Option<String>) = sqlx::query_as("SELECT to_txn_id, from_txn_id FROM moves WHERE move_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert!(linked.0.is_some() && linked.1.is_some(), "{linked:?}");
    assert_eq!(moves(&t, &s).await.len(), 1);
}

#[tokio::test]
async fn a_tap_after_a_split_credit_takes_it_over() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(800, "10Dec26", "SELF", 430512345609)).await;
    paste(&t, &s, &credit_text(800, "10Dec26", 430512345610)).await;
    assert_eq!(moves(&t, &s).await.iter().filter(|m| m.2 == "bank").count(), 1, "joy split it");
    tap(&t, &s, &p, "allocation", "2026-12-01", 80_000).await;
    // The tap is the record now: joy's split goes, and no balance moves twice.
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 80_000, "tap".to_string())]);
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 80_000, 80_000));
}

#[tokio::test]
async fn a_tap_split_into_bill_and_spends_matches_one_transfer() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    tap(&t, &s, &p, "card_bill", &format!("{p}visa:a"), 100_000).await;
    tap(&t, &s, &p, "card_bill", &format!("{p}visa:b"), 200_000).await;
    paste(&t, &s, &credit_text(3000, "10Dec26", 430512345611)).await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE user_id = ? AND to_txn_id IS NOT NULL").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 2);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 300_000);
}

#[tokio::test]
async fn one_tap_paid_as_two_credits() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    paste(&t, &s, &credit_text(6000, "10Dec26", 430512345612)).await;
    paste(&t, &s, &credit_text(4000, "11Dec26", 430512345613)).await;
    let covers: Vec<(i64, Option<String>)> =
        sqlx::query_as("SELECT amount_paise, tap_id FROM moves WHERE user_id = ? AND tap_id IS NOT NULL").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(covers, [(0, Some(id.clone())), (0, Some(id.clone()))], "two zero-amount cover rows");
    // Kotak moved once: by the credits, the tap's own move gave way to them.
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000));
    assert_eq!(tap_own_moves(&t, &id).await, [-1_000_000, 0]);
    // The list shows each credit as the tap's.
    let r = get_as(&t, &s, "/api/moves/transfers").await;
    assert!(r.json.as_array().unwrap().iter().all(|x| x["tapped"] == true && x["purpose"] == "savings"), "{}", r.text);
    let listed = get_as(&t, &s, "/api/moves/list").await;
    assert_eq!(listed.json.as_array().unwrap().len(), 1, "cover rows are part of their tap: {}", listed.text);
}

#[tokio::test]
async fn one_tap_paid_as_two_transfers_seen_in_both_banks() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    // The first half lands in both banks before the second: joy splits it, then the tap takes it.
    paste(&t, &s, &debit_text(6000, "10Dec26", "SELF", 430512345630)).await;
    paste(&t, &s, &credit_text(6000, "10Dec26", 430512345631)).await;
    paste(&t, &s, &debit_text(4000, "11Dec26", "SELF", 430512345632)).await;
    paste(&t, &s, &credit_text(4000, "11Dec26", 430512345633)).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000), "each balance moved once, by the tap");
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 0, "bank".to_string()), ("allocation".into(), 0, "bank".into()), ("allocation".into(), 1_000_000, "tap".into())]);
    assert_eq!(categories(&t, &s).await, ["transfer", "transfer", "transfer", "transfer"]);
}

#[tokio::test]
async fn the_purpose_can_be_changed_and_ruled_out() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    paste(&t, &s, &debit_text(800, "10Dec26", "SELF", 430512345614)).await;
    let credit = paste(&t, &s, &credit_text(800, "10Dec26", 430512345615)).await;
    let txn = credit["transaction"]["txn_id"].as_str().unwrap().to_string();
    let listed = get_as(&t, &s, "/api/moves/transfers").await;
    assert_eq!(listed.json[0]["confirmed"], false, "joy's own guess is not confirmed");
    let set = |purpose: &str| json!({"txn_id": txn, "purpose": purpose});
    let r = post_as(&t, &s, "/api/moves/purpose", set("card")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["purpose"].as_str(), r.json["card_paise"].as_i64(), r.json["confirmed"].as_bool()), (Some("card"), Some(80_000), Some(true)));
    let r = post_as(&t, &s, "/api/moves/purpose", set("savings")).await;
    assert_eq!((r.json["purpose"].as_str(), r.json["savings_paise"].as_i64()), (Some("savings"), Some(80_000)));
    let r = post_as(&t, &s, "/api/moves/purpose", set("none")).await;
    assert_eq!(r.json["purpose"], "none");
    // A statement that shows it again does not bring it back.
    let csv = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n10/12/26,IMPS-ASHA-SELF-612345678990,10/12/26,,800.00,612345678990,800.00\r\n";
    let r = post_as(&t, &s, "/api/ingest/statement", json!({"csv": csv, "account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(moves(&t, &s).await.is_empty());
    let r = post_as(&t, &s, "/api/moves/purpose", json!({"txn_id": txn, "purpose": "gift"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_reserve_statement_finds_the_transfers_the_alerts_missed() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    // Only HDFC's text came in; Kotak's statement shows the money arriving.
    paste(&t, &s, &debit_text(900, "10Dec26", "SELF", 430512345616)).await;
    let csv = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n10/12/26,IMPS-ASHA-SELF-612345678999,10/12/26,,900.00,612345678999,900.00\r\n";
    let r = post_as(&t, &s, "/api/ingest/statement", json!({"csv": csv, "account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(moves(&t, &s).await.iter().map(|m| m.1).sum::<i64>(), 90_000);
    assert_eq!(categories(&t, &s).await, ["transfer", "transfer"]);
}

#[tokio::test]
async fn move_replay_with_body_key() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let body = json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 200_000, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak"), "idempotency_key": "tap-1"});
    let a = post_as(&t, &s, "/api/moves/record", body.clone()).await;
    // Later than the double-tap window: only the key says it is the same.
    let later = app_at(Some(t.db.clone()), NOW + time::Duration::minutes(5)).await;
    let b = post_as(&later, &s, "/api/moves/record", body.clone()).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
    assert_eq!(a.json["move_id"], b.json["move_id"]);
    assert_eq!(moves(&t, &s).await.len(), 1);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 200_000);
    // The same key for a different move is refused.
    let mut other = body.clone();
    other["amount_paise"] = json!(300_000);
    assert_eq!(post_as(&later, &s, "/api/moves/record", other).await.status, StatusCode::CONFLICT);
    // The header key works too.
    let auth = s.bearer();
    let headers = [("authorization", auth.as_str()), ("idempotency-key", "hdr-1")];
    let body = json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 1_000, "mode": "already_covered"});
    let x = later.call(Method::POST, "/api/moves/record", &headers, Some(body.clone())).await;
    let y = later.call(Method::POST, "/api/moves/record", &headers, Some(body)).await;
    assert_eq!(x.status, StatusCode::OK, "{}", x.text);
    assert_eq!(x.json["move_id"], y.json["move_id"]);
    assert_eq!(moves(&t, &s).await.len(), 2);
}

/// T7-R2: two moves with the same figures, each under its own Idempotency-Key, within the
/// double-tap window are two moves ("Already done": ₹X done plus ₹X skippable).
#[tokio::test]
async fn keyed_moves_of_the_same_amount_are_two_moves() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let auth = s.bearer();
    let body = json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 50_000, "mode": "already_covered",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")});
    let a = t.call(Method::POST, "/api/moves/record", &[("authorization", auth.as_str()), ("idempotency-key", "tap-x:0")], Some(body.clone())).await;
    let b = t.call(Method::POST, "/api/moves/record", &[("authorization", auth.as_str()), ("idempotency-key", "tap-x:1")], Some(body)).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
    assert_ne!(a.json["move_id"], b.json["move_id"]);
    assert_eq!(moves(&t, &s).await.len(), 2);
}

/// Without a key, the same move twice within 10 s is one move (the double-tap guard).
#[tokio::test]
async fn unkeyed_identical_moves_within_ten_seconds_are_one() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let body = json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 50_000, "mode": "already_covered",
        "from_account_id": format!("{p}hdfc"), "to_account_id": format!("{p}kotak")});
    let a = post_as(&t, &s, "/api/moves/record", body.clone()).await;
    let b = post_as(&t, &s, "/api/moves/record", body).await;
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK), "{} {}", a.text, b.text);
    assert_eq!(a.json["move_id"], b.json["move_id"]);
    assert_eq!(moves(&t, &s).await.len(), 1);
}

#[tokio::test]
async fn undo_gives_back_what_the_tap_moved_and_keeps_what_the_bank_showed() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 300_000).await;
    let r = post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC, 0));
    assert_eq!(balance_moves(&t, &format!("{p}kotak")).await, 0);
    // A tap the HDFC text has since shown: HDFC's money did leave, Kotak's tap is taken back.
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 300_000).await;
    paste(&t, &s, &debit_text(3000, "10Dec26", "SELF", 430512345617)).await;
    post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 300_000, 0));
    assert_eq!(post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await.status, StatusCode::NOT_FOUND);
    // Someone else's account is not a place to move money.
    let r = post_as(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": "k", "amount_paise": 1, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": "nobody"})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn kotak_question_goes_once_matched_by_money_kept_saved_and_stays_for_money_moved_to_hdfc() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, locked, balance_as_of, balance_source)
        VALUES ('{p}rd', '{u}', 'RD', 'rd', 0, 0, 'other', 1, '2026-12-01T00:00:00Z', 'typed')").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{p}out', '{u}', '2026-12-08', 'debit', 300000, 'SELF', 'uncategorized', '{p}kotak', 'sms', '{p}d1', '2026-12-08T05:00:00Z'),
               ('{p}save', '{u}', '2026-12-08', 'debit', 400000, 'SELF', 'uncategorized', '{p}kotak', 'sms', '{p}d2', '2026-12-08T05:01:00Z')").await;
    let asked = |r: &Res, id: &str| r.json.as_array().unwrap().iter().any(|q| q["txn_id"] == format!("{p}{id}"));
    let qs = get_as(&t, &s, "/api/money/questions").await;
    assert!(asked(&qs, "out") && asked(&qs, "save"), "withdrawals nothing explains are asked: {}", qs.text);
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{p}in', '{u}', '2026-12-10', 'credit', 300000, 'SELF', 'income', '{p}hdfc', 'sms', '{p}c1', '2026-12-10T04:00:00Z'),
               ('{p}rd-in', '{u}', '2026-12-10', 'credit', 400000, 'SELF', 'income', '{p}rd', 'sms', '{p}c2', '2026-12-10T04:01:00Z')").await;
    let qs = get_as(&t, &s, "/api/money/questions").await;
    assert!(!asked(&qs, "save"), "the RD credit two days later explains it: the money stays saved");
    // Money moved to the spending account has left the reserve's promises: still asked, and
    // "Moved to HDFC" is one of the answers (Task 11, the production copy's December withdrawals).
    assert!(asked(&qs, "out"), "{}", qs.text);
}

#[tokio::test]
async fn a_moved_to_hdfc_answer_stands_when_its_money_lands() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 1000000, base_paise = 1000000 WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{p}out', '{u}', '2026-12-08', 'debit', 300000, 'Merchant A', 'uncategorized', '{p}kotak', 'sms', '{p}d1', '2026-12-08T05:00:00Z')").await;
    let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}out"), "parts": [
        {"kind": "moved_to_spending", "amount_paise": 100_000}, {"kind": "invested", "amount_paise": 200_000}]})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    // ₹1,000 of it lands in HDFC: that money arriving, not income; the answer stands.
    let credit = paste(&t, &s, "Dear User, your A/c X1111-credited by Rs.1000 on 09Dec26 transfer from ASHA Ref No 430512345620 -BANK").await;
    assert_eq!(credit["transaction"]["category"], "transfer", "{credit}");
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC + 100_000, "the credit moves HDFC once");
    let qs = get_as(&t, &s, "/api/money/questions").await;
    let q = qs.json.as_array().unwrap().iter().find(|q| q["txn_id"] == format!("{p}out")).unwrap_or_else(|| panic!("{}", qs.text)).clone();
    assert_eq!(q["parts"].as_array().unwrap().len(), 2, "{q}");
}

/// S2-R19: money from the reserve to the spending account is Stage 3's take-back; a tap that way is
/// refused, and one carried over never counts as money moved into the reserve.
#[tokio::test]
async fn a_tap_from_kotak_to_hdfc_is_refused_and_never_counts_as_savings_moved() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 1000000, base_paise = 1000000 WHERE account_id = '{p}kotak'").await;
    let r = post_as(&t, &s, "/api/moves/record", json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 300_000, "mode": "moved",
        "from_account_id": format!("{p}kotak"), "to_account_id": format!("{p}hdfc")})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!((balance(&t, &format!("{p}kotak")).await, balance(&t, &format!("{p}hdfc")).await), (1_000_000, HDFC));
    let before = summary(&t, &s).await["cash"]["alloc_remaining"].clone();
    exec(&t, &s, &p, "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at)
        VALUES ('{p}rev', '{u}', 'allocation', '2026-12-01', 300000, 'moved', '{p}kotak', '{p}hdfc', '2026-12-10T04:00:00Z')").await;
    assert_eq!(summary(&t, &s).await["cash"]["alloc_remaining"], before, "money into HDFC covers no savings");
}

#[tokio::test]
async fn an_auto_posting_already_moved_the_amount_only_text() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at)
        VALUES ('{u}', 'commitment', '{p}rent', '{p}hdfc', '2026-12-09', 'Rent', -2200000, '2026-12-09T18:29:59Z')").await;
    exec(&t, &s, &p, "INSERT INTO balance_moves (move_id, account_id, at, amount_paise, created_at) VALUES ('{p}bm', '{p}hdfc', '2026-12-09T18:29:59Z', -2200000, '2026-12-10T00:00:00Z')").await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = balance_paise - 2200000 WHERE account_id = '{p}hdfc'").await;
    let r = paste(&t, &s, &debit_text(22000, "10Dec26", "LANDLORD", 430512345622)).await;
    assert!(r["balance_updated"].is_null(), "{r}");
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 2_200_000, "the rent left once");
    // A second one is not the posting's: it moves the balance.
    paste(&t, &s, &debit_text(22000, "10Dec26", "LANDLORD", 430512345623)).await;
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 4_400_000);
}

/// R19: an ATM withdrawal moved cash into the wallet as of the bank's 10:00. Re-filed as spending
/// later, the cash comes back out as of 10:00 too, so against a wallet figure typed at 12:00 it
/// counts in neither direction.
#[tokio::test]
async fn atm_refile_reverses_at_the_original_instant() {
    let early = app_at(None, datetime!(2026-12-10 04:30:00 UTC)).await;
    let s = person(&early).await;
    let p = seed(&early, &s).await;
    exec(&early, &s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
        VALUES ('{p}cash', '{u}', 'Wallet', 'cash', 50000, 50000, 'other', '2026-12-01T00:00:00Z', 'typed')").await;
    // Printed 10:00 IST, but forwarded at 12:30 IST, after the wallet was counted at 12:00 (₹3,000).
    let late = app_at(Some(early.db.clone()), datetime!(2026-12-10 07:00:00 UTC)).await;
    exec(&late, &s, &p, "UPDATE accounts SET base_paise = 300000, balance_paise = 300000, balance_as_of = '2026-12-10T06:30:00Z' WHERE account_id = '{p}cash'").await;
    let r = paste(&late, &s, "Rs.2000 withdrawn at ATM S1AW0123 from A/c XX1111 on 10-12-26 10:00").await;
    assert_eq!(r["transaction"]["category"], "transfer", "{r}");
    let at: String = sqlx::query_scalar("SELECT at FROM balance_moves WHERE account_id = ?").bind(format!("{p}cash")).fetch_one(&late.db).await.unwrap();
    assert_eq!(at, "2026-12-10T04:30:00Z");
    assert_eq!(balance(&late, &format!("{p}cash")).await, 300_000, "the 12:00 figure already has it");
    // Re-filed as spending at 23:00.
    let night = app_at(Some(early.db.clone()), datetime!(2026-12-10 17:30:00 UTC)).await;
    let txn = r["transaction"]["txn_id"].as_str().unwrap();
    let u = post_as(&night, &s, "/api/ingest/transactions/update", json!({"txn_id": txn, "category": "cash"})).await;
    assert_eq!(u.status, StatusCode::OK, "{}", u.text);
    let ats: Vec<String> = sqlx::query_scalar("SELECT at FROM balance_moves WHERE account_id = ? ORDER BY created_at").bind(format!("{p}cash")).fetch_all(&night.db).await.unwrap();
    assert_eq!(ats, ["2026-12-10T04:30:00Z", "2026-12-10T04:30:00Z"], "the reversal is dated when the cash moved");
    assert_eq!(balance(&night, &format!("{p}cash")).await, 300_000, "the wallet is the 12:00 figure");
}

/// The tap is recorded on 11 Dec for money that moved on 10 Dec; Kotak's statement (closing end of
/// 10 Dec, which has the credit in it) is imported after the tap.
#[tokio::test]
async fn a_statement_after_the_tap_does_not_count_the_money_twice() {
    let t = app_at(None, datetime!(2026-12-11 04:30:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    let csv = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n10/12/26,IMPS-ASHA-SELF-612345678991,10/12/26,,5000.00,612345678991,5000.00\r\n";
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-11 06:30:00 UTC)).await;
    let r = post_as(&later, &s, "/api/ingest/statement", json!({"csv": csv, "account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 500_000);
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 500_000, "HDFC's side is still the tap's");
}

/// A tap at 12:30; HDFC's text printed 10:00, with Avl Bal, arrives at 13:30.
#[tokio::test]
async fn a_late_avl_bal_text_after_the_tap_does_not_count_the_money_twice() {
    let t = app_at(None, datetime!(2026-12-10 07:00:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-10 08:00:00 UTC)).await;
    let r = post_as(&later, &s, "/api/ingest/parse", json!({"text": "Rs.5000 debited from A/c X1111 on 10Dec26 10:00 trf to SELF Refno 430512345699. Avl bal Rs 95,000.00"})).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, 9_500_000);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 500_000);
}

/// One transfer paid as two, both seen in both banks, then the tap.
#[tokio::test]
async fn a_tap_after_two_split_transfers_takes_both() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(6000, "09Dec26", "SELF", 430512345640)).await;
    paste(&t, &s, &credit_text(6000, "09Dec26", 430512345641)).await;
    paste(&t, &s, &debit_text(4000, "10Dec26", "SELF", 430512345642)).await;
    paste(&t, &s, &credit_text(4000, "10Dec26", 430512345643)).await;
    tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000));
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 0, "bank".to_string()), ("allocation".into(), 0, "bank".into()), ("allocation".into(), 1_000_000, "tap".into())], "the savings moved once");
}

/// One "Moved to HDFC" answer of ₹1,000; two HDFC credits of ₹1,000 within three days.
#[tokio::test]
async fn a_moved_to_hdfc_answer_takes_one_credit() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_paise = 1000000, base_paise = 1000000 WHERE account_id = '{p}kotak'").await;
    exec(&t, &s, &p, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at)
        VALUES ('{p}out', '{u}', '2026-12-08', 'debit', 100000, 'Merchant A', 'uncategorized', '{p}kotak', 'sms', '{p}d1', '2026-12-08T05:00:00Z')").await;
    let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}out"), "parts": [{"kind": "moved_to_spending", "amount_paise": 100_000}]})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    paste(&t, &s, "Dear User, your A/c X1111-credited by Rs.1000 on 09Dec26 transfer from ASHA Ref No 430512345650 -BANK").await;
    paste(&t, &s, "Dear User, your A/c X1111-credited by Rs.1000 on 10Dec26 transfer from FRIEND Ref No 430512345651 -BANK").await;
    assert_eq!(categories(&t, &s).await, ["uncategorized", "transfer", "income"]);
    // A re-answer keeps the link.
    let r = post_as(&t, &s, "/api/money/questions/answer", json!({"txn_id": format!("{p}out"), "parts": [{"kind": "moved_to_spending", "amount_paise": 100_000}]})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    paste(&t, &s, "Dear User, your A/c X1111-credited by Rs.1000 on 10Dec26 transfer from OTHER Ref No 430512345652 -BANK").await;
    assert_eq!(categories(&t, &s).await, ["uncategorized", "transfer", "income", "income"]);
}

/// A same-amount spend on HDFC is never a tap's debit; the real transfer later is.
#[tokio::test]
async fn a_tap_never_takes_a_spend_or_an_atm_withdrawal() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(5000, "09Dec26", "SWIGGY", 430512345660)).await;
    paste(&t, &s, "Rs.5000 withdrawn at ATM S1AW0123 from A/c XX1111 on 09-12-26").await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    let from: Option<String> = sqlx::query_scalar("SELECT from_txn_id FROM moves WHERE move_id = ?").bind(&id).fetch_one(&t.db).await.unwrap();
    assert_eq!(from, None);
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 1_500_000);
    paste(&t, &s, &debit_text(5000, "10Dec26", "SELF", 430512345661)).await;
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 1_500_000, "the real transfer is the tap's");
    assert_eq!(categories(&t, &s).await, ["food", "cash", "transfer"]);
}

/// Undoing a tap that took a transfer joy had split gives the split back.
#[tokio::test]
async fn undo_after_a_tap_took_the_bank_rows_brings_the_split_back() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(800, "10Dec26", "SELF", 430512345670)).await;
    paste(&t, &s, &credit_text(800, "10Dec26", 430512345671)).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 80_000).await;
    let r = post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 80_000, "bank".to_string())]);
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 80_000, 80_000));
}

/// A tap after two credits that cover it and only the first debit: the tap moves only what HDFC has
/// not shown, and the second debit later moves HDFC once, with or without an undo in between.
#[tokio::test]
async fn a_tap_with_some_debits_seen_moves_only_the_rest() {
    for undo in [false, true] {
        let t = app().await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        paste(&t, &s, &debit_text(6000, "09Dec26", "SELF", 430512345680)).await;
        paste(&t, &s, &credit_text(6000, "09Dec26", 430512345681)).await;
        paste(&t, &s, &credit_text(4000, "10Dec26", 430512345682)).await;
        let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
        assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000));
        if undo {
            post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await;
            assert_eq!(balance(&t, &format!("{p}hdfc")).await, HDFC - 600_000);
        }
        paste(&t, &s, &debit_text(4000, "10Dec26", "SELF", 430512345683)).await;
        assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000), "undo: {undo}");
    }
}

/// What a tap's own balance moves still stand for: (from, to).
async fn tap_own_moves(t: &TestApp, id: &str) -> Vec<i64> {
    sqlx::query_scalar("SELECT amount_paise FROM balance_moves WHERE move_id IN (?1 || ':from', ?1 || ':to') ORDER BY move_id").bind(id).fetch_all(&t.db).await.unwrap()
}

/// One credit into Kotak, but HDFC paid it as two debits: the tap takes both debits.
#[tokio::test]
async fn a_tap_after_one_credit_and_two_debits_takes_both_debits() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(6000, "09Dec26", "SELF", 430512345690)).await;
    paste(&t, &s, &debit_text(4000, "10Dec26", "SELF", 430512345691)).await;
    paste(&t, &s, &credit_text(10000, "10Dec26", 430512345692)).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000));
    assert_eq!(tap_own_moves(&t, &id).await, [0, 0]);
    assert_eq!(categories(&t, &s).await, ["transfer", "transfer", "transfer"]);
}

/// S2-R20 (probe PE): "I moved ₹10,000", but the bank only ever shows a ₹6,000 transfer. It is the
/// tap's, in part: each balance is what the bank showed, the savings moved stay the ₹10,000 tapped,
/// and ₹4,000 is tapped but not seen yet. When the rest comes, it is the tap's too.
#[tokio::test]
async fn a_smaller_transfer_is_part_of_the_tap() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    paste(&t, &s, &debit_text(6000, "10Dec26", "SELF", 430512345750)).await;
    paste(&t, &s, &credit_text(6000, "10Dec26", 430512345751)).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 600_000, 600_000));
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 0, "bank".to_string()), ("allocation".into(), 1_000_000, "tap".into())], "savings moved: the tap");
    assert_eq!(categories(&t, &s).await, ["transfer", "transfer"]);
    let unseen = |r: Res| r.json.as_array().unwrap().iter().find(|m| m["move_id"] == id).map(|m| m["unseen_paise"].clone());
    assert_eq!(unseen(get_as(&t, &s, "/api/moves/list").await), Some(json!(400_000)));
    // Each account's tapped-not-seen money is the server's sum.
    let by_account = get_as(&t, &s, "/api/moves/unseen").await;
    assert_eq!(by_account.status, StatusCode::OK, "{}", by_account.text);
    assert_eq!(by_account.json, json!({"accounts": [{"account_id": format!("{p}kotak"), "unseen_paise": 400_000}]}));
    // The rest arrives the next day.
    paste(&t, &s, &credit_text(4000, "11Dec26", 430512345753)).await;
    paste(&t, &s, &debit_text(4000, "11Dec26", "SELF", 430512345752)).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_000_000, 1_000_000));
    assert_eq!(moves(&t, &s).await.iter().map(|m| m.1).sum::<i64>(), 1_000_000);
    assert_eq!(unseen(get_as(&t, &s, "/api/moves/list").await), Some(json!(0)));
    assert_eq!(get_as(&t, &s, "/api/moves/unseen").await.json, json!({"accounts": []}));
}

/// The unseen sum takes every tap, not only the 50 the list shows.
#[tokio::test]
async fn unseen_money_counts_every_tap() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    for i in 0..55 {
        exec(&t, &s, &p, &format!(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
             VALUES ('{{p}}m{i}', '{{u}}', 'allocation', 'k{i}', 101, 'moved', '{{p}}hdfc', '{{p}}kotak', '2026-11-{:02}T04:00:00Z', 'tap')",
            i % 28 + 1
        ))
        .await;
    }
    assert_eq!(get_as(&t, &s, "/api/moves/list").await.json.as_array().unwrap().len(), 50);
    assert_eq!(get_as(&t, &s, "/api/moves/unseen").await.json, json!({"accounts": [{"account_id": format!("{p}kotak"), "unseen_paise": 55 * 101}]}));
}

/// The same, the other way round: the ₹6,000 transfer is in both banks before the ₹10,000 tap.
#[tokio::test]
async fn a_tap_after_a_smaller_transfer_takes_it_as_part() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &debit_text(6000, "10Dec26", "SELF", 430512345760)).await;
    paste(&t, &s, &credit_text(6000, "10Dec26", 430512345761)).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 600_000, 600_000));
    assert_eq!(moves(&t, &s).await, [("allocation".to_string(), 0, "bank".to_string()), ("allocation".into(), 1_000_000, "tap".into())]);
    assert_eq!(tap_own_moves(&t, &id).await, [0, 0]);
    // Undone, the transfer is joy's split again.
    post_as(&t, &s, "/api/moves/undo", json!({"move_id": id})).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 600_000, 600_000));
    assert_eq!(moves(&t, &s).await.iter().map(|m| (m.1, m.2.as_str())).collect::<Vec<_>>(), [(600_000, "bank")]);
}

/// S2-R23: a ₹10,000 tap seen first as a ₹6,000 transfer, then as an exact ₹10,000 one. The exact
/// one is the tap; the ₹6,000 is a transfer of its own again (split as untapped), so savings moved
/// are ₹16,000 and each balance moved ₹16,000.
#[tokio::test]
async fn an_exact_transfer_after_a_part_gives_the_part_back() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let id = tap(&t, &s, &p, "allocation", "2026-12-01", 1_000_000).await;
    paste(&t, &s, &debit_text(6000, "10Dec26", "SELF", 430512399031)).await;
    paste(&t, &s, &credit_text(6000, "10Dec26", 430512399032)).await;
    paste(&t, &s, &debit_text(10000, "10Dec26", "SELF", 430512399033)).await;
    paste(&t, &s, &credit_text(10000, "10Dec26", 430512399034)).await;
    assert_eq!((balance(&t, &format!("{p}hdfc")).await, balance(&t, &format!("{p}kotak")).await), (HDFC - 1_600_000, 1_600_000));
    assert_eq!(moves(&t, &s).await.iter().map(|m| m.1).sum::<i64>(), 1_600_000, "{:?}", moves(&t, &s).await);
    assert_eq!(moves(&t, &s).await.iter().filter(|m| m.1 == 0).count(), 0, "no cover row left");
    let unseen = get_as(&t, &s, "/api/moves/list").await.json.as_array().unwrap().iter().find(|m| m["move_id"] == id).map(|m| m["unseen_paise"].clone());
    assert_eq!(unseen, Some(json!(0)));
}

/// Batch A fix round 1 (C1): Kotak's statement (closing end of 10 Dec, the credit in it) comes
/// first and the tap after. The tap's share of the statement row is dated at the closing's own
/// instant and is already in that figure: the balance is the closing, never the closing plus the
/// transfer again (only a hand-typed entry counts at a figure's instant).
#[tokio::test]
async fn a_tap_after_the_statement_does_not_count_the_money_twice() {
    let t = app_at(None, datetime!(2026-12-11 04:30:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let csv = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n10/12/26,IMPS-ASHA-SELF-612345678981,10/12/26,,5000.00,612345678981,5000.00\r\n";
    let r = post_as(&t, &s, "/api/ingest/statement", json!({"csv": csv, "account_id": format!("{p}kotak")})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 500_000);
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-11 06:30:00 UTC)).await;
    tap(&later, &s, &p, "allocation", "2026-12-01", 500_000).await;
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 500_000, "the closing already has the transfer");
}

#[tokio::test]
async fn partial_bank_transfer_covers_card_even_when_savings_are_open() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    card_with_spends(&t, &s, &p).await;
    paste(&t, &s, &credit_text(1000, "10Dec26", 430512345611)).await;
    paste(&t, &s, &debit_text(1000, "10Dec26", "SELF", 430512345612)).await;
    assert_eq!(moves(&t, &s).await, [("card_bill".into(), 100_000, "bank".into())]);
}

#[tokio::test]
async fn manual_move_both_sms_retries_and_both_statements_count_once() {
    let t = app().await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    tap(&t, &s, &p, "allocation", "2026-12-01", 500_000).await;
    let h = format!("{p}hdfc");
    let k = format!("{p}kotak");
    for text in [credit_text(5000, "10Dec26", 612345678991), debit_text(5000, "10Dec26", "SELF", 612345678992)] {
        paste(&t, &s, &text).await;
        let retry = post_as(&t, &s, "/api/ingest/parse", json!({"text": text})).await;
        assert_eq!(retry.status, StatusCode::OK);
        assert_eq!((balance(&t, &h).await, balance(&t, &k).await), (HDFC - 500_000, 500_000));
    }
    for (account,reference,amount) in [(&h,612345678992_i64,"5000.00,,612345678992,95000.00"),(&k,612345678991_i64,",5000.00,612345678991,5000.00")] {
        let csv = format!("Date,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n10/12/26,IMPS-ASHA-SELF-{reference},10/12/26,{amount}\r\n");
        let r = post_as(&t,&s,"/api/ingest/statement",json!({"csv":csv,"account_id":account})).await;
        assert_eq!(r.status,StatusCode::OK,"{}",r.text);
    }
    assert_eq!((balance(&t,&h).await,balance(&t,&k).await),(HDFC-500_000,500_000));
    assert_eq!(categories(&t,&s).await.len(),2);
    assert_eq!(moves(&t,&s).await.iter().map(|r|r.1).sum::<i64>(),500_000);
}

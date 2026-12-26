//! "Which card was this for?": a bill paid through CRED leaves the bank naming no card, so the plan
//! asks (`card_payments`) and `POST /api/money/card_payments/answer` takes it off the card said.
//! The owner's case: ₹4,997 paid on a card read at ₹5,000.42.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{COUNTER, Res, Session, TestApp, app_at, real_person};

/// 24 Dec 2026, 13:30 in India.
const NOW: OffsetDateTime = datetime!(2026-12-24 08:00:00 UTC);
const CRED: &str = "Sent Rs.4997.00 from Kotak Bank A/c X2222 to CRED Club on 24-12-26. UPI Ref 635812345251. Not done by you? Tap https://kotak.bank.in/KBANKT/Fraud";

async fn post(t: &TestApp, s: &Session, path: &str, body: Value) -> Res {
    let key = format!("cp-{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.call(Method::POST, path, &[("authorization", &s.bearer()), ("idempotency-key", &key)], Some(body)).await
}

async fn get(t: &TestApp, s: &Session, path: &str) -> Value {
    let r = t.call(Method::GET, path, &[("authorization", &s.bearer())], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

async fn plan(t: &TestApp, s: &Session) -> Value {
    get(t, s, "/api/dashboard/summary").await
}

/// Kotak (reserve, ending 2222) and two cards read on 20 Dec: Main owes ₹9,000, Cred ₹5,000.42,
/// both billed on the 22nd. The payment's text has come in. The app, the person, the ids' prefix.
async fn setup() -> (TestApp, Session, String) {
    let t = app_at(None, NOW).await;
    let s = real_person(&t, "cardpay").await;
    let p = format!("cp{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    for sql in [
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, last_4_digits, balance_as_of, balance_source) VALUES
            ('{p}hdfc', '{u}', 'HDFC savings', 'bank', 3000000, 3000000, 'spending', '1111', '2026-12-20T00:00:00Z', 'typed'),
            ('{p}kotak', '{u}', 'Kotak savings', 'bank', 5000000, 5000000, 'reserve', '2222', '2026-12-20T00:00:00Z', 'typed')",
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits, statement_day, due_day, pay_from_account_id, created_at) VALUES
            ('{p}main', '{u}', 'Main Card', 'HDFC Bank', 1, 1, '8765', 22, 12, '{p}kotak', '2026-11-20T00:00:00Z'),
            ('{p}cred', '{u}', 'Cred Card', 'Other Bank', 1, 1, '4321', 22, 12, '{p}kotak', '2026-11-20T00:00:01Z')",
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, is_starting, created_at) VALUES
            ('{p}s1', '{p}main', 0, 900000, 1, '2026-12-20T09:30:00Z'), ('{p}s2', '{p}cred', 0, 500042, 1, '2026-12-20T09:30:00Z')",
        // Cred's bill money is already in Kotak.
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at) VALUES
            ('{p}m', '{u}', 'card_bill', '{p}cred:2027-01-12', 500042, 'already_covered', '{p}hdfc', '{p}kotak', '2026-12-20T10:00:00Z')",
    ] {
        t.exec(&sql.replace("{u}", &s.user_id).replace("{p}", &p)).await;
    }
    let r = post(&t, &s, "/api/ingest/parse", json!({ "text": CRED })).await;
    assert_eq!((r.status, r.json["status"].as_str()), (StatusCode::OK, Some("created")), "{}", r.text);
    (t, s, p)
}

/// (owed on the Cards page, due in the plan) for a card.
async fn figures(t: &TestApp, s: &Session, card: &str) -> (i64, i64) {
    let list = get(t, s, "/api/card/get_all_cards").await;
    let owed = list["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == card).unwrap()["last_total_due_paise"].as_i64().unwrap();
    let due = plan(t, s).await["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == card).unwrap()["due_now_paise"].as_i64().unwrap();
    (owed, due)
}

fn card_money(plan: &Value) -> i64 {
    let kotak = plan["accounts"].as_array().unwrap().iter().find(|a| a["name"] == "Kotak savings").unwrap();
    kotak["earmarks"].as_array().unwrap().iter().filter(|e| e["kind"] == "card_money").map(|e| e["paise"].as_i64().unwrap()).sum()
}

#[tokio::test]
async fn the_payment_asks_then_comes_off_the_card_said_and_can_be_undone() {
    let (t, s, p) = setup().await;
    let (cred, main) = (format!("{p}cred"), format!("{p}main"));
    let before = plan(&t, &s).await;
    let q = before["card_payments"].as_array().unwrap();
    assert_eq!(q.len(), 1, "{q:#?}");
    assert_eq!(q[0]["text"], "₹4,997 went to CRED Club on 24 Dec. Which card was it for?");
    assert_eq!(q[0]["cards"][0]["card_id"], cred.as_str(), "the closest bill first");
    assert_eq!(q[0]["cards"][0]["to_pay_paise"], 500_042);
    assert_eq!(figures(&t, &s, &cred).await, (500_042, 500_042), "nothing comes off before the answer");
    let txn = q[0]["txn_id"].clone();

    let r = post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["card_payments"].as_array().unwrap().is_empty());
    assert_eq!(figures(&t, &s, &cred).await, (342, 342));
    assert_eq!(figures(&t, &s, &main).await, (900_000, 900_000), "the other card is left alone");
    assert_eq!(card_money(&before) - card_money(&r.json), 499_700, "Kotak stops holding it");
    let b = post(&t, &s, "/api/card/breakdown", json!({"card_id": cred})).await.json;
    assert_eq!((b["payments"][0]["amount_paise"].as_i64(), b["payments"][0]["paid_from"].as_str()), (Some(499_700), Some("Kotak savings")));
    // The bank's own figures are as they were read.
    assert_eq!(t.scalar(&format!("SELECT outstanding_paise FROM card_snapshots WHERE card_id = '{cred}'")).await, 500_042);
    assert_eq!(post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": main})).await.status, StatusCode::NOT_FOUND, "asked once");

    let r = post(&t, &s, "/api/money/card_payments/clear", json!({"txn_id": txn})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["card_payments"].as_array().unwrap().len(), 1, "asked again");
    assert_eq!(card_money(&r.json), card_money(&before));
    assert_eq!(figures(&t, &s, &cred).await, (500_042, 500_042));
    assert_eq!(post(&t, &s, "/api/money/card_payments/clear", json!({"txn_id": txn})).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_same_payment_reported_by_the_cards_bank_counts_once() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, card_id, occurred_on, direction, category, amount_paise, source, dedupe_key, created_at)
         VALUES ('{p}seen', '{}', '{cred}', '2026-12-24', 'credit', 'transfer', 499700, 'sms', '{p}seen', '2026-12-24T07:59:00Z')", s.user_id)).await;
    assert_eq!(figures(&t, &s, &cred).await, (342, 342));
    let b = post(&t, &s, "/api/card/breakdown", json!({"card_id": cred})).await.json;
    assert_eq!((b["payments"].as_array().unwrap().len(), b["payments"][0]["paid_from"].as_str()), (1, None));
    // Said to be no card's, or never answered: the bank's record explains it, so it is not asked.
    post(&t, &s, "/api/money/card_payments/clear", json!({"txn_id": txn})).await;
    assert!(plan(&t, &s).await["card_payments"].as_array().unwrap().is_empty());
    assert_eq!(figures(&t, &s, &cred).await, (342, 342));
}

/// A credit on the card as its own bank reports it.
async fn reported(t: &TestApp, s: &Session, p: &str, id: &str, on: &str, category: &str, paise: i64) {
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, card_id, occurred_on, direction, category, amount_paise, source, dedupe_key, created_at)
         VALUES ('{p}{id}', '{}', '{p}cred', '{on}', 'credit', '{category}', {paise}, 'sms', '{p}{id}', '2026-12-24T07:59:00Z')", s.user_id)).await;
}

/// The app credits the card ₹3.42 more than left the bank: one payment, at the card's own figure.
#[tokio::test]
async fn a_credit_a_little_over_the_debit_is_the_same_payment() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    // Bought since, so a payment taken off twice would show on the next bill.
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, card_id, occurred_on, direction, category, amount_paise, source, dedupe_key, created_at)
         VALUES ('{p}buy', '{}', '{cred}', '2026-12-23', 'debit', 'food', 600000, 'sms', '{p}buy', '2026-12-23T07:00:00Z')", s.user_id)).await;
    let next = |plan: Value| plan["cards"].as_array().unwrap().iter().find(|c| c["card_id"] == cred.as_str()).unwrap()["next_bill_est_paise"].as_i64().unwrap();
    let before = next(plan(&t, &s).await);
    for category in ["transfer", "refund"] {
        reported(&t, &s, &p, category, "2026-12-24", category, 500_042).await;
        assert_eq!(figures(&t, &s, &cred).await, (0, 0), "{category}: the card's own ₹5,000.42 came off, not ₹4,997 or both");
        assert_eq!(next(plan(&t, &s).await), before, "{category}");
        let b = post(&t, &s, "/api/card/breakdown", json!({"card_id": cred})).await.json;
        assert_eq!((b["payments"].as_array().unwrap().len(), b["payments"][0]["amount_paise"].as_i64()), (1, Some(500_042)), "{category}");
        t.exec(&format!("DELETE FROM transactions WHERE txn_id = '{p}{category}'")).await;
    }
    // More than ₹5 over is another payment.
    reported(&t, &s, &p, "far", "2026-12-24", "transfer", 499_700 + 501).await;
    let b = post(&t, &s, "/api/card/breakdown", json!({"card_id": cred})).await.json;
    assert_eq!(b["payments"].as_array().unwrap().len(), 2);
}

/// Two like payments a day apart, one credit: the other still counts once placed, and still asks
/// until then.
#[tokio::test]
async fn one_credit_never_answers_for_two_payments() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    t.exec(&format!("UPDATE card_snapshots SET outstanding_paise = 1500000 WHERE card_id = '{cred}'")).await;
    let first = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": first, "card_id": cred})).await;
    reported(&t, &s, &p, "seen", "2026-12-24", "transfer", 500_000).await;
    let again = CRED.replace("on 24-12-26", "on 23-12-26").replace("635812345251", "635812345252");
    assert_eq!(post(&t, &s, "/api/ingest/parse", json!({ "text": again })).await.json["status"], "created");
    let q = plan(&t, &s).await["card_payments"].clone();
    assert_eq!(q.as_array().unwrap().len(), 1, "the credit is the first payment's: {q:#?}");
    assert_eq!(figures(&t, &s, &cred).await.0, 1_000_000);
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": q[0]["txn_id"], "card_id": cred})).await;
    assert_eq!(figures(&t, &s, &cred).await.0, 1_000_000 - 499_700, "one at the card's figure, one at the bank's");
}

#[tokio::test]
async fn newer_figures_win_over_the_payment() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    let r = post(&t, &s, "/api/card/snapshot", json!({"card_id": cred, "total_due": "0", "outstanding": "3.14"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(figures(&t, &s, &cred).await.0, 314, "the payment is not taken off twice");
    // And a payment older than the card's figures is not asked about at all.
    post(&t, &s, "/api/money/card_payments/clear", json!({"txn_id": txn})).await;
    assert!(plan(&t, &s).await["card_payments"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn not_my_card_changes_nothing_and_only_their_own_can_be_answered() {
    let (t, s, p) = setup().await;
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    let other = real_person(&t, "cardpayother").await;
    let answer = |card: Value| json!({"txn_id": txn, "card_id": card});
    assert_eq!(post(&t, &other, "/api/money/card_payments/answer", answer(Value::Null)).await.status, StatusCode::NOT_FOUND);
    assert_eq!(post(&t, &s, "/api/money/card_payments/answer", answer(json!("someone-elses"))).await.status, StatusCode::NOT_FOUND);
    let r = post(&t, &s, "/api/money/card_payments/answer", answer(Value::Null)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["card_payments"].as_array().unwrap().is_empty());
    assert_eq!(figures(&t, &s, &format!("{p}cred")).await, (500_042, 500_042));
    assert_eq!(post(&t, &other, "/api/money/card_payments/clear", json!({"txn_id": txn})).await.status, StatusCode::NOT_FOUND);
}

/// A payment's credit read as a refund takes nothing off what was bought, in the month or the week.
#[tokio::test]
async fn a_payment_filed_as_a_refund_hides_no_spending() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    t.exec(&format!(
        "INSERT INTO transactions (txn_id, user_id, card_id, occurred_on, direction, category, amount_paise, source, dedupe_key, created_at)
         VALUES ('{p}buy', '{}', '{cred}', '2026-12-24', 'debit', 'food', 600000, 'sms', '{p}buy', '2026-12-24T07:00:00Z')", s.user_id)).await;
    reported(&t, &s, &p, "seen", "2026-12-24", "refund", 500_042).await;
    let mut c = t.db.acquire().await.unwrap();
    let input = joy::db::money::load_input(&mut c, &s.user_id, time::macros::date!(2026 - 12 - 24), 330).await.unwrap_or_else(|e| panic!("{}", e.1));
    assert_eq!(input.cards.iter().find(|c| c.card_id == cred).unwrap().spent_this_period, Some(600_000));
    assert_eq!(input.week.card_days.iter().map(|d| d.1).sum::<i64>(), 600_000, "{:?}", input.week.card_days);
}

/// The card's bank credits one payment in two parts: it counts once.
#[tokio::test]
async fn a_payment_credited_in_two_parts_counts_once() {
    let (t, s, p) = setup().await;
    let cred = format!("{p}cred");
    let txn = plan(&t, &s).await["card_payments"][0]["txn_id"].clone();
    post(&t, &s, "/api/money/card_payments/answer", json!({"txn_id": txn, "card_id": cred})).await;
    t.exec(&format!("UPDATE card_snapshots SET outstanding_paise = 1500000 WHERE card_id = '{cred}'")).await;
    reported(&t, &s, &p, "one", "2026-12-24", "transfer", 300_000).await;
    assert_eq!(figures(&t, &s, &cred).await.0, 1_500_000 - 499_700 - 300_000, "one part alone is another payment");
    reported(&t, &s, &p, "two", "2026-12-24", "transfer", 199_700).await;
    assert_eq!(figures(&t, &s, &cred).await.0, 1_500_000 - 499_700);
}

//! An "I moved" tap into the reserve and the bank rows that show it: the tap is linked whether the
//! bank paid it as one transfer of the same amount, as several that add up to it, or as more than was
//! tapped. The tap stays the record of the money: its bank rows never count as savings again and never
//! move a balance.

use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};

struct Setup {
    token: String,
    hdfc: String,
    kotak: String,
}

async fn setup(app: &TestApp, label: &str) -> Setup {
    let token = app.user(label).await;
    let mut ids = Vec::new();
    for (name, role, last4, balance) in [("HDFC", "spending", "1111", 10_000_000), ("Kotak", "reserve", "2222", 0)] {
        let res = app
            .post(
                "/api/account/create",
                &token,
                json!({"name": name, "kind": "bank", "balance_paise": balance, "role": role, "last_4_digits": last4}),
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.text);
        ids.push(res.json["account_id"].as_str().unwrap().to_string());
    }
    let kotak = ids.pop().unwrap();
    let hdfc = ids.pop().unwrap();
    Setup { token, hdfc, kotak }
}

/// "I moved" `rupees` from HDFC to Kotak: moves both balances now.
async fn tap(app: &TestApp, s: &Setup, rupees: i64) -> String {
    let body = json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": rupees * 100, "mode": "moved", "from_account_id": s.hdfc, "to_account_id": s.kotak});
    let res = app.post("/api/moves/record", &s.token, body).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json["move_id"].as_str().unwrap().to_string()
}

/// "05Dec26", as the bank texts write a day.
fn day() -> String {
    let d = joy::handlers::common::today_local();
    d.format(time::macros::format_description!("[day][month repr:short][year repr:last_two]")).unwrap()
}

async fn ingest(app: &TestApp, s: &Setup, text: String) {
    let res = app.post("/api/ingest/parse", &s.token, json!({ "text": text })).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(res.json["status"], "created", "{text}");
}

async fn credit(app: &TestApp, s: &Setup, rupees: i64, reference: u64) {
    ingest(app, s, format!("Dear User, your A/c X2222-credited by Rs.{rupees} on {} transfer from ANJAL Ref No {reference} -BANK", day())).await;
}

async fn debit(app: &TestApp, s: &Setup, rupees: i64, reference: u64) {
    ingest(app, s, format!("Rs.{rupees} debited from A/c X1111 on {} trf to SELF Refno {reference}.", day())).await;
}

async fn balance(app: &TestApp, s: &Setup, account_id: &str) -> i64 {
    let list = app.get("/api/account/list", &s.token).await.json;
    list.as_array().unwrap().iter().find(|a| a["account_id"] == account_id).unwrap()["balance_paise"].as_i64().unwrap()
}

/// What counts as moved for this person: the sum of their moves (cover rows carry no amount).
async fn counted(app: &TestApp, s: &Setup) -> i64 {
    app.scalar(&format!(
        "SELECT COALESCE(SUM(amount_paise), 0) FROM moves WHERE to_account_id = '{}' AND NOT (source = 'bank' AND to_txn_id IS NULL)",
        s.kotak
    ))
    .await
}

async fn bank_moves_with_money(app: &TestApp, s: &Setup) -> i64 {
    app.scalar(&format!("SELECT COUNT(*) FROM moves WHERE to_account_id = '{}' AND source = 'bank' AND amount_paise > 0", s.kotak)).await
}

/// Every bank row of this person is accounted for by a move.
async fn unlinked_rows(app: &TestApp, s: &Setup) -> i64 {
    app.scalar(&format!(
        "SELECT COUNT(*) FROM transactions t WHERE t.account_id IN ('{}', '{}')
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id)",
        s.hdfc, s.kotak
    ))
    .await
}

async fn transfers(app: &TestApp, s: &Setup) -> Vec<Value> {
    let res = app.get("/api/moves/transfers", &s.token).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    res.json.as_array().unwrap().clone()
}

async fn tap_linked(app: &TestApp, tap_id: &str) -> bool {
    app.scalar(&format!("SELECT to_txn_id IS NOT NULL AND from_txn_id IS NOT NULL FROM moves WHERE move_id = '{tap_id}'")).await == 1
}

#[tokio::test]
async fn a_tap_paid_as_one_transfer_of_the_same_amount_is_linked() {
    let app = TestApp::new().await;
    let s = setup(&app, "tapexact").await;
    let t = tap(&app, &s, 5_000).await;
    credit(&app, &s, 5_000, 430512340001).await;
    debit(&app, &s, 5_000, 430512340002).await;

    assert!(tap_linked(&app, &t).await);
    assert_eq!(bank_moves_with_money(&app, &s).await, 0);
    assert_eq!(counted(&app, &s).await, 500_000);
    assert_eq!(unlinked_rows(&app, &s).await, 0);
    // The tap moved both balances; the bank rows did not move them again.
    assert_eq!((balance(&app, &s, &s.hdfc).await, balance(&app, &s, &s.kotak).await), (10_000_000 - 500_000, 500_000));
    let list = transfers(&app, &s).await;
    assert_eq!(list.len(), 1);
    assert_eq!((list[0]["tapped"].as_bool(), list[0]["purpose"].as_str()), (Some(true), Some("savings")));
}

#[tokio::test]
async fn a_tap_split_across_two_credits_is_linked_to_both() {
    let app = TestApp::new().await;
    let s = setup(&app, "tapsplit").await;
    let t = tap(&app, &s, 5_000).await;
    // The first transfer alone is short of the tap: for now joy counts it on its own.
    credit(&app, &s, 3_000, 430512340011).await;
    debit(&app, &s, 3_000, 430512340012).await;
    assert_eq!(bank_moves_with_money(&app, &s).await, 1);

    let (hdfc, kotak) = (balance(&app, &s, &s.hdfc).await, balance(&app, &s, &s.kotak).await);
    credit(&app, &s, 2_000, 430512340013).await;
    debit(&app, &s, 2_000, 430512340014).await;

    // Together they make the tap: it takes both, and the first one's bank allocation goes.
    assert!(tap_linked(&app, &t).await);
    assert_eq!(bank_moves_with_money(&app, &s).await, 0);
    assert_eq!(counted(&app, &s).await, 500_000, "the tap counts once, the credits not again");
    assert_eq!(unlinked_rows(&app, &s).await, 0, "both credits and both debits are the tap's");
    assert_eq!((balance(&app, &s, &s.hdfc).await, balance(&app, &s, &s.kotak).await), (hdfc, kotak), "the second transfer moved no balance");
    let list = transfers(&app, &s).await;
    assert_eq!(list.len(), 2);
    for t in &list {
        assert_eq!((t["tapped"].as_bool(), t["purpose"].as_str()), (Some(true), Some("savings")), "{t}");
    }
}

#[tokio::test]
async fn a_tap_paid_as_more_than_was_tapped_takes_every_credit_around_it() {
    let app = TestApp::new().await;
    let s = setup(&app, "tapmore").await;
    let t = tap(&app, &s, 27_659).await;
    let (hdfc, kotak) = (balance(&app, &s, &s.hdfc).await, balance(&app, &s, &s.kotak).await);
    // As on 5 Dec 2026: two transfers back to back, the first already a bit more than tapped.
    credit(&app, &s, 27_780, 430512340021).await;
    debit(&app, &s, 27_780, 430512340022).await;
    assert!(tap_linked(&app, &t).await);
    credit(&app, &s, 27_000, 430512340023).await;
    debit(&app, &s, 27_000, 430512340024).await;

    assert_eq!(bank_moves_with_money(&app, &s).await, 0, "neither transfer counts as a separate allocation");
    assert_eq!(counted(&app, &s).await, 2_765_900, "the tap is the record of the money");
    assert_eq!(unlinked_rows(&app, &s).await, 0);
    assert_eq!((balance(&app, &s, &s.hdfc).await, balance(&app, &s, &s.kotak).await), (hdfc, kotak), "bank rows never move a balance");
    let list = transfers(&app, &s).await;
    assert!(list.iter().all(|t| t["tapped"] == true), "{list:?}");

    // Tagging the second one as not a transfer gives it back; the tap keeps the first.
    let second = list.iter().find(|t| t["amount_paise"] == 2_700_000).unwrap()["txn_id"].as_str().unwrap().to_string();
    let res = app.post("/api/moves/purpose", &s.token, json!({"txn_id": second, "purpose": "none"})).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.text);
    assert_eq!(res.json["purpose"], "none");
    assert!(tap_linked(&app, &t).await);
    assert_eq!(counted(&app, &s).await, 2_765_900);
}

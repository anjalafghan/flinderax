//! A wallet as an ordinary account (simplify review, section 2): a railway wallet's own texts print
//! no digits, so the wallet is found by the name its texts call it (`accounts.text_names`). Its
//! fares are spending (filed under its default category when nothing else names one); money into it
//! is a top-up of your own money, and the spending account's debit of the same amount within three
//! days is the other half of that move. With no wallet set up, its texts wait in the unread inbox.

use axum::http::StatusCode;
use serde_json::{Value, json};
use time::{Date, Duration};

use super::{balance, get_as, hook, hook_key, person, post_as, today};
use crate::common::{Session, TestApp};

/// "Rs.30.00 debited from your RWallet Account on Dec 15 2026 9:01AM . Available Balance Rs.221.88."
fn wallet_text(day: Date, rs: &str, debited: bool, avl: &str) -> String {
    let (how, prep) = if debited { ("debited", "from") } else { ("credited", "to") };
    format!("Rs.{rs} {how} {prep} your RWallet Account on {} {} {} 9:01AM . Available Balance Rs.{avl}. Indian Railway", month(day), day.day(), day.year())
}

fn month(d: Date) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.month() as usize - 1]
}

/// The bank's side of a top-up: a UPI debit from HDFC (ending 1111) to the railway.
fn bank_top_up(day: Date, rs: &str, reference: &str) -> String {
    format!("Sent Rs.{rs} From HDFC Bank A/C *1111 To Indian Railways On {:02}/{:02}/{:02} Ref {reference} Not You?", day.day(), day.month() as u8, day.year() % 100)
}

async fn create(t: &TestApp, s: &Session, body: Value) -> String {
    let r = post_as(t, s, "/api/account/create", body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json["account_id"].as_str().unwrap().to_string()
}

async fn wallet(t: &TestApp, s: &Session) -> String {
    create(t, s, json!({"name": "RWallet", "kind": "wallet", "text_names": "RWallet, IRCTC eWallet", "default_category": "office_travel"})).await
}

async fn hdfc(t: &TestApp, s: &Session) -> String {
    create(t, s, json!({"name": "HDFC", "kind": "bank", "role": "spending", "last_4_digits": "1111", "balance": "10,000"})).await
}

async fn row_of(t: &TestApp, r: &super::Res) -> (Option<String>, String) {
    assert_eq!(r.json["status"], "created", "{}", r.text);
    let id = r.json["transaction"]["txn_id"].as_str().unwrap();
    sqlx::query_as("SELECT account_id, category FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

async fn category(t: &TestApp, id: &str) -> String {
    sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn with_no_wallet_its_texts_wait_in_the_inbox() {
    let t = super::app().await;
    let s = person(&t).await;
    hdfc(&t, &s).await;
    let key = hook_key(&t, &s).await;
    let text = wallet_text(today(), "30.00", true, "221.88");
    let r = hook(&t, &key, &text).await;
    assert_eq!(r.json["status"], "unrecognized", "{}", r.text);
    let inbox = get_as(&t, &s, "/api/ingest/unrecognized").await;
    assert_eq!(inbox.json["count"], 1, "{}", inbox.text);
    assert_eq!(inbox.json["items"][0]["text"], text);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(rows, 0);
}

#[tokio::test]
async fn a_fare_is_spent_from_the_wallet_its_text_names() {
    let t = super::app().await;
    let s = person(&t).await;
    hdfc(&t, &s).await;
    let w = wallet(&t, &s).await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today(), "30.00", true, "221.88") })).await;
    assert_eq!(row_of(&t, &r).await, (Some(w.clone()), "office_travel".to_string()));
    // "Available Balance" is the wallet's own figure, as any account's "Avl Bal".
    let (paise, _, source) = balance(&t, &w).await;
    assert_eq!((paise, source.as_deref()), (22_188, Some("bank_text")));
    assert_eq!(r.json["balance_updated"]["balance_paise"], 22_188, "{}", r.text);
    // The listing shows it as the wallet's, which is no side of a transfer.
    assert_eq!(r.json["transaction"]["account_side"], "other", "{}", r.text);
}

#[tokio::test]
async fn a_top_up_is_own_money_and_files_the_banks_debit_as_a_transfer() {
    let t = super::app().await;
    let s = person(&t).await;
    hdfc(&t, &s).await;
    let w = wallet(&t, &s).await;
    // The bank's text first: the railway payee reads as travel, until the wallet's credit lands.
    let bank = post_as(&t, &s, "/api/ingest/parse", json!({ "text": bank_top_up(today() - Duration::days(1), "300.00", "530512345678") })).await;
    let (on, filed) = row_of(&t, &bank).await;
    assert_ne!(on.as_deref(), Some(w.as_str()), "digits win: the bank's text lands on HDFC");
    assert_ne!(filed, "transfer");
    let bank_id = bank.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    let credit = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today(), "300.00", false, "521.88") })).await;
    assert_eq!(row_of(&t, &credit).await, (Some(w.clone()), "transfer".to_string()));
    assert_eq!(category(&t, &bank_id).await, "transfer");

    // The other order: the wallet's credit first, then the bank's debit, two days later.
    let credit = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today() - Duration::days(3), "150.00", false, "671.88") })).await;
    assert_eq!(row_of(&t, &credit).await.1, "transfer");
    let bank = post_as(&t, &s, "/api/ingest/parse", json!({ "text": bank_top_up(today() - Duration::days(1), "150.00", "530512345679") })).await;
    assert_eq!(row_of(&t, &bank).await.1, "transfer");

    // A debit of another amount is left as it was.
    let other = post_as(&t, &s, "/api/ingest/parse", json!({ "text": bank_top_up(today(), "99.00", "530512345680") })).await;
    assert_ne!(row_of(&t, &other).await.1, "transfer");
}

#[tokio::test]
async fn a_refund_into_the_wallet_is_a_refund() {
    let t = super::app().await;
    let s = person(&t).await;
    let w = wallet(&t, &s).await;
    let text = format!("Rs.30.00 credited to your RWallet Account on {} {} {} 9:01AM towards refund of ticket. Available Balance Rs.251.88. Indian Railway", month(today()), today().day(), today().year());
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": text })).await;
    assert_eq!(row_of(&t, &r).await, (Some(w), "refund".to_string()));
}

#[tokio::test]
async fn a_wallets_names_and_category_are_checked_and_listed() {
    let t = super::app().await;
    let s = person(&t).await;
    let bad = post_as(&t, &s, "/api/account/create", json!({"name": "RWallet", "kind": "wallet", "default_category": "not_a_category"})).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.text);
    let w = wallet(&t, &s).await;
    let list = get_as(&t, &s, "/api/accounts").await;
    let mine = list.json.as_array().unwrap().iter().find(|a| a["account_id"] == w.as_str()).unwrap().clone();
    assert_eq!((mine["kind"].as_str(), mine["text_names"].as_str(), mine["default_category"].as_str()), (Some("wallet"), Some("RWallet, IRCTC eWallet"), Some("office_travel")));
    // Its names and category can be changed later.
    let r = post_as(&t, &s, "/api/account/update", json!({"account_id": w, "text_names": "RWallet", "default_category": null})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let row: (Option<String>, Option<String>) = sqlx::query_as("SELECT text_names, default_category FROM accounts WHERE account_id = ?").bind(&w).fetch_one(&t.db).await.unwrap();
    assert_eq!(row, (Some("RWallet".into()), None));
}

#[tokio::test]
async fn a_statement_of_the_spending_account_finds_its_top_up_debit() {
    let t = super::app().await;
    let s = person(&t).await;
    let h = hdfc(&t, &s).await;
    wallet(&t, &s).await;
    let day = today() - Duration::days(2);
    let credit = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(day, "300.00", false, "521.88") })).await;
    assert_eq!(row_of(&t, &credit).await.1, "transfer");
    let d = format!("{:02}/{:02}/{:02}", day.day(), day.month() as u8, day.year() % 100);
    let csv = format!(
        "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n{d},UPI-INDIAN RAILWAYS-INDIANRAILWAYS@SBI-SBIN0001234-612345678911-UPI,{d},300.00,,612345678911,9700.00"
    );
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": h })).await;
    assert_eq!((r.status, r.json["added"].as_i64()), (StatusCode::OK, Some(1)), "{}", r.text);
    let filed: String = sqlx::query_scalar("SELECT category FROM transactions WHERE account_id = ? AND direction = 'debit'").bind(&h).fetch_one(&t.db).await.unwrap();
    assert_eq!(filed, "transfer");
}

/// Fix round 1 (I-1): a closer debit of the same amount filed as something else (groceries), or one
/// set by hand, is never taken for a top-up; the bank's railway payment is.
#[tokio::test]
async fn a_top_up_never_takes_an_unrelated_debit_of_its_amount() {
    let t = super::app().await;
    let s = person(&t).await;
    hdfc(&t, &s).await;
    wallet(&t, &s).await;
    let real = post_as(&t, &s, "/api/ingest/parse", json!({ "text": bank_top_up(today() - Duration::days(2), "300.00", "530512345690") })).await;
    let real = real.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    let shop = format!("Sent Rs.300.00 From HDFC Bank A/C *1111 To RAJU STORE On {} Ref 530512345691 Not You?", super::dmy(today()).replace('-', "/"));
    let shop = post_as(&t, &s, "/api/ingest/parse", json!({ "text": shop })).await;
    let shop = shop.json["transaction"]["txn_id"].as_str().unwrap().to_string();
    t.exec(&format!("UPDATE transactions SET category = 'groceries' WHERE txn_id = '{shop}'")).await;
    let credit = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today(), "300.00", false, "521.88") })).await;
    assert_eq!(row_of(&t, &credit).await.1, "transfer");
    assert_eq!(category(&t, &shop).await, "groceries");
    assert_eq!(category(&t, &real).await, "transfer");
}

/// Fix round 1 (I-2): a wallet is never the spending account or the reserve (it would become half
/// of a transfer and its top-ups would never pair), so the API refuses that role for it.
#[tokio::test]
async fn a_wallet_is_never_spending_or_reserve() {
    let t = super::app().await;
    let s = person(&t).await;
    for role in ["spending", "reserve"] {
        let r = post_as(&t, &s, "/api/account/create", json!({"name": "RWallet", "kind": "wallet", "role": role, "text_names": "RWallet"})).await;
        assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{role}: {}", r.text);
        assert_eq!(r.json["field"], "role", "{}", r.text);
    }
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM accounts WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 0);
    let ok = post_as(&t, &s, "/api/account/create", json!({"name": "RWallet", "kind": "wallet", "role": "other"})).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
}

/// S7-T1: with the Rail wallet's fares filed as office travel, a top-up into it pays the office
/// travel budget down (HDFC holds less), its fares do not, and its money is kept for office travel.
#[tokio::test]
async fn a_top_up_into_the_rail_wallet_pays_the_office_travel_budget() {
    let t = super::app().await;
    let s = person(&t).await;
    let h = hdfc(&t, &s).await;
    let w = wallet(&t, &s).await;
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, spread, created_at)
         VALUES ('office', ?, 'Office travel', 54000, 1, ?, 'office_travel', 'needs', 'monthly', 1, '2026-01-01T00:00:00Z')",
    )
    .bind(&s.user_id)
    .bind(&h)
    .execute(&t.db)
    .await
    .unwrap();
    let left = |plan: &Value| plan["fixed"].as_array().unwrap().iter().find(|f| f["commitment_id"] == "office").map(|f| f["left_paise"].as_i64().unwrap());
    let before = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(left(&before), Some(54_000), "{before}");
    let bank = post_as(&t, &s, "/api/ingest/parse", json!({ "text": bank_top_up(today(), "300.00", "530512345690") })).await;
    assert_eq!(bank.json["status"], "created", "{}", bank.text);
    let credit = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today(), "300.00", false, "300.00") })).await;
    assert_eq!(row_of(&t, &credit).await, (Some(w.clone()), "transfer".to_string()));
    let fare = post_as(&t, &s, "/api/ingest/parse", json!({ "text": wallet_text(today(), "15.00", true, "285.00") })).await;
    assert_eq!(row_of(&t, &fare).await, (Some(w.clone()), "office_travel".to_string()));
    let after = get_as(&t, &s, "/api/dashboard/summary").await.json;
    assert_eq!(left(&after), Some(24_000), "the top-up paid ₹300; the fare paid nothing: {after}");
    let wallet = after["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == w.as_str()).unwrap().clone();
    assert_eq!((wallet["balance_paise"].as_i64(), wallet["free"]["paise"].as_i64()), (Some(28_500), Some(0)), "{wallet}");
    assert_eq!(after["safe_to_spend"]["paise"], before["safe_to_spend"]["paise"], "free money never moved");
}

/// S7-T3: the payments API takes a budget paid in bits with a pause or a last month, as December's
/// two office travel budgets are set up (no special code).
#[tokio::test]
async fn the_payments_api_takes_spread_paused_until_and_end_month() {
    let t = super::app().await;
    let s = person(&t).await;
    let h = hdfc(&t, &s).await;
    let mut ids = Vec::new();
    for body in [
        json!({"label": "office travel", "amount": "1,084", "day_of_month": 1, "account_id": h, "category": "office_travel", "bucket": "needs", "frequency": "monthly", "spread": true, "paused_until": "2026-12"}),
        json!({"label": "office travel December", "amount": "360", "day_of_month": 1, "account_id": h, "category": "office_travel", "bucket": "needs", "frequency": "monthly", "spread": true, "end_month": "2026-12"}),
    ] {
        let r = post_as(&t, &s, "/api/plan/commitment/create", body).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        ids.push(r.json["id"].as_str().unwrap().to_string());
    }
    let row = |id: String| {
        let db = t.db.clone();
        async move {
            sqlx::query_as::<_, (i64, bool, Option<String>, Option<String>, String)>("SELECT amount_paise, spread, paused_until, end_month, category FROM commitments WHERE commitment_id = ?")
                .bind(id)
                .fetch_one(&db)
                .await
                .unwrap()
        }
    };
    assert_eq!(row(ids[0].clone()).await, (108_400, true, Some("2026-12".into()), None, "office_travel".into()));
    assert_eq!(row(ids[1].clone()).await, (36_000, true, None, Some("2026-12".into()), "office_travel".into()));
}

/// Several rows at once are filed exactly as one after the other: a debit filed for one row is
/// seen by the next, and each row looks only at its own days.
#[tokio::test]
async fn many_rows_at_once_file_the_same_as_one_by_one() {
    let mut results = Vec::new();
    for at_once in [true, false] {
        let t = super::app().await;
        let s = person(&t).await;
        let (w, h) = (wallet(&t, &s).await, hdfc(&t, &s).await);
        let mut ids = Vec::new();
        for (n, day, account, direction, category, paise) in [
            ("d1", "2026-12-01", &h, "debit", "uncategorized", 50_000),
            ("w1", "2026-12-01", &w, "credit", "transfer", 50_000),
            ("d2", "2026-12-02", &h, "debit", "travel", 50_000),
            ("d3", "2026-12-05", &h, "debit", "uncategorized", 50_000),
            ("w2", "2026-12-08", &w, "credit", "transfer", 50_000),
            ("d4", "2026-12-20", &h, "debit", "uncategorized", 70_000),
            ("w3", "2026-12-21", &w, "credit", "transfer", 70_000),
            ("d5", "2026-12-21", &h, "debit", "food", 70_000),
        ] {
            let id = format!("{}{n}", s.user_id);
            sqlx::query("INSERT INTO transactions (txn_id, user_id, account_id, occurred_on, direction, amount_paise, category, source, dedupe_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'sms', ?1)")
                .bind(&id).bind(&s.user_id).bind(account).bind(day).bind(direction).bind(paise).bind(category).execute(&t.db).await.unwrap();
            ids.push(id);
        }
        let mut c = t.db.acquire().await.unwrap();
        let mut filed = 0;
        for some in if at_once { vec![ids.clone()] } else { ids.iter().map(|i| vec![i.clone()]).collect() } {
            filed += joy::db::ingest::file_top_ups(&mut c, &s.user_id, &some).await.unwrap();
        }
        drop(c);
        let mut now = Vec::new();
        for id in &ids {
            now.push(category(&t, id).await);
        }
        results.push((filed, now));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0].0, 3, "one debit for each top-up: {results:?}");
}

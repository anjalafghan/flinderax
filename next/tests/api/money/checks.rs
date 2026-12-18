//! Bank texts check the engine (Task 7): a text's "Avl Bal" is compared with the balance joy
//! expected just before it, the difference is kept and shown, and the bank's figure is used; a
//! text older than the account's real figure, or at its instant, checks nothing. CRED pass-through
//! credits and money from the holder's own name are filed `transfer` as they come in; a card EMI
//! conversion books the EMI once; a statement layout is saved only with its import.

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};
use time::{OffsetDateTime, macros::datetime};
use tower::ServiceExt;

use crate::common::{Res, Session, TestApp, COUNTER, app_at, real_person};

/// 10 Dec 2026, 11:00 in India.
const NOW: OffsetDateTime = datetime!(2026-12-10 05:30:00 UTC);

async fn person(t: &TestApp) -> Session {
    real_person(t, "checker").await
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

/// HDFC (spending, ending 1111) ₹1,00,000 known on 1 Dec, and Kotak (reserve, ending 2222)
/// ₹20,000 known at 09:00 on 10 Dec; pay of ₹2,00,000 on the 1st. Returns the ids' prefix.
async fn seed(t: &TestApp, s: &Session) -> String {
    let p = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    exec(t, s, &p, "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, last_4_digits, balance_as_of, balance_source) VALUES
        ('{p}hdfc', '{u}', 'HDFC', 'bank', 10000000, 10000000, 'spending', '1111', '2026-12-01T00:00:00Z', 'typed'),
        ('{p}kotak', '{u}', 'Kotak', 'bank', 2000000, 2000000, 'reserve', '2222', '2026-12-10T03:30:00Z', 'typed')").await;
    exec(t, s, &p, "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
        VALUES ('{p}pay', '{u}', 'Salary', 20000000, 1, '{p}hdfc', '2026-01-01T00:00:00Z')").await;
    p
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

/// (expected, bank) of every check on `account`, oldest first.
async fn checks(t: &TestApp, account: &str) -> Vec<(i64, i64)> {
    sqlx::query_as("SELECT expected_paise, bank_paise FROM balance_checks WHERE account_id = ? ORDER BY at, created_at").bind(account).fetch_all(&t.db).await.unwrap()
}

async fn summary(t: &TestApp, s: &Session) -> Value {
    let r = get_as(t, s, "/api/dashboard/summary").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    r.json
}

fn account<'a>(plan: &'a Value, id: &str) -> &'a Value {
    plan["accounts"].as_array().unwrap().iter().find(|a| a["account_id"] == id).unwrap_or_else(|| panic!("no {id}: {plan}"))
}

async fn category_of(t: &TestApp, txn: &Value) -> String {
    sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(txn["transaction"]["txn_id"].as_str().unwrap()).fetch_one(&t.db).await.unwrap()
}

fn kotak_debit(rupees: &str, at: &str, to: &str, reference: u64, avl: Option<&str>) -> String {
    let avl = avl.map(|b| format!(" Avl bal Rs {b}")).unwrap_or_default();
    format!("Rs.{rupees} debited from A/c X2222 on 10Dec26 {at} trf to {to} Refno {reference}.{avl}")
}

/// Kotak ₹20,000 at 09:00; an amount-only ₹500 debit at 10:00; at 11:00 a ₹100 debit says Avl Bal
/// ₹19,500, where joy expected ₹19,400.
#[tokio::test]
async fn avl_bal_difference_is_kept_and_shown() {
    let t = app_at(None, datetime!(2026-12-10 04:30:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &kotak_debit("500", "10:00", "SWIGGY", 430512340001, None)).await;
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 1_950_000);
    let later = app_at(Some(t.db.clone()), NOW).await;
    let r = paste(&later, &s, &kotak_debit("100", "11:00", "ZEPTO", 430512340002, Some("19,500.00"))).await;
    assert_eq!(checks(&t, &format!("{p}kotak")).await, [(1_940_000, 1_950_000)]);
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 1_950_000, "the bank's figure is used");
    assert_eq!(r["hint"], "Kotak says ₹19,500; joy expected ₹19,400: ₹100 more than joy knew. Using the bank's figure.", "{r}");
    let plan = summary(&later, &s).await;
    let check = &account(&plan, &format!("{p}kotak"))["bank_check"];
    assert_eq!((check["expected_paise"].as_i64(), check["bank_paise"].as_i64(), check["diff_paise"].as_i64()), (Some(1_940_000), Some(1_950_000), Some(10_000)), "{check}");
    assert_eq!(check["at"], "2026-12-10T05:30:00Z");
    assert!(account(&plan, &format!("{p}hdfc"))["bank_check"].is_null());
}

#[tokio::test]
async fn agreeing_text_clears_the_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // ₹100 less than joy knew.
    let r = paste(&t, &s, &kotak_debit("100", "10:00", "ZEPTO", 430512340003, Some("19,800.00"))).await;
    assert_eq!(r["hint"], "Kotak says ₹19,800; joy expected ₹19,900: ₹100 less than joy knew. Using the bank's figure.", "{r}");
    assert_eq!(account(&summary(&t, &s).await, &format!("{p}kotak"))["bank_check"]["diff_paise"], -10_000);
    // The next one agrees: no difference left to show, and no word about it.
    let r = paste(&t, &s, &kotak_debit("300", "10:30", "SWIGGY", 430512340004, Some("19,500.00"))).await;
    assert_ne!(r["hint"].as_str().map(|h| h.contains("joy expected")), Some(true), "{r}");
    assert_eq!(checks(&t, &format!("{p}kotak")).await, [(1_990_000, 1_980_000), (1_950_000, 1_950_000)]);
    assert!(account(&summary(&t, &s).await, &format!("{p}kotak"))["bank_check"].is_null());
}

#[tokio::test]
async fn older_text_makes_no_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    // Printed 08:00, before the 09:00 figure: it is already in it.
    let r = paste(&t, &s, &kotak_debit("100", "08:00", "ZEPTO", 430512340005, Some("18,000.00"))).await;
    assert!(checks(&t, &format!("{p}kotak")).await.is_empty());
    assert_eq!(balance(&t, &format!("{p}kotak")).await, 2_000_000);
    assert!(r["hint"].as_str().is_none_or(|h| !h.contains("joy expected")), "{r}");
}

#[tokio::test]
async fn text_at_the_base_instant_makes_no_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    paste(&t, &s, &kotak_debit("100", "09:00", "ZEPTO", 430512340006, Some("18,000.00"))).await;
    assert!(checks(&t, &format!("{p}kotak")).await.is_empty());
    // An account with no real figure yet has nothing to check against either.
    exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = NULL, balance_source = NULL WHERE account_id = '{p}kotak'").await;
    paste(&t, &s, &kotak_debit("100", "10:00", "ZEPTO", 430512340007, Some("17,000.00"))).await;
    assert!(checks(&t, &format!("{p}kotak")).await.is_empty());
    assert!(account(&summary(&t, &s).await, &format!("{p}kotak"))["bank_check"].is_null());
}

/// Important 1 (review): salary posted automatically at 08:00, then its own text at 09:30 with Avl
/// Bal: the posting already moved that money, so joy expected the bank's figure.
#[tokio::test]
async fn a_text_an_auto_posting_already_moved_checks_without_its_money_twice() {
    let t = app_at(None, datetime!(2026-12-01 02:30:00 UTC)).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "UPDATE accounts SET balance_as_of = '2026-11-30T00:00:00Z' WHERE user_id = '{u}'").await;
    summary(&t, &s).await;
    assert_eq!(balance(&t, &format!("{p}hdfc")).await, 30_000_000, "the salary was posted");
    let later = app_at(Some(t.db.clone()), datetime!(2026-12-01 04:30:00 UTC)).await;
    let r = paste(&later, &s, "INR 2,00,000.00 credited to A/c no. XX1111 on 01-12-26 09:30:00 SALARY Cr from DEMO CORP. Avl Bal INR 3,00,000.00 - Axis Bank").await;
    assert!(r["hint"].as_str().is_none_or(|h| !h.contains("joy expected")), "{r}");
    assert_eq!(checks(&t, &format!("{p}hdfc")).await, [(30_000_000, 30_000_000)]);
    assert!(account(&summary(&later, &s).await, &format!("{p}hdfc"))["bank_check"].is_null());
}

/// S2-R21/S2-R24: a newer statement figure is checked like a text's. joy expected its last real
/// figure plus the moves since, plus the rows this import added after that figure (they moved no
/// balance). Agreeing clears the open check; a difference replaces it.
#[tokio::test]
async fn a_newer_statement_figure_is_checked() {
    let zepto = "10/12/26,UPI-ZEPTO-ZEPTO@YBL-YESB0000001-612345678930-X,10/12/26,100.00,,612345678930";
    let swiggy = "11/12/26,UPI-SWIGGY-SWIGGY@YBL-YESB0000001-612345678931-X,11/12/26,500.00,,612345678931";
    // (rows besides the matched text, closing, the check shown after)
    let cases: [(&[&str], &str, Option<i64>); 4] = [
        (&[], "19800.00", None),
        (&[], "19000.00", Some(-80_000)),
        (&[swiggy], "19300.00", None),
        (&[swiggy], "19000.00", Some(-30_000)),
    ];
    for (more, closing, shown) in cases {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        paste(&t, &s, &kotak_debit("100", "10:00", "ZEPTO", 430512340030, Some("19,800.00"))).await;
        assert_eq!(account(&summary(&t, &s).await, &format!("{p}kotak"))["bank_check"]["diff_paise"], -10_000);
        let mut lines = vec![format!("{zepto},{}", if more.is_empty() { closing } else { "19800.00" })];
        lines.extend(more.iter().map(|l| format!("{l},{closing}")));
        let csv = format!("{HEADER}{}\r\n", lines.join("\r\n"));
        let later = app_at(Some(t.db.clone()), datetime!(2026-12-12 05:30:00 UTC)).await;
        let r = post_as(&later, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": format!("{p}kotak") })).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        assert!(r.json["balance_updated"].is_object(), "the statement's figure is the newer one: {}", r.text);
        let plan = summary(&later, &s).await;
        let check = &account(&plan, &format!("{p}kotak"))["bank_check"];
        assert_eq!(check["diff_paise"].as_i64(), shown, "rows {more:?}, closing {closing}: {check}");
    }
}

/// S2-R26 (the re-review's probe): a row the statement adds on the previous figure's own local day
/// may be before or after that figure. The bank's figure agreeing with either expectation clears
/// the open check; otherwise a check is recorded with the row counted. Never superseded unjudged.
#[tokio::test]
async fn a_same_day_statement_row_still_gets_a_verdict() {
    // (closing, the check shown after)
    for (closing, shown) in [("14600.00", Some(-500_000)), ("19600.00", None), ("19800.00", None)] {
        let t = app_at(None, NOW).await;
        let s = person(&t).await;
        let p = seed(&t, &s).await;
        paste(&t, &s, &kotak_debit("100", "10:00", "ZEPTO", 430512349930, Some("19,800.00"))).await;
        assert_eq!(account(&summary(&t, &s).await, &format!("{p}kotak"))["bank_check"]["diff_paise"], -10_000);
        let csv = format!("{HEADER}10/12/26,UPI-SWIGGY-SWIGGY@YBL-YESB0000001-612345679931-X,10/12/26,200.00,,612345679931,{closing}\r\n");
        let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": format!("{p}kotak") })).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        assert!(r.json["balance_updated"].is_object(), "{}", r.text);
        let plan = summary(&t, &s).await;
        let check = &account(&plan, &format!("{p}kotak"))["bank_check"];
        assert_eq!(check["diff_paise"].as_i64(), shown, "closing {closing}: {check}");
        if shown.is_some() {
            assert_eq!(check["expected_paise"], 1_960_000, "the same-day row counted");
        }
    }
}

fn kotak_credit(rupees: &str, day: &str, from: &str, reference: u64) -> String {
    format!("Dear User, your A/c X2222-credited by Rs.{rupees} on {day} transfer from {from} Ref No {reference} -BANK")
}

#[tokio::test]
async fn cred_credit_text_is_a_transfer() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    seed(&t, &s).await;
    // The bill paid through CRED, then the money coming back: a pass-through.
    paste(&t, &s, &kotak_debit("6000", "09:30", "CRED CLUB", 430512340010, None)).await;
    let credit = paste(&t, &s, &kotak_credit("6000", "10Dec26", "ASHA RAO PAID VIA CRED", 430512340011)).await;
    assert_eq!(category_of(&t, &credit).await, "transfer");
    // One with no equal debit (someone paid through the CRED app) stays as it was filed.
    let lone = paste(&t, &s, &kotak_credit("2500", "10Dec26", "RAVI KUMAR PAID VIA CRED", 430512340012)).await;
    assert_eq!(category_of(&t, &lone).await, "income");
    // Its debit comes in later: then it is a pass-through too.
    paste(&t, &s, &kotak_debit("2500", "10:30", "CRED CLUB", 430512340013, None)).await;
    assert_eq!(category_of(&t, &lone).await, "transfer");
}

const HEADER: &str = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";

#[tokio::test]
async fn cred_credit_statement_row_is_a_transfer() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let csv = format!(
        "{HEADER}09/12/26,UPI-CRED CLUB-CRED.CLUB@AXISB-UTIB0000114-612345678920-PAYMENT,09/12/26,6000.00,,612345678920,14000.00\r\n\
         09/12/26,UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678921-PAID VIA CRED,09/12/26,,6000.00,612345678921,20000.00\r\n\
         09/12/26,UPI-RAVI KUMAR-98XXXXXX13@YESCRED-KKBK0001234-612345678922-PAID VIA CRED,09/12/26,,700.00,612345678922,20700.00\r\n"
    );
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": format!("{p}kotak") })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT amount_paise, category FROM transactions WHERE user_id = ? AND direction = 'credit' ORDER BY amount_paise").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows, [(70_000, "income".to_string()), (600_000, "transfer".to_string())]);
    // A later import re-checks the older rows' categories: the pass-through stays a transfer.
    let again = format!("{HEADER}10/12/26,UPI-ZEPTO-ZEPTO@YBL-YESB0000001-612345678923-X,10/12/26,100.00,,612345678923,20600.00\r\n");
    let r = post_as(&t, &s, "/api/ingest/statement", json!({ "csv": again, "account_id": format!("{p}kotak") })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let kept: String = sqlx::query_scalar("SELECT category FROM transactions WHERE user_id = ? AND amount_paise = 600000 AND direction = 'credit'").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!(kept, "transfer");
}

#[tokio::test]
async fn holder_name_payee_is_a_transfer() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO user_settings (user_id, holder_names) VALUES ('{u}', 'A KUMAR')").await;
    let mine = paste(&t, &s, &kotak_credit("700", "10Dec26", "A Kumar", 430512340020)).await;
    assert_eq!(category_of(&t, &mine).await, "transfer");
    let theirs = paste(&t, &s, &kotak_credit("800", "10Dec26", "B Sharma", 430512340021)).await;
    assert_eq!(category_of(&t, &theirs).await, "income");
}

/// The bank's text turning a card buy into an EMI (the old fixture).
const EMI_TEXT: &str = "Dear Customer, your request to convert Rs 32,999.00 spent at CROMA RETAIL on HDFC Bank Credit Card 7420 into EMI of Rs 5,775.00 for 6 months has been processed.";

#[tokio::test]
async fn emi_conversion_books_the_emi() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    exec(&t, &s, &p, "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits) VALUES ('{p}card', '{u}', 'Regalia', 'HDFC', 1, 2, '7420')").await;
    paste(&t, &s, "Spent Rs.32999.00 On HDFC Bank Card 7420 At CROMA RETAIL On 2026-12-09:20:30:00 Not You? Call 18002586161").await;
    let emis = || async {
        sqlx::query_as::<_, (String, String, i64, i64, i64, Option<String>, String)>(
            "SELECT card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at FROM card_emis",
        )
        .fetch_all(&t.db)
        .await
        .unwrap()
    };
    let r = paste(&t, &s, EMI_TEXT).await;
    assert_eq!(r["transaction"]["category"], "emi_purchase", "{r}");
    assert_eq!(emis().await, [(format!("{p}card"), "CROMA RETAIL".to_string(), 577_500, 3_299_900, 6, Some("2026-12".to_string()), "2026-12-10T05:30:00Z".to_string())]);
    paste(&t, &s, EMI_TEXT).await;
    assert_eq!(emis().await.len(), 1, "the same text again books nothing more");
    // Forwarded again next month: still the one EMI.
    let next_month = app_at(Some(t.db.clone()), datetime!(2027-01-05 05:30:00 UTC)).await;
    paste(&next_month, &s, EMI_TEXT).await;
    assert_eq!(emis().await.len(), 1, "a later forward books nothing more");
    // Another buy of the same price turned into a different EMI is its own.
    paste(&t, &s, &EMI_TEXT.replace("5,775.00 for 6 months", "2,999.00 for 12 months")).await;
    assert_eq!(emis().await.len(), 2, "two EMIs of the same principal never merge");
}

/// A multipart upload of `csv` with a column mapping to save.
async fn upload(t: &TestApp, s: &Session, csv: &str, account_id: &str, mapping: &Value) -> Res {
    let b = "XBOUNDARYX";
    let mut body = String::new();
    for (name, value) in [("account_id", account_id.to_string()), ("mapping", mapping.to_string()), ("save_profile", "true".into()), ("label", "Kotak".into())] {
        body.push_str(&format!("--{b}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"));
    }
    body.push_str(&format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"s.csv\"\r\nContent-Type: text/csv\r\n\r\n{csv}\r\n--{b}--\r\n"));
    let req = Request::post("/api/ingest/statement/upload")
        .header("fly-client-ip", "10.99.0.1")
        .header("authorization", s.bearer())
        .header("content-type", format!("multipart/form-data; boundary={b}"))
        .body(Body::from(body))
        .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let text = String::from_utf8_lossy(&to_bytes(res.into_body(), usize::MAX).await.unwrap()).into_owned();
    Res { status, headers, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
}

async fn layouts(t: &TestApp, s: &Session) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM statement_profiles WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap()
}

#[tokio::test]
async fn a_failed_statement_import_saves_no_layout() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let csv = "When,What,Out,In\r\n09/12/26,UPI-RAVI KUMAR,250.00,\r\n";
    let mapping = json!({ "header_row": 0, "date": 0, "narration": 1, "debit": 2, "credit": 3, "sign": { "kind": "separate_columns" } });
    // Into an account that is not theirs: the import fails, and so does the layout with it.
    let r = upload(&t, &s, csv, "someone-elses", &mapping).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text);
    assert_eq!(layouts(&t, &s).await, 0);
    // The columns read no row: refused, nothing kept.
    let wrong = json!({ "header_row": 0, "date": 1, "narration": 0, "debit": 2, "credit": 3, "sign": { "kind": "separate_columns" } });
    let r = upload(&t, &s, csv, &format!("{p}kotak"), &wrong).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
    assert_eq!(layouts(&t, &s).await, 0);
    // The layout fails to save: the import goes with it (R19), so nothing is half done.
    t.exec("CREATE TRIGGER no_layouts BEFORE INSERT ON statement_profiles BEGIN SELECT RAISE(ABORT, 'refused'); END").await;
    let r = upload(&t, &s, csv, &format!("{p}kotak"), &mapping).await;
    assert!(r.status.is_server_error(), "{} {}", r.status, r.text);
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_one(&t.db).await.unwrap();
    assert_eq!((rows, layouts(&t, &s).await), (0, 0), "no rows without their layout");
    t.exec("DROP TRIGGER no_layouts").await;
    // A good one keeps it, in the same go.
    let r = upload(&t, &s, csv, &format!("{p}kotak"), &mapping).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(layouts(&t, &s).await, 1);
}

/// Item 9 (production, 13 Dec): ₹10,000 left HDFC by text and reached Kotak, but joy only learnt of
/// the Kotak credit from a statement pasted after a typed Kotak figure. The typed figure was checked
/// against what joy knew then (₹20,000 against ₹30,000), and the statement, older than that figure,
/// never revisited the check, so "joy expected ₹20,000" stayed. The statement's own closing figure
/// explains it: the check is judged again from it. The balance moves once (the typed figure has the
/// money), and a tap for the same money later moves nothing more.
#[tokio::test]
async fn a_statement_older_than_a_typed_figure_explains_its_check() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    let day11 = app_at(Some(t.db.clone()), datetime!(2026-12-11 10:00:00 UTC)).await;
    paste(&day11, &s, "Rs.10000 debited from A/c X1111 on 11Dec26 trf to SELF Refno 430512340911.").await;
    let hdfc_after = balance(&t, &format!("{p}hdfc")).await;
    // 13 Dec: Kotak typed at ₹30,000; joy knew of nothing in, so it expected ₹20,000.
    let day13 = app_at(Some(t.db.clone()), datetime!(2026-12-13 05:30:00 UTC)).await;
    let r = post_as(&day13, &s, "/api/account/update_balance", json!({"account_id": kotak, "balance": "30000"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(account(&summary(&day13, &s).await, &kotak)["bank_check"]["diff_paise"], 1_000_000);
    // Then Kotak's statement: the ₹10,000 credit on 11 Dec, closing ₹30,000.
    let csv = format!("{HEADER}11/12/26,UPI-SELF-HDFC-612345670911-ADJUST,11/12/26,,10000.00,612345670911,30000.00\r\n");
    let r = post_as(&day13, &s, "/api/ingest/statement", json!({ "csv": csv, "account_id": kotak })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.json["balance_updated"].is_null(), "the typed figure is newer: {}", r.text);
    let plan = summary(&day13, &s).await;
    assert!(account(&plan, &kotak)["bank_check"].is_null(), "the statement explains the difference: {}", account(&plan, &kotak));
    assert_eq!(checks(&t, &kotak).await.last().copied(), Some((3_000_000, 3_000_000)));
    assert_eq!((balance(&t, &kotak).await, balance(&t, &format!("{p}hdfc")).await), (3_000_000, hdfc_after), "moved once, by the typed figure");
    // A tap for the same money afterwards is the bank's rows' already: nothing moves again.
    let r = post_as(&day13, &s, "/api/moves/record", json!({"kind": "allocation", "key": "2026-12-01", "amount_paise": 1_000_000, "mode": "moved",
        "from_account_id": format!("{p}hdfc"), "to_account_id": kotak})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((balance(&t, &kotak).await, balance(&t, &format!("{p}hdfc")).await), (3_000_000, hdfc_after), "the tap moved nothing twice");
}

/// Re-review n2: an older statement re-judges a check only when its balances chain, and never
/// undoes a re-judgement made from a newer statement figure.
#[tokio::test]
async fn an_older_statement_never_undoes_a_newer_rejudgement() {
    let t = app_at(None, NOW).await;
    let s = person(&t).await;
    let p = seed(&t, &s).await;
    let kotak = format!("{p}kotak");
    let day15 = app_at(Some(t.db.clone()), datetime!(2026-12-15 05:30:00 UTC)).await;
    let r = post_as(&day15, &s, "/api/account/update_balance", json!({"account_id": kotak, "balance": "30000"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(shown_check(&day15, &s, &kotak).await, Some(1_000_000));
    // Balances that do not chain (₹20,000 + ₹5,000 is not ₹99,999): not exact, so not used.
    let broken = format!("{HEADER}11/12/26,UPI-A-612345670001-X,11/12/26,,5000.00,612345670001,25000.00\r\n12/12/26,UPI-B-612345670002-X,12/12/26,,5000.00,612345670002,99999.00\r\n");
    let r = post_as(&day15, &s, "/api/ingest/statement", json!({ "csv": broken, "account_id": kotak })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(shown_check(&day15, &s, &kotak).await, Some(1_000_000), "a broken chain judges nothing");
    // Statement A, to the 13th: it explains the difference.
    let a = format!("{HEADER}13/12/26,UPI-SELF-HDFC-612345670913-ADJUST,13/12/26,,10000.00,612345670913,30000.00\r\n");
    post_as(&day15, &s, "/api/ingest/statement", json!({ "csv": a, "account_id": kotak })).await;
    assert_eq!(shown_check(&day15, &s, &kotak).await, None);
    // Statement B, to the 11th only (older than A's figure): A's verdict stands.
    let b = format!("{HEADER}11/12/26,UPI-ZEPTO-612345670911-X,11/12/26,100.00,,612345670911,19900.00\r\n");
    let r = post_as(&day15, &s, "/api/ingest/statement", json!({ "csv": b, "account_id": kotak })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(shown_check(&day15, &s, &kotak).await, None, "an older statement does not undo a newer one's verdict");
}

async fn shown_check(t: &TestApp, s: &Session, account_id: &str) -> Option<i64> {
    account(&summary(t, s).await, account_id)["bank_check"]["diff_paise"].as_i64()
}

//! A statement fills each row's UPI note, and a note that starts with "DATE" files a payment as
//! Dates spending (money-first cutover, Task 2; preflight F-C3, ruling M-T1a). The note rule runs
//! after the statement's own structure and never re-files a row that is hand-locked, paid a fixed
//! payment, went into a Dates RD, is linked to a date, or is an emergency health bill.

use serde_json::{Value, json};
use time::{Date, Duration};

use super::{account, amount_only_text, balance, person, post_as, today};
use crate::common::{COUNTER, TestApp};

/// The day every row here is on: a few days back, so a statement of it is complete.
fn day() -> Date {
    today() - Duration::days(3)
}

/// `DD/MM/YY`, as the statement prints it.
fn slash(d: Date) -> String {
    format!("{:02}/{:02}/{:02}", d.day(), d.month() as u8, d.year() % 100)
}

const HEADER: &str = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";
const REF: &str = "612345678901";

/// One HDFC UPI line: a debit (or credit) of `rupees` to `payee` with the person's `remark`.
fn line(payee: &str, vpa: &str, reference: &str, remark: &str, rupees: &str, credit: bool, closing: &str) -> String {
    let d = slash(day());
    let (dr, cr) = if credit { ("", rupees) } else { (rupees, "") };
    format!("{d},UPI-{payee}-{vpa}-EXMP0000001-{reference}-{remark},{d},{dr},{cr},0000{reference},{closing}")
}

fn cafe(remark: &str) -> String {
    line("CAFE EXAMPLE", "cafe.example@okbank", REF, remark, "450.00", false, "5000.00")
}

/// The same payment to a payee no keyword or rule files (`uncategorized`, which can pay a bill).
fn plain(remark: &str) -> String {
    line("ZQX EXAMPLE", "zqx.example@okbank", REF, remark, "450.00", false, "5000.00")
}

fn csv(lines: &[String]) -> String {
    format!("{HEADER}{}", lines.join("\r\n"))
}

/// An account with a balance typed ten days ago, so the statement's closing balance applies.
async fn fresh_account(t: &TestApp, s: &crate::common::Session) -> String {
    let typed = joy_next::time::to_rfc3339(super::pinned() - Duration::days(10));
    account(t, s, 1_000_000, Some((&typed, "typed"))).await
}

async fn import(t: &TestApp, s: &crate::common::Session, id: &str, lines: &[String]) -> Value {
    let r = post_as(t, s, "/api/ingest/statement", json!({ "csv": csv(lines), "account_id": id })).await;
    assert_eq!(r.status, axum::http::StatusCode::OK, "{}", r.text);
    r.json
}

/// A bank-text row waiting for the statement: `amount` paise on [`day`], filed `category`.
async fn twin(t: &TestApp, s: &crate::common::Session, acct: &str, amount: i64, category: &str, rrn: Option<&str>) -> String {
    let id = format!("twin{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, raw_text, dedupe_key, rrn)
         VALUES (?, ?, ?, 'debit', ?, 'CAFE EXAMPLE', ?, ?, 'sms', 'alert text', ?, ?)",
    )
    .bind(&id)
    .bind(&s.user_id)
    .bind(day().to_string())
    .bind(amount)
    .bind(category)
    .bind(acct)
    .bind(format!("alert:{id}"))
    .bind(rrn)
    .execute(&t.db)
    .await
    .unwrap();
    id
}

async fn row(t: &TestApp, txn: &str) -> (String, Option<String>, bool) {
    sqlx::query_as("SELECT category, note, category_locked FROM transactions WHERE txn_id = ?").bind(txn).fetch_one(&t.db).await.unwrap()
}

async fn only_row(t: &TestApp, s: &crate::common::Session) -> (String, String, Option<String>, bool) {
    let rows: Vec<(String, String, Option<String>, bool)> =
        sqlx::query_as("SELECT txn_id, category, note, category_locked FROM transactions WHERE user_id = ?").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    rows.into_iter().next().unwrap()
}

fn counts(r: &Value) -> (i64, i64, i64, i64) {
    (r["added"].as_i64().unwrap(), r["upgraded"].as_i64().unwrap(), r["notes_added"].as_i64().unwrap(), r["filed_by_note"].as_i64().unwrap())
}

// ---------- the brief's tests ----------

#[tokio::test]
async fn statement_fills_the_note_on_the_sms_row() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let r = post_as(&t, &s, "/api/ingest/parse", json!({ "text": amount_only_text(day(), "450.00", "CAFE EXAMPLE", REF) })).await;
    assert_eq!(r.json["status"], "created", "{}", r.text);
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(counts(&res), (0, 1, 1, 1), "{res}");
    let (_, category, note, locked) = only_row(&t, &s).await;
    assert_eq!((category.as_str(), note.as_deref(), locked), ("dates", Some("DATE FOOD"), false));
    assert_eq!(balance(&t, &id).await.0, 500_000, "the statement's closing balance");
}

#[tokio::test]
async fn a_locked_category_keeps_its_category_but_gets_the_note() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "uncategorized", Some(REF)).await;
    let r = post_as(&t, &s, "/api/ingest/transactions/update", json!({ "txn_id": txn, "category": "food" })).await;
    assert_eq!(r.status, axum::http::StatusCode::OK, "{}", r.text);
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(counts(&res), (0, 1, 1, 0), "{res}");
    assert_eq!(row(&t, &txn).await, ("food".into(), Some("DATE FOOD".into()), true));
}

#[tokio::test]
async fn reimport_fills_a_note_the_old_app_dropped() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    let (txn, ..) = only_row(&t, &s).await;
    // What the old app left: confirmed, its text purged, no note, filed by its payee.
    sqlx::query("UPDATE transactions SET on_statement = 1, raw_text = NULL, note = NULL, category = 'food' WHERE txn_id = ?").bind(&txn).execute(&t.db).await.unwrap();
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(res["duplicates"], 1, "{res}");
    assert_eq!((res["notes_added"].as_i64(), res["filed_by_note"].as_i64()), (Some(1), Some(1)), "{res}");
    assert_eq!(row(&t, &txn).await, ("dates".into(), Some("DATE FOOD".into()), false));
}

#[tokio::test]
async fn a_note_never_replaces_a_note() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "food", Some(REF)).await;
    sqlx::query("UPDATE transactions SET note = 'EARLIER' WHERE txn_id = ?").bind(&txn).execute(&t.db).await.unwrap();
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(res["notes_added"], 0, "{res}");
    assert_eq!(row(&t, &txn).await, ("food".into(), Some("EARLIER".into()), false), "the row's own note decides, and it is no DATE note");
}

#[tokio::test]
async fn a_credit_with_a_date_note_is_not_filed() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let res = import(&t, &s, &id, &[line("CAFE EXAMPLE", "cafe.example@okbank", REF, "DATE FOOD", "450.00", true, "5000.00")]).await;
    assert_eq!(counts(&res), (1, 0, 1, 0), "{res}");
    let (_, category, note, _) = only_row(&t, &s).await;
    assert_eq!(note.as_deref(), Some("DATE FOOD"));
    assert_ne!(category, "dates");
}

#[tokio::test]
async fn a_new_statement_row_with_a_date_note_is_dates() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let res = import(&t, &s, &id, &[cafe("DATE TRAVEL")]).await;
    assert_eq!(counts(&res), (1, 0, 1, 1), "{res}");
    let (_, category, note, locked) = only_row(&t, &s).await;
    assert_eq!((category.as_str(), note.as_deref(), locked), ("dates", Some("DATE TRAVEL"), false));
}

/// The statement's structure is read first (F-C3): money to your own name stays a transfer, whether
/// the row is new or confirms a bank text filed by its payee.
#[tokio::test]
async fn own_transfer_with_a_date_note_stays_a_transfer() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    t.exec(&format!("INSERT INTO user_settings (user_id, holder_names) VALUES ('{}', 'A KUMAR')", s.user_id)).await;
    let other = "612345678909";
    let txn = twin(&t, &s, &id, 45_000, "people", Some(other)).await;
    let res = import(
        &t,
        &s,
        &id,
        &[
            line("A KUMAR", "akumar.example@okbank", REF, "DATE", "200.00", false, "5250.00"),
            line("A KUMAR", "akumar.example@okbank", other, "DATE", "450.00", false, "4800.00"),
        ],
    )
    .await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    let new: String = sqlx::query_scalar("SELECT category FROM transactions WHERE user_id = ? AND txn_id <> ?").bind(&s.user_id).bind(&txn).fetch_one(&t.db).await.unwrap();
    assert_eq!(new, "transfer");
    assert_eq!(row(&t, &txn).await.0, "transfer", "the statement's structure wins over the payee, and the note never moves it");
}

/// Review Focus 2: a bank text with no reference is matched on amount and day, confirmed (not
/// doubled) and takes the note.
#[tokio::test]
async fn an_alert_without_a_reference_is_confirmed_and_takes_the_note() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "uncategorized", None).await;
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(counts(&res), (0, 1, 1, 1), "{res}");
    assert_eq!(only_row(&t, &s).await.0, txn);
    assert_eq!(row(&t, &txn).await, ("dates".into(), Some("DATE FOOD".into()), false));
}

/// Review Focus 1: the second import adds nothing, fills nothing and moves no balance.
#[tokio::test]
async fn importing_twice_changes_nothing_the_second_time() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    twin(&t, &s, &id, 45_000, "uncategorized", Some(REF)).await;
    let lines = [cafe("DATE FOOD"), line("SHOP EXAMPLE", "shop.example@okbank", "612345678902", "DATES", "100.00", false, "4900.00")];
    let first = import(&t, &s, &id, &lines).await;
    assert_eq!(counts(&first), (1, 1, 2, 2), "{first}");
    let state = || async {
        let rows: Vec<(String, String, Option<String>)> =
            sqlx::query_as("SELECT txn_id, category, note FROM transactions WHERE user_id = ? ORDER BY txn_id").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
        (rows, balance(&t, &id).await)
    };
    let before = state().await;
    let second = import(&t, &s, &id, &lines).await;
    assert_eq!(counts(&second), (0, 0, 0, 0), "{second}");
    assert_eq!(state().await, before);
}

// ---------- what a note never re-files (F-C3, M-T1a) ----------

/// A row already in Dates is left alone: no write, not counted.
#[tokio::test]
async fn a_row_already_in_dates_is_not_filed_again() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "dates", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!((res["notes_added"].as_i64(), res["filed_by_note"].as_i64()), (Some(1), Some(0)), "{res}");
    assert_eq!(row(&t, &txn).await.0, "dates");
}

/// Savings stay savings: a SIP the bank text filed `investments` is never Dates spending.
#[tokio::test]
async fn a_sip_debit_noted_dates_stays_investments() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "investments", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATES")]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_eq!(row(&t, &txn).await, ("investments".into(), Some("DATES".into()), false));
}

/// A bill the plan holds on its own line keeps its category.
#[tokio::test]
async fn a_bills_twin_keeps_bills() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "bills", Some(REF)).await;
    import(&t, &s, &id, &[cafe("DATE")]).await;
    assert_eq!(row(&t, &txn).await.0, "bills");
}

/// A fixed payment from `acct`: (amount, day of the month, category, paid in bits, into account).
type Fixed<'a> = (i64, u8, &'a str, bool, Option<&'a str>);

async fn commitment(t: &TestApp, s: &crate::common::Session, acct: &str, (amount, day_of_month, category, spread, to): Fixed<'_>) {
    let id = format!("c{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, created_at, spread, to_account_id)
         VALUES (?, ?, 'Example', ?, ?, ?, ?, '2026-01-01T00:00:00Z', ?, ?)",
    )
    .bind(id)
    .bind(&s.user_id)
    .bind(amount)
    .bind(day_of_month as i64)
    .bind(acct)
    .bind(category)
    .bind(spread)
    .bind(to)
    .execute(&t.db)
    .await
    .unwrap();
}

/// A debit of exactly a fixed payment's amount near its day pays it: a note must not make it
/// spending, or the bill reads unpaid and is counted twice.
#[tokio::test]
async fn a_row_that_paid_a_fixed_payment_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    commitment(&t, &s, &id, (45_000, day().day(), "other", false, None)).await;
    let txn = twin(&t, &s, &id, 45_000, "uncategorized", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATES")]).await;
    assert_eq!((res["notes_added"].as_i64(), res["filed_by_note"].as_i64()), (Some(1), Some(0)), "{res}");
    assert_ne!(row(&t, &txn).await.0, "dates");
    // A new statement row that pays it is not Dates either (a payee no keyword files).
    let s2 = person(&t).await;
    let id2 = fresh_account(&t, &s2).await;
    commitment(&t, &s2, &id2, (45_000, day().day(), "other", false, None)).await;
    let res = import(&t, &s2, &id2, &[plain("DATES")]).await;
    assert_eq!(counts(&res), (1, 0, 1, 0), "{res}");
    assert_ne!(only_row(&t, &s2).await.1, "dates");
}

/// A fixed payment paid in bits (office travel fares) is paid down by debits of its category.
#[tokio::test]
async fn a_row_that_paid_a_spread_payment_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    commitment(&t, &s, &id, (300_000, 1, "transport", true, None)).await;
    let txn = twin(&t, &s, &id, 45_000, "transport", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATE CAB")]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_eq!(row(&t, &txn).await.0, "transport");
}

/// A payment into the trips RD (`purpose = 'dates'`) is Dates saving, never Dates spending, even
/// on a day that is not its due day.
#[tokio::test]
async fn a_payment_into_a_dates_rd_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let rd = format!("rd{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, purpose) VALUES (?, ?, 'Trips RD', 'rd', 'dates')").bind(&rd).bind(&s.user_id).execute(&t.db).await.unwrap();
    // Two weeks from the row's day, so only the RD (not the due-day match) can refuse it.
    let due = (day().day() + 13) % 28 + 1;
    commitment(&t, &s, &id, (45_000, due, "investments", false, Some(&rd))).await;
    let txn = twin(&t, &s, &id, 45_000, "uncategorized", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATES RD")]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_ne!(row(&t, &txn).await.0, "dates");
}

/// A payment already linked to a date belongs to that date.
#[tokio::test]
async fn a_row_linked_to_a_date_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "food", Some(REF)).await;
    let couple = format!("cp{}", COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    t.exec(&format!("INSERT INTO couples (couple_id) VALUES ('{couple}')")).await;
    let activity: i64 = sqlx::query_scalar("INSERT INTO joy_activities (couple_id, title, setting, duration) VALUES (?, 'Sunset walk', 'outdoor', 'short') RETURNING id")
        .bind(&couple)
        .fetch_one(&t.db)
        .await
        .unwrap();
    let history: i64 =
        sqlx::query_scalar("INSERT INTO joy_history (couple_id, activity_id, outcome) VALUES (?, ?, 'did_it') RETURNING id").bind(&couple).bind(activity).fetch_one(&t.db).await.unwrap();
    sqlx::query("INSERT INTO joy_history_txns (history_id, txn_id) VALUES (?, ?)").bind(history).bind(&txn).execute(&t.db).await.unwrap();
    let res = import(&t, &s, &id, &[cafe("DATE FOOD")]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_eq!(row(&t, &txn).await, ("food".into(), Some("DATE FOOD".into()), false));
}

/// A medical bill this big is an emergency, met from the emergency fund: never Dates spending.
#[tokio::test]
async fn an_emergency_health_debit_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 1_200_000, "health", Some(REF)).await;
    let big = line("CAFE EXAMPLE", "cafe.example@okbank", REF, "DATE", "12000.00", false, "5000.00");
    let res = import(&t, &s, &id, &[big]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_eq!(row(&t, &txn).await.0, "health");
}

/// A category joy does not know (odd imported data) is never moved.
#[tokio::test]
async fn an_unknown_category_is_not_refiled() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    let txn = twin(&t, &s, &id, 45_000, "mystery", Some(REF)).await;
    let res = import(&t, &s, &id, &[cafe("DATE")]).await;
    assert_eq!(res["filed_by_note"], 0, "{res}");
    assert_eq!(row(&t, &txn).await.0, "mystery");
}

/// The re-check of older statement rows (after an import, or a new payee rule) follows the same
/// refusals: a linked or fixed-payment row keeps its category, an everyday one moves to Dates.
#[tokio::test]
async fn the_recheck_of_older_rows_follows_the_same_refusals() {
    let t = super::app().await;
    let s = person(&t).await;
    let id = fresh_account(&t, &s).await;
    commitment(&t, &s, &id, (45_000, day().day(), "other", false, None)).await;
    import(&t, &s, &id, &[plain("DATES"), line("SHOP EXAMPLE", "shop.example@okbank", "612345678902", "DATE", "100.00", false, "4900.00")]).await;
    let rows: Vec<(String, i64, String)> =
        sqlx::query_as("SELECT txn_id, amount_paise, category FROM transactions WHERE user_id = ? ORDER BY amount_paise").bind(&s.user_id).fetch_all(&t.db).await.unwrap();
    let (shop, fixed) = (&rows[0], &rows[1]);
    assert_eq!((shop.2.as_str(), fixed.1), ("dates", 45_000));
    assert_ne!(fixed.2, "dates");
    // Someone files the everyday one by hand-free SQL as food; the next import's re-check moves it
    // back by its note, and leaves the fixed payment where it is.
    sqlx::query("UPDATE transactions SET category = 'food' WHERE txn_id = ?").bind(&shop.0).execute(&t.db).await.unwrap();
    let other = line("OTHER EXAMPLE", "other.example@okbank", "612345678903", "LUNCH", "10.00", false, "4890.00");
    let res = import(&t, &s, &id, &[other]).await;
    assert_eq!(res["older_recategorized"], 1, "{res}");
    assert_eq!(row(&t, &shop.0).await.0, "dates");
    assert_ne!(row(&t, &fixed.0).await.0, "dates");
}

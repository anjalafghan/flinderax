//! Tests for `db::money::transfers`: an untapped transfer's split, with what is open given.

use super::*;
use time::macros::{date, datetime};

async fn db() -> sqlx::SqlitePool {
    let db = crate::test_support::db().await;
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, role, balance_paise, base_paise) VALUES
            ('hdfc', 'u', 'HDFC', 'bank', 'spending', 10000000, 10000000), ('kotak', 'u', 'Kotak', 'bank', 'reserve', 0, 0)",
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key, created_at) VALUES
            ('d', 'u', '2026-12-10', 'debit', 2000000, 'uncategorized', 'hdfc', 'sms', 'k1', '2026-12-10T04:50:00Z'),
            ('c', 'u', '2026-12-10', 'credit', 2000000, 'income', 'kotak', 'sms', 'k2', '2026-12-10T05:00:00Z')",
        // The card the bills given below are read from: ₹4,000 billed (due 14 Dec), ₹3,000 unbilled
        // (due 14 Jan). A pair is split as of when it came in, against what the card owed then.
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
            VALUES ('visa', 'u', 'Visa', 'HDFC', 0, 0, 20, 14, 'kotak')",
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
            VALUES ('snap', 'visa', 400000, 700000, 300000, 0, '2026-12-09T06:00:00Z')",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn untapped_credit_is_card_then_savings() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    let open = Open {
        alloc_key: "2026-12-01".into(),
        alloc_left: 1_500_000,
        bills: vec![OpenBill { key: "visa:2026-12-14".into(), open: 400_000 }, OpenBill { key: "visa:2027-01-14".into(), open: 300_000 }],
    };
    let mut ctx = Ctx::given(open, date!(2026 - 12 - 01), Some("hdfc"), 330);
    assert!(!observe(&mut c, &mut ctx, "u", "c", datetime!(2026-12-10 05:00:00 UTC)).await.unwrap_or_else(|e| panic!("{}", e.1)), "no tap: the bank rows move the balances");
    type MoveOut = (String, String, i64, String, Option<String>, Option<String>);
    let rows: Vec<MoveOut> =
        sqlx::query_as("SELECT kind, move_key, amount_paise, source, to_txn_id, from_txn_id FROM moves ORDER BY rowid").fetch_all(&mut *c).await.unwrap();
    let bank = |kind: &str, key: &str, amount: i64| (kind.to_string(), key.to_string(), amount, "bank".to_string(), Some("c".to_string()), Some("d".to_string()));
    assert_eq!(rows, [bank("card_bill", "visa:2026-12-14", 400_000), bank("card_bill", "visa:2027-01-14", 300_000), bank("allocation", "2026-12-01", 1_300_000)]);
    let cats: Vec<String> = sqlx::query_scalar("SELECT category FROM transactions ORDER BY rowid").fetch_all(&mut *c).await.unwrap();
    assert_eq!(cats, ["transfer", "transfer"]);
    // Seen again (a statement), it is already accounted for.
    assert!(!observe(&mut c, &mut ctx, "u", "c", datetime!(2026-12-10 06:00:00 UTC)).await.unwrap_or_else(|e| panic!("{}", e.1)));
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves").fetch_one(&mut *c).await.unwrap();
    assert_eq!(n, 3);
}

#[tokio::test]
async fn a_credit_from_before_the_period_is_that_periods_savings() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    sqlx::query("UPDATE transactions SET occurred_on = '2026-11-28'").execute(&mut *c).await.unwrap();
    let open = Open { alloc_key: "2026-12-01".into(), alloc_left: 1_500_000, bills: vec![OpenBill { key: "visa:2026-12-14".into(), open: 400_000 }] };
    let mut ctx = Ctx::given(open, date!(2026 - 12 - 01), Some("hdfc"), 330);
    observe(&mut c, &mut ctx, "u", "c", datetime!(2026-12-10 05:00:00 UTC)).await.unwrap_or_else(|e| panic!("{}", e.1));
    let rows: Vec<(String, i64)> = sqlx::query_as("SELECT kind, amount_paise FROM moves").fetch_all(&mut *c).await.unwrap();
    assert_eq!(rows, [("allocation".to_string(), 2_000_000)]);
}

#[test]
fn the_local_day_modifier_is_signed() {
    assert_eq!(local_modifier(330), "+330 minutes");
    assert_eq!(local_modifier(-300), "-300 minutes");
    assert_eq!(local_modifier(0), "+0 minutes");
}

/// S3-R12 M1: only a cover row that is a move shows its tap. A stale `already_covered` row with a
/// `tap_id` (never written by this app, but not refused by the schema) shows nothing of it.
#[tokio::test]
async fn a_stale_already_covered_row_is_not_seen() {
    let db = db().await;
    let mut c = db.acquire().await.unwrap();
    for q in [
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source) VALUES
            ('tap', 'u', 'allocation', '2026-12-01', 2000000, 'moved', 'hdfc', 'kotak', '2026-12-10T05:00:00Z', 'tap')",
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source, to_txn_id, from_txn_id, tap_id, covered_paise) VALUES
            ('stale', 'u', 'allocation', '2026-12-01', 0, 'already_covered', '2026-12-10T06:00:00Z', 'bank', 'c', 'd', 'tap', 2000000)",
    ] {
        sqlx::query(q).execute(&mut *c).await.unwrap();
    }
    assert_eq!(seen_of(&mut c, "tap").await.unwrap_or_else(|e| panic!("{}", e.1)), (0, 0));
    // The same row as a real cover row shows it in full.
    sqlx::query("UPDATE moves SET mode = 'moved' WHERE move_id = 'stale'").execute(&mut *c).await.unwrap();
    assert_eq!(seen_of(&mut c, "tap").await.unwrap_or_else(|e| panic!("{}", e.1)), (2_000_000, 2_000_000));
}

// ---------- taps the other way (reserve → spending), not a take back's ----------
//
// Characterisation tests (simplify 1.3): what `observe` does today with a tap from the reserve to the
// spending account that is not a take back's (one only an import can bring: the route refuses
// them, S2-R19). A take back's tap is worked by `tap_links::relink` (tests/api/money/take_backs.rs).

/// The ledger with no bank rows: HDFC spending, Kotak reserve, nothing open.
async fn reverse_db() -> sqlx::SqlitePool {
    let db = db().await;
    sqlx::query("DELETE FROM transactions").execute(&db).await.unwrap();
    db
}

/// A Kotak → HDFC tap `id` of `amount` made at `at`, with its two balance moves.
async fn reverse_tap(c: &mut SqliteConnection, id: &str, amount: i64, at: &str) {
    sqlx::query(
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
         VALUES (?, 'u', 'allocation', '2026-12-01', ?, 'moved', 'kotak', 'hdfc', ?, 'tap')",
    )
    .bind(id)
    .bind(amount)
    .bind(at)
    .execute(&mut *c)
    .await
    .unwrap();
    let now = OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339).unwrap();
    crate::db::ledger::add_move_as(c, &format!("{id}:from"), "kotak", -amount, at, None, now).await.unwrap();
    crate::db::ledger::add_move_as(c, &format!("{id}:to"), "hdfc", amount, at, None, now).await.unwrap();
}

/// A bank text row `id` on `account` (`direction`, `amount`, `day`), stored at noon that day.
async fn bank_row(c: &mut SqliteConnection, id: &str, account: &str, direction: &str, amount: i64, day: &str, text: &str) {
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key, created_at, raw_text)
         VALUES (?, 'u', ?, ?, ?, 'uncategorized', ?, 'sms', ?, ?, ?)",
    )
    .bind(id)
    .bind(day)
    .bind(direction)
    .bind(amount)
    .bind(account)
    .bind(id)
    .bind(format!("{day}T06:30:00Z"))
    .bind(text)
    .execute(&mut *c)
    .await
    .unwrap();
}

async fn see(c: &mut SqliteConnection, txn: &str) -> bool {
    let mut ctx = Ctx::given(Open { alloc_key: "2026-12-01".into(), alloc_left: 0, bills: Vec::new() }, date!(2026 - 12 - 01), Some("hdfc"), 330);
    observe(c, &mut ctx, "u", txn, datetime!(2026-12-14 06:30:00 UTC)).await.unwrap_or_else(|e| panic!("{}", e.1))
}

/// Each tap's links: (move id, from_txn_id, to_txn_id), by id.
async fn reverse_links(c: &mut SqliteConnection) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as("SELECT move_id, from_txn_id, to_txn_id FROM moves WHERE source = 'tap' ORDER BY move_id").fetch_all(&mut *c).await.unwrap()
}

/// A tap's two balance moves: (from, to).
async fn tap_moves(c: &mut SqliteConnection, id: &str) -> (i64, i64) {
    let get = async |c: &mut SqliteConnection, name: String| -> i64 {
        sqlx::query_scalar("SELECT amount_paise FROM balance_moves WHERE move_id = ?").bind(name).fetch_one(&mut *c).await.unwrap()
    };
    (get(c, format!("{id}:from")).await, get(c, format!("{id}:to")).await)
}

fn link(id: &str, from: Option<&str>, to: Option<&str>) -> (String, Option<String>, Option<String>) {
    (id.to_string(), from.map(str::to_string), to.map(str::to_string))
}

/// One tap of the amount: the Kotak debit and the HDFC credit each show it (any text: no SELF
/// needed), are transfers, and the tap's own moves give way to them.
#[tokio::test]
async fn a_reverse_tap_of_the_amount_is_shown_by_both_rows() {
    let db = reverse_db().await;
    let mut c = db.acquire().await.unwrap();
    reverse_tap(&mut c, "r1", 500_000, "2026-12-10T05:00:00Z").await;
    bank_row(&mut c, "kd", "kotak", "debit", 500_000, "2026-12-11", "Rs 5000 debited from Kotak a/c by NEFT").await;
    assert!(see(&mut c, "kd").await, "the debit shows the tap");
    assert_eq!(reverse_links(&mut c).await, [link("r1", Some("kd"), None)]);
    assert_eq!(tap_moves(&mut c, "r1").await, (0, 500_000), "the reserve side is the bank's now; HDFC still waits");
    bank_row(&mut c, "hc", "hdfc", "credit", 500_000, "2026-12-11", "Rs 5000 credited to HDFC a/c by NEFT").await;
    assert!(see(&mut c, "hc").await, "the credit shows it too");
    assert_eq!(reverse_links(&mut c).await, [link("r1", Some("kd"), Some("hc"))]);
    assert_eq!(tap_moves(&mut c, "r1").await, (0, 0));
    let cats: Vec<String> = sqlx::query_scalar("SELECT category FROM transactions ORDER BY rowid").fetch_all(&mut *c).await.unwrap();
    assert_eq!(cats, ["transfer", "transfer"]);
    // Seen again, it is already linked.
    assert!(!see(&mut c, "kd").await);
}

/// Several taps of one day adding up to the row are all shown by it; one tap of the amount comes
/// first, even from a farther day.
#[tokio::test]
async fn a_days_reverse_taps_adding_up_are_shown_by_one_row() {
    let db = reverse_db().await;
    let mut c = db.acquire().await.unwrap();
    reverse_tap(&mut c, "r1", 300_000, "2026-12-10T05:00:00Z").await;
    reverse_tap(&mut c, "r2", 200_000, "2026-12-10T07:00:00Z").await;
    bank_row(&mut c, "kd", "kotak", "debit", 500_000, "2026-12-10", "Rs 5000 debited").await;
    assert!(see(&mut c, "kd").await);
    assert_eq!(reverse_links(&mut c).await, [link("r1", Some("kd"), None), link("r2", Some("kd"), None)]);
    assert_eq!((tap_moves(&mut c, "r1").await, tap_moves(&mut c, "r2").await), ((0, 300_000), (0, 200_000)));

    reverse_tap(&mut c, "r3", 300_000, "2026-12-11T05:00:00Z").await;
    reverse_tap(&mut c, "r4", 200_000, "2026-12-11T06:00:00Z").await;
    reverse_tap(&mut c, "r5", 500_000, "2026-12-13T05:00:00Z").await;
    bank_row(&mut c, "hc", "hdfc", "credit", 500_000, "2026-12-11", "Rs 5000 credited").await;
    assert!(see(&mut c, "hc").await);
    let links = reverse_links(&mut c).await;
    assert_eq!(links[2..], [link("r3", None, None), link("r4", None, None), link("r5", None, Some("hc"))], "one tap of the amount first");
}

/// A tap paid as several credits: only a whole match links, so no part of it is shown and the tap
/// stands in full (the old finder's rule).
#[tokio::test]
async fn a_reverse_tap_paid_as_several_credits_is_not_shown() {
    let db = reverse_db().await;
    let mut c = db.acquire().await.unwrap();
    reverse_tap(&mut c, "r1", 100_000, "2026-12-10T05:00:00Z").await;
    bank_row(&mut c, "h1", "hdfc", "credit", 60_000, "2026-12-11", "Rs 600 credited").await;
    bank_row(&mut c, "h2", "hdfc", "credit", 40_000, "2026-12-11", "Rs 400 credited").await;
    assert!(!see(&mut c, "h1").await);
    assert!(!see(&mut c, "h2").await);
    assert_eq!(reverse_links(&mut c).await, [link("r1", None, None)]);
    assert_eq!(tap_moves(&mut c, "r1").await, (-100_000, 100_000));
}

/// Of two taps of the amount, the one tapped closest to the row's day is the one it shows.
#[tokio::test]
async fn the_closest_reverse_tap_is_shown() {
    let db = reverse_db().await;
    let mut c = db.acquire().await.unwrap();
    reverse_tap(&mut c, "r1", 500_000, "2026-12-10T05:00:00Z").await;
    reverse_tap(&mut c, "r2", 500_000, "2026-12-13T05:00:00Z").await;
    bank_row(&mut c, "kd", "kotak", "debit", 500_000, "2026-12-12", "Rs 5000 debited").await;
    assert!(see(&mut c, "kd").await);
    assert_eq!(reverse_links(&mut c).await, [link("r1", None, None), link("r2", Some("kd"), None)]);
}

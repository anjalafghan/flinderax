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
async fn untapped_credit_is_savings_then_card() {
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
    assert_eq!(rows, [bank("allocation", "2026-12-01", 1_500_000), bank("card_bill", "visa:2026-12-14", 400_000), bank("card_bill", "visa:2027-01-14", 100_000)]);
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

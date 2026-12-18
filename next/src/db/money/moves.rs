//! What the moves ledger says is covered: card bills moved to the account that pays them, and each
//! pay period's savings move (the old `moves::coverage`).

use std::collections::HashMap;

use sqlx::SqliteConnection;
use time::Date;

use crate::rules::money::account::{sql::RESERVE, Role};

/// The ledger key for a card's bill due on `due` (the old `dashboard::bill_key`).
pub fn bill_key(card_id: &str, due: Option<Date>) -> String {
    format!("{}:{}", card_id, due.map_or("none".to_string(), |d| d.to_string()))
}

/// Move key -> (moved or already covered, skipped). A move made from a bank credit stops counting
/// once that credit is deleted.
pub async fn coverage(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashMap<String, (i64, i64)>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        sqlx::AssertSqlSafe(format!("SELECT move_key, mode, SUM(amount_paise) FROM moves
          WHERE user_id = ? AND NOT (source = 'bank' AND to_txn_id IS NULL)
            AND (to_account_id IS NULL OR to_account_id IN (SELECT account_id FROM accounts WHERE role = {RESERVE}))
          GROUP BY move_key, mode"))
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<String, (i64, i64)> = HashMap::new();
    for (key, mode, total) in rows {
        let e = out.entry(key).or_default();
        if mode == "skipped" {
            e.1 = e.1.saturating_add(total);
        } else {
            e.0 = e.0.saturating_add(total);
        }
    }
    Ok(out)
}

// ---------- the "I moved" ledger ----------

/// The role of `account_id` (`spending`, `reserve`, ...).
pub async fn account_role(conn: &mut SqliteConnection, account_id: Option<&str>) -> sqlx::Result<Option<Role>> {
    let Some(id) = account_id else { return Ok(None) };
    let role: Option<String> = sqlx::query_scalar("SELECT role FROM accounts WHERE account_id = ?").bind(id).fetch_optional(conn).await?;
    Ok(role.as_deref().map(Role::parse))
}

/// The bank rows a tap took, itself or through its cover rows: credits first.
pub async fn rows_of_tap(conn: &mut SqliteConnection, user_id: &str, move_id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT txn FROM (
            SELECT to_txn_id AS txn, 0 AS side FROM moves WHERE user_id = ?1 AND (move_id = ?2 OR tap_id = ?2)
            UNION SELECT from_txn_id, 1 FROM moves WHERE user_id = ?1 AND (move_id = ?2 OR tap_id = ?2))
          WHERE txn IS NOT NULL GROUP BY txn ORDER BY MIN(side), txn",
    )
    .bind(user_id)
    .bind(move_id)
    .fetch_all(conn)
    .await
}

/// One row of the moves ledger as `/api/moves/list` shows it.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct MoveRow {
    pub move_id: String,
    /// `card_bill` | `allocation`
    pub kind: String,
    pub key: String,
    pub amount_paise: i64,
    /// `moved` | `already_covered` | `skipped`
    pub mode: String,
    pub from_account_id: Option<String>,
    pub to_account_id: Option<String>,
    pub created_at: String,
    /// `tap` ("I moved") | `bank` (made from a credit seen in the reserve)
    pub source: String,
    /// The reserve's credit that shows this move happened.
    pub to_txn_id: Option<String>,
    /// What of an "I moved" tap the bank has not shown yet ("tapped, not seen yet", S2-R20): the
    /// whole tap until a bank row shows it; 0 for anything else.
    pub unseen_paise: i64,
    /// What of an "I moved" tap the bank has shown (0 for anything else): what "I moved less"
    /// shrinks it to (S2-R50).
    pub seen_paise: i64,
    /// The person's own "I moved", "already there" or "skipped" for a card bill or the month's
    /// move: `POST /api/moves/undo` takes it back. A move joy made from the bank's rows, or a take
    /// back (its envelope has its own cancel), is not undone from the list.
    pub can_undo: bool,
}

/// A move as it is recorded.
pub struct NewMove<'a> {
    pub move_id: &'a str,
    pub user_id: &'a str,
    pub kind: &'a str,
    pub key: &'a str,
    pub amount_paise: i64,
    pub mode: &'a str,
    pub from_account_id: Option<&'a str>,
    pub to_account_id: Option<&'a str>,
    pub idempotency_key: Option<&'a str>,
    /// `…Z`
    pub created_at: &'a str,
}

pub async fn insert_move(conn: &mut SqliteConnection, m: &NewMove<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, idempotency_key, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(m.move_id)
    .bind(m.user_id)
    .bind(m.kind)
    .bind(m.key)
    .bind(m.amount_paise)
    .bind(m.mode)
    .bind(m.from_account_id)
    .bind(m.to_account_id)
    .bind(m.idempotency_key)
    .bind(m.created_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// The move recorded under the body's `idempotency_key`: (move_id, kind, key, amount, mode, from, to).
pub type KeyedMove = (String, String, String, i64, String, Option<String>, Option<String>);

pub async fn by_idempotency_key(conn: &mut SqliteConnection, user_id: &str, key: &str) -> sqlx::Result<Option<KeyedMove>> {
    sqlx::query_as("SELECT move_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id FROM moves WHERE user_id = ? AND idempotency_key = ?")
        .bind(user_id)
        .bind(key)
        .fetch_optional(conn)
        .await
}

/// The same move recorded since `since` (`…Z`): a double tap or a retried request.
pub async fn recent_same(conn: &mut SqliteConnection, m: &NewMove<'_>, since: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT move_id FROM moves
          WHERE user_id = ? AND kind = ? AND move_key = ? AND mode = ? AND amount_paise = ?
            AND from_account_id IS ? AND to_account_id IS ? AND source = 'tap' AND created_at >= ?
          ORDER BY created_at DESC, rowid DESC LIMIT 1",
    )
    .bind(m.user_id)
    .bind(m.kind)
    .bind(m.key)
    .bind(m.mode)
    .bind(m.amount_paise)
    .bind(m.from_account_id)
    .bind(m.to_account_id)
    .bind(since)
    .fetch_optional(conn)
    .await
}

/// A move as undo needs it.
#[derive(Debug, sqlx::FromRow)]
pub struct Recorded {
    pub amount_paise: i64,
    pub mode: String,
    pub source: String,
    pub from_account_id: Option<String>,
    pub to_account_id: Option<String>,
    pub from_txn_id: Option<String>,
    pub to_txn_id: Option<String>,
    pub created_at: String,
}

/// Deletes the move (its cover rows go with it) and returns it as it was.
pub async fn delete_move(conn: &mut SqliteConnection, user_id: &str, move_id: &str) -> sqlx::Result<Option<Recorded>> {
    sqlx::query_as(
        "DELETE FROM moves WHERE move_id = ? AND user_id = ?
         RETURNING amount_paise, mode, source, from_account_id, to_account_id, from_txn_id, to_txn_id, created_at",
    )
    .bind(move_id)
    .bind(user_id)
    .fetch_optional(conn)
    .await
}

/// The latest 50 moves (cover rows are part of their tap, so not listed).
pub async fn list_moves(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<MoveRow>> {
    // What the bank showed of a tap: each cover row by the tap's share of its row (S3-R4).
    let seen = format!("MAX({}, {})", super::transfer_cover::seen_sql("m.move_id", "from_txn_id"), super::transfer_cover::seen_sql("m.move_id", "to_txn_id"));
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.move_id, m.kind, m.move_key AS key, m.amount_paise, m.mode, m.from_account_id, m.to_account_id, m.created_at, m.source, m.to_txn_id,
                CASE WHEN m.source = 'tap' AND m.mode = 'moved' THEN MAX(0, m.amount_paise - {seen}) ELSE 0 END AS unseen_paise,
                CASE WHEN m.source = 'tap' AND m.mode = 'moved' THEN MIN(m.amount_paise, {seen}) ELSE 0 END AS seen_paise,
                (m.source = 'tap' AND m.kind IN ('card_bill', 'allocation')) AS can_undo
           FROM moves m WHERE m.user_id = ? AND m.tap_id IS NULL ORDER BY m.created_at DESC, m.rowid DESC LIMIT 50"
    )))
    .bind(user_id)
    .fetch_all(conn)
    .await
}

/// What of one account's "I moved" taps the bank has not shown yet (S2-R20), added up.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct AccountUnseen {
    pub account_id: String,
    pub unseen_paise: i64,
}

/// Every account with tapped money not seen yet, by destination: every tap counts, not only the
/// 50 the list shows. Accounts with none are left out.
pub async fn unseen_by_account(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<AccountUnseen>> {
    let seen = format!("MAX({}, {})", super::transfer_cover::seen_sql("m.move_id", "from_txn_id"), super::transfer_cover::seen_sql("m.move_id", "to_txn_id"));
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT account_id, unseen_paise FROM (
             SELECT m.to_account_id AS account_id, SUM(MAX(0, m.amount_paise - {seen})) AS unseen_paise
               FROM moves m
              WHERE m.user_id = ? AND m.tap_id IS NULL AND m.source = 'tap' AND m.mode = 'moved' AND m.to_account_id IS NOT NULL
              GROUP BY m.to_account_id)
          WHERE unseen_paise > 0 ORDER BY account_id"
    )))
    .bind(user_id)
    .fetch_all(conn)
    .await
}

/// Where a move came from (`tap` | `bank`), when it is the user's.
pub async fn move_source(conn: &mut SqliteConnection, user_id: &str, move_id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT source FROM moves WHERE move_id = ? AND user_id = ?").bind(move_id).bind(user_id).fetch_optional(conn).await
}

/// A balance change the app made by itself (`auto_postings`): pay and fixed payments landing on
/// their dates.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct AutoPosting {
    pub occurs_on: String,
    pub label: String,
    pub account_name: String,
    /// Signed: + money in, - money out.
    pub amount_paise: i64,
}

/// The latest 20 automatic balance changes, newest first.
pub async fn list_auto_postings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<AutoPosting>> {
    sqlx::query_as(
        "SELECT p.occurs_on, p.label, a.name AS account_name, p.amount_paise
           FROM auto_postings p JOIN accounts a ON a.account_id = p.account_id
          WHERE p.user_id = ? ORDER BY p.occurs_on DESC, p.created_at DESC, p.rowid DESC LIMIT 20",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await
}

/// Whether `account_id` (when given) is one of the user's.
pub async fn account_is_theirs(conn: &mut SqliteConnection, user_id: &str, account_id: Option<&str>) -> sqlx::Result<bool> {
    let Some(id) = account_id else { return Ok(true) };
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM accounts WHERE account_id = ? AND user_id = ?").bind(id).bind(user_id).fetch_one(conn).await?;
    Ok(n > 0)
}

/// Whether `card_id` is one of the user's.
pub async fn card_is_theirs(conn: &mut SqliteConnection, user_id: &str, card_id: &str) -> sqlx::Result<bool> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cards WHERE card_id = ? AND user_id = ?").bind(card_id).bind(user_id).fetch_one(conn).await?;
    Ok(n > 0)
}

/// An "I moved" tap of `user_id`'s that moved money: its amount.
pub async fn open_tap(conn: &mut SqliteConnection, user_id: &str, move_id: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT amount_paise FROM moves WHERE move_id = ? AND user_id = ? AND source = 'tap' AND mode = 'moved' AND tap_id IS NULL")
        .bind(move_id)
        .bind(user_id)
        .fetch_optional(conn)
        .await
}

/// A tap shrunk to `amount` ("I moved less", S2-R50).
pub async fn set_amount(conn: &mut SqliteConnection, move_id: &str, amount: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE moves SET amount_paise = ? WHERE move_id = ?").bind(amount).bind(move_id).execute(conn).await?;
    Ok(())
}

//! What the bank has shown of an "I moved" tap, as SQL over its links (its own `to_txn_id` /
//! `from_txn_id` and its cover rows, each by the tap's share, S3-R4), for the plan, the moves list
//! and "I moved less"; and a tap the other way giving way to its rows ([`give_way`]). Which rows a
//! forward tap takes is worked out in `tap_links` (S3-R6).

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::{db::ledger, http::error::AppError};

use super::transfers::{Ctx, Row};

/// Drops the bank moves made from `credit` (their money is open again in `ctx`); the debit they
/// were paired with, if any.
pub(super) async fn drop_bank_moves(conn: &mut SqliteConnection, ctx: Option<&mut Ctx>, user_id: &str, credit: &str) -> Result<Option<String>, AppError> {
    let old: Vec<(String, String, i64, Option<String>)> =
        sqlx::query_as("SELECT kind, move_key, amount_paise, from_txn_id FROM moves WHERE to_txn_id = ? AND user_id = ? AND source = 'bank' AND tap_id IS NULL")
            .bind(credit)
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?;
    if let Some(ctx) = ctx {
        for (kind, key, amount, _) in &old {
            ctx.give_back(kind, key, *amount);
        }
    }
    sqlx::query("DELETE FROM moves WHERE to_txn_id = ? AND user_id = ? AND source = 'bank' AND tap_id IS NULL")
        .bind(credit)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(old.into_iter().find_map(|m| m.3))
}

// ---------- a tap gives way to the rows that show its money ----------

/// SQL: what the cover rows of the tap `tap` (an SQL expression for its id) claim of the bank rows on
/// `side` (`to_txn_id` | `from_txn_id`): each its share of the row (S3-R4), else the whole row. Only
/// a cover row that is a move counts (S3-R12): a stale `already_covered` row shows nothing.
fn covered_sql(tap: &str, side: &str) -> String {
    format!(
        "COALESCE((SELECT SUM(COALESCE(c.covered_paise, x.amount_paise)) FROM moves c JOIN transactions x ON x.txn_id = c.{side} WHERE c.tap_id = {tap} AND c.mode = 'moved'), 0)"
    )
}

/// SQL: what the bank rows on `side` show of the tap `tap`: its cover rows' shares, and the row
/// linked to the tap itself when no cover row of it has that row.
pub(crate) fn seen_sql(tap: &str, side: &str) -> String {
    format!(
        "({} + COALESCE((SELECT x.amount_paise FROM moves o JOIN transactions x ON x.txn_id = o.{side} WHERE o.move_id = {tap}
             AND NOT EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = {tap} AND c.mode = 'moved' AND c.{side} = o.{side})), 0))",
        covered_sql(tap, side)
    )
}

/// SQL condition: the tap `tap` (of `amount_paise`) is not yet shown in full by its parts (S3-R1).
pub(super) fn not_shown_in_full_sql(tap: &str) -> String {
    format!("MAX({}, {}) < amount_paise", covered_sql(tap, "to_txn_id"), covered_sql(tap, "from_txn_id"))
}

/// What the bank rows linked to tap `tap_id` (directly or through its cover rows) show of it:
/// (debits, credits) in paise, each cover row by the tap's share of its row (S3-R4).
pub async fn seen_of(conn: &mut SqliteConnection, tap_id: &str) -> Result<(i64, i64), AppError> {
    let sql = format!("SELECT {}, {}", seen_sql("?1", "from_txn_id"), seen_sql("?1", "to_txn_id"));
    let seen: (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(tap_id).fetch_one(&mut *conn).await?;
    Ok(seen)
}

/// The taps' own balance moves shrink to what their bank rows have not shown yet. Once the bank
/// shows any of a tap, the tap stands for no more than it has shown on either side (S2-R20: a
/// ₹10,000 tap seen as one ₹6,000 transfer moves nothing more; the rest is "not seen yet"); a side
/// still unseen moves what the other side showed. A statement row
/// moves no balance itself, so the money a tap gives way to one is moved again as of that row's
/// day (a statement's closing figure later than it already has it). Text rows speak for
/// themselves (their amount-only move, or their "Avl Bal").
pub async fn give_way(conn: &mut SqliteConnection, offset_minutes: i64, taps: &[String], rows: &[Row]) -> Result<(), AppError> {
    let (mut from_freed, mut to_freed) = (0i64, 0i64);
    for tap in taps {
        let amount: Option<i64> = sqlx::query_scalar("SELECT amount_paise FROM moves WHERE move_id = ? AND source = 'tap' AND mode = 'moved'").bind(tap).fetch_optional(&mut *conn).await?;
        let Some(amount) = amount else { continue };
        let (seen_from, seen_to) = seen_of(conn, tap).await?;
        let stands = if seen_from == 0 && seen_to == 0 { amount } else { amount.min(seen_from.max(seen_to)) };
        from_freed += ledger::shrink_move(conn, &format!("{tap}:from"), stands.saturating_sub(seen_from)).await?;
        to_freed += ledger::shrink_move(conn, &format!("{tap}:to"), stands.saturating_sub(seen_to)).await?;
    }
    for row in rows.iter().filter(|r| r.statement) {
        let freed = if row.direction == "debit" { &mut from_freed } else { &mut to_freed };
        let part = (*freed).min(row.amount);
        if part > 0 {
            *freed -= part;
            let signed = if row.direction == "debit" { -part } else { part };
            ledger::add_move(conn, &row.account_id, signed, &row.instant(offset_minutes), Some(&row.txn_id), OffsetDateTime::parse(&row.created_at, &time::format_description::well_known::Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH)).await?;
        }
    }
    Ok(())
}

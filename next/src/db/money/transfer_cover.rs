//! How an "I moved" tap takes the bank rows that show its money (split out of `transfers.rs`):
//! one tap paid as several credits, or as more than was tapped ([`cover_taps`], [`take`], cover
//! rows), and the tap's own balance moves giving way to those rows ([`give_way`]).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::{
    db::ledger,
    http::error::AppError,
    rules::money::transfers::{cover_taps as covering, could_be_own_money, portions, MATCH_DAYS},
    time::to_rfc3339,
};

use super::transfers::{find_debit, load_row, mark_transfer, Ctx, Row};

/// A credit no tap matches exactly may still be one: the bank can pay one "I moved" as several
/// transfers, or as more than was tapped. The taps of one day are taken by every own-money credit
/// within `MATCH_DAYS` of them once those credits add up to at least what was tapped
/// (`rules::money::transfers::cover_taps`); what they bring beyond what the taps still had to see
/// is untapped money, split on its own (S3-R3). Once a tap is shown in full, a later credit is its
/// own transfer (S3-R1). The credits taken drop their bank moves, and the taps' own balance moves
/// give way to them. Returns true when a tap took `credit`.
pub(super) async fn cover_taps(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &Row, now: OffsetDateTime) -> Result<bool, AppError> {
    let on = credit.on.to_string();
    // S3-R1: a tap the bank has shown in full takes no further credit; one shown only in part
    // takes its rest as a part of it (`transfer_parts`), never here.
    // Taps of one day not yet seen in the bank (none shown in full by its parts, S3-R1), closest first.
    let days: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT date(created_at, ?5), SUM(amount_paise) FROM moves
          WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND to_account_id = ?2 AND to_txn_id IS NULL
            AND {open}
            AND abs(julianday(date(created_at, ?5)) - julianday(?3)) <= ?4
          GROUP BY date(created_at, ?5)
          ORDER BY abs(julianday(date(created_at, ?5)) - julianday(?3))",
        open = not_shown_in_full_sql("moves.move_id")
    )))
    .bind(user_id)
    .bind(&credit.account_id)
    .bind(&on)
    .bind(MATCH_DAYS)
    .bind(ctx.local())
    .fetch_all(&mut *conn)
    .await?;
    for (day, tapped) in days {
        let mut credits = free_credits(conn, user_id, &credit.account_id, &day).await?;
        if !credits.iter().any(|c| c.txn_id == credit.txn_id) {
            credits.push(credit.clone());
        }
        let dated: Vec<(String, Date, i64)> = credits.iter().map(|c| (c.txn_id.clone(), c.on, c.amount)).collect();
        if covering(tapped, &dated).is_none() {
            continue;
        }
        let taps: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT move_id FROM moves
              WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND to_account_id = ?2 AND to_txn_id IS NULL AND date(created_at, ?4) = ?3
                AND {open}
              ORDER BY created_at, rowid",
            open = not_shown_in_full_sql("moves.move_id")
        )))
        .bind(user_id)
        .bind(&credit.account_id)
        .bind(&day)
        .bind(ctx.local())
        .fetch_all(&mut *conn)
        .await?;
        let Some(anchor) = taps.first() else { continue };
        // What the taps still had to see before these credits (S3-R3: beyond it is not theirs).
        let mut open = 0i64;
        for id in &taps {
            let amount: i64 = sqlx::query_scalar("SELECT amount_paise FROM moves WHERE move_id = ?").bind(id).fetch_one(&mut *conn).await?;
            open += super::transfer_parts::unseen_of(conn, id, amount).await?;
        }
        // The order they came in (the last ones bring the excess, S3-R4).
        let came: Vec<String> = credits.iter().map(|c| c.txn_id.clone()).collect();
        // The taps' own bank rows are the transfer closest to what was tapped.
        credits.sort_by_key(|c| ((c.amount - tapped).abs(), c.on));
        let pairs = take(conn, Some(&mut *ctx), user_id, anchor, &credits, now).await?;
        let (to_txn, from_txn) = &pairs[0];
        for id in &taps {
            sqlx::query("UPDATE moves SET to_txn_id = ?, from_txn_id = COALESCE(from_txn_id, ?) WHERE move_id = ?")
                .bind(to_txn)
                .bind(from_txn)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        // S3-R4/R5: the anchor's share of each row; the excess of rows with a debit is split.
        let mut taken: Vec<(Row, Option<String>)> = credits.iter().cloned().zip(pairs.iter().map(|p| p.1.clone())).collect();
        taken.sort_by_key(|(c, _)| came.iter().position(|id| id == &c.txn_id));
        let parts = portions(&taken.iter().map(|(c, d)| (c.amount, d.is_some())).collect::<Vec<_>>(), open);
        for ((credit, _), part) in taken.iter().zip(&parts) {
            set_share(conn, anchor, &credit.txn_id, part.share).await?;
        }
        let rows = taken_rows(conn, user_id, &pairs).await?;
        give_way(conn, ctx.offset_minutes(), &taps, &rows).await?;
        let splits: Vec<(Row, Option<String>, i64)> = taken.into_iter().zip(parts).map(|((c, d), p)| (c, d, p.split)).collect();
        super::transfer_parts::split_excess(conn, ctx, user_id, &splits, now).await?;
        return Ok(true);
    }
    Ok(false)
}

/// Credits into `account_id` within `MATCH_DAYS` of `day` that could be the person's own money and
/// that no tap has taken. Ones the person tagged themselves are theirs to keep.
pub(super) async fn free_credits(conn: &mut SqliteConnection, user_id: &str, account_id: &str, day: &str) -> Result<Vec<Row>, AppError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t
          WHERE t.user_id = ? AND t.account_id = ? AND t.direction = 'credit'
            AND abs(julianday(t.occurred_on) - julianday(?)) <= ?
            AND t.transfer_confirmed_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = t.txn_id)
            AND NOT (t.category_locked = 1 AND t.category <> 'transfer')
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
          ORDER BY t.occurred_on, t.rowid",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(day)
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && could_be_own_money(&row.category, row.text.as_deref())
        {
            out.push(row);
        }
    }
    Ok(out)
}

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

/// Hands `credits` to the tap `anchor`: each drops the bank moves joy had made from it and gets a
/// cover row, with the spending-account debit it pairs with. Returns each credit with that debit,
/// in the order given. The caller lets the taps give way ([`give_way`]).
pub(super) async fn take(conn: &mut SqliteConnection, mut ctx: Option<&mut Ctx>, user_id: &str, anchor: &str, credits: &[Row], now: OffsetDateTime) -> Result<Vec<(String, Option<String>)>, AppError> {
    let mut out = Vec::new();
    for credit in credits {
        let debit = match drop_bank_moves(conn, ctx.as_deref_mut(), user_id, &credit.txn_id).await? {
            Some(id) => Some(id),
            None => find_debit(conn, user_id, credit).await?.map(|d| d.txn_id),
        };
        cover_row(conn, anchor, Some(&credit.txn_id), debit.as_deref(), now).await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        if let Some(d) = &debit {
            mark_transfer(conn, user_id, d).await?;
        }
        out.push((credit.txn_id.clone(), debit));
    }
    Ok(out)
}

/// A zero-amount row that ties a bank row to the tap `anchor` (the tap is the money).
pub(super) async fn cover_row(conn: &mut SqliteConnection, anchor: &str, to_txn: Option<&str>, from_txn: Option<&str>, now: OffsetDateTime) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id, tap_id)
         SELECT ?, user_id, kind, move_key, 0, 'moved', from_account_id, to_account_id, ?, 'bank', ?, ?, move_id FROM moves WHERE move_id = ?",
    )
    .bind(nanoid::nanoid!())
    .bind(to_rfc3339(now))
    .bind(to_txn)
    .bind(from_txn)
    .bind(anchor)
    .execute(&mut *conn)
    .await?;
    Ok(())
}


// ---------- a tap gives way to the rows that show its money ----------

/// The bank rows (credits and the debits paired with them) of `pairs`.
pub(super) async fn taken_rows(conn: &mut SqliteConnection, user_id: &str, pairs: &[(String, Option<String>)]) -> Result<Vec<Row>, AppError> {
    let ids: Vec<String> = pairs.iter().flat_map(|(c, d)| std::iter::once(c.clone()).chain(d.clone())).collect();
    let mut rows = Vec::new();
    for id in &ids {
        if let Some(r) = load_row(conn, user_id, id).await? {
            rows.push(r);
        }
    }
    Ok(rows)
}

/// SQL: what the cover rows of the tap `tap` (an SQL expression for its id) claim of the bank rows on
/// `side` (`to_txn_id` | `from_txn_id`): each its share of the row (S3-R4), else the whole row.
fn covered_sql(tap: &str, side: &str) -> String {
    format!("COALESCE((SELECT SUM(COALESCE(c.covered_paise, x.amount_paise)) FROM moves c JOIN transactions x ON x.txn_id = c.{side} WHERE c.tap_id = {tap}), 0)")
}

/// SQL: what the bank rows on `side` show of the tap `tap`: its cover rows' shares, and the row
/// linked to the tap itself when no cover row of it has that row.
pub(crate) fn seen_sql(tap: &str, side: &str) -> String {
    format!(
        "({} + COALESCE((SELECT x.amount_paise FROM moves o JOIN transactions x ON x.txn_id = o.{side} WHERE o.move_id = {tap}
             AND NOT EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = {tap} AND c.{side} = o.{side})), 0))",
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

/// Records the tap `tap`'s share of the bank row `credit` on its cover row (S3-R4).
pub(super) async fn set_share(conn: &mut SqliteConnection, tap: &str, credit: &str, share: i64) -> Result<(), AppError> {
    sqlx::query("UPDATE moves SET covered_paise = ? WHERE tap_id = ? AND to_txn_id = ?").bind(share).bind(tap).bind(credit).execute(&mut *conn).await?;
    Ok(())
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

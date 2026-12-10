//! A transfer smaller than an "I moved" tap is part of it (S2-R20). "I moved ₹10,000", and the
//! bank shows a ₹6,000 transfer from the spending account to the reserve within `MATCH_DAYS`: the
//! pair is linked to the tap as partial cover (a zero-amount cover row), it is not split into
//! savings and card money again, and the tap's own balance moves give way to it
//! ([`super::transfers::give_way`]: once the bank shows any of a tap, the tap stands for no more
//! than the bank has shown). The rest, ₹4,000, is "tapped, not seen yet" (`MoveRow::unseen_paise`)
//! until another transfer shows it. A tap only takes a part it still has room for.
//!
//! Either order: the pair after the tap ([`part_of_a_tap`], from `observe`), or the pair first and
//! the tap after it ([`seen_parts`], from `claim_seen`).

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::{http::error::AppError, rules::money::transfers::MATCH_DAYS};

use super::transfer_tags::Tapped;
use super::transfers::{cover_row, give_way, load_row, mark_transfer, seen_of, take, taken_rows, Ctx, Row};

/// What of tap `tap` (of `amount`) no bank row has shown yet.
pub async fn unseen_of(conn: &mut SqliteConnection, tap: &str, amount: i64) -> Result<i64, AppError> {
    let (from, to) = seen_of(conn, tap).await?;
    Ok(amount.saturating_sub(from.max(to)).max(0))
}

/// The transfer `debit` → `credit` (the same amount), when an "I moved" tap the same way within
/// `MATCH_DAYS` still has room for it: linked to the closest such tap as part of it. Whether one
/// took it.
pub async fn part_of_a_tap(conn: &mut SqliteConnection, ctx: &Ctx, user_id: &str, credit: &Row, debit: &Row, now: OffsetDateTime) -> Result<bool, AppError> {
    let taps: Vec<(String, i64)> = sqlx::query_as(
        "SELECT move_id, amount_paise FROM moves
          WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND from_account_id = ?2 AND to_account_id = ?3
            AND abs(julianday(date(created_at, ?6)) - julianday(?4)) <= ?5
          ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)), created_at, rowid",
    )
    .bind(user_id)
    .bind(&debit.account_id)
    .bind(&credit.account_id)
    .bind(credit.on.to_string())
    .bind(MATCH_DAYS)
    .bind(ctx.local())
    .fetch_all(&mut *conn)
    .await?;
    for (tap, amount) in taps {
        if unseen_of(conn, &tap, amount).await? < credit.amount {
            continue;
        }
        cover_row(conn, &tap, Some(&credit.txn_id), Some(&debit.txn_id), now).await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        give_way(conn, ctx.offset_minutes(), std::slice::from_ref(&tap), &[credit.clone(), debit.clone()]).await?;
        return Ok(true);
    }
    Ok(false)
}

/// For a new tap (on `on`): the transfers between its two accounts
/// within `MATCH_DAYS` that joy had split as untapped, closest first, as many as fit in the tap.
/// Each becomes part of it (its split dropped, a cover row). The rows taken, for the tap's own
/// moves to give way to.
pub async fn seen_parts(conn: &mut SqliteConnection, user_id: &str, t: &Tapped<'_>, on: &str, now: OffsetDateTime) -> Result<Vec<Row>, AppError> {
    let Tapped { move_id, from, to, amount } = *t;
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT c.txn_id FROM transactions c
          WHERE c.user_id = ?1 AND c.account_id = ?2 AND c.direction = 'credit'
            AND abs(julianday(c.occurred_on) - julianday(?4)) <= ?5
            AND EXISTS (SELECT 1 FROM moves m JOIN transactions d ON d.txn_id = m.from_txn_id
                         WHERE m.to_txn_id = c.txn_id AND m.source = 'bank' AND m.tap_id IS NULL AND d.account_id = ?3)
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = c.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
          ORDER BY abs(julianday(c.occurred_on) - julianday(?4)), c.rowid",
    )
    .bind(user_id)
    .bind(to)
    .bind(from)
    .bind(on)
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    let mut room = amount;
    let mut chosen = Vec::new();
    for id in ids {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && row.amount > 0
            && row.amount <= room
        {
            room -= row.amount;
            chosen.push(row);
        }
    }
    if chosen.is_empty() {
        return Ok(Vec::new());
    }
    let pairs = take(conn, None, user_id, move_id, &chosen, now).await?;
    taken_rows(conn, user_id, &pairs).await
}

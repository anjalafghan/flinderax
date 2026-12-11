//! The engine's dated input (`rules::money::input_dated`): how each reserve stood just before its
//! answered withdrawals (S2-R45), goal money, set-asides and card money with their days, and the
//! taps the bank has shown only part of (S2-R47).

use std::collections::HashMap;

use sqlx::SqliteConnection;
use time::{format_description::well_known::Rfc3339, Date, OffsetDateTime};

use crate::{
    rules::{
        dates::parse_ymd_prefix,
        money::input_dated::{BalanceBefore, DatedCardMove, DatedContribution, DatedIn, DatedSetAside, TappedIn},
    },
    time::{end_of_local_day, local_instant, to_rfc3339},
};

use super::{cards::local_day_of, transfer_cover::seen_of};

/// The moves the coverage counts (`moves::coverage`): a move made from a bank credit only while
/// the credit is there, and only into a reserve.
const COUNTED_MOVE: &str = "NOT (m.source = 'bank' AND m.to_txn_id IS NULL)
    AND (m.to_account_id IS NULL OR m.to_account_id IN (SELECT account_id FROM accounts WHERE role = 'reserve'))";

/// One own-account transaction as the balance reckoning reads it.
struct Txn {
    txn_id: String,
    signed: i64,
    at: String,
}

/// The instant a transaction speaks for: its time that day, else the end of its day; never later
/// than when it was stored (as `transfers::Row::instant`).
fn instant_of(on: Date, time: Option<&str>, created_at: &str, offset_minutes: i64) -> String {
    let at = time.and_then(|hm| local_instant(on, hm, offset_minutes)).unwrap_or_else(|| end_of_local_day(on, offset_minutes));
    let stored = OffsetDateTime::parse(created_at, &Rfc3339).unwrap_or(at);
    to_rfc3339(at.min(stored))
}

/// `txn_id`'s instant on `account_id`: the instant of the move it made, else its own.
async fn withdrawal_at(conn: &mut SqliteConnection, account_id: &str, txn_id: &str, offset_minutes: i64) -> sqlx::Result<Option<(String, i64)>> {
    let row: Option<(String, Option<String>, String, i64)> =
        sqlx::query_as("SELECT occurred_on, occurred_time, created_at, amount_paise FROM transactions WHERE txn_id = ?").bind(txn_id).fetch_optional(&mut *conn).await?;
    let Some((on, time, created_at, amount)) = row else { return Ok(None) };
    let Some(on) = parse_ymd_prefix(&on) else { return Ok(None) };
    let at = match super::super::ledger::move_at_of(conn, account_id, txn_id).await? {
        Some(at) => at,
        None => instant_of(on, time.as_deref(), &created_at, offset_minutes),
    };
    Ok(Some((at, amount)))
}

/// Joy's balance for `account_id` just before its withdrawal `txn_id` (R17): the last real figure at
/// or before it plus the moves between (a figure at its very instant is the bank's word just after
/// it: the withdrawal is added back). With no figure that early, the first figure after it,
/// reckoned back through the bank rows between them. `None` with no figure at all.
async fn balance_before(conn: &mut SqliteConnection, account_id: &str, txn_id: &str, offset_minutes: i64) -> sqlx::Result<Option<i64>> {
    let Some((w_at, amount)) = withdrawal_at(conn, account_id, txn_id, offset_minutes).await? else { return Ok(None) };
    let figures: Vec<(String, i64)> =
        sqlx::query_as("SELECT at, paise FROM balance_figures WHERE account_id = ? ORDER BY at, figure_id").bind(account_id).fetch_all(&mut *conn).await?;
    if let Some((at, paise)) = figures.iter().rev().find(|(at, _)| *at <= w_at) {
        if *at == w_at {
            return Ok(Some(paise.saturating_add(amount)));
        }
        let moved: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(amount_paise), 0) FROM balance_moves WHERE account_id = ? AND at > ? AND at < ?")
            .bind(account_id)
            .bind(at)
            .bind(&w_at)
            .fetch_one(&mut *conn)
            .await?;
        return Ok(Some(paise.saturating_add(moved)));
    }
    let Some((first_at, first)) = figures.first() else { return Ok(None) };
    let (Some(from), Some(until)) = (local_day_of(&w_at, offset_minutes), local_day_of(first_at, offset_minutes)) else { return Ok(None) };
    let rows: Vec<(String, String, Option<String>, String, String, i64)> = sqlx::query_as(
        "SELECT txn_id, occurred_on, occurred_time, created_at, direction, amount_paise FROM transactions
          WHERE account_id = ? AND occurred_on >= ? AND occurred_on <= ?",
    )
    .bind(account_id)
    .bind(from.to_string())
    .bind(until.to_string())
    .fetch_all(&mut *conn)
    .await?;
    let between = rows
        .into_iter()
        .filter_map(|(id, on, time, created, dir, amount)| {
            let at = instant_of(parse_ymd_prefix(&on)?, time.as_deref(), &created, offset_minutes);
            Some(Txn { txn_id: id, signed: if dir == "credit" { amount } else { -amount }, at })
        })
        .filter(|t| t.txn_id != txn_id && t.at > w_at && t.at <= *first_at)
        .map(|t| t.signed)
        .fold(0i64, i64::saturating_add);
    Ok(Some(first.saturating_add(amount).saturating_sub(between)))
}

/// Each answered withdrawal's balance just before it: (txn id, account id) pairs in.
pub async fn balances_before(conn: &mut SqliteConnection, answered: &[(String, String)], offset_minutes: i64) -> sqlx::Result<Vec<BalanceBefore>> {
    let mut out = Vec::new();
    for (txn_id, account_id) in answered {
        if let Some(paise) = balance_before(conn, account_id, txn_id, offset_minutes).await? {
            out.push(BalanceBefore { txn_id: txn_id.clone(), paise });
        }
    }
    Ok(out)
}

/// Splits `amount` over `parts` (day, weight) in proportion, the rounding on the last.
fn split(amount: i64, parts: &[(Date, i64)]) -> Vec<(Date, i64)> {
    let total: i64 = parts.iter().map(|p| p.1.max(0)).sum();
    if total <= 0 {
        return Vec::new();
    }
    let mut left = amount;
    let mut out = Vec::new();
    for (i, (day, w)) in parts.iter().enumerate() {
        let part = if i + 1 == parts.len() { left } else { i64::try_from(i128::from(amount) * i128::from((*w).max(0)) / i128::from(total)).unwrap_or(0) };
        left -= part;
        out.push((*day, part));
    }
    out
}

/// Every goal contribution with its day. A pay period's goal money is dated by the moves that
/// brought it to the reserve, split in proportion to what each moved (its own day when none did).
pub async fn contributions(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<Vec<DatedContribution>> {
    let rows: Vec<(String, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT c.goal_id, c.amount_paise, c.on_day, c.period_key FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? ORDER BY c.id",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let moved: Vec<(String, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.move_key, m.amount_paise, m.created_at FROM moves m
          WHERE m.user_id = ? AND m.kind = 'allocation' AND m.mode <> 'skipped' AND m.amount_paise > 0 AND {COUNTED_MOVE}
          ORDER BY m.created_at, m.rowid"
    )))
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut by_key: HashMap<&str, Vec<(Date, i64)>> = HashMap::new();
    for (key, amount, at) in &moved {
        if let Some(day) = local_day_of(at, offset_minutes) {
            by_key.entry(key.as_str()).or_default().push((day, *amount));
        }
    }
    let mut out = Vec::new();
    for (goal_id, amount, on_day, key) in rows {
        let Some(on) = parse_ymd_prefix(&on_day) else { continue };
        let parts = key.as_deref().and_then(|k| by_key.get(k)).map(|p| split(amount, p)).unwrap_or_default();
        if parts.is_empty() {
            out.push(DatedContribution { goal_id, on, amount });
        } else {
            out.extend(parts.into_iter().map(|(on, amount)| DatedContribution { goal_id: goal_id.clone(), on, amount }));
        }
    }
    Ok(out)
}

/// Every bill set-aside with the day it was made.
pub async fn set_asides(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<Vec<DatedSetAside>> {
    let rows: Vec<(String, String, i64, String)> =
        sqlx::query_as("SELECT commitment_id, due_on, amount_paise, created_at FROM bill_set_asides WHERE user_id = ?").bind(user_id).fetch_all(conn).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(commitment_id, due, amount, at)| Some(DatedSetAside { commitment_id, due: parse_ymd_prefix(&due)?, made_on: local_day_of(&at, offset_minutes)?, amount }))
        .collect())
}

/// Card money moved (or marked as there) for each bill, with its day.
pub async fn card_moves(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<Vec<DatedCardMove>> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.move_key, m.amount_paise, m.created_at FROM moves m
          WHERE m.user_id = ? AND m.kind = 'card_bill' AND m.mode <> 'skipped' AND m.amount_paise > 0 AND {COUNTED_MOVE}"
    )))
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(key, amount, at)| {
            let (card_id, due) = key.rsplit_once(':')?;
            Some(DatedCardMove { card_id: card_id.into(), due: parse_ymd_prefix(due), on: local_day_of(&at, offset_minutes)?, amount })
        })
        .collect())
}

/// The taps the bank has shown part of, with what it has not (S2-R47): the tap's own balance moves
/// gave way to what was shown (`transfer_cover::give_way`), so the rest is in neither account.
pub async fn tapped(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> Result<Vec<TappedIn>, crate::http::error::AppError> {
    let taps: Vec<(String, String, String, i64, String)> = sqlx::query_as(
        "SELECT move_id, from_account_id, to_account_id, amount_paise, created_at FROM moves
          WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND tap_id IS NULL AND amount_paise > 0
            AND from_account_id IS NOT NULL AND to_account_id IS NOT NULL
          ORDER BY created_at, rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for (move_id, from, to, amount, at) in taps {
        let (seen_from, seen_to) = seen_of(conn, &move_id).await?;
        let seen = seen_from.max(seen_to);
        if seen <= 0 || seen >= amount {
            continue;
        }
        let Some(on) = local_day_of(&at, offset_minutes) else { continue };
        out.push(TappedIn { move_id, from_account_id: from, to_account_id: to, on, paise: amount - seen });
    }
    Ok(out)
}

/// Everything above but the taps, for `load_input`.
pub async fn load(conn: &mut SqliteConnection, user_id: &str, answered: &[(String, String)], offset_minutes: i64) -> sqlx::Result<DatedIn> {
    Ok(DatedIn {
        balances: balances_before(conn, answered, offset_minutes).await?,
        contributions: contributions(conn, user_id, offset_minutes).await?,
        set_asides: set_asides(conn, user_id, offset_minutes).await?,
        card_moves: card_moves(conn, user_id, offset_minutes).await?,
    })
}

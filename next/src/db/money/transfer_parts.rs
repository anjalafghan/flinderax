//! A transfer smaller than an "I moved" tap is part of it (S2-R20). "I moved ₹10,000", and the
//! bank shows a ₹6,000 transfer from the spending account to the reserve within `MATCH_DAYS`: the
//! pair is linked to the tap as partial cover (a zero-amount cover row), it is not split into
//! savings and card money again, and the tap's own balance moves give way to it
//! ([`super::transfers::give_way`]: once the bank shows any of a tap, the tap stands for no more
//! than the bank has shown). The rest, ₹4,000, is "tapped, not seen yet" (`MoveRow::unseen_paise`)
//! until another transfer shows it. A tap takes a part it still has room for; a pair bigger than
//! its rest, within `MATCH_DAYS`, covers the rest and its excess is split on its own (S3-R3). Past
//! them, only the exact rest links (S2-R50).
//!
//! Either order: the pair after the tap ([`part_of_a_tap`], from `observe`), or the pair first and
//! the tap after it ([`seen_parts`], from `claim_seen`).

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::{
    http::error::AppError,
    rules::money::{questions::QUESTION_DAYS, transfers::MATCH_DAYS},
};

use super::transfer_tags::Tapped;
use super::transfer_cover::set_share;
use super::transfers::{cover_row, give_way, insert_bank_moves, load_row, mark_transfer, seen_of, take, taken_rows, BankLink, Ctx, Row};

/// What of tap `tap` (of `amount`) no bank row has shown yet.
pub async fn unseen_of(conn: &mut SqliteConnection, tap: &str, amount: i64) -> Result<i64, AppError> {
    let (from, to) = seen_of(conn, tap).await?;
    Ok(amount.saturating_sub(from.max(to)).max(0))
}

/// The transfer `debit` → `credit` (the same amount), when an "I moved" tap the same way within
/// `MATCH_DAYS` still has room for it, or (S2-R50) when it is exactly the unseen rest of a tap the
/// bank has shown part of, within the question window (`QUESTION_DAYS`): linked to the closest such
/// tap as part of it; a pair bigger than such a tap's rest (within `MATCH_DAYS`) covers the rest and
/// its excess is its own allocation (S3-R3). Whether one took it.
pub async fn part_of_a_tap(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &Row, debit: &Row, now: OffsetDateTime) -> Result<bool, AppError> {
    let taps: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT move_id, amount_paise, CAST(abs(julianday(date(created_at, ?6)) - julianday(?4)) AS INTEGER) FROM moves
          WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND from_account_id = ?2 AND to_account_id = ?3
            AND abs(julianday(date(created_at, ?6)) - julianday(?4)) < ?5
          ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)), created_at, rowid",
    )
    .bind(user_id)
    .bind(&debit.account_id)
    .bind(&credit.account_id)
    .bind(credit.on.to_string())
    .bind(QUESTION_DAYS)
    .bind(ctx.local())
    .fetch_all(&mut *conn)
    .await?;
    for (tap, amount, days) in taps {
        let unseen = unseen_of(conn, &tap, amount).await?;
        // Within the ±3 days any part fits; later, only the whole rest of a tap the bank has
        // already shown part of (S2-R50).
        // S3-R3: within them a bigger pair covers the rest of a tap the bank has shown part of,
        // and what it brings beyond that rest is its own allocation.
        let fits = if days <= MATCH_DAYS { unseen >= credit.amount || (unseen > 0 && unseen < amount) } else { unseen == credit.amount && unseen < amount };
        if !fits {
            continue;
        }
        // S3-R4: the tap's share of the pair is what it still had to see.
        let share = credit.amount.min(unseen);
        cover_row(conn, &tap, Some(&credit.txn_id), Some(&debit.txn_id), now).await?;
        set_share(conn, &tap, &credit.txn_id, share).await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        give_way(conn, ctx.offset_minutes(), std::slice::from_ref(&tap), &[credit.clone(), debit.clone()]).await?;
        split_excess(conn, ctx, user_id, &[(credit.clone(), Some(debit.txn_id.clone()), credit.amount - share)], now).await?;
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

/// S2-R23: once a tap has its exact transfer (a bank row of the tap's own amount linked to it) and
/// the bank has shown more than was tapped, the smaller transfers taken before as parts of it are
/// transfers of their own again: their cover rows go and they are split as untapped (savings
/// first, then card money). Their balances already moved with their rows.
pub async fn release_parts(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, taps: &[String], now: OffsetDateTime) -> Result<(), AppError> {
    for tap in taps {
        let exact: Option<i64> = sqlx::query_scalar(
            "SELECT t.amount_paise FROM moves t
              WHERE t.move_id = ?1 AND t.source = 'tap' AND t.mode = 'moved'
                AND (EXISTS (SELECT 1 FROM transactions x WHERE x.txn_id = t.to_txn_id AND x.amount_paise = t.amount_paise)
                     OR EXISTS (SELECT 1 FROM transactions x WHERE x.txn_id = t.from_txn_id AND x.amount_paise = t.amount_paise))",
        )
        .bind(tap)
        .fetch_optional(&mut *conn)
        .await?;
        let Some(amount) = exact else { continue };
        let (from, to) = seen_of(conn, tap).await?;
        if from.max(to) <= amount {
            continue;
        }
        let parts: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT c.move_id, c.to_txn_id, c.from_txn_id FROM moves c JOIN moves t ON t.move_id = c.tap_id
              WHERE c.tap_id = ?1 AND c.to_txn_id IS NOT NULL AND c.from_txn_id IS NOT NULL
                AND c.to_txn_id IS NOT t.to_txn_id AND c.from_txn_id IS NOT t.from_txn_id
              ORDER BY c.rowid",
        )
        .bind(tap)
        .fetch_all(&mut *conn)
        .await?;
        for (cover, to_txn, from_txn) in parts {
            let (Some(credit), Some(debit)) = (load_row(conn, user_id, &to_txn).await?, load_row(conn, user_id, &from_txn).await?) else { continue };
            sqlx::query("DELETE FROM moves WHERE move_id = ?").bind(&cover).execute(&mut *conn).await?;
            let pieces = ctx.pieces(credit.amount, credit.on, None);
            let link = BankLink { from_account: Some(&debit.account_id), to_account: &credit.account_id, to_txn: &credit.txn_id, from_txn: Some(&debit.txn_id) };
            insert_bank_moves(conn, user_id, &pieces, &link, now).await?;
        }
    }
    Ok(())
}

/// S3-R3: what bank rows a tap took brought beyond what the tap still had to see is not the tap's:
/// each row's `split` (from [`crate::rules::money::transfers::portions`]) is untapped money, split
/// on that row (savings first, then card money). S3-R5: only a row whose debit is seen; a credit
/// alone keeps its excess unclaimed until its debit arrives (then [`split_rest`]).
/// (credit, its debit, split) in the order taken.
pub async fn split_excess(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, taken: &[(Row, Option<String>, i64)], now: OffsetDateTime) -> Result<(), AppError> {
    for (credit, debit, split) in taken {
        let Some(debit) = debit else { continue };
        let part = (*split).min(credit.amount);
        if part <= 0 {
            continue;
        }
        let from_account = load_row(conn, user_id, debit).await?.map(|r| r.account_id);
        let pieces = ctx.pieces(part, credit.on, None);
        let link = BankLink { from_account: from_account.as_deref(), to_account: &credit.account_id, to_txn: &credit.txn_id, from_txn: Some(debit) };
        insert_bank_moves(conn, user_id, &pieces, &link, now).await?;
    }
    Ok(())
}

/// S3-R5: the debit of a credit a tap took only part of has arrived: what of the credit is no tap's
/// share (and not split yet) is its own allocation now.
pub async fn split_rest(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &str, debit: &str, now: OffsetDateTime) -> Result<(), AppError> {
    let Some(row) = load_row(conn, user_id, credit).await? else { return Ok(()) };
    let claimed: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE WHEN tap_id IS NOT NULL THEN COALESCE(covered_paise, ?2)
                                  WHEN source = 'bank' THEN amount_paise
                                  WHEN NOT EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = m.move_id AND c.to_txn_id = ?1) THEN ?2
                                  ELSE 0 END), 0)
           FROM moves m WHERE m.to_txn_id = ?1 AND m.mode = 'moved'",
    )
    .bind(credit)
    .bind(row.amount)
    .fetch_one(&mut *conn)
    .await?;
    let rest = row.amount.saturating_sub(claimed).max(0);
    split_excess(conn, ctx, user_id, &[(row, Some(debit.to_string()), rest)], now).await
}

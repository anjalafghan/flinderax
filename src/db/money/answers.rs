//! The reserve's questions and answers as stored: the ledger rows the questions are read from, what
//! the ledger already explains (moves, auto-postings), and the answers (parts only: the plan works
//! out their draws, S2-R13), with the answers about money that went before the window (S2-R12).

use std::collections::{HashMap, HashSet};

use sqlx::SqliteConnection;
use time::Date;

use crate::rules::{
    classify::Rail,
    dates::parse_ymd_prefix,
    money::{
        account::{Account, Kind},
        input::{AnswerIn, BeforeAnswerIn},
        questions::{AnswerKind, AnswerPart, LedgerRow},
    },
};

/// txn id, day, direction, amount, account, account kind, role, locked, category, merchant, narration, rail.
type LedgerRowIn = (String, String, String, i64, String, String, String, bool, String, Option<String>, Option<String>, Option<String>, bool, bool);

/// Every row on one of the user's own accounts from `from` to `today`, oldest first. A locked
/// account's rows read as `Other`: a fixed deposit is never the reserve.
pub async fn load_ledger(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date) -> sqlx::Result<Vec<LedgerRow>> {
    let rows: Vec<LedgerRowIn> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.account_id, a.kind, a.role, a.locked, t.category, t.merchant, t.raw_text, t.rail, EXISTS(SELECT 1 FROM personal_extras e WHERE e.txn_id=t.txn_id AND e.category=t.category AND t.direction='debit' AND a.role='spending' AND a.locked=0), EXISTS(SELECT 1 FROM savings_spends s WHERE s.txn_id=t.txn_id AND s.category=t.category AND t.direction='debit' AND a.role='spending' AND a.locked=0)
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.user_id = ?1 AND t.occurred_on >= ?2 AND t.occurred_on <= ?3
          ORDER BY t.occurred_on, t.created_at, t.txn_id",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(today.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, on, direction, amount, account_id, kind, role, locked, category, merchant, raw, rail, personal_extra, savings_funded)| {
            let account = Account::from_columns(&kind, &role, locked, None);
            Some(LedgerRow {
                personal_extra,
                txn_id,
                account_id,
                role: account.side(),
                spends: account.counts_spending() && !savings_funded,
                wallet: account.kind == Kind::Wallet,
                on: parse_ymd_prefix(&on)?,
                amount,
                debit: direction == "debit",
                category,
                merchant,
                raw,
                rail: Rail::parse(rail.as_deref()),
            })
        })
        .collect())
}

/// Transactions a move is linked to (the money it says moved).
pub async fn move_txns(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashSet<String>> {
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT from_txn_id FROM moves WHERE user_id = ?1 AND from_txn_id IS NOT NULL
         UNION SELECT to_txn_id FROM moves WHERE user_id = ?1 AND to_txn_id IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// S3-R17: the part of each reserve debit a take back's tap takes as a share (its cover rows). A
/// debit taken whole is linked straight to the tap and is not here.
pub async fn take_back_shares(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT from_txn_id, SUM(covered_paise) FROM moves
          WHERE user_id = ? AND kind = 'take_back' AND tap_id IS NOT NULL AND from_txn_id IS NOT NULL AND covered_paise IS NOT NULL
          GROUP BY from_txn_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Debits auto-posted from `from` on: (account, day, amount).
pub async fn autoposted_debits(conn: &mut SqliteConnection, user_id: &str, from: Date) -> sqlx::Result<Vec<(String, Date, i64)>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT account_id, occurs_on, amount_paise FROM auto_postings WHERE user_id = ? AND amount_paise < 0 AND occurs_on >= ?",
    )
    .bind(user_id)
    .bind(from.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().filter_map(|(a, on, amount)| Some((a, parse_ymd_prefix(&on)?, amount.saturating_neg()))).collect())
}

/// A stored answer with the withdrawal it answers.
#[derive(Debug, Clone)]
pub struct Answered {
    pub answer: AnswerIn,
    pub on: Date,
    pub account_id: Option<String>,
    pub amount: i64,
    pub merchant: Option<String>,
}

/// txn id, day, account, amount, merchant (or narration), kind, amount, goal, commitment.
type PartRow = (String, String, Option<String>, i64, Option<String>, String, i64, Option<String>, Option<String>);

fn part(kind: &str, amount_paise: i64, goal_id: Option<String>, commitment_id: Option<String>) -> Option<AnswerPart> {
    Some(AnswerPart { kind: AnswerKind::parse(kind)?, amount_paise, goal_id, commitment_id })
}

/// Every answer of the user, with the withdrawal it answers, in the withdrawals' order.
pub async fn load_answers(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<Answered>> {
    let parts: Vec<PartRow> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.account_id, t.amount_paise, COALESCE(NULLIF(TRIM(t.merchant), ''), t.raw_text),
                r.kind, r.amount_paise, r.goal_id, r.commitment_id
           FROM reserve_answers r JOIN transactions t ON t.txn_id = r.txn_id
          WHERE r.user_id = ?1 AND t.user_id = ?1
          ORDER BY t.occurred_on, t.txn_id, r.position",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let mut out: Vec<Answered> = Vec::new();
    for (txn_id, on, account_id, amount, merchant, kind, part_amount, goal_id, commitment_id) in parts {
        let (Some(on), Some(p)) = (parse_ymd_prefix(&on), part(&kind, part_amount, goal_id, commitment_id)) else { continue };
        if out.last().is_none_or(|a| a.answer.txn_id != txn_id) {
            out.push(Answered { answer: AnswerIn { txn_id, parts: Vec::new() }, on, account_id, amount, merchant });
        }
        out.last_mut().expect("just pushed").answer.parts.push(p);
    }
    Ok(out)
}

/// Removes the answer to `txn_id`. How many parts it had.
pub async fn clear_answer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM reserve_answers WHERE user_id = ? AND txn_id = ?").bind(user_id).bind(txn_id).execute(conn).await?.rows_affected())
}

/// What a part stores: a want's envelope, or a need's goal or bill (one of them).
fn names(p: &AnswerPart) -> (Option<&str>, Option<&str>) {
    match p.kind {
        AnswerKind::Want => (p.goal_id.as_deref(), None),
        AnswerKind::Need => (p.goal_id.as_deref(), if p.goal_id.is_some() { None } else { p.commitment_id.as_deref() }),
        _ => (None, None),
    }
}

/// The category the answer to `txn_id` replaced when it filed the row under Dates (Minor 1).
pub async fn filed_from(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT filed_from FROM reserve_answers WHERE txn_id = ? AND user_id = ? AND filed_from IS NOT NULL ORDER BY position LIMIT 1")
        .bind(txn_id)
        .bind(user_id)
        .fetch_optional(conn)
        .await
}

/// Files the row of `txn_id` under Dates unless it is locked ("Dates", O-4). The category it
/// replaced, to keep on the answer: `kept` when an earlier Dates answer already filed it, else what
/// the row was, or `None` when it was already Dates or is locked (nothing was filed).
pub async fn file_as_dates(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, kept: Option<String>) -> sqlx::Result<Option<String>> {
    let row: Option<(String, bool)> = sqlx::query_as("SELECT category, category_locked FROM transactions WHERE txn_id = ? AND user_id = ?")
        .bind(txn_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    let Some((category, locked)) = row else { return Ok(None) };
    if locked {
        return Ok(None);
    }
    if category == "dates" {
        return Ok(kept);
    }
    // Filed, not locked: "Was this one date?" lists unlocked Dates rows (as the jar files them).
    sqlx::query("UPDATE transactions SET category = 'dates' WHERE txn_id = ? AND user_id = ? AND category_locked = 0").bind(txn_id).bind(user_id).execute(&mut *conn).await?;
    Ok(Some(category))
}

/// Minor 1 (PF-I4): puts back the category the answer to `txn_id` replaced when it filed the row
/// under Dates, while the row is unlocked and still Dates. Read before the answer is replaced or
/// cleared. Rows filed before `filed_from` was kept have none and are left as they are.
pub async fn undo_dates_filing(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<()> {
    let Some(from) = filed_from(&mut *conn, user_id, txn_id).await? else { return Ok(()) };
    sqlx::query("UPDATE transactions SET category = ? WHERE txn_id = ? AND user_id = ? AND category_locked = 0 AND category = 'dates'")
        .bind(from)
        .bind(txn_id)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Replaces the answer to `txn_id` with `parts`, made at `now` (RFC 3339). Only the parts are kept:
/// the plan works out the draws (S2-R13). `filed_from` is the category a Dates filing replaced,
/// kept on the first part.
pub async fn write_answer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, parts: &[AnswerPart], filed_from: Option<&str>, now: &str) -> sqlx::Result<()> {
    // The credit a "Moved to HDFC" answer landed as stays paired while it is still that answer.
    let landed: Option<String> = sqlx::query_scalar("SELECT landed_txn_id FROM reserve_answers WHERE txn_id = ? AND user_id = ? AND landed_txn_id IS NOT NULL LIMIT 1")
        .bind(txn_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    let landed = landed.filter(|_| parts.iter().any(|p| p.kind == AnswerKind::MovedToSpending));
    clear_answer(conn, user_id, txn_id).await?;
    for (position, p) in parts.iter().enumerate() {
        let (goal_id, commitment_id) = names(p);
        sqlx::query(
            "INSERT INTO reserve_answers (answer_id, user_id, txn_id, kind, amount_paise, goal_id, commitment_id, position, created_at, landed_txn_id, filed_from)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(nanoid::nanoid!())
        .bind(user_id)
        .bind(txn_id)
        .bind(p.kind.as_str())
        .bind(p.amount_paise)
        .bind(goal_id)
        .bind(commitment_id)
        .bind(i64::try_from(position).unwrap_or(i64::MAX))
        .bind(now)
        .bind(if position == 0 { landed.as_deref() } else { None })
        .bind(if position == 0 { filed_from } else { None })
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// account, batch, window start, kind, amount, goal, commitment.
type BeforeRow = (String, String, String, String, i64, Option<String>, Option<String>, i64);

/// The answers about money that went before the window, one per batch, oldest first.
pub async fn load_before_answers(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<BeforeAnswerIn>> {
    let rows: Vec<BeforeRow> = sqlx::query_as(
        "SELECT account_id, batch_id, window_start, kind, amount_paise, goal_id, commitment_id, undated_paise FROM reserve_before_answers
          WHERE user_id = ? ORDER BY created_at, batch_id, position",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let mut out: Vec<(String, BeforeAnswerIn)> = Vec::new();
    for (account_id, batch, window_start, kind, amount, goal_id, commitment_id, undated_seen) in rows {
        let (Some(p), Some(window_start)) = (part(&kind, amount, goal_id, commitment_id), parse_ymd_prefix(&window_start)) else { continue };
        if out.last().is_none_or(|(b, _)| *b != batch) {
            out.push((batch, BeforeAnswerIn { account_id, window_start, parts: Vec::new(), undated_seen }));
        }
        out.last_mut().expect("just pushed").1.parts.push(p);
    }
    Ok(out.into_iter().map(|(_, a)| a).collect())
}

/// Adds an answer about money that went before the window starting `window_start` in `account_id`,
/// given when `undated` of the reserve's shortfall had no withdrawal to show for it (S2-R18).
pub async fn add_before_answer(conn: &mut SqliteConnection, user_id: &str, account_id: &str, window_start: Date, undated: i64, parts: &[AnswerPart], now: &str) -> sqlx::Result<()> {
    let batch = nanoid::nanoid!();
    for (position, p) in parts.iter().enumerate() {
        let (goal_id, commitment_id) = names(p);
        sqlx::query(
            "INSERT INTO reserve_before_answers (answer_id, user_id, account_id, batch_id, window_start, kind, amount_paise, goal_id, commitment_id, position, undated_paise, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(nanoid::nanoid!())
        .bind(user_id)
        .bind(account_id)
        .bind(&batch)
        .bind(window_start.to_string())
        .bind(p.kind.as_str())
        .bind(p.amount_paise)
        .bind(goal_id)
        .bind(commitment_id)
        .bind(i64::try_from(position).unwrap_or(i64::MAX))
        .bind(undated.max(0))
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Forgets every answer about money that went before the window in `account_id`.
pub async fn clear_before_answers(conn: &mut SqliteConnection, user_id: &str, account_id: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM reserve_before_answers WHERE user_id = ? AND account_id = ?").bind(user_id).bind(account_id).execute(conn).await?.rows_affected())
}

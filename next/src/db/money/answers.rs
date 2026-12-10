//! The reserve's questions and answers as stored: the ledger rows the questions are read from, what
//! the ledger already explains (moves, auto-postings), and the answers with their draws.

use std::collections::HashSet;

use sqlx::SqliteConnection;
use time::Date;

use crate::rules::{
    dates::parse_ymd_prefix,
    money::{
        input::Role,
        questions::{AnswerKind, AnswerPart, DrawOut, LedgerRow, StoredAnswer},
    },
};

/// txn id, day, direction, amount, account, account role, locked, category, merchant, narration.
type LedgerRowIn = (String, String, String, i64, String, String, bool, String, Option<String>, Option<String>);

/// Every row on one of the user's own accounts from `from` to `today`, oldest first. A locked
/// account's rows read as `Other`: a fixed deposit is never the reserve.
pub async fn load_ledger(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date) -> sqlx::Result<Vec<LedgerRow>> {
    let rows: Vec<LedgerRowIn> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.account_id, a.role, a.locked, t.category, t.merchant, t.raw_text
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
        .filter_map(|(txn_id, on, direction, amount, account_id, role, locked, category, merchant, raw)| {
            Some(LedgerRow {
                txn_id,
                account_id,
                role: if locked { Role::Other } else { Role::parse(&role) },
                on: parse_ymd_prefix(&on)?,
                amount,
                debit: direction == "debit",
                category,
                merchant,
                raw,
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
    pub answer: StoredAnswer,
    pub account_id: Option<String>,
    pub amount: i64,
    pub merchant: Option<String>,
}

/// txn id, day, account, amount, merchant (or narration), answer id, kind, amount, goal, commitment.
type PartRow = (String, String, Option<String>, i64, Option<String>, String, String, i64, Option<String>, Option<String>);
/// answer id, goal, commitment, due date, amount, refill.
type DrawRow = (String, Option<String>, Option<String>, Option<String>, i64, i64);

/// Every answer of the user, with the withdrawal it answers, in the withdrawals' order.
pub async fn load_answers(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<Answered>> {
    let parts: Vec<PartRow> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.account_id, t.amount_paise, COALESCE(NULLIF(TRIM(t.merchant), ''), t.raw_text),
                r.answer_id, r.kind, r.amount_paise, r.goal_id, r.commitment_id
           FROM reserve_answers r JOIN transactions t ON t.txn_id = r.txn_id
          WHERE r.user_id = ?1 AND t.user_id = ?1
          ORDER BY t.occurred_on, t.txn_id, r.position",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let draws: Vec<DrawRow> = sqlx::query_as(
        "SELECT d.answer_id, d.goal_id, d.commitment_id, d.due_on, d.amount_paise, d.refill_monthly_paise
           FROM answer_draws d JOIN reserve_answers r ON r.answer_id = d.answer_id
          WHERE r.user_id = ? ORDER BY d.rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out: Vec<Answered> = Vec::new();
    for (txn_id, on, account_id, amount, merchant, answer_id, kind, part_amount, goal_id, commitment_id) in parts {
        let Some(on) = parse_ymd_prefix(&on) else { continue };
        let Some(kind) = AnswerKind::parse(&kind) else { continue };
        if out.last().is_none_or(|a| a.answer.txn_id != txn_id) {
            out.push(Answered { answer: StoredAnswer { txn_id: txn_id.clone(), on, parts: Vec::new(), draws: Vec::new() }, account_id, amount, merchant });
        }
        let a = out.last_mut().expect("just pushed");
        a.answer.parts.push(AnswerPart { kind, amount_paise: part_amount, goal_id, commitment_id });
        a.answer.draws.extend(draws.iter().filter(|d| d.0 == answer_id).map(|(_, goal_id, commitment_id, due, amount, refill)| DrawOut {
            goal_id: goal_id.clone(),
            commitment_id: commitment_id.clone(),
            due_on: due.as_deref().and_then(parse_ymd_prefix),
            amount_paise: *amount,
            refill_monthly_paise: *refill,
        }));
    }
    Ok(out)
}

/// Removes the answer to `txn_id` (its draws go with it). How many parts it had.
pub async fn clear_answer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM reserve_answers WHERE user_id = ? AND txn_id = ?").bind(user_id).bind(txn_id).execute(conn).await?.rows_affected())
}

/// Replaces the answer to `txn_id` with `parts` and its `draws` (all kept with the first part),
/// dated `on` (the withdrawal's day) and made at `now` (RFC 3339).
pub async fn write_answer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, on: Date, parts: &[AnswerPart], draws: &[DrawOut], now: &str) -> sqlx::Result<()> {
    clear_answer(conn, user_id, txn_id).await?;
    let mut first: Option<String> = None;
    for (position, p) in parts.iter().enumerate() {
        let id = nanoid::nanoid!();
        let (goal_id, commitment_id) = match p.kind {
            AnswerKind::Want => (p.goal_id.as_deref(), None),
            AnswerKind::Need => (p.goal_id.as_deref(), if p.goal_id.is_some() { None } else { p.commitment_id.as_deref() }),
            _ => (None, None),
        };
        sqlx::query(
            "INSERT INTO reserve_answers (answer_id, user_id, txn_id, kind, amount_paise, goal_id, commitment_id, position, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(user_id)
        .bind(txn_id)
        .bind(p.kind.as_str())
        .bind(p.amount_paise)
        .bind(goal_id)
        .bind(commitment_id)
        .bind(i64::try_from(position).unwrap_or(i64::MAX))
        .bind(now)
        .execute(&mut *conn)
        .await?;
        first.get_or_insert(id);
    }
    let Some(answer_id) = first else { return Ok(()) };
    for d in draws {
        sqlx::query(
            "INSERT INTO answer_draws (draw_id, answer_id, goal_id, commitment_id, due_on, amount_paise, refill_monthly_paise, on_day, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(nanoid::nanoid!())
        .bind(&answer_id)
        .bind(d.goal_id.as_deref())
        .bind(d.commitment_id.as_deref())
        .bind(d.due_on.map(|d| d.to_string()))
        .bind(d.amount_paise)
        .bind(d.refill_monthly_paise)
        .bind(on.to_string())
        .bind(now)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

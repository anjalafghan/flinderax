//! Linking a kept date to the bank debits that paid for it (an advance and the dinner: one date can
//! have several; one debit pays for at most one date). Links live in `joy_history_txns`.

use serde::Serialize;
use sqlx::SqlitePool;

/// A debit of the asker's that could be what a date cost.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Candidate_ {
    pub txn_id: String,
    pub merchant: String,
    pub amount_paise: i64,
    pub day: String,
}

pub type TxnCandidate = Candidate_;

/// The asker's own debits from a month before the date (an advance, a booking) to three days after it, that no date has
/// claimed yet, closest in day then in amount first. Only their own: the partner's bank data is theirs.
pub async fn txn_candidates(db: &SqlitePool, user_id: &str, history_id: i64) -> sqlx::Result<Vec<TxnCandidate>> {
    sqlx::query_as(
        "SELECT t.txn_id, COALESCE(t.merchant, '') AS merchant, t.amount_paise, t.occurred_on AS day
           FROM joy_history h
           JOIN transactions t ON t.user_id = ?1 AND t.direction = 'debit'
          WHERE h.id = ?2
            AND julianday(t.occurred_on) BETWEEN julianday(date(COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime')) - 30
                                             AND julianday(date(COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime')) + 3
            AND t.txn_id NOT IN (SELECT txn_id FROM joy_history_txns)
          ORDER BY ABS(julianday(t.occurred_on) - julianday(date(COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime'))),
                   ABS(t.amount_paise - COALESCE(h.est_cost, 0)), t.txn_id
          LIMIT 8",
    )
    .bind(user_id)
    .bind(history_id)
    .fetch_all(db)
    .await
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinkOutcome {
    Linked,
    /// Not a debit of this person's.
    NoSuchTransaction,
    /// Already paying for another date.
    Taken,
    NoSuchDate,
}

/// Link `txn_id` to the date as one of its payments: the date's real cost becomes the sum of its
/// linked payments, and the transaction is labelled a date and locked so a later re-sort leaves it alone.
pub async fn link_txn(db: &SqlitePool, couple: &str, user_id: &str, history_id: i64, txn_id: &str) -> sqlx::Result<LinkOutcome> {
    let mut tx = db.begin().await?;
    let date: Option<i64> = sqlx::query_scalar("SELECT id FROM joy_history WHERE id = ? AND couple_id = ? AND outcome = 'did_it'")
        .bind(history_id)
        .bind(couple)
        .fetch_optional(&mut *tx)
        .await?;
    if date.is_none() {
        return Ok(LinkOutcome::NoSuchDate);
    }
    let is_debit: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM transactions WHERE txn_id = ? AND user_id = ? AND direction = 'debit')")
        .bind(txn_id)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if !is_debit {
        return Ok(LinkOutcome::NoSuchTransaction);
    }
    let taken: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM joy_history_txns WHERE txn_id = ? AND history_id <> ?)")
        .bind(txn_id)
        .bind(history_id)
        .fetch_one(&mut *tx)
        .await?;
    if taken {
        return Ok(LinkOutcome::Taken);
    }
    sqlx::query("INSERT OR IGNORE INTO joy_history_txns (history_id, txn_id) VALUES (?, ?)")
        .bind(history_id)
        .bind(txn_id)
        .execute(&mut *tx)
        .await?;
    set_cost_from_links(&mut tx, couple, history_id).await?;
    // Date travel stays date travel: both count for Dates.
    sqlx::query(
        "UPDATE transactions SET category = CASE WHEN category = 'date_travel' THEN 'date_travel' ELSE 'dates' END, category_locked = 1
          WHERE txn_id = ? AND user_id = ?",
    )
        .bind(txn_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(LinkOutcome::Linked)
}

/// The date's real cost: the sum of every payment linked to it (both partners' own).
async fn set_cost_from_links(tx: &mut sqlx::SqliteConnection, couple: &str, history_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE joy_history SET actual_cost = (
             SELECT SUM(t.amount_paise) FROM joy_history_txns l JOIN transactions t ON t.txn_id = l.txn_id WHERE l.history_id = ?1)
          WHERE id = ?1 AND couple_id = ?2 AND EXISTS (SELECT 1 FROM joy_history_txns WHERE history_id = ?1)",
    )
    .bind(history_id)
    .bind(couple)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Take a link off: one payment (`txn_id`), or all of the asker's on the date when none is named.
/// Each unlinked transaction is unlocked and sorted again later. Payments still linked set the cost;
/// with none left the date keeps the cost it had.
pub async fn unlink_txn(db: &SqlitePool, couple: &str, user_id: &str, history_id: i64, txn_id: Option<&str>) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let gone: Vec<String> = sqlx::query_scalar(
        "SELECT l.txn_id FROM joy_history_txns l
           JOIN joy_history h ON h.id = l.history_id AND h.couple_id = ?2
           JOIN transactions t ON t.txn_id = l.txn_id AND t.user_id = ?3
          WHERE l.history_id = ?1 AND (?4 IS NULL OR l.txn_id = ?4)",
    )
    .bind(history_id)
    .bind(couple)
    .bind(user_id)
    .bind(txn_id)
    .fetch_all(&mut *tx)
    .await?;
    if gone.is_empty() {
        return Ok(false);
    }
    for id in &gone {
        sqlx::query("DELETE FROM joy_history_txns WHERE history_id = ? AND txn_id = ?").bind(history_id).bind(id).execute(&mut *tx).await?;
        sqlx::query("UPDATE transactions SET category_locked = 0, category = 'uncategorized' WHERE txn_id = ?").bind(id).execute(&mut *tx).await?;
    }
    set_cost_from_links(&mut tx, couple, history_id).await?;
    tx.commit().await?;
    Ok(true)
}

/// For the Kept page: the asker's own linked transactions, by history id, oldest payment first.
pub async fn linked_txns(db: &SqlitePool, couple: &str, user_id: &str) -> sqlx::Result<Vec<(i64, TxnCandidate)>> {
    let rows: Vec<(i64, String, String, i64, String)> = sqlx::query_as(
        "SELECT h.id, t.txn_id, COALESCE(t.merchant, ''), t.amount_paise, t.occurred_on
           FROM joy_history h
           JOIN joy_history_txns l ON l.history_id = h.id
           JOIN transactions t ON t.txn_id = l.txn_id AND t.user_id = ?
          WHERE h.couple_id = ?
          ORDER BY h.id, t.occurred_on, t.txn_id",
    )
    .bind(user_id)
    .bind(couple)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(id, txn_id, merchant, amount_paise, day)| (id, TxnCandidate { txn_id, merchant, amount_paise, day })).collect())
}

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
/// claimed yet, closest in day first, then the place named on the slip, then what was spent once the
/// date had begun, then closest in amount. Only their own: the partner's bank data is theirs.
pub async fn txn_candidates(db: &SqlitePool, user_id: &str, history_id: i64, offset_minutes: i64) -> sqlx::Result<Vec<TxnCandidate>> {
    sqlx::query_as(
        "SELECT t.txn_id, COALESCE(t.merchant, '') AS merchant, t.amount_paise, t.occurred_on AS day
           FROM joy_history h
           LEFT JOIN joy_activities a ON a.id = h.activity_id
           JOIN transactions t ON t.user_id = ?1 AND t.direction = 'debit'
          WHERE h.id = ?2
            AND julianday(t.occurred_on) BETWEEN julianday(date(COALESCE(h.planned_at, h.picked_at) + ?3 * 60, 'unixepoch')) - 30
                                             AND julianday(date(COALESCE(h.planned_at, h.picked_at) + ?3 * 60, 'unixepoch')) + 3
            AND t.txn_id NOT IN (SELECT txn_id FROM joy_history_txns)
          ORDER BY ABS(julianday(t.occurred_on) - julianday(date(COALESCE(h.planned_at, h.picked_at) + ?3 * 60, 'unixepoch'))),
                   -- the place named on the slip, then what was spent once the date had begun
                   CASE WHEN t.merchant <> '' AND instr(upper(COALESCE(a.title, '')), upper(t.merchant)) > 0 THEN 0 ELSE 1 END,
                   CASE WHEN t.occurred_time >= strftime('%H:%M', h.planned_at - 3600 + ?3 * 60, 'unixepoch') THEN 0 ELSE 1 END,
                   ABS(t.amount_paise - COALESCE(h.est_cost, 0)), t.txn_id
          LIMIT 8",
    )
    .bind(user_id)
    .bind(history_id)
    .bind(offset_minutes)
    .fetch_all(db)
    .await
}

/// Kinds of spend that go out with a date: the meal, the ride, the flowers, the ice cream after.
/// Bills, rent, EMIs, investments and money to people stay where they are.
pub(crate) const DATE_KINDS: &[&str] =
    &["food", "transport", "entertainment", "shopping", "gifts", "uncategorized", "travel", "personal_care", "dates", "date_travel"];
/// Up to this much, a spend during a date is taken for part of it whatever the date was meant to cost.
const AUTO_LINK_FLOOR_PAISE: i64 = 300_000;
/// A spend over this many times the date's estimate is something else (a phone bought that day).
const AUTO_LINK_TIMES_ESTIMATE: i64 = 3;

/// A spend made during a planned date (that day, from an hour before it starts) of a going-out
/// kind and not out of proportion, is linked to the date: it counts for Dates, not personal
/// money, and sets what the date really cost. Spends with no time of day, locked ones and dates
/// sealed as a surprise for this person are left alone. Returns the date's title when linked.
/// The row is read again: the transfer matching may have re-filed it since it was inserted.
pub async fn auto_link_date(db: &mut sqlx::SqliteConnection, user_id: &str, txn_id: &str, offset_minutes: i64) -> sqlx::Result<Option<String>> {
    let txn: Option<(String, Option<String>, i64, String, bool)> = sqlx::query_as(
        "SELECT occurred_on, occurred_time, amount_paise, category, category_locked FROM transactions
          WHERE txn_id = ? AND user_id = ? AND direction = 'debit'",
    )
    .bind(txn_id)
    .bind(user_id)
    .fetch_optional(&mut *db)
    .await?;
    let Some((on, Some(at), amount, category, false)) = txn else { return Ok(None) };
    if !DATE_KINDS.contains(&category.as_str()) {
        return Ok(None);
    }
    let date: Option<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT h.id, h.couple_id, COALESCE(h.est_cost, 0), a.title FROM joy_history h
           JOIN couples c ON c.couple_id = h.couple_id JOIN joy_activities a ON a.id = h.activity_id
          WHERE (c.user_0 = ?1 OR c.user_1 = ?1) AND h.outcome = 'did_it' AND h.planned_at IS NOT NULL
            AND date(h.planned_at + ?4 * 60, 'unixepoch') = ?2
            AND strftime('%H:%M', h.planned_at - 3600 + ?4 * 60, 'unixepoch') <= ?3
            AND NOT (h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> CASE WHEN c.user_0 = ?1 THEN 0 ELSE 1 END)
          ORDER BY h.planned_at DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(&on)
    .bind(&at)
    .bind(offset_minutes)
    .fetch_optional(&mut *db)
    .await?;
    let Some((history_id, couple, est, title)) = date else { return Ok(None) };
    if amount > (est * AUTO_LINK_TIMES_ESTIMATE).max(AUTO_LINK_FLOOR_PAISE) {
        return Ok(None);
    }
    if category == "transport" {
        sqlx::query("UPDATE transactions SET category = 'date_travel' WHERE txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).execute(&mut *db).await?;
    }
    Ok((link_txn(&mut *db, &couple, user_id, history_id, txn_id).await? == LinkOutcome::Linked).then_some(title))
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
/// `db` must be a transaction its caller opened with `BEGIN IMMEDIATE` (it reads, then writes):
/// this is a savepoint of it, so a refusal leaves the caller's transaction as it was.
pub async fn link_txn(db: &mut sqlx::SqliteConnection, couple: &str, user_id: &str, history_id: i64, txn_id: &str) -> sqlx::Result<LinkOutcome> {
    // savepoint of the caller's immediate transaction (history::link, groups, ingest_text).
    let mut tx = sqlx::Connection::begin(db).await?;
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
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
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

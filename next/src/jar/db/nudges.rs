//! Gentle nudges: what is coming up, and how long since the last date.

use super::*;
use sqlx::SqlitePool;

// ── gentle nudges ─────────────────────────────────────────────────────────

/// Today and tomorrow as local "YYYY-MM-DD", plus today's weekday (0 = Sunday) and month.
pub fn local_today(today: time::Date) -> (String, String, u8, u8) {
    let tomorrow = today.next_day().unwrap_or(today);
    (today.to_string(), tomorrow.to_string(), today.weekday().number_days_from_sunday(), today.month() as u8)
}

/// Kept dates planned from now until the end of tomorrow (local), soonest first.
pub async fn upcoming(db: &SqlitePool, couple: &str, today: time::Date, offset_minutes: i64) -> sqlx::Result<Vec<HistoryRow>> {
    let cols = history_cols(offset_minutes);
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {cols} FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id
         WHERE h.couple_id = ? AND h.outcome = 'did_it' AND h.planned_at >= unixepoch() - 3 * 3600
           AND date(h.planned_at + ? * 60, 'unixepoch') <= date(?, '+1 day')
         ORDER BY h.planned_at, h.id"
    )))
    .bind(couple)
    .bind(offset_minutes)
    .bind(today.to_string())
    .fetch_all(db)
    .await
}

/// Is anything planned for later (beyond tomorrow too)?
pub async fn anything_planned(db: &SqlitePool, couple: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM joy_history WHERE couple_id = ? AND outcome = 'did_it' AND planned_at > unixepoch())",
    )
        .bind(couple)
        .fetch_one(db)
        .await
}

/// Whole days since our last date happened (its planned time if set, else when it was kept).
pub async fn days_since_last_date(db: &SqlitePool, couple: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT CAST((unixepoch() - MAX(COALESCE(planned_at, picked_at))) / 86400 AS INTEGER) FROM joy_history
         WHERE couple_id = ? AND outcome = 'did_it' AND COALESCE(planned_at, picked_at) <= unixepoch()",
    )
    .bind(couple)
    .fetch_one(db)
    .await
}


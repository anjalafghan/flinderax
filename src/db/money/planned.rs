//! Dates planned for later and not yet paid, as the engine holds them beside Safe to Spend.

use sqlx::SqliteConnection;
use time::Date;

use crate::{
    http::error::AppError,
    jar::couple::couple_of,
    rules::{dates::parse_ymd, money::input::PlannedDateIn},
};

/// Dates kept for `today` or later (their local day, under `offset_minutes`) whose cost is not yet
/// paid: the estimate, less what linked payments already paid, in paise. A surprise still sealed
/// from this user keeps its amount but not its name. (The old app compared with the instant now;
/// the engine has only the day, so a date later today still counts.)
pub async fn planned_dates(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<Vec<PlannedDateIn>, AppError> {
    let Some((couple, who)) = couple_of(&mut *conn, user_id).await? else { return Ok(Vec::new()) };
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT date(h.planned_at + ?4 * 60, 'unixepoch'),
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?2
                     THEN 'A surprise date' ELSE COALESCE(a.title, 'A date') END,
                MAX(h.est_cost
                    - CASE WHEN EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id) THEN COALESCE(h.actual_cost, 0) ELSE 0 END, 0)
           FROM joy_history h LEFT JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it'
            -- A cost typed by hand is the whole cost; linked payments (an advance, say) are part of it
            -- and already counted as spent, so only the rest is still held.
            AND (h.actual_cost IS NULL OR EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id))
            AND h.planned_at IS NOT NULL AND date(h.planned_at + ?4 * 60, 'unixepoch') >= ?3 AND h.est_cost > 0
          ORDER BY h.planned_at, h.id",
    )
    .bind(&couple)
    .bind(who as i64)
    .bind(today.to_string())
    .bind(offset_minutes)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().filter_map(|(day, label, amount)| Some(PlannedDateIn { date: parse_ymd(&day)?, label, amount })).collect())
}

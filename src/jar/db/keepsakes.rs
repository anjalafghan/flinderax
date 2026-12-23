//! 3D keepsakes made for one kept date (`joy_keepsakes`, `tools/keepsakes3d`). They belong to the
//! date, not to its slip, so an evening that never was a slip has one too. Nothing here can name a
//! date that is still a sealed surprise: the lists leave it out and `joy keepsake` refuses it.

use std::collections::HashMap;

use sqlx::{FromRow, SqliteConnection, SqlitePool};

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct KeepsakeRow {
    pub history_id: i64,
    /// The files' shared name, without an ending.
    pub file: String,
    pub name: String,
    pub open: String,
    pub close: String,
    pub width: i64,
    pub height: i64,
    pub moment: i64,
    pub turn: i64,
}

/// Every keepsake of the couple's dates that both may see, by date.
pub async fn of_couple(db: &SqlitePool, couple: &str) -> sqlx::Result<HashMap<i64, KeepsakeRow>> {
    let rows: Vec<KeepsakeRow> = sqlx::query_as(
        "SELECT k.history_id, k.file, k.name, k.open, k.close, k.width, k.height, k.moment, k.turn
           FROM joy_keepsakes k JOIN joy_history h ON h.id = k.history_id
          WHERE h.couple_id = ? AND h.outcome = 'did_it' AND (h.surprise = 0 OR h.revealed = 1)",
    )
    .bind(couple)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.history_id, r)).collect())
}

/// The file name of one date's keepsake whatever its state, for removing it with the date.
pub async fn file_of(db: &SqlitePool, couple: &str, history_id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT k.file FROM joy_keepsakes k JOIN joy_history h ON h.id = k.history_id WHERE h.couple_id = ? AND k.history_id = ?")
        .bind(couple)
        .bind(history_id)
        .fetch_optional(db)
        .await
}

/// The couple whose date this file is for; `None` when it is not that date's keepsake, or the date is
/// a surprise not yet revealed (the signed public link has no login to ask).
pub async fn couple_of(db: &SqlitePool, history_id: i64, file: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT h.couple_id FROM joy_keepsakes k JOIN joy_history h ON h.id = k.history_id
          WHERE k.history_id = ? AND k.file = ? AND (h.surprise = 0 OR h.revealed = 1)",
    )
    .bind(history_id)
    .bind(file)
    .fetch_optional(db)
    .await
}

/// A kept date that a keepsake can be made for.
#[derive(Debug, Clone, PartialEq, Eq, FromRow, serde::Serialize)]
pub struct Makeable {
    pub id: i64,
    pub title: String,
    /// "2026-11-24"
    pub day: String,
    pub made: bool,
}

/// Dates that have happened and hide nothing, newest first.
pub async fn makeable(conn: &mut SqliteConnection, offset_minutes: i64) -> sqlx::Result<Vec<Makeable>> {
    sqlx::query_as(
        "SELECT h.id, a.title, date(COALESCE(h.planned_at, h.picked_at) + ? * 60, 'unixepoch') AS day,
                EXISTS (SELECT 1 FROM joy_keepsakes k WHERE k.history_id = h.id) AS made
           FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.outcome = 'did_it' AND (h.surprise = 0 OR h.revealed = 1) AND COALESCE(h.planned_at, h.picked_at) <= unixepoch()
          ORDER BY COALESCE(h.planned_at, h.picked_at) DESC, h.id DESC",
    )
    .bind(offset_minutes)
    .fetch_all(conn)
    .await
}

/// The couple of a date a keepsake may be put on (kept, and not a sealed surprise).
pub async fn couple_to_make_for(conn: &mut SqliteConnection, history_id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT couple_id FROM joy_history WHERE id = ? AND outcome = 'did_it' AND (surprise = 0 OR revealed = 1)")
        .bind(history_id)
        .fetch_optional(conn)
        .await
}

/// Puts the keepsake on its date and answers the file name it replaced.
pub async fn put(conn: &mut SqliteConnection, k: &KeepsakeRow) -> sqlx::Result<Option<String>> {
    let old: Option<String> = sqlx::query_scalar("SELECT file FROM joy_keepsakes WHERE history_id = ?").bind(k.history_id).fetch_optional(&mut *conn).await?;
    sqlx::query(
        "INSERT INTO joy_keepsakes (history_id, file, name, open, close, width, height, moment, turn) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (history_id) DO UPDATE SET file = excluded.file, name = excluded.name, open = excluded.open, close = excluded.close,
            width = excluded.width, height = excluded.height, moment = excluded.moment, turn = excluded.turn, made_at = unixepoch()",
    )
    .bind(k.history_id)
    .bind(&k.file)
    .bind(&k.name)
    .bind(&k.open)
    .bind(&k.close)
    .bind(k.width)
    .bind(k.height)
    .bind(k.moment)
    .bind(k.turn)
    .execute(conn)
    .await?;
    Ok(old)
}

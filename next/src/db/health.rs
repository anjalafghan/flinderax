//! Health's SQL: every query filters by the caller's `user_id`.

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    health::{Kind, MarkIn},
};

pub async fn marks(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<MarkIn>> {
    let rows: Vec<(String, String, String, Option<i64>)> = sqlx::query_as("SELECT mark_id, kind, measured_on, value_x10 FROM health_marks WHERE user_id = ?").bind(user_id).fetch_all(conn).await?;
    Ok(rows.into_iter().filter_map(|(id, kind, on, value_x10)| Some(MarkIn { id, kind: Kind::parse(&kind)?, on: parse_ymd_prefix(&on)?, value_x10 })).collect())
}

pub struct NewMark<'a> {
    pub kind: &'a str,
    pub on: Date,
    pub value_x10: Option<i64>,
    pub note: &'a str,
}

pub async fn add(conn: &mut SqliteConnection, user_id: &str, id: &str, m: &NewMark<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO health_marks (mark_id, user_id, kind, measured_on, value_x10, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(user_id)
        .bind(m.kind)
        .bind(m.on.to_string())
        .bind(m.value_x10)
        .bind(m.note)
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Whether a reading of the caller's was deleted.
pub async fn delete(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query("DELETE FROM health_marks WHERE user_id = ? AND mark_id = ?").bind(user_id).bind(id).execute(conn).await?.rows_affected() == 1)
}

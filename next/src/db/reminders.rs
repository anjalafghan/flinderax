//! The reminders feed link (`reminder_feeds`): one secret token per person.

use sqlx::SqliteConnection;

/// The person's token, made (as `fresh`) on first use.
pub async fn token_for(conn: &mut SqliteConnection, user_id: &str, fresh: &str, created_at: &str) -> sqlx::Result<String> {
    sqlx::query("INSERT INTO reminder_feeds (user_id, token, created_at) VALUES (?, ?, ?) ON CONFLICT(user_id) DO NOTHING")
        .bind(user_id)
        .bind(fresh)
        .bind(created_at)
        .execute(&mut *conn)
        .await?;
    sqlx::query_scalar("SELECT token FROM reminder_feeds WHERE user_id = ?").bind(user_id).fetch_one(conn).await
}

/// Replaces the person's token with `fresh` (making the row when there is none): the old link stops
/// working at once.
pub async fn replace_token(conn: &mut SqliteConnection, user_id: &str, fresh: &str, created_at: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO reminder_feeds (user_id, token, created_at) VALUES (?, ?, ?) ON CONFLICT(user_id) DO UPDATE SET token = excluded.token")
        .bind(user_id)
        .bind(fresh)
        .bind(created_at)
        .execute(conn)
        .await?;
    Ok(())
}

/// Whose feed `token` is.
pub async fn owner_of(conn: &mut SqliteConnection, token: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT user_id FROM reminder_feeds WHERE token = ?").bind(token).fetch_optional(conn).await
}

/// The person's dates of people not archived, for the feed.
pub async fn person_dates(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<crate::rules::reminders::PersonDate>> {
    let rows: Vec<(String, String, String, i64, i64)> = sqlx::query_as(
        "SELECT d.date_id, d.kind, p.circle, d.month, d.day FROM person_dates d JOIN people p ON p.person_id = d.person_id
         WHERE d.user_id = ? AND p.user_id = d.user_id AND p.archived = 0 ORDER BY d.date_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(date_id, kind, circle, month, day)| {
            Some(crate::rules::reminders::PersonDate { date_id, kind, circle, month: u8::try_from(month).ok()?, day: u8::try_from(day).ok()? })
        })
        .collect())
}

/// The person's cards with a due day, for the feed.
pub async fn card_dues(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<crate::rules::reminders::CardDue>> {
    let rows: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT card_id, card_name, due_day FROM cards WHERE user_id = ? AND due_day IS NOT NULL ORDER BY card_id").bind(user_id).fetch_all(conn).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(card_id, name, due)| Some(crate::rules::reminders::CardDue { card_id, name, due_day: u8::try_from(due).ok()? }))
        .collect())
}

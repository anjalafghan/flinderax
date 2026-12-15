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

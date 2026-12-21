//! The `users` table: sign-in lookups, sign-ups and the session check.

use sqlx::SqlitePool;

/// What a sign-in needs about one person.
pub struct Login {
    pub user_id: String,
    pub password_hash: String,
    pub role: String,
    pub token_version: i64,
}

/// The person called exactly `name` (names are matched as stored, as the old app did).
pub async fn by_name(db: &SqlitePool, name: &str) -> sqlx::Result<Option<Login>> {
    let row: Option<(String, String, String, i64)> =
        sqlx::query_as("SELECT user_id, user_password, user_role, token_version FROM users WHERE user_name = ?").bind(name).fetch_optional(db).await?;
    Ok(row.map(|(user_id, password_hash, role, token_version)| Login { user_id, password_hash, role, token_version }))
}

/// Adds a person. A taken name is a unique violation, for the caller to answer.
pub async fn insert(db: &SqlitePool, user_id: &str, name: &str, password_hash: &str, role: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES (?, ?, ?, ?)")
        .bind(user_id)
        .bind(name)
        .bind(password_hash)
        .bind(role)
        .execute(db)
        .await?;
    Ok(())
}

/// The current role and token version, or `None` once the account is gone.
pub async fn role_and_version(db: &SqlitePool, user_id: &str) -> sqlx::Result<Option<(String, i64)>> {
    sqlx::query_as("SELECT user_role, token_version FROM users WHERE user_id = ?").bind(user_id).fetch_optional(db).await
}

/// Name and role, for `GET /api/me`.
pub async fn profile(db: &SqlitePool, user_id: &str) -> sqlx::Result<Option<(String, String)>> {
    sqlx::query_as("SELECT user_name, user_role FROM users WHERE user_id = ?").bind(user_id).fetch_optional(db).await
}

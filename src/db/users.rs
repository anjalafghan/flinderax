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

/// The sign-in facts for one person by id (the password route checks the current password).
pub async fn by_id(db: &SqlitePool, user_id: &str) -> sqlx::Result<Option<Login>> {
    let row: Option<(String, String, String, i64)> =
        sqlx::query_as("SELECT user_id, user_password, user_role, token_version FROM users WHERE user_id = ?").bind(user_id).fetch_optional(db).await?;
    Ok(row.map(|(user_id, password_hash, role, token_version)| Login { user_id, password_hash, role, token_version }))
}

/// Stores a new password hash, ends every older session and turns off every connector token of
/// this person, all in one transaction: returns the new token version.
pub async fn set_password(db: &SqlitePool, user_id: &str, password_hash: &str, now: &str) -> sqlx::Result<Option<i64>> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let version: Option<i64> = sqlx::query_scalar("UPDATE users SET user_password = ?, token_version = token_version + 1 WHERE user_id = ? RETURNING token_version")
        .bind(password_hash)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
    if version.is_some() {
        super::tokens::revoke_all_in(&mut tx, user_id, now).await?;
    }
    tx.commit().await?;
    Ok(version)
}

/// Ends every session of this person (their tokens carry the old version), turns off every
/// connector token of theirs and forgets the devices that get their notifications (a lost phone must
/// stop hearing about them), in one transaction: returns the new version.
pub async fn bump_token_version(db: &SqlitePool, user_id: &str, now: &str) -> sqlx::Result<Option<i64>> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let version: Option<i64> =
        sqlx::query_scalar("UPDATE users SET token_version = token_version + 1 WHERE user_id = ? RETURNING token_version").bind(user_id).fetch_optional(&mut *tx).await?;
    if version.is_some() {
        super::tokens::revoke_all_in(&mut tx, user_id, now).await?;
        sqlx::query("DELETE FROM push_subscriptions WHERE user_id = ?").bind(user_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(version)
}

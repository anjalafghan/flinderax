//! Scoped API tokens (`api_tokens`) and their audit log (`audit_log`). A token is stored only as
//! `hex(sha256(token))`, the old app's hashing, so tokens imported from it keep working. Every time
//! is `…Z` text from the app's clock, compared as text.

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::jar::common::hex;

/// How a token is stored and looked up.
pub fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// A live token: (token id, user id, the user's role, scopes as JSON).
pub type LiveToken = (String, String, String, String);

/// The live token whose hash is `hash` at `now` (not revoked, not expired), with its user's role.
pub async fn live(db: &SqlitePool, hash: &str, now: &str) -> sqlx::Result<Option<LiveToken>> {
    sqlx::query_as(
        "SELECT t.id, t.user_id, u.user_role, t.scopes FROM api_tokens t
           JOIN users u ON u.user_id = t.user_id
          WHERE t.token_hash = ? AND t.revoked_at IS NULL AND (t.expires_at IS NULL OR t.expires_at > ?)",
    )
    .bind(hash)
    .bind(now)
    .fetch_optional(db)
    .await
}

/// Records that token `id` was used at `now`.
pub async fn touch(db: &SqlitePool, id: &str, now: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?").bind(now).bind(id).execute(db).await?;
    Ok(())
}

/// One row of the audit log: a write (or a refused write) by a token, by route template.
pub struct AuditRow<'a> {
    pub token_id: &'a str,
    pub user_id: &'a str,
    pub method: &'a str,
    pub route: &'a str,
    pub status: u16,
    pub created_at: &'a str,
}

/// Writes an audit row; its id. A write is recorded with status 0 before it runs (so a write is
/// never left unrecorded) and given its answer's status by [`audit_status`] once it has one.
pub async fn audit(db: &SqlitePool, row: &AuditRow<'_>) -> sqlx::Result<i64> {
    let done = sqlx::query("INSERT INTO audit_log (token_id, user_id, method, route, status, created_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(row.token_id)
        .bind(row.user_id)
        .bind(row.method)
        .bind(row.route)
        .bind(i64::from(row.status))
        .bind(row.created_at)
        .execute(db)
        .await?;
    Ok(done.last_insert_rowid())
}

/// Sets the answer's status on audit row `id` (written by [`audit`] before the write ran).
pub async fn audit_status(db: &SqlitePool, id: i64, status: u16) -> sqlx::Result<()> {
    sqlx::query("UPDATE audit_log SET status = ? WHERE id = ?").bind(i64::from(status)).bind(id).execute(db).await?;
    Ok(())
}

/// A new token row.
pub struct NewToken<'a> {
    pub id: &'a str,
    pub user_id: &'a str,
    pub name: &'a str,
    pub hash: &'a str,
    pub scopes_json: &'a str,
    pub created_at: &'a str,
    pub expires_at: Option<&'a str>,
}

pub async fn insert(db: &SqlitePool, t: &NewToken<'_>) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(t.id)
        .bind(t.user_id)
        .bind(t.name)
        .bind(t.hash)
        .bind(t.scopes_json)
        .bind(t.created_at)
        .bind(t.expires_at)
        .execute(db)
        .await?;
    Ok(())
}

/// A token as its owner sees it: (id, name, scopes JSON, created, last used, expires, revoked).
pub type TokenRow = (String, String, String, String, Option<String>, Option<String>, Option<String>);

/// `user_id`'s tokens, newest first. Never the hash.
pub async fn list(db: &SqlitePool, user_id: &str) -> sqlx::Result<Vec<TokenRow>> {
    sqlx::query_as(
        "SELECT id, name, scopes, created_at, last_used_at, expires_at, revoked_at
           FROM api_tokens WHERE user_id = ? ORDER BY created_at DESC, id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Revokes `user_id`'s live token `id` at `now`; false when there is no such live token of theirs.
pub async fn revoke(db: &SqlitePool, user_id: &str, id: &str, now: &str) -> sqlx::Result<bool> {
    let done = sqlx::query("UPDATE api_tokens SET revoked_at = ? WHERE id = ? AND user_id = ? AND revoked_at IS NULL")
        .bind(now)
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// Revokes every live token of `user_id` at `now`, inside the caller's transaction (a password
/// change or "sign out everywhere" must end connector tokens too).
pub async fn revoke_all_in(tx: &mut sqlx::SqliteConnection, user_id: &str, now: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE api_tokens SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL").bind(now).bind(user_id).execute(&mut *tx).await?;
    Ok(())
}

/// An audit row as its owner sees it: (id, token id, method, route, status, created).
pub type AuditLine = (i64, String, String, String, i64, String);

/// `user_id`'s newest 200 audit rows.
pub async fn audit_list(db: &SqlitePool, user_id: &str) -> sqlx::Result<Vec<AuditLine>> {
    sqlx::query_as(
        "SELECT id, token_id, method, route, status, created_at FROM audit_log
          WHERE user_id = ? ORDER BY created_at DESC, id DESC LIMIT 200",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashing_matches_the_old_app() {
        // sha256("abc"), lower-case hex: the old `api_tokens::hash_token`.
        assert_eq!(hash_token("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

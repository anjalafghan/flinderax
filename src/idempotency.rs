//! `Idempotency-Key` on a POST: do it once, answer the same every time. Applies to every
//! authenticated route, so any money-changing request can be retried safely (an offline queue, a
//! double tap, a phone that never heard back). Only successful answers are remembered, so a refused
//! request can be fixed and sent again under the same key. Keys are per person and forgotten after a week.

use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{handlers::common::AppError, models::AppState};

const MAX_KEY: usize = 100;
const KEEP_DAYS: i64 = 7;

/// Forgets keys older than a week. Run by the daily housekeeping, not on every request.
pub async fn prune(db: &sqlx::SqlitePool) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM idempotency_keys WHERE created_at < datetime('now', ?)").bind(format!("-{KEEP_DAYS} days")).execute(db).await?;
    Ok(())
}

pub async fn layer(State(state): State<AppState>, request: Request, next: Next) -> Result<Response, AppError> {
    let key = request.headers().get("idempotency-key").and_then(|v| v.to_str().ok()).map(str::trim).filter(|k| !k.is_empty()).map(String::from);
    let user = request.extensions().get::<(String, String)>().map(|(u, _)| u.clone());
    let (Some(key), Some(user), true) = (key, user, request.method() == Method::POST) else {
        return Ok(next.run(request).await);
    };
    if key.len() > MAX_KEY {
        return Err(crate::handlers::common::bad_request("Idempotency-Key is too long"));
    }

    let claimed = claim(&state.db, &user, &key).await?;
    if !claimed {
        let (status, body): (i64, String) = sqlx::query_as("SELECT status, body FROM idempotency_keys WHERE user_id = ? AND key = ?").bind(&user).bind(&key).fetch_one(&state.db).await?;
        if status == 0 {
            return Err(AppError(StatusCode::CONFLICT, "That request is still being handled. Try again in a moment.".into()));
        }
        let mut res = (StatusCode::from_u16(status as u16).unwrap_or(StatusCode::OK), [(axum::http::header::CONTENT_TYPE, "application/json")], body).into_response();
        res.headers_mut().insert("idempotent-replay", HeaderValue::from_static("true"));
        return Ok(res);
    }

    // The request runs to the end and its answer is recorded in a task of its own: a phone that
    // drops off the network (or the request timeout) must not leave the key claimed but unanswered,
    // or every retry would be refused until the key expires.
    let db = state.db.clone();
    let task = tokio::spawn(async move {
        let response = next.run(request).await;
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if parts.status.is_success() {
            sqlx::query("UPDATE idempotency_keys SET status = ?, body = ? WHERE user_id = ? AND key = ?")
                .bind(i64::from(parts.status.as_u16()))
                .bind(String::from_utf8_lossy(&bytes).into_owned())
                .bind(&user)
                .bind(&key)
                .execute(&db)
                .await?;
        } else {
            // Not remembered: let the same key try again once the problem is fixed.
            forget(&db, &user, &key).await?;
        }
        Ok::<_, AppError>(Response::from_parts(parts, Body::from(bytes)))
    });
    task.await.map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

/// A claim left unanswered this long belongs to a request that never finished (the server
/// restarted mid-request): a retry may take it over. Longer than the request timeout.
const STALE_SECS: i64 = 120;

/// Claims `key` for this request: a new key, or one whose earlier request died before answering.
async fn claim(db: &sqlx::SqlitePool, user: &str, key: &str) -> sqlx::Result<bool> {
    if sqlx::query("INSERT OR IGNORE INTO idempotency_keys (user_id, key) VALUES (?, ?)").bind(user).bind(key).execute(db).await?.rows_affected() == 1 {
        return Ok(true);
    }
    let taken = sqlx::query(
        "UPDATE idempotency_keys SET created_at = CURRENT_TIMESTAMP
          WHERE user_id = ? AND key = ? AND status = 0 AND created_at < datetime('now', ?)",
    )
    .bind(user)
    .bind(key)
    .bind(format!("-{STALE_SECS} seconds"))
    .execute(db)
    .await?;
    Ok(taken.rows_affected() == 1)
}

async fn forget(db: &sqlx::SqlitePool, user: &str, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM idempotency_keys WHERE user_id = ? AND key = ?").bind(user).bind(key).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db_with_user() -> sqlx::SqlitePool {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
        db
    }

    async fn age(db: &sqlx::SqlitePool, modifier: &str) {
        sqlx::query("UPDATE idempotency_keys SET created_at = datetime('now', ?)").bind(modifier).execute(db).await.unwrap();
    }

    #[tokio::test]
    async fn a_key_is_claimed_once_while_its_request_is_running() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k").await.unwrap());
        assert!(!claim(&db, "u", "k").await.unwrap(), "a second claim while the first runs is refused");
        assert!(claim(&db, "u", "other").await.unwrap(), "another key is free");
    }

    #[tokio::test]
    async fn an_unanswered_claim_is_taken_over_only_once_it_is_stale() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k").await.unwrap());
        age(&db, &format!("-{} seconds", STALE_SECS - 30)).await;
        assert!(!claim(&db, "u", "k").await.unwrap(), "still within the request timeout");
        age(&db, &format!("-{} seconds", STALE_SECS + 30)).await;
        assert!(claim(&db, "u", "k").await.unwrap(), "a request that never answered gives its key up");
        assert!(!claim(&db, "u", "k").await.unwrap(), "the takeover is a fresh claim");
    }

    #[tokio::test]
    async fn an_answered_key_is_never_taken_over_however_old() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k").await.unwrap());
        sqlx::query("UPDATE idempotency_keys SET status = 200, body = '{}'").execute(&db).await.unwrap();
        age(&db, "-1 day").await;
        assert!(!claim(&db, "u", "k").await.unwrap());
    }

    #[tokio::test]
    async fn forget_frees_the_key_and_prune_drops_only_old_ones() {
        let db = db_with_user().await;
        claim(&db, "u", "k").await.unwrap();
        forget(&db, "u", "k").await.unwrap();
        assert!(claim(&db, "u", "k").await.unwrap(), "a failed request's key can be used again");

        claim(&db, "u", "new").await.unwrap();
        sqlx::query("UPDATE idempotency_keys SET created_at = datetime('now', '-8 days') WHERE key = 'k'").execute(&db).await.unwrap();
        prune(&db).await.unwrap();
        let left: Vec<String> = sqlx::query_scalar("SELECT key FROM idempotency_keys").fetch_all(&db).await.unwrap();
        assert_eq!(left, ["new"]);
    }
}

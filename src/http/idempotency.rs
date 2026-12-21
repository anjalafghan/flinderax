//! `Idempotency-Key` on a POST: do it once, answer the same every time (ported from
//! `/src/idempotency.rs`). Applies to every authenticated route, so any money-changing request can
//! be retried safely (an offline queue, a double tap, a phone that never heard back). Only
//! successful answers are remembered, so a refused request can be fixed and sent again under the
//! same key. Keys are per person and forgotten after a week.
//!
//! `created_at` is `…Z` text, so every comparison is against `strftime('%Y-%m-%dT%H:%M:%SZ', …)`,
//! never `datetime(…)` (whose `' '` sorts before `'T'`). "Now" is the app's clock (`AppState::now`),
//! passed in as `…Z` text.

use axum::{
    body::{Body, to_bytes},
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::SqlitePool;

use time::OffsetDateTime;

use crate::{
    http::error::{AppError, bad_request, internal},
    state::AppState,
    time::to_rfc3339,
};

const MAX_KEY: usize = 100;
const KEEP_DAYS: i64 = 7;
/// A claim left unanswered this long belongs to a request that never finished (the server
/// restarted mid-request): a retry may take it over. Longer than the request timeout.
const STALE_SECS: i64 = 120;

/// Put on a response (`Extension(NoReplay)`) whose body must never be stored: one that hands out a
/// secret, such as a new hook key. The request is still done once; a repeat of it answers 409
/// instead of the stored answer.
#[derive(Clone, Copy, Debug)]
pub struct NoReplay;

/// What a repeat of a `NoReplay` request answers.
fn not_replayed() -> String {
    serde_json::json!({
        "code": "conflict",
        "message": "That was already done, and its answer is not kept. Send it again without the same Idempotency-Key to do it again.",
        "field": null,
    })
    .to_string()
}

/// Forgets keys older than a week at `now`. Run once a day by `http::housekeeping`, not on every
/// request. A week is far past both the 2-minute in-flight window and any client's retry, so no
/// claim still running and no answer still worth replaying is dropped.
pub async fn prune(db: &SqlitePool, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM idempotency_keys WHERE created_at < strftime('%Y-%m-%dT%H:%M:%SZ', ?, ?)")
        .bind(to_rfc3339(now))
        .bind(format!("-{KEEP_DAYS} days"))
        .execute(db)
        .await?;
    Ok(())
}

/// The middleware. Runs inside the auth layer, so it knows whose key it is.
pub async fn layer(State(state): State<AppState>, request: Request, next: Next) -> Result<Response, AppError> {
    let key = request.headers().get("idempotency-key").and_then(|v| v.to_str().ok()).map(str::trim).filter(|k| !k.is_empty()).map(String::from);
    let user = request.extensions().get::<(String, String)>().map(|(u, _)| u.clone());
    let (Some(key), Some(user), true) = (key, user, request.method() == Method::POST) else {
        return Ok(next.run(request).await);
    };
    if key.len() > MAX_KEY {
        return Err(bad_request("Idempotency-Key is too long"));
    }

    if !claim(&state.db, &user, &key, state.now()).await? {
        let (status, body): (i64, String) =
            sqlx::query_as("SELECT status, body FROM idempotency_keys WHERE user_id = ? AND key = ?").bind(&user).bind(&key).fetch_one(&state.db).await?;
        if status == 0 {
            return Err(AppError(StatusCode::CONFLICT, "That request is still being handled. Try again in a moment.".into()));
        }
        let status = u16::try_from(status).ok().and_then(|s| StatusCode::from_u16(s).ok()).unwrap_or(StatusCode::OK);
        let mut res = (status, [(header::CONTENT_TYPE, "application/json")], body).into_response();
        res.headers_mut().insert("idempotent-replay", HeaderValue::from_static("true"));
        return Ok(res);
    }

    // The request runs to the end and its answer is recorded in a task of its own: a phone that
    // drops off the network (or the request timeout) must not leave the key claimed but unanswered,
    // or every retry would be refused until the key went stale.
    let db = state.db.clone();
    let task = tokio::spawn(async move {
        let response = next.run(request).await;
        let (parts, body) = response.into_parts();
        let bytes = to_bytes(body, usize::MAX).await.map_err(internal)?;
        if parts.status.is_success() {
            let (status, body) = match parts.extensions.get::<NoReplay>() {
                Some(_) => (StatusCode::CONFLICT, not_replayed()),
                None => (parts.status, String::from_utf8_lossy(&bytes).into_owned()),
            };
            sqlx::query("UPDATE idempotency_keys SET status = ?, body = ? WHERE user_id = ? AND key = ?")
                .bind(i64::from(status.as_u16()))
                .bind(body)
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
    task.await.map_err(internal)?
}

/// Claims `key` for this request at `now`: a new key, or one whose earlier request died before answering.
pub async fn claim(db: &SqlitePool, user: &str, key: &str, now: OffsetDateTime) -> sqlx::Result<bool> {
    let now = to_rfc3339(now);
    let inserted = sqlx::query("INSERT OR IGNORE INTO idempotency_keys (user_id, key, created_at) VALUES (?, ?, ?)").bind(user).bind(key).bind(&now).execute(db).await?;
    if inserted.rows_affected() == 1 {
        return Ok(true);
    }
    let taken = sqlx::query(
        "UPDATE idempotency_keys SET created_at = ?
          WHERE user_id = ? AND key = ? AND status = 0 AND created_at < strftime('%Y-%m-%dT%H:%M:%SZ', ?, ?)",
    )
    .bind(&now)
    .bind(user)
    .bind(key)
    .bind(&now)
    .bind(format!("-{STALE_SECS} seconds"))
    .execute(db)
    .await?;
    Ok(taken.rows_affected() == 1)
}

async fn forget(db: &SqlitePool, user: &str, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM idempotency_keys WHERE user_id = ? AND key = ?").bind(user).bind(key).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> OffsetDateTime {
        crate::time::now_utc()
    }

    async fn db_with_user() -> SqlitePool {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
        db
    }

    async fn age(db: &SqlitePool, modifier: &str) {
        sqlx::query("UPDATE idempotency_keys SET created_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', ?)").bind(modifier).execute(db).await.unwrap();
    }

    #[tokio::test]
    async fn a_key_is_claimed_once_while_its_request_is_running() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k", now()).await.unwrap());
        assert!(!claim(&db, "u", "k", now()).await.unwrap(), "a second claim while the first runs is refused");
        assert!(claim(&db, "u", "other", now()).await.unwrap(), "another key is free");
    }

    #[tokio::test]
    async fn an_unanswered_claim_is_taken_over_only_once_it_is_stale() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k", now()).await.unwrap());
        age(&db, &format!("-{} seconds", STALE_SECS - 30)).await;
        assert!(!claim(&db, "u", "k", now()).await.unwrap(), "still within the request timeout");
        age(&db, &format!("-{} seconds", STALE_SECS + 30)).await;
        // Same day: with `datetime('now', …)` against `…Z` text this claim would never look stale.
        assert!(claim(&db, "u", "k", now()).await.unwrap(), "a request that never answered gives its key up");
        assert!(!claim(&db, "u", "k", now()).await.unwrap(), "the takeover is a fresh claim");
        let at: String = sqlx::query_scalar("SELECT created_at FROM idempotency_keys").fetch_one(&db).await.unwrap();
        assert!(at.ends_with('Z') && at.contains('T'), "the takeover writes …Z text: {at}");
    }

    #[tokio::test]
    async fn an_answered_key_is_never_taken_over_however_old() {
        let db = db_with_user().await;
        assert!(claim(&db, "u", "k", now()).await.unwrap());
        sqlx::query("UPDATE idempotency_keys SET status = 200, body = '{}'").execute(&db).await.unwrap();
        age(&db, "-1 day").await;
        assert!(!claim(&db, "u", "k", now()).await.unwrap());
    }

    #[tokio::test]
    async fn forget_frees_the_key_and_prune_drops_only_old_ones() {
        let db = db_with_user().await;
        claim(&db, "u", "k", now()).await.unwrap();
        forget(&db, "u", "k").await.unwrap();
        assert!(claim(&db, "u", "k", now()).await.unwrap(), "a failed request's key can be used again");

        claim(&db, "u", "new", now()).await.unwrap();
        claim(&db, "u", "six-days", now()).await.unwrap();
        sqlx::query("UPDATE idempotency_keys SET created_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-8 days') WHERE key = 'k'").execute(&db).await.unwrap();
        sqlx::query("UPDATE idempotency_keys SET created_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-6 days') WHERE key = 'six-days'").execute(&db).await.unwrap();
        prune(&db, now()).await.unwrap();
        let left: Vec<String> = sqlx::query_scalar("SELECT key FROM idempotency_keys ORDER BY key").fetch_all(&db).await.unwrap();
        assert_eq!(left, ["new", "six-days"]);
    }
}

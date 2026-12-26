//! The daily housekeeping: once a day, and it forgets old idempotency keys.

use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

use axum::{Router, http::{Method, StatusCode}};
use joy::{
    http::{build_router_with, housekeeping},
    state::AppState,
};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{COUNTER, TestApp};

/// A clock the test can move: unix seconds in an atomic.
fn movable_clock(at: OffsetDateTime) -> (Arc<AtomicI64>, joy::state::Clock) {
    let secs = Arc::new(AtomicI64::new(at.unix_timestamp()));
    let read = secs.clone();
    (secs, Arc::new(move || OffsetDateTime::from_unix_timestamp(read.load(Ordering::SeqCst)).unwrap()))
}

async fn old_keys(t: &TestApp) -> Vec<String> {
    sqlx::query_scalar("SELECT key FROM idempotency_keys WHERE key IN ('old', 'recent', 'running') ORDER BY key").fetch_all(&t.db).await.unwrap()
}

#[tokio::test]
async fn housekeeping_runs_once_a_day_and_prunes_keys() {
    let db = joy::test_support::db().await;
    // 20:00 UTC is 01:30 the next day in IST.
    let (secs, clock) = movable_clock(datetime!(2026-12-14 20:00:00 UTC));
    let mut state = AppState::for_tests(db.clone());
    state.clock = clock;
    let t = TestApp { app: build_router_with(state, Router::new()), db };
    let s = t.sign_up(&format!("house{}", COUNTER.fetch_add(1, Ordering::Relaxed))).await;
    t.exec(&format!(
        "INSERT INTO idempotency_keys (user_id, key, created_at, status, body) VALUES
           ('{u}', 'old', '2026-12-06T20:00:00Z', 200, '{{}}'),
           ('{u}', 'recent', '2026-12-12T20:00:00Z', 200, '{{}}'),
           ('{u}', 'running', '2026-12-14T19:59:30Z', 0, '')",
        u = s.user_id
    ))
    .await;

    let auth = s.bearer();
    assert_eq!(t.call(Method::GET, "/api/me", &[("authorization", &auth)], None).await.status, StatusCode::OK);
    for _ in 0..200 {
        if old_keys(&t).await.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(old_keys(&t).await, ["recent", "running"], "an 8-day-old key goes; a recent answer and a claim in flight stay");

    // A key that is old tomorrow goes on the next local day, not on the next request.
    t.exec("UPDATE idempotency_keys SET created_at = '2026-12-01T00:00:00Z' WHERE key = 'recent'").await;
    assert_eq!(t.call(Method::GET, "/api/me", &[("authorization", &auth)], None).await.status, StatusCode::OK);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(old_keys(&t).await, ["recent", "running"], "the same day: not run again");
    secs.fetch_add(24 * 3600, Ordering::SeqCst);
    assert_eq!(t.call(Method::GET, "/api/me", &[("authorization", &auth)], None).await.status, StatusCode::OK);
    for _ in 0..200 {
        if old_keys(&t).await.len() == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(old_keys(&t).await, ["running"], "the next day runs it again");
}

#[tokio::test]
async fn the_daily_guard_is_shared_by_clones_of_the_state() {
    let db = joy::test_support::db().await;
    let state = AppState::for_tests(db).at(datetime!(2026-12-14 06:00:00 UTC));
    let (a, b) = (state.clone(), state.clone());
    assert!(housekeeping::claim(&a), "the first call of the day claims it");
    assert!(!housekeeping::claim(&b), "a clone sees the same day already claimed");
}

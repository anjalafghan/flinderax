//! Daily housekeeping (idempotency prune, the on-volume copy) and the internal backup routes that
//! `scripts/pull-backup.sh` calls (money-first cutover, Task 10, D11).

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use axum::{Router, http::{Method, StatusCode}};
use joy_next::{
    http::{build_router_with, housekeeping},
    state::AppState,
};
use time::{OffsetDateTime, macros::datetime};

use crate::common::{COUNTER, TestApp};

const SECRET: &str = "backup-secret-for-tests";

/// A folder of its own under the system temp dir, emptied first.
fn temp_dir(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("joy-next-backup-{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A clock the test can move: unix seconds in an atomic.
fn movable_clock(at: OffsetDateTime) -> (Arc<AtomicI64>, joy_next::state::Clock) {
    let secs = Arc::new(AtomicI64::new(at.unix_timestamp()));
    let read = secs.clone();
    (secs, Arc::new(move || OffsetDateTime::from_unix_timestamp(read.load(Ordering::SeqCst)).unwrap()))
}

/// An app over a database FILE (`live.db` in a folder of its own beside `dir`): `VACUUM INTO`
/// from an in-memory database would write into memory, not to disk.
async fn file_app(dir: &Path, tweak: impl FnOnce(AppState) -> AppState) -> TestApp {
    let live = dir.with_extension("live");
    std::fs::create_dir_all(&live).unwrap();
    let db = joy_next::test_support::file_db(&live.join("live.db")).await;
    let state = tweak(AppState::for_tests(db.clone()));
    TestApp { app: build_router_with(state, Router::new()), db }
}

async fn app_in(dir: &Path, clock: joy_next::state::Clock, token: Option<&str>) -> TestApp {
    let dir = dir.to_path_buf();
    let token = token.map(str::to_string);
    file_app(&dir.clone(), move |mut s: AppState| {
        s.backup_dir = Some(dir.as_path().into());
        s.backup_run_token = token.map(Into::into);
        s.clock = clock;
        s
    })
    .await
}

fn cleanup(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(dir.with_extension("live"));
}

fn copies(dir: &Path, prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && n.ends_with(".db"))
        .collect();
    out.sort();
    out
}

/// Waits (up to 10 s) for the spawned housekeeping to leave `n` `next-*.db` copies.
async fn wait_for_copies(dir: &Path, n: usize) -> Vec<String> {
    for _ in 0..200 {
        let now = copies(dir, "next-");
        if now.len() == n {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    copies(dir, "next-")
}

#[tokio::test]
async fn housekeeping_runs_once_a_day_and_prunes_keys() {
    let dir = temp_dir("daily");
    // 20:00 UTC is 01:30 the next day in IST: the copy is named by the local day.
    let (secs, clock) = movable_clock(datetime!(2026-12-14 20:00:00 UTC));
    let t = app_in(&dir, clock, None).await;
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
    for _ in 0..2 {
        assert_eq!(t.call(Method::GET, "/api/me", &[("authorization", &auth)], None).await.status, StatusCode::OK);
    }
    assert_eq!(wait_for_copies(&dir, 1).await, ["next-2026-12-15.db"], "two requests the same day make one copy");
    // The prune runs before the copy, so it is done by now.
    let left: Vec<String> = sqlx::query_scalar("SELECT key FROM idempotency_keys WHERE key IN ('old', 'recent', 'running') ORDER BY key").fetch_all(&t.db).await.unwrap();
    assert_eq!(left, ["recent", "running"], "an 8-day-old key goes; a recent answer and a claim in flight stay");

    secs.fetch_add(24 * 3600, Ordering::SeqCst);
    assert_eq!(t.call(Method::GET, "/api/me", &[("authorization", &auth)], None).await.status, StatusCode::OK);
    assert_eq!(wait_for_copies(&dir, 2).await, ["next-2026-12-15.db", "next-2026-12-16.db"], "the next day makes a second");
    cleanup(&dir);
}

#[tokio::test]
async fn the_daily_guard_is_shared_by_clones_of_the_state() {
    let dir = temp_dir("clones");
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let t = app_in(&dir, clock.clone(), None).await;
    let mut state = AppState::for_tests(t.db.clone());
    state.backup_dir = Some(dir.as_path().into());
    state.clock = clock;
    let (a, b) = (state.clone(), state.clone());
    assert!(housekeeping::claim(&a), "the first call of the day claims it");
    assert!(!housekeeping::claim(&b), "a clone sees the same day already claimed");
    cleanup(&dir);
}

#[tokio::test]
async fn daily_backup_keeps_seven_and_never_touches_old_app_backups() {
    let dir = temp_dir("keep");
    for d in 1..=9 {
        std::fs::write(dir.join(format!("next-2026-11-0{d}.db")), b"x").unwrap();
    }
    std::fs::write(dir.join("joy-2026-11-01.db"), b"x").unwrap();
    std::fs::write(dir.join("joy-2026-11-02.db"), b"x").unwrap();
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let t = app_in(&dir, clock, None).await;
    let mut state = AppState::for_tests(t.db.clone()).at(datetime!(2026-12-14 06:00:00 UTC));
    state.backup_dir = Some(dir.as_path().into());
    housekeeping::daily_once(state).await;

    let next = copies(&dir, "next-");
    assert_eq!(next.len(), 7, "{next:?}");
    assert_eq!(next.last().map(String::as_str), Some("next-2026-12-14.db"), "today's copy is kept");
    assert_eq!(next.first().map(String::as_str), Some("next-2026-11-04.db"), "the oldest go first");
    assert_eq!(copies(&dir, "joy-"), ["joy-2026-11-01.db", "joy-2026-11-02.db"], "the old app's copies are not ours to prune");
    assert!(dir.join("notes.txt").exists());
    assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")), "no temp file is left");
    cleanup(&dir);
}

#[tokio::test]
async fn a_backup_opens_and_matches() {
    let dir = temp_dir("match");
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let t = app_in(&dir, clock, None).await;
    let s = t.sign_up(&format!("copy{}", COUNTER.fetch_add(1, Ordering::Relaxed))).await;
    for i in 0..3 {
        t.exec(&format!(
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, source, dedupe_key)
             VALUES ('t{i}', '{u}', '2026-12-1{i}', 'debit', 10000, 'CAFE EXAMPLE', 'manual', 'k{i}')",
            u = s.user_id
        ))
        .await;
    }
    let mut state = AppState::for_tests(t.db.clone()).at(datetime!(2026-12-14 06:00:00 UTC));
    state.backup_dir = Some(dir.as_path().into());
    housekeeping::daily_once(state).await;

    let file = dir.join("next-2026-12-14.db");
    let copy = sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&file).read_only(true)).await.unwrap();
    let check: String = sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&copy).await.unwrap();
    assert_eq!(check, "ok");
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transactions").fetch_one(&copy).await.unwrap();
    assert_eq!(n, t.scalar("SELECT COUNT(*) FROM transactions").await);
    assert_eq!(n, 3);
    copy.close().await;
    cleanup(&dir);
}

#[tokio::test]
async fn backup_run_needs_the_token() {
    let dir = temp_dir("run");
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let unset = app_in(&dir, clock.clone(), None).await;
    let r = unset.call(Method::POST, "/api/internal/backup/run", &[("authorization", &format!("Bearer {SECRET}"))], None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "no secret set: the route does not exist");

    let t = app_in(&dir, clock, Some(SECRET)).await;
    assert_eq!(t.call(Method::POST, "/api/internal/backup/run", &[], None).await.status, StatusCode::UNAUTHORIZED);
    let wrong = t.call(Method::POST, "/api/internal/backup/run", &[("authorization", "Bearer not-the-secret")], None).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);

    // A signed-in session is not the secret.
    let s = t.sign_up(&format!("intl{}", COUNTER.fetch_add(1, Ordering::Relaxed))).await;
    let session = t.call(Method::POST, "/api/internal/backup/run", &[("authorization", &s.bearer())], None).await;
    assert_eq!(session.status, StatusCode::UNAUTHORIZED);
    let cookie = t.call(Method::POST, "/api/internal/backup/run", &[("cookie", &s.cookie), ("x-joy", "1")], None).await;
    assert_eq!(cookie.status, StatusCode::UNAUTHORIZED);

    let right = t.call(Method::POST, "/api/internal/backup/run", &[("authorization", &format!("Bearer {SECRET}"))], None).await;
    assert_eq!(right.status, StatusCode::OK);
    assert!(right.text.as_bytes().starts_with(b"SQLite format 3\0"), "a SQLite file");
    assert_eq!(right.headers.get("cache-control").and_then(|v| v.to_str().ok()), Some("no-store"));
    assert!(copies(&dir, "").iter().all(|n| !n.starts_with("pull-")), "the pulled snapshot leaves no file behind");
    assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("pull-")));

    let errors = t.call(Method::POST, "/api/internal/errors?days=7", &[("authorization", &format!("Bearer {SECRET}"))], None).await;
    assert_eq!((errors.status, errors.json.clone()), (StatusCode::OK, serde_json::json!([])), "{}", errors.text);
    cleanup(&dir);
}

#[tokio::test]
async fn error_counts_cover_the_last_days_newest_first() {
    let dir = temp_dir("errors");
    let (_, clock) = movable_clock(datetime!(2026-12-14 20:00:00 UTC)); // 15 Dec in IST
    let t = app_in(&dir, clock, Some(SECRET)).await;
    t.exec(
        "INSERT INTO server_errors (day, route, status, count) VALUES
           ('2026-12-15', '/api/plan', 500, 2), ('2026-12-09', '/api/plan', 500, 1), ('2026-12-08', '/api/old', 500, 4)",
    )
    .await;
    let auth = format!("Bearer {SECRET}");
    let r = t.call(Method::POST, "/api/internal/errors?days=7", &[("authorization", &auth)], None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let days: Vec<&str> = r.json.as_array().unwrap().iter().map(|row| row["day"].as_str().unwrap()).collect();
    assert_eq!(days, ["2026-12-15", "2026-12-09"], "seven local days, today included");
    assert_eq!(r.json[0]["count"], 2);
    assert_eq!(r.json[0]["route"], "/api/plan");
    let r = t.call(Method::POST, "/api/internal/errors", &[("authorization", &auth)], None).await;
    assert_eq!(r.json.as_array().unwrap().len(), 2, "the default is seven days");
    cleanup(&dir);
}

#[tokio::test]
async fn photo_names_cannot_escape_the_folder() {
    let dir = temp_dir("photos");
    let photos = dir.join("joy-photos");
    std::fs::create_dir_all(&photos).unwrap();
    std::fs::write(photos.join("12-00000000000000aa.jpg"), b"jpeg bytes").unwrap();
    std::fs::write(dir.join("joy.db"), b"secret").unwrap();
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let photos_root = photos.clone();
    let backups = dir.join("backups-next");
    let t = file_app(&dir, move |mut s: AppState| {
        s.backup_dir = Some(backups.as_path().into());
        s.backup_run_token = Some(SECRET.into());
        s.photos_dir = photos_root.as_path().into();
        s.clock = clock;
        s
    })
    .await;
    let auth = format!("Bearer {SECRET}");

    assert_eq!(t.call(Method::POST, "/api/internal/backup/photos", &[], None).await.status, StatusCode::UNAUTHORIZED);
    let list = t.call(Method::POST, "/api/internal/backup/photos", &[("authorization", &auth)], None).await;
    assert_eq!((list.status, list.json.clone()), (StatusCode::OK, serde_json::json!([{"name": "12-00000000000000aa.jpg", "size": 10}])));

    let one = t.call(Method::POST, "/api/internal/backup/photos/12-00000000000000aa.jpg", &[("authorization", &auth)], None).await;
    assert_eq!((one.status, one.text.as_str()), (StatusCode::OK, "jpeg bytes"));
    for name in ["..%2Fjoy.db", "%2E%2E%2Fjoy.db", ".hidden", "..%5Cjoy.db", "missing.jpg"] {
        let r = t.call(Method::POST, &format!("/api/internal/backup/photos/{name}"), &[("authorization", &auth)], None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{name}: {}", r.text);
        assert_ne!(r.text, "secret");
    }
    let wrong = t.call(Method::POST, "/api/internal/backup/photos/12-00000000000000aa.jpg", &[("authorization", "Bearer nope")], None).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    cleanup(&dir);
}

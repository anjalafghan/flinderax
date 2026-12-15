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

// ---------- fix round 1: photos in couple folders, links, leftovers, backoff ----------

const COUPLE: &str = "Cpl_example-01";

/// An app whose photos folder holds one photo in a couple folder and one loose file, with a
/// secret file beside the photos folder for escapes to aim at.
async fn photo_app(dir: &Path) -> TestApp {
    let photos = dir.join("joy-photos");
    std::fs::create_dir_all(photos.join(COUPLE)).unwrap();
    std::fs::write(photos.join(COUPLE).join("12-00000000000000bb.jpg"), b"couple photo").unwrap();
    std::fs::write(photos.join(COUPLE).join("12-00000000000000bb.jpg.t.jpg"), b"thumb").unwrap();
    std::fs::write(dir.join("joy.db"), b"secret").unwrap();
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let backups = dir.join("backups-next");
    file_app(dir, move |mut s: AppState| {
        s.backup_dir = Some(backups.as_path().into());
        s.backup_run_token = Some(SECRET.into());
        s.photos_dir = photos.as_path().into();
        s.clock = clock;
        s
    })
    .await
}

#[tokio::test]
async fn a_photo_in_a_couple_folder_is_listed_and_served() {
    let dir = temp_dir("couple");
    let t = photo_app(&dir).await;
    let auth = format!("Bearer {SECRET}");
    let list = t.call(Method::POST, "/api/internal/backup/photos", &[("authorization", &auth)], None).await;
    assert_eq!(
        (list.status, list.json.clone()),
        (
            StatusCode::OK,
            serde_json::json!([
                {"name": format!("{COUPLE}~12-00000000000000bb.jpg"), "size": 12},
                {"name": format!("{COUPLE}~12-00000000000000bb.jpg.t.jpg"), "size": 5},
            ])
        )
    );
    for row in list.json.as_array().unwrap() {
        let name = row["name"].as_str().unwrap();
        assert!(!name.contains('/') && !name.contains(".."), "a flat name: {name}");
    }
    let one = t.call(Method::POST, &format!("/api/internal/backup/photos/{COUPLE}~12-00000000000000bb.jpg"), &[("authorization", &auth)], None).await;
    assert_eq!((one.status, one.text.as_str()), (StatusCode::OK, "couple photo"));
    cleanup(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn photo_names_with_dots_absolute_paths_or_links_are_refused() {
    let dir = temp_dir("links");
    let t = photo_app(&dir).await;
    let photos = dir.join("joy-photos");
    std::os::unix::fs::symlink(dir.join("joy.db"), photos.join(COUPLE).join("link.jpg")).unwrap();
    std::os::unix::fs::symlink(dir.join("joy.db"), photos.join("loose-link.jpg")).unwrap();
    std::os::unix::fs::symlink(photos.join(COUPLE), photos.join("LinkedCouple")).unwrap();
    let auth = format!("Bearer {SECRET}");

    let list = t.call(Method::POST, "/api/internal/backup/photos", &[("authorization", &auth)], None).await;
    let names: Vec<&str> = list.json.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert!(names.iter().all(|n| !n.contains("link") && !n.contains("Linked")), "links are never listed: {names:?}");

    for name in [
        format!("{COUPLE}~link.jpg"),
        "loose-link.jpg".to_string(),
        "LinkedCouple~12-00000000000000bb.jpg".to_string(),
        "..~joy.db".to_string(),
        format!("{COUPLE}~..%2F..%2Fjoy.db"),
        format!("{COUPLE}~.."),
        format!("{COUPLE}%2F12-00000000000000bb.jpg"),
        format!("{COUPLE}~sub~12-00000000000000bb.jpg"),
        "%2Fetc%2Fpasswd".to_string(),
        format!("%2F{COUPLE}~12-00000000000000bb.jpg"),
        "~12-00000000000000bb.jpg".to_string(),
        format!("{COUPLE}~"),
        ".hidden~x.jpg".to_string(),
    ] {
        let r = t.call(Method::POST, &format!("/api/internal/backup/photos/{name}"), &[("authorization", &auth)], None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{name}: {}", r.text);
        assert_ne!(r.text, "secret");
    }
    cleanup(&dir);
}

/// `next/scripts/pull-backup.sh` against a real server: the database and the couple's photos land
/// in the destination under their flat names. Skipped where `curl`, `sqlite3` or `python3` is missing.
#[tokio::test]
async fn the_pull_script_fetches_the_database_and_the_photos() {
    let have = |tool: &str| std::process::Command::new("sh").arg("-c").arg(format!("command -v {tool}")).output().is_ok_and(|o| o.status.success());
    if !["curl", "sqlite3", "python3", "bash"].iter().all(|t| have(t)) {
        eprintln!("skipped: curl, sqlite3, python3 and bash are needed");
        return;
    }
    let dir = temp_dir("pull");
    let t = photo_app(&dir).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(axum::serve(listener, t.app.clone().into_make_service_with_connect_info::<std::net::SocketAddr>()).into_future());
    let dest = dir.join("pulled");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/pull-backup.sh");
    let out = tokio::process::Command::new("bash")
        .arg(script)
        .arg(&dest)
        .env("JOY_URL", format!("http://{addr}"))
        .env("BACKUP_RUN_TOKEN", SECRET)
        .output()
        .await
        .unwrap();
    server.abort();
    assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let photo = std::fs::read(dest.join("photos").join(format!("{COUPLE}~12-00000000000000bb.jpg"))).unwrap();
    assert_eq!(photo, b"couple photo");
    let dbs: Vec<String> = std::fs::read_dir(dest.join("db")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(dbs.len() == 1 && dbs[0].starts_with("next-") && dbs[0].ends_with(".db"), "{dbs:?}");
    cleanup(&dir);
}

#[tokio::test]
async fn leftover_temp_files_older_than_an_hour_are_removed() {
    let dir = temp_dir("leftovers");
    let old = std::time::SystemTime::now() - Duration::from_secs(2 * 3600);
    for name in ["next-2026-11-01.db.tmp", "pull-1-00000000000000aa.tmp"] {
        let f = std::fs::File::create(dir.join(name)).unwrap();
        f.set_modified(old).unwrap();
    }
    std::fs::write(dir.join("pull-2-00000000000000bb.tmp"), b"a pull still running").unwrap();
    std::fs::File::create(dir.join("other.tmp")).unwrap().set_modified(old).unwrap();
    let (_, clock) = movable_clock(datetime!(2026-12-14 06:00:00 UTC));
    let t = app_in(&dir, clock, None).await;
    let mut state = AppState::for_tests(t.db.clone()).at(datetime!(2026-12-14 06:00:00 UTC));
    state.backup_dir = Some(dir.as_path().into());
    housekeeping::daily_once(state).await;
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["next-2026-12-14.db", "other.tmp", "pull-2-00000000000000bb.tmp"]);
    cleanup(&dir);
}

#[tokio::test]
async fn a_failing_copy_is_retried_at_most_once_an_hour() {
    let dir = temp_dir("failing");
    // The backup folder is a file: every copy fails.
    let not_a_dir = dir.join("backups-next");
    std::fs::write(&not_a_dir, b"x").unwrap();
    let (secs, clock) = movable_clock(datetime!(2026-12-14 04:00:00 UTC));
    let t = app_in(&dir, clock.clone(), None).await;
    let mut state = AppState::for_tests(t.db.clone());
    state.backup_dir = Some(not_a_dir.as_path().into());
    state.clock = clock;

    let mut runs = 0;
    for _ in 0..5 {
        runs += usize::from(housekeeping::daily_once(state.clone()).await);
        secs.fetch_add(60, Ordering::SeqCst);
    }
    assert_eq!(runs, 1, "five requests within the hour after a failure: one attempt");
    secs.fetch_add(3600, Ordering::SeqCst);
    for _ in 0..5 {
        runs += usize::from(housekeeping::daily_once(state.clone()).await);
    }
    assert_eq!(runs, 2, "an hour later: one more attempt");
    // A new local day starts afresh.
    secs.fetch_add(24 * 3600, Ordering::SeqCst);
    assert!(housekeeping::daily_once(state.clone()).await);
    cleanup(&dir);
}

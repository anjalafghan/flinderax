//! The two one-off commands `joy snapshot <path>` and `joy errors [--days N]`, run on the server
//! with `fly ssh console` by the owner's backup job (`scripts/pull-backup.sh`). They open the
//! database named by `DATABASE_URL` (else `JOY_DB_FILE`) on their own: no server, no secrets
//! needed, no migrations, and no database is ever created.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use sqlx::{
    Connection, SqliteConnection,
    sqlite::SqliteConnectOptions,
};
use time::Date;

/// Days of error counts that can be asked for.
pub const MAX_ERROR_DAYS: i64 = 30;

/// The database URL a command uses: `DATABASE_URL`, else `sqlite://<JOY_DB_FILE>`.
pub fn database_url(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<String> {
    get("DATABASE_URL")
        .or_else(|| get("JOY_DB_FILE").map(|f| format!("sqlite://{f}")))
        .context("neither DATABASE_URL nor JOY_DB_FILE is set")
}

/// An existing database file, opened as the server opens it (WAL), never created.
pub(crate) async fn open_existing(database_url: &str) -> anyhow::Result<SqliteConnection> {
    let options = crate::db::sqlite_options(database_url)?.create_if_missing(false);
    let file = options.get_filename().to_path_buf();
    if !file.is_file() {
        bail!("no database file at {}", file.display());
    }
    Ok(SqliteConnection::connect_with(&options).await?)
}

/// A consistent copy of the live database at `out` (`VACUUM INTO`, taken while the app keeps
/// serving), checked with `PRAGMA integrity_check` and fsynced. It is written under a `.part`
/// name and renamed last, so a file at `out` is always a whole, checked copy.
pub async fn snapshot(database_url: &str, out: &Path) -> anyhow::Result<()> {
    let part = PathBuf::from(format!("{}.part", out.display()));
    let result = write_snapshot(database_url, &part, out).await;
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// A path with symlinks and `..` resolved, even when the file itself does not exist yet (its
/// folder is resolved and the name kept).
fn resolved(path: &Path) -> PathBuf {
    if let Ok(p) = std::fs::canonicalize(path) {
        return p;
    }
    let name = path.file_name().map(PathBuf::from).unwrap_or_default();
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::canonicalize(dir).map(|d| d.join(&name)).unwrap_or_else(|_| path.to_path_buf())
}

/// Refuses an `out` (or `out.part`) that is the live database or its `-wal` / `-shm` file: the
/// copy would be written over, or deleted as a leftover, the database being copied.
fn refuse_live_file(live: &Path, part: &Path, out: &Path) -> anyhow::Result<()> {
    let name = live.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let live = resolved(live);
    let guarded: Vec<PathBuf> = ["", "-wal", "-shm"].iter().map(|suffix| live.with_file_name(format!("{name}{suffix}"))).collect();
    for target in [resolved(out), resolved(part)] {
        if guarded.contains(&target) {
            bail!("refusing to write the snapshot over the live database file {}", target.display());
        }
    }
    Ok(())
}

async fn write_snapshot(database_url: &str, part: &Path, out: &Path) -> anyhow::Result<()> {
    let live_file = crate::db::sqlite_options(database_url)?.get_filename().to_path_buf();
    refuse_live_file(&live_file, part, out)?;
    let mut live = open_existing(database_url).await?;
    // SQLite refuses to write over a file, so a leftover goes first.
    match std::fs::remove_file(part) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).context("clearing an old .part file"),
        _ => {}
    }
    // The path is the caller's own argument, quoted as an SQL string literal.
    let quoted = part.to_string_lossy().replace('\'', "''");
    sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{quoted}'"))).execute(&mut live).await.context("VACUUM INTO failed")?;
    live.close().await?;

    let options = SqliteConnectOptions::new().filename(part).create_if_missing(false).read_only(true);
    let mut copy = SqliteConnection::connect_with(&options).await.context("opening the copy")?;
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check").fetch_all(&mut copy).await?;
    copy.close().await?;
    if rows != ["ok"] {
        bail!("the copy failed integrity_check: {}", rows.join("; "));
    }
    std::fs::File::open(part)?.sync_all()?;
    std::fs::rename(part, out).context("moving the copy into place")?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// One day's count of one route's server errors.
#[derive(Debug, PartialEq, sqlx::FromRow)]
pub struct ErrorCount {
    pub day: String,
    pub route: String,
    pub status: i64,
    pub count: i64,
}

impl ErrorCount {
    /// `  2026-12-15  500  x2  /api/route/{id}`
    pub fn line(&self) -> String {
        format!("  {}  {}  x{}  {}", self.day, self.status, self.count, self.route)
    }
}

/// The counts of the last `days` local days (1 to 30), `today` included, newest first.
pub async fn errors(database_url: &str, days: i64, today: Date) -> anyhow::Result<Vec<ErrorCount>> {
    if !(1..=MAX_ERROR_DAYS).contains(&days) {
        bail!("--days must be from 1 to {MAX_ERROR_DAYS}");
    }
    let mut db = open_existing(database_url).await?;
    let from = today - time::Duration::days(days - 1);
    let rows = sqlx::query_as::<_, ErrorCount>("SELECT day, route, status, count FROM server_errors WHERE day >= ? ORDER BY day DESC, count DESC, route")
        .bind(from.to_string())
        .fetch_all(&mut db)
        .await?;
    db.close().await?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("joy-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_database_comes_from_database_url_else_the_db_file() {
        let get = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        assert_eq!(database_url(get(&[("DATABASE_URL", "sqlite:///a.db"), ("JOY_DB_FILE", "/b.db")])).unwrap(), "sqlite:///a.db");
        assert_eq!(database_url(get(&[("JOY_DB_FILE", "/data/next.db")])).unwrap(), "sqlite:///data/next.db");
        assert!(database_url(get(&[])).is_err());
    }

    #[tokio::test]
    async fn a_snapshot_is_a_whole_checked_copy_and_replaces_an_old_one() {
        let dir = scratch("snap");
        let live = dir.join("live.db");
        drop(crate::test_support::file_db(&live).await);
        let url = format!("sqlite://{}?mode=rwc", live.display());
        let out = dir.join("copy.db");
        std::fs::write(&out, b"an older copy").unwrap();
        std::fs::write(dir.join("copy.db.part"), b"half a file").unwrap();
        snapshot(&url, &out).await.unwrap();
        assert!(std::fs::read(&out).unwrap().starts_with(b"SQLite format 3\0"));
        assert!(!dir.join("copy.db.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_snapshot_never_overwrites_the_live_database_or_its_wal() {
        let dir = scratch("selfsnap");
        let live = dir.join("live.db");
        drop(crate::test_support::file_db(&live).await);
        let url = format!("sqlite://{}?mode=rwc", live.display());
        let before = std::fs::read(&live).unwrap();
        // The database itself, through a `..` detour and through a symlink, and its -wal / -shm.
        let detour = dir.join("sub/../live.db");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let link = dir.join("link.db");
        std::os::unix::fs::symlink(&live, &link).unwrap();
        for out in [live.clone(), detour, link, dir.join("live.db-wal"), dir.join("live.db-shm")] {
            let err = snapshot(&url, &out).await.unwrap_err().to_string();
            assert!(err.contains("refusing"), "{}: {err}", out.display());
        }
        assert_eq!(std::fs::read(&live).unwrap(), before, "the live database is untouched");
        snapshot(&url, &dir.join("fine.db")).await.unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_part_file_that_is_the_live_database_is_refused() {
        let dir = scratch("partlive");
        let live = dir.join("live.db");
        std::fs::write(&live, b"x").unwrap();
        // out = `live` without its `.part`, so out.part is the live file.
        assert!(refuse_live_file(&live, &live, &dir.join("live")).is_err());
        assert!(refuse_live_file(&live, &dir.join("copy.db.part"), &dir.join("copy.db")).is_ok());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_missing_database_is_an_error_and_is_never_created() {
        let dir = scratch("missing");
        let url = format!("sqlite://{}?mode=rwc", dir.join("none.db").display());
        assert!(snapshot(&url, &dir.join("out.db")).await.is_err());
        assert!(errors(&url, 7, time::macros::date!(2026 - 12 - 15)).await.is_err());
        assert!(!dir.join("none.db").exists(), "nothing was created");
        assert!(!dir.join("out.db").exists() && !dir.join("out.db.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn errors_lists_the_window_newest_first() {
        let dir = scratch("errors");
        let live = dir.join("live.db");
        let pool = crate::test_support::file_db(&live).await;
        for (day, route, count) in [("2026-12-15", "/api/a/{id}", 2), ("2026-12-15", "/api/b", 5), ("2026-12-09", "/api/old", 1), ("2026-12-10", "/api/edge", 1)] {
            sqlx::query("INSERT INTO server_errors (day, route, status, count) VALUES (?, ?, 500, ?)").bind(day).bind(route).bind(count).execute(&pool).await.unwrap();
        }
        pool.close().await;
        let url = format!("sqlite://{}", live.display());
        let rows = errors(&url, 7, time::macros::date!(2026 - 12 - 16)).await.unwrap();
        let lines: Vec<String> = rows.iter().map(ErrorCount::line).collect();
        assert_eq!(lines, ["  2026-12-15  500  x5  /api/b", "  2026-12-15  500  x2  /api/a/{id}", "  2026-12-10  500  x1  /api/edge"]);
        assert!(errors(&url, 0, time::macros::date!(2026 - 12 - 16)).await.is_err());
        assert!(errors(&url, 31, time::macros::date!(2026 - 12 - 16)).await.is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

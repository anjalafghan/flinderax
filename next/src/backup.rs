//! Backups (ported from the old app's `src/backup.rs`, money-first cutover D11). A daily copy of the
//! database on the volume, `next-YYYY-MM-DD.db` in `BACKUP_DIR` (`/data/backups-next` on Fly), the
//! newest `BACKUP_KEEP` kept. Only `next-*.db` files are ever pruned, so the old app's
//! `joy-*.db` copies beside them are left alone. There is no timer (the machine suspends when
//! idle): the first signed-in request of each local day makes the copy (`http::housekeeping`).
//!
//! Every copy is `VACUUM INTO`: a consistent snapshot taken while the app keeps serving, never a
//! file copy of a live WAL database. The daily copy is written to a temp name, fsynced, then
//! renamed, so a half-written file never carries a copy's name.
//!
//! To get a copy off the volume, `scripts/pull-backup.sh` calls `POST /api/internal/backup/run`
//! (`http::internal`), which streams a fresh snapshot ([`snapshot_file`]). Fly's daily volume
//! snapshots stay on as a second layer.

use std::path::{Path, PathBuf};

use sqlx::SqlitePool;
use time::Date;

/// The daily copy's file name for `day`.
pub fn copy_name(day: Date) -> String {
    format!("next-{day}.db")
}

/// Makes `day`'s copy in `dir` unless it exists, then prunes the folder to the newest `keep`
/// copies. Returns the copy's path.
pub async fn maybe_backup(db: &SqlitePool, dir: &Path, keep: usize, day: Date) -> Result<PathBuf, String> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    // First, so a crash's leftovers never stand between a full disk and today's copy.
    remove_leftovers(dir, LEFTOVER_AGE).await.map_err(|e| e.to_string())?;
    let target = dir.join(copy_name(day));
    if !tokio::fs::try_exists(&target).await.map_err(|e| e.to_string())? {
        let tmp = dir.join(format!("{}.tmp", copy_name(day)));
        if let Err(e) = write_durably(db, &tmp, &target).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e);
        }
    }
    prune(dir, keep).await.map_err(|e| e.to_string())?;
    Ok(target)
}

/// Snapshot into `tmp`, fsync it, rename it to `target`, fsync the folder (so the rename survives
/// a crash).
async fn write_durably(db: &SqlitePool, tmp: &Path, target: &Path) -> Result<(), String> {
    vacuum_into(db, tmp).await?;
    let file = tokio::fs::File::open(tmp).await.map_err(|e| e.to_string())?;
    file.sync_all().await.map_err(|e| e.to_string())?;
    drop(file);
    tokio::fs::rename(tmp, target).await.map_err(|e| e.to_string())?;
    if let Some(dir) = target.parent() {
        let dir = tokio::fs::File::open(dir).await.map_err(|e| e.to_string())?;
        dir.sync_all().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `VACUUM INTO` `target`, replacing a leftover file of that name first (SQLite refuses to write
/// over one). The path is ours, built from constants and the day, never from request input; it is
/// quoted as an SQL string literal.
async fn vacuum_into(db: &SqlitePool, target: &Path) -> Result<(), String> {
    remove_if_there(target).await.map_err(|e| e.to_string())?;
    let path = target.to_string_lossy().replace('\'', "''");
    sqlx::query(sqlx::AssertSqlSafe(format!("VACUUM INTO '{path}'"))).execute(db).await.map_err(|e| e.to_string())?;
    Ok(())
}

/// A fresh snapshot for the off-volume pull, written in `dir` under a `pull-…` name that pruning
/// never matches. The file is unlinked once open, so the streaming response holds the only handle
/// and nothing is left behind.
pub async fn snapshot_file(db: &SqlitePool, dir: &Path) -> Result<tokio::fs::File, String> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("pull-{}-{:016x}.tmp", std::process::id(), rand::random::<u64>()));
    let result = async {
        vacuum_into(db, &tmp).await?;
        tokio::fs::File::open(&tmp).await.map_err(|e| e.to_string())
    }
    .await;
    let _ = tokio::fs::remove_file(&tmp).await;
    result
}

/// Temp files older than this are leftovers of a crash (a copy or a pull takes seconds).
const LEFTOVER_AGE: std::time::Duration = std::time::Duration::from_secs(3600);

/// Removes `next-….db.tmp` and `pull-….tmp` files last written more than `age` ago (by the
/// file's own time): each is a database-sized file a crash left behind. A younger one may belong
/// to a copy or a pull still running, so it stays.
async fn remove_leftovers(dir: &Path, age: std::time::Duration) -> std::io::Result<()> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let ours = (name.starts_with("next-") && name.ends_with(".db.tmp")) || (name.starts_with("pull-") && name.ends_with(".tmp"));
        if !ours {
            continue;
        }
        let meta = entry.metadata().await?;
        let old = meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|elapsed| elapsed > age);
        if meta.is_file() && old {
            remove_if_there(&entry.path()).await?;
        }
    }
    Ok(())
}

/// `remove_file`, where a file already gone (another prune got there first) is fine.
async fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Deletes all but the newest `keep` `next-YYYY-MM-DD.db` copies (the names sort by day). Nothing
/// else in the folder is touched.
async fn prune(dir: &Path, keep: usize) -> std::io::Result<()> {
    let mut copies = Vec::new();
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        if name.to_str().is_some_and(is_copy_name) {
            copies.push(entry.path());
        }
    }
    copies.sort();
    let extra = copies.len().saturating_sub(keep.max(1));
    for old in &copies[..extra] {
        remove_if_there(old).await?;
    }
    Ok(())
}

/// `next-YYYY-MM-DD.db`, exactly.
fn is_copy_name(name: &str) -> bool {
    name.strip_prefix("next-").and_then(|r| r.strip_suffix(".db")).is_some_and(|day| {
        day.len() == 10 && day.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_daily_copies_are_prunable() {
        assert!(is_copy_name("next-2026-12-14.db"));
        for other in ["joy-2026-12-14.db", "next-2026-12-14.db.tmp", "next-latest.db", "pull-1-ab.tmp", "next-2026-12-1.db", "next.db"] {
            assert!(!is_copy_name(other), "{other}");
        }
    }

    #[tokio::test]
    async fn a_leftover_temp_file_does_not_block_the_copy() {
        let dir = std::env::temp_dir().join(format!("joy-next-backup-unit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let day = time::macros::date!(2026 - 12 - 14);
        std::fs::write(dir.join("next-2026-12-14.db.tmp"), b"half a file").unwrap();
        let db = crate::test_support::file_db(&dir.join("live.db")).await;
        let path = maybe_backup(&db, &dir, 7, day).await.unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"SQLite format 3\0"));
        assert!(!dir.join("next-2026-12-14.db.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

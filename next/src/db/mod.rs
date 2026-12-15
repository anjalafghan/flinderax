//! The database: one SQLite file on a volume, one process.

use std::{str::FromStr, time::Duration};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous};

pub mod ingest;
pub mod health;
pub mod ledger;
pub mod people;
pub mod merchant_rules;
pub mod money;
pub mod reminders;
pub mod tokens;
pub mod users;
pub mod week;

/// WAL so reads never wait on the writer; `foreign_keys` ON, which the schema's `ON DELETE
/// CASCADE`s rely on.
pub fn sqlite_options(database_url: &str) -> Result<SqliteConnectOptions, sqlx::Error> {
    Ok(tuned(SqliteConnectOptions::from_str(database_url)?))
}

/// `sqlite_options` for a file path (never read as URL text).
pub fn sqlite_file_options(path: &std::path::Path) -> SqliteConnectOptions {
    tuned(SqliteConnectOptions::new().filename(path))
}

fn tuned(opts: SqliteConnectOptions) -> SqliteConnectOptions {
    opts.create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5))
        .pragma("cache_size", "-2000") // 2 MB per connection: the DB is small; keep RSS low
        .pragma("temp_store", "MEMORY")
        .pragma("mmap_size", "33554432") // 32 MB window, file-backed (reclaimable)
}

/// Opens the database at `database_url` and brings its schema up to date.
pub async fn connect_and_migrate(database_url: &str) -> anyhow::Result<SqlitePool> {
    // A few pooled connections: SQLite serialises writers anyway.
    let pool = SqlitePoolOptions::new().min_connections(1).max_connections(3).connect_with(sqlite_options(database_url)?).await?;
    sqlx::migrate!().run(&pool).await?;
    if let Err(e) = sqlx::query("PRAGMA optimize").execute(&pool).await {
        tracing::error!("PRAGMA optimize failed: {e}");
    }
    Ok(pool)
}

/// Minutes the process's local time (`TZ`, as SQLite's `'localtime'` reads it) is ahead of UTC now.
pub async fn process_offset_minutes(db: &SqlitePool) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT CAST(round((julianday('now', 'localtime') - julianday('now')) * 1440) AS INTEGER)").fetch_one(db).await
}

/// The Date Jar's SQL reads the day through `'localtime'` (the process `TZ`) while everything else
/// uses `JOY_UTC_OFFSET_MINUTES`: the two must agree, or the jar and the ledger see different days
/// for hours each night. The server refuses to start when they don't.
pub fn check_process_offset(process_minutes: i64, configured_minutes: i64) -> anyhow::Result<()> {
    if process_minutes == configured_minutes {
        return Ok(());
    }
    let hm = |m: i64| format!("{}{:02}:{:02}", if m < 0 { '-' } else { '+' }, m.abs() / 60, m.abs() % 60);
    anyhow::bail!(
        "the process time zone is UTC{} but JOY_UTC_OFFSET_MINUTES says UTC{} ({configured_minutes}). Set TZ to match \
         (TZ=Asia/Kolkata for +330) or change JOY_UTC_OFFSET_MINUTES: the Date Jar reads days through the process \
         time zone and the rest of the app through the offset, so they must agree",
        hm(process_minutes),
        hm(configured_minutes)
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_process_time_zone_must_match_the_configured_offset() {
        assert!(super::check_process_offset(330, 330).is_ok());
        let e = super::check_process_offset(0, 330).unwrap_err().to_string();
        assert!(e.contains("UTC+00:00") && e.contains("UTC+05:30") && e.contains("TZ=Asia/Kolkata"), "{e}");
        assert!(super::check_process_offset(-300, -300).is_ok());
        assert!(super::check_process_offset(-300, 0).unwrap_err().to_string().contains("UTC-05:00"));
    }

    #[tokio::test]
    async fn the_process_offset_is_read_from_sqlite() {
        let db = crate::test_support::db().await;
        let m = super::process_offset_minutes(&db).await.unwrap();
        assert!((-14 * 60..=14 * 60).contains(&m), "{m}");
    }

    #[tokio::test]
    async fn a_new_file_is_created_migrated_and_keeps_foreign_keys() {
        let dir = std::env::temp_dir().join(format!("joy-next-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = format!("sqlite://{}", dir.join("t.db").display());
        let pool = super::connect_and_migrate(&url).await.unwrap();
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations").fetch_one(&pool).await.unwrap();
        assert_eq!(n as usize, sqlx::migrate!().iter().count());
        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&pool).await.unwrap();
        assert_eq!(fk, 1);
        pool.close().await;
        // Again on the same file: nothing left to apply, no error.
        super::connect_and_migrate(&url).await.unwrap().close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Section 2: `accounts` is rebuilt to take a `wallet` kind and its text names. Every row that
    /// points at an account (a transaction, the balance history) is still there and still points
    /// at it, keys are on afterwards, and the balance-history trigger still fires.
    #[tokio::test]
    async fn the_wallet_rebuild_keeps_every_row_that_points_at_an_account() {
        let dir = std::env::temp_dir().join(format!("joy-next-wallet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("t.db")).create_if_missing(true).foreign_keys(true);
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
        sqlx::migrate!().run_to(20270101000016, &pool).await.unwrap();
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, role, balance_paise, base_paise) VALUES ('a', 'u', 'HDFC', 'bank', 'spending', 500, 500)",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, account_id, source, dedupe_key) VALUES ('t', 'u', '2026-12-01', 'debit', 100, 'a', 'sms', 'k')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        sqlx::migrate!().run(&pool).await.unwrap();
        let kept: Option<String> = sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = 't'").fetch_one(&pool).await.unwrap();
        assert_eq!(kept.as_deref(), Some("a"));
        let history: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM balance_history WHERE account_id = 'a'").fetch_one(&pool).await.unwrap();
        assert_eq!(history, 1);
        let broken: Vec<(String,)> = sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check").fetch_all(&pool).await.unwrap();
        assert!(broken.is_empty(), "{broken:?}");
        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&pool).await.unwrap();
        assert_eq!(fk, 1);
        sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, text_names, default_category) VALUES ('w', 'u', 'RWallet', 'wallet', 'RWallet, IRCTC eWallet', 'office_travel')")
            .execute(&pool)
            .await
            .unwrap();
        let history: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM balance_history WHERE account_id = 'w'").fetch_one(&pool).await.unwrap();
        assert_eq!(history, 1, "the trigger came back with the table");
        // Deleting the account still clears what points at it (the keys came back with it).
        sqlx::query("DELETE FROM accounts WHERE account_id = 'a'").execute(&pool).await.unwrap();
        let gone: Option<String> = sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = 't'").fetch_one(&pool).await.unwrap();
        assert_eq!(gone, None);
        pool.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}

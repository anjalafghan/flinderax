//! The database: one SQLite file on a volume, one process.

use std::{str::FromStr, time::Duration};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions, SqliteSynchronous};

pub mod ingest;
pub mod health;
pub mod ledger;
pub mod people;
pub mod merchant_rules;
pub mod money;
pub mod push;
pub mod reminders;
pub mod review;
pub mod tokens;
pub mod users;
pub mod habits;
pub mod practice;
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
    // Review 1.2: `rules::classify` is the one authority on a row's rail; the migration's SQL fill
    // only approximates it. A count only, never a row's text.
    let corrected = ledger::recompute_rails(&pool).await?;
    if corrected > 0 {
        tracing::info!(corrected, "rails decided again");
    }
    if let Err(e) = sqlx::query("PRAGMA optimize").execute(&pool).await {
        tracing::error!("PRAGMA optimize failed: {e}");
    }
    Ok(pool)
}

#[cfg(test)]
mod tests {
    /// A write transaction starts `BEGIN IMMEDIATE`. A deferred one that reads first and then writes
    /// fails at once with SQLITE_BUSY_SNAPSHOT when another connection committed in between (the
    /// busy timeout does not wait that out): the flaky 500 from `/api/couple/join` under load. Only
    /// a read-only transaction, marked so on the line before, may stay deferred.
    #[test]
    fn write_transactions_begin_immediate() {
        fn walk(dir: &std::path::Path, bad: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, bad);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let lines: Vec<&str> = text.lines().collect();
                    for (i, line) in lines.iter().enumerate() {
                        // Any deferred begin: on a pool, `Connection::` or `Acquire::`, split over
                        // lines or not (`begin_with` is not one).
                        // Spelled in parts so these lines do not match themselves. Allowed only
                        // under a fixed marker: a read-only transaction, or a savepoint of one
                        // every caller opened immediate.
                        let marked = i > 0 && [concat!("// read-only ", "transaction"), concat!("// savepoint ", "of")].iter().any(|m| lines[i - 1].contains(m));
                        if line.contains(concat!("begin", "(")) && !line.contains(concat!("fn be", "gin(")) && !marked {
                            bad.push(format!("{}:{}", path.display(), i + 1));
                        }
                    }
                }
            }
        }
        let mut bad = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut bad);
        assert!(bad.is_empty(), "use begin_with(\"BEGIN IMMEDIATE\") for a write: {bad:?}");
    }

    #[tokio::test]
    async fn a_new_file_is_created_migrated_and_keeps_foreign_keys() {
        let dir = std::env::temp_dir().join(format!("joy-db-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("joy-wallet-{}", std::process::id()));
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

    /// Review 1.2 fix: the migration's SQL fill only approximates `rules::classify::rail_of`, so a
    /// text stored before the deploy may get the SQL's answer. Opening the database decides every
    /// row's rail again in Rust: these four, which the SQL reads wrongly, end as `rail_of` says.
    #[tokio::test]
    async fn opening_the_database_corrects_rails_the_sql_fill_got_wrong() {
        use crate::rules::{alerts::Direction, classify::{rail_of, Rail}};
        let dir = std::env::temp_dir().join(format!("joy-rails-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("t.db")).create_if_missing(true);
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
        sqlx::migrate!().run_to(20270101000018, &pool).await.unwrap();
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&pool).await.unwrap();
        let rows = [
            ("far", "debit", "Rs 300 withdrawn from A/c XX12 via UPI to ZOMATO on 01-12-26. Not you? Block card via ATM / NetBanking", None::<Rail>),
            ("lines", "debit", "ATM\ncash", None),
            ("spaces", "debit", "Rs 500 paid at  ATM S1AW0123", Some(Rail::Atm)),
            ("note", "credit", "X PAID VIA CRED(VALUE DATE: 1) (NOTE)", None),
        ];
        for (id, d, text, _) in &rows {
            sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, dedupe_key, raw_text) VALUES (?, 'u', '2026-12-01', ?, 1, 'sms', ?, ?)")
                .bind(id).bind(d).bind(id).bind(text).execute(&pool).await.unwrap();
        }
        sqlx::migrate!().run(&pool).await.unwrap();
        let sql_wrong: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM transactions WHERE (txn_id = 'spaces') = (rail IS NULL)").fetch_one(&pool).await.unwrap();
        assert_eq!(sql_wrong, 4, "the SQL fill reads all four wrongly");
        pool.close().await;
        let url = format!("sqlite://{}", dir.join("t.db").display());
        let pool = super::connect_and_migrate(&url).await.unwrap();
        for (id, d, text, want) in &rows {
            let stored: Option<String> = sqlx::query_scalar("SELECT rail FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&pool).await.unwrap();
            assert_eq!(rail_of(Direction::parse(d), Some(text), None), *want, "{id}");
            assert_eq!(Rail::parse(stored.as_deref()), *want, "{id}");
        }
        // Again: nothing left to change.
        assert_eq!(super::ledger::recompute_rails(&pool).await.unwrap(), 0);
        pool.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// S7-T4: migration 0053 merges transport and fuel into travel, subscriptions into bills and
    /// education into other, in every table that stores a category; a spread "transport" payment
    /// (the office commute) becomes office travel.
    #[tokio::test]
    async fn the_merged_tags_move_everywhere_they_are_stored() {
        let dir = std::env::temp_dir().join(format!("joy-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.join("t.db")).create_if_missing(true);
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
        sqlx::migrate!().run_to(20270101000052, &pool).await.unwrap();
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, default_category) VALUES ('w', 'u', 'Wallet', 'wallet', 'fuel')",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, source, dedupe_key) VALUES
                ('t1', 'u', '2026-12-01', 'debit', 100, 'transport', 'sms', 'k1'), ('t2', 'u', '2026-12-01', 'debit', 100, 'fuel', 'sms', 'k2'),
                ('t3', 'u', '2026-12-01', 'debit', 100, 'subscriptions', 'sms', 'k3'), ('t4', 'u', '2026-12-01', 'debit', 100, 'education', 'sms', 'k4'),
                ('t5', 'u', '2026-12-01', 'debit', 100, 'food', 'sms', 'k5')",
            "INSERT INTO merchant_rules (user_id, pattern, category) VALUES ('u', 'uber', 'transport'), ('u', 'netflix', 'subscriptions')",
            "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, category, spread, created_at) VALUES
                ('office', 'u', 'office travel', 54000, 1, 'transport', 1, '2026-01-01T00:00:00Z'),
                ('car', 'u', 'Car fuel', 300000, 1, 'fuel', 0, '2026-01-01T00:00:00Z'),
                ('cab', 'u', 'Cab pass', 100000, 1, 'transport', 0, '2026-01-01T00:00:00Z'),
                ('course', 'u', 'Course', 100000, 1, 'education', 0, '2026-01-01T00:00:00Z')",
            "INSERT INTO reserve_answers (answer_id, user_id, txn_id, kind, amount_paise, position, created_at, filed_from) VALUES
                ('a1', 'u', 't5', 'myself', 100, 0, '2026-12-01T00:00:00Z', 'subscriptions')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        sqlx::migrate!().run(&pool).await.unwrap();
        let txns: Vec<(String, String)> = sqlx::query_as("SELECT txn_id, category FROM transactions ORDER BY txn_id").fetch_all(&pool).await.unwrap();
        let want = [("t1", "travel"), ("t2", "travel"), ("t3", "bills"), ("t4", "other"), ("t5", "food")].map(|(a, b)| (a.to_string(), b.to_string()));
        assert_eq!(txns, want);
        let rules: Vec<(String, String)> = sqlx::query_as("SELECT pattern, category FROM merchant_rules ORDER BY pattern").fetch_all(&pool).await.unwrap();
        assert_eq!(rules, [("netflix".to_string(), "bills".to_string()), ("uber".to_string(), "travel".to_string())]);
        let commitments: Vec<(String, String)> = sqlx::query_as("SELECT commitment_id, category FROM commitments ORDER BY commitment_id").fetch_all(&pool).await.unwrap();
        let want = [("cab", "travel"), ("car", "travel"), ("course", "other"), ("office", "office_travel")].map(|(a, b)| (a.to_string(), b.to_string()));
        assert_eq!(commitments, want);
        let wallet: Option<String> = sqlx::query_scalar("SELECT default_category FROM accounts WHERE account_id = 'w'").fetch_one(&pool).await.unwrap();
        assert_eq!(wallet.as_deref(), Some("travel"));
        let filed: Option<String> = sqlx::query_scalar("SELECT filed_from FROM reserve_answers").fetch_one(&pool).await.unwrap();
        assert_eq!(filed.as_deref(), Some("bills"));
        pool.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}

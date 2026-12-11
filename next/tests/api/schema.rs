//! The baseline schema: what it keeps from the old app, what it cleans, and what it leaves out.

use sqlx::{Row, SqlitePool};

use crate::common::db;

/// The Date Jar's tables (and the couple tables it hangs on) are copied verbatim from the old
/// schema, timestamp columns included, so the ported Jar SQL runs unchanged. Every other table
/// keeps its instants as RFC 3339 UTC text ending in `Z`.
fn is_verbatim_jar_table(name: &str) -> bool {
    name.starts_with("joy_") || name == "couples" || name == "couple_invites"
}

const UTC_Z_DEFAULT: &str = "strftime('%Y-%m-%dT%H:%M:%SZ','now')";

/// `YYYY-MM-DDTHH:MM:SSZ`, exactly.
fn is_utc_z(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

async fn tables(db: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> '_sqlx_migrations' ORDER BY name")
        .fetch_all(db)
        .await
        .unwrap()
}

/// (name, declared type, default) of every column of `table`.
async fn columns(db: &SqlitePool, table: &str) -> Vec<(String, String, Option<String>)> {
    sqlx::query("SELECT name, type, dflt_value FROM pragma_table_info(?)")
        .bind(table)
        .fetch_all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
        .collect()
}

async fn has_table(db: &SqlitePool, name: &str) -> bool {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?").bind(name).fetch_one(db).await.unwrap();
    n == 1
}

#[test]
fn the_utc_z_check_is_strict() {
    assert!(is_utc_z("2026-12-09T10:11:12Z"));
    for bad in ["2026-12-09 10:11:12", "2026-12-09T10:11:12", "2026-12-09T10:11:12+00:00", "2026-12-09T10:11:12.123Z", "1765274400"] {
        assert!(!is_utc_z(bad), "{bad}");
    }
}

#[tokio::test]
async fn every_timestamp_column_defaults_to_utc_z() {
    let db = db().await;
    let tables = tables(&db).await;
    assert!(tables.iter().any(|t| t == "users"), "the baseline has run");
    for table in tables.iter().filter(|t| !is_verbatim_jar_table(t)) {
        for (col, ty, default) in columns(&db, table).await {
            let ty = ty.to_ascii_uppercase();
            assert_ne!(ty, "DATETIME", "{table}.{col}: instants are TEXT");
            if col.ends_with("_at") || col.ends_with("_as_of") {
                assert_eq!(ty, "TEXT", "{table}.{col}: an instant is TEXT (RFC 3339 UTC)");
            }
            let Some(default) = default else { continue };
            let lower = default.to_ascii_lowercase();
            if ["current_timestamp", "unixepoch", "datetime(", "strftime(", "'now'", "julianday"].iter().any(|k| lower.contains(k)) {
                assert_eq!(default, UTC_Z_DEFAULT, "{table}.{col}: a time default is the UTC `Z` one");
            }
        }
    }

    // And the defaults really produce `…Z` instants.
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, dedupe_key)
         VALUES ('t', 'u', '2026-12-09', 'debit', 100, 'manual', 'k')",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind) VALUES ('a', 'u', 'HDFC', 'bank')").execute(&db).await.unwrap();
    for sql in [
        "SELECT created_at FROM users WHERE user_id = 'u'",
        "SELECT created_at FROM transactions WHERE txn_id = 't'",
        // Written by the accounts trigger.
        "SELECT recorded_at FROM balance_history WHERE account_id = 'a'",
    ] {
        let at: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(&db).await.unwrap();
        assert!(is_utc_z(&at), "{sql} gave {at:?}");
    }
}

#[tokio::test]
async fn the_jar_keeps_its_old_columns_verbatim() {
    let db = db().await;
    // The ported Jar SQL compares these with `datetime('now', …)` strings: same text format as before.
    for (table, col) in [("couples", "created_at"), ("joy_settlements", "created_at"), ("couple_invites", "expires_at")] {
        let (_, ty, _) = columns(&db, table).await.into_iter().find(|(c, _, _)| c == col).unwrap();
        assert_eq!(ty, "DATETIME", "{table}.{col}");
    }
    let (_, _, d) = columns(&db, "joy_settlements").await.into_iter().find(|(c, _, _)| c == "created_at").unwrap();
    assert_eq!(d.as_deref(), Some("CURRENT_TIMESTAMP"));
    // Unix-second integers stay integers.
    let (_, ty, d) = columns(&db, "joy_history").await.into_iter().find(|(c, _, _)| c == "picked_at").unwrap();
    assert_eq!((ty.as_str(), d.as_deref()), ("INTEGER", Some("unixepoch()")));
    // Dates paid from the removed savings jar are gone.
    assert!(!columns(&db, "joy_history").await.iter().any(|(c, _, _)| c == "from_savings"));
    for kept in ["joy_seed_activities", "joy_checkins", "joy_regular_visits", "joy_history_photos", "joy_history_txns", "joy_other_spending", "joy_peeks", "joy_settings"] {
        assert!(has_table(&db, kept).await, "{kept} is kept");
    }
}

#[tokio::test]
async fn removed_tables_do_not_exist() {
    let db = db().await;
    assert!(has_table(&db, "users").await, "the baseline has run");
    for gone in ["joy_savings", "joy_wants", "joy_vetoes", "goal_items", "goal_milestones", "app_meta"] {
        assert!(!has_table(&db, gone).await, "{gone} should not exist");
    }
}

#[tokio::test]
async fn accounts_carry_balance_freshness() {
    let db = db().await;
    let cols = columns(&db, "accounts").await;
    let col = |name: &str| cols.iter().find(|(c, _, _)| c == name).cloned();
    assert_eq!(col("balance_as_of").map(|c| c.1), Some("TEXT".to_string()));
    assert_eq!(col("balance_source").map(|c| c.1), Some("TEXT".to_string()));
    assert!(col("updated_at").is_none() && col("balance_set_on").is_none(), "replaced by balance_as_of / balance_source");
    assert!(col("purpose").is_some(), "the Dates RD marker is kept");

    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    // No balance set yet: both empty.
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind) VALUES ('a0', 'u', 'Cash', 'cash')").execute(&db).await.unwrap();
    for (i, source) in ["bank_text", "statement", "typed", "estimate"].iter().enumerate() {
        sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_as_of, balance_source) VALUES (?, 'u', 'HDFC', 'bank', '2026-12-09T04:30:00Z', ?)")
            .bind(format!("a{}", i + 1))
            .bind(source)
            .execute(&db)
            .await
            .unwrap();
    }
    for (as_of, source) in [
        (Some("2026-12-09T04:30:00Z"), Some("guess")), // not a source
        (Some("2026-12-09"), Some("typed")),           // a day, not an instant
        (Some("2026-12-09 04:30:00"), Some("typed")),  // not UTC `Z`
        (Some("2026-12-09T04:30:00Z"), None),          // when without how
        (None, Some("typed")),                         // how without when
    ] {
        let res = sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_as_of, balance_source) VALUES ('bad', 'u', 'X', 'bank', ?, ?)")
            .bind(as_of)
            .bind(source)
            .execute(&db)
            .await;
        assert!(res.is_err(), "{as_of:?} / {source:?} should be refused");
    }
}

#[tokio::test]
async fn every_foreign_key_resolves() {
    let db = db().await;
    let tables = tables(&db).await;
    for table in &tables {
        let fks: Vec<(String, String)> = sqlx::query("SELECT \"table\", \"to\" FROM pragma_foreign_key_list(?)")
            .bind(table)
            .fetch_all(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.get(0), r.get(1)))
            .collect();
        for (target, to) in fks {
            assert!(tables.contains(&target), "{table} references missing table {target}");
            assert!(columns(&db, &target).await.iter().any(|(c, _, _)| *c == to), "{table} references missing column {target}.{to}");
        }
    }
    let broken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check").fetch_one(&db).await.unwrap();
    assert_eq!(broken, 0);
}

#[tokio::test]
async fn balance_history_follows_the_account_balance() {
    let db = db().await;
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise) VALUES ('a', 'u', 'HDFC', 'bank', 100)").execute(&db).await.unwrap();
    sqlx::query("UPDATE accounts SET balance_paise = 100 WHERE account_id = 'a'").execute(&db).await.unwrap(); // unchanged: no row
    sqlx::query("UPDATE accounts SET balance_paise = 250 WHERE account_id = 'a'").execute(&db).await.unwrap();
    let rows: Vec<i64> = sqlx::query_scalar("SELECT balance_paise FROM balance_history WHERE account_id = 'a' ORDER BY history_id").fetch_all(&db).await.unwrap();
    assert_eq!(rows, vec![100, 250]);
}

/// Stage 2's money tables (migration 20270101000004). Rows written by this app bind `created_at`
/// from the app clock, so no column defaults to SQLite's own `now` (R19, PF1). `user_settings`
/// never had a `created_at` (one row per person, rewritten in place).
const MONEY_TABLES: &[&str] = &[
    "balance_figures",
    "income_sources",
    "commitments",
    "goals",
    "goal_contributions",
    "goal_skips",
    "bill_set_asides",
    "moves",
    "auto_postings",
    "card_snapshots",
    "card_emis",
    "pending_charges",
    "user_settings",
    "reminder_feeds",
    // Task 5 (migrations 20270101000005 and 6): the reserve's answers, and those about money that
    // went before the questions' window.
    "reserve_answers",
    "reserve_before_answers",
];

#[tokio::test]
async fn money_tables_bind_created_at() {
    let db = db().await;
    for t in MONEY_TABLES {
        assert!(has_table(&db, t).await, "{t} exists");
        let row: Option<(String, i64, Option<String>)> = sqlx::query_as("SELECT type, \"notnull\", dflt_value FROM pragma_table_info(?) WHERE name = 'created_at'")
            .bind(*t)
            .fetch_optional(&db)
            .await
            .unwrap();
        if *t == "user_settings" {
            assert!(row.is_none(), "user_settings has no created_at");
            continue;
        }
        let (ty, not_null, default) = row.unwrap_or_else(|| panic!("{t}.created_at"));
        assert_eq!((ty.as_str(), not_null, default), ("TEXT", 1, None), "{t}.created_at is TEXT NOT NULL with no default");
        // Every instant column is GLOB-checked as UTC `Z`.
        let sql: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?").bind(*t).fetch_one(&db).await.unwrap();
        assert!(sql.contains("created_at GLOB"), "{t}.created_at is checked");
    }
    // balance_moves (migration 3) keeps its default (migrations are immutable, PF1).
    let d: Option<String> = sqlx::query_scalar("SELECT dflt_value FROM pragma_table_info('balance_moves') WHERE name = 'created_at'").fetch_one(&db).await.unwrap();
    assert!(d.is_some());

    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    let insert = |at: Option<&'static str>| {
        let db = db.clone();
        async move {
            sqlx::query("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, created_at) VALUES (?, 'u', 'Pay', 100, 1, ?)")
                .bind(nanoid::nanoid!(6))
                .bind(at)
                .execute(&db)
                .await
        }
    };
    assert!(insert(None).await.is_err(), "created_at must be bound");
    assert!(insert(Some("2026-12-09 10:00:00")).await.is_err(), "not UTC `Z`");
    assert!(insert(Some("2026-12-09T10:00:00Z")).await.is_ok());
}

/// S2-R50 / S3-PF-T0: no trigger writes the figure history (a trigger can't read the app clock);
/// the app writes each figure, and its `at` is a `…Z` instant.
#[tokio::test]
async fn no_trigger_writes_balance_figures() {
    let db = db().await;
    let triggers: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'trigger' AND sql LIKE '%balance_figures%'").fetch_all(&db).await.unwrap();
    assert!(triggers.is_empty(), "{triggers:?}");
    let sql: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'balance_figures'").fetch_one(&db).await.unwrap();
    assert!(sql.contains("at GLOB"), "{sql}");
}

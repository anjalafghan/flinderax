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
    "card_art",
    "card_payments",
    "card_emis",
    "pending_charges",
    "user_settings",
    "reminder_feeds",
    // Task 5 (migrations 20270101000005 and 6): the reserve's answers, and those about money that
    // went before the questions' window.
    "reserve_answers",
    "reserve_before_answers",
    // Stage 3 (migration 20270101000012): what was taken back out of an envelope.
    "take_backs",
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

/// A user, a want goal and a contribution to it, for the take-back rows below.
async fn with_a_want(db: &SqlitePool) {
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO goals (goal_id, user_id, name, target_paise, bucket, created_at) VALUES ('g', 'u', 'Shoes', 400000, 'wants', '2026-12-01T10:00:00Z')",
        "INSERT INTO goal_contributions (id, goal_id, amount_paise, on_day, created_at) VALUES (7, 'g', -100000, '2026-12-10', '2026-12-10T10:00:00Z')",
    ] {
        sqlx::query(q).execute(db).await.unwrap();
    }
}

async fn insert_take_back(db: &SqlitePool, goal: Option<&str>, reason: &str, on_day: &str) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
    sqlx::query(
        "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, created_at)
         VALUES (?, 'u', ?, ?, 100000, NULL, 1, ?, '2026-12-10T10:00:00Z')",
    )
    .bind(nanoid::nanoid!(8))
    .bind(goal)
    .bind(reason)
    .bind(on_day)
    .execute(db)
    .await
}

/// A treat is money for something that is no envelope; every other take back names its envelope.
#[tokio::test]
async fn take_back_reason_and_goal_agree() {
    let db = db().await;
    with_a_want(&db).await;
    assert!(insert_take_back(&db, Some("g"), "treat", "2026-12-10").await.is_err(), "a treat names no envelope");
    assert!(insert_take_back(&db, None, "pause", "2026-12-10").await.is_err(), "a pause names its envelope");
    assert!(insert_take_back(&db, None, "treat", "2026-12-10").await.is_ok());
    for reason in ["take_back", "pause", "bought"] {
        assert!(insert_take_back(&db, Some("g"), reason, "2026-12-10").await.is_ok(), "{reason}");
    }
    assert!(insert_take_back(&db, Some("g"), "spent", "2026-12-10").await.is_err(), "unknown reason");
    // M17: the day is a plain `YYYY-MM-DD`.
    for bad in ["2026-12-10T10:00:00Z", "10 Dec 2026", "2026-12-1"] {
        assert!(insert_take_back(&db, Some("g"), "take_back", bad).await.is_err(), "{bad}");
    }
    let bad_amount = sqlx::query(
        "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, to_spending, on_day, created_at)
         VALUES ('z', 'u', 'g', 'take_back', 0, 1, '2026-12-10', '2026-12-10T10:00:00Z')",
    )
    .execute(&db)
    .await;
    assert!(bad_amount.is_err(), "a take back takes something");
}

/// The contribution a take back wrote may go (it is then unlinked); the move that brought it back
/// may be undone (it is then not moved); the envelope going takes its take backs with it.
#[tokio::test]
async fn take_backs_follow_their_contribution_move_and_goal() {
    let db = db().await;
    with_a_want(&db).await;
    for q in [
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at) VALUES ('m', 'u', 'take_back', 'tb', 100000, 'moved', '2026-12-10T11:00:00Z')",
        "INSERT INTO take_backs (take_back_id, user_id, goal_id, reason, amount_paise, contribution_id, to_spending, on_day, move_id, created_at)
         VALUES ('tb', 'u', 'g', 'take_back', 100000, 7, 1, '2026-12-10', 'm', '2026-12-10T10:00:00Z')",
        "DELETE FROM goal_contributions WHERE id = 7",
        "DELETE FROM moves WHERE move_id = 'm'",
    ] {
        sqlx::query(q).execute(&db).await.unwrap();
    }
    let row: (Option<i64>, Option<String>) = sqlx::query_as("SELECT contribution_id, move_id FROM take_backs WHERE take_back_id = 'tb'").fetch_one(&db).await.unwrap();
    assert_eq!(row, (None, None));
    sqlx::query("DELETE FROM goals WHERE goal_id = 'g'").execute(&db).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM take_backs").fetch_one(&db).await.unwrap();
    assert_eq!(n, 0);
}

/// Every `CHECK (...)` clause of a `CREATE TABLE` statement, in order.
fn checks(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = sql;
    while let Some(i) = rest.find("CHECK (") {
        let body = &rest[i + "CHECK ".len()..];
        let mut depth = 0;
        let end = body
            .char_indices()
            .find(|&(_, c)| {
                depth += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                depth == 0
            })
            .map(|(j, _)| j)
            .unwrap();
        out.push(body[..=end].to_string());
        rest = &body[end..];
    }
    out
}

/// What `moves` is, apart from its rows: columns, keys, indexes, checks and triggers.
async fn moves_shape(db: &SqlitePool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for q in [
        "SELECT cid || '|' || name || '|' || type || '|' || \"notnull\" || '|' || COALESCE(dflt_value, 'NULL') || '|' || pk FROM pragma_table_info('moves') ORDER BY cid",
        "SELECT \"table\" || '|' || \"from\" || '|' || \"to\" || '|' || on_update || '|' || on_delete FROM pragma_foreign_key_list('moves') ORDER BY id, seq",
        "SELECT type || '|' || name || '|' || COALESCE(sql, '') FROM sqlite_master WHERE tbl_name = 'moves' AND type IN ('index', 'trigger') ORDER BY name",
    ] {
        out.extend(sqlx::query_scalar::<_, String>(q).fetch_all(db).await.unwrap());
    }
    out
}

/// F-C4: migration 12 rebuilds `moves` to let a take back's "I moved it" be a move of its own. On
/// a seeded database the rows (rowids too), columns, keys, indexes, triggers and checks stay as
/// they were; only the kind check widens. A take-back move then goes in, and a tap still takes
/// its cover rows with it.
#[tokio::test]
async fn moves_rebuild_keeps_everything_but_the_kind_check() {
    use std::borrow::Cow;
    const TWELVE: i64 = 20270101000012;
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(sqlx::sqlite::SqliteConnectOptions::new().in_memory(true).foreign_keys(true))
        .await
        .unwrap();
    let all = sqlx::migrate!();
    let mut before = sqlx::migrate!();
    before.migrations = Cow::Owned(all.migrations.iter().filter(|m| m.version < TWELVE).cloned().collect());
    before.run(&pool).await.unwrap();
    for q in [
        "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
        "INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('hdfc', 'u', 'HDFC', 'bank', 'spending'), ('kotak', 'u', 'Kotak', 'bank', 'reserve')",
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, category, account_id, source, dedupe_key) VALUES
            ('d', 'u', '2026-12-10', 'debit', 600000, 'transfer', 'hdfc', 'sms', 'k1'), ('c', 'u', '2026-12-10', 'credit', 600000, 'transfer', 'kotak', 'sms', 'k2')",
        // A cover row before its tap (rowid order), so the copy must not check keys row by row.
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, idempotency_key, source, to_txn_id, from_txn_id, tap_id, covered_paise) VALUES
            ('zz-tap', 'u', 'allocation', '2026-12-01', 1000000, 'moved', 'hdfc', 'kotak', '2026-12-10T05:00:00Z', 'idem-1', 'tap', NULL, NULL, NULL, NULL)",
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source, to_txn_id, from_txn_id, tap_id, covered_paise) VALUES
            ('aa-cover', 'u', 'allocation', '2026-12-01', 0, 'moved', '2026-12-10T06:00:00Z', 'bank', 'c', 'd', 'zz-tap', 600000)",
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source) VALUES
            ('bill', 'u', 'card_bill', 'visa:2026-12-14', 400000, 'already_covered', '2026-12-09T05:00:00Z', 'tap')",
        "DELETE FROM moves WHERE move_id = 'bill'",
        "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, source) VALUES
            ('skip', 'u', 'allocation', '2026-11-01', 0, 'skipped', '2026-11-09T05:00:00Z', 'tap')",
    ] {
        sqlx::query(q).execute(&pool).await.unwrap();
    }
    let rows = |pool: SqlitePool| async move {
        let r: Vec<String> = sqlx::query_scalar(
            "SELECT rowid || '|' || quote(move_id) || '|' || quote(user_id) || '|' || quote(kind) || '|' || quote(move_key) || '|' || quote(amount_paise) || '|' || quote(mode)
                    || '|' || quote(from_account_id) || '|' || quote(to_account_id) || '|' || quote(created_at) || '|' || quote(idempotency_key) || '|' || quote(source)
                    || '|' || quote(to_txn_id) || '|' || quote(from_txn_id) || '|' || quote(tap_id) || '|' || quote(covered_paise)
               FROM moves ORDER BY rowid",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        r
    };
    let table_sql = |pool: SqlitePool| async move {
        let s: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'moves'").fetch_one(&pool).await.unwrap();
        s
    };
    let (rows_before, shape_before, sql_before) = (rows(pool.clone()).await, moves_shape(&pool).await, table_sql(pool.clone()).await);
    assert_eq!(rows_before.len(), 3);

    all.run(&pool).await.unwrap();

    assert_eq!(rows(pool.clone()).await, rows_before, "every row, rowid and value");
    assert_eq!(moves_shape(&pool).await, shape_before, "columns, keys, indexes and triggers");
    let sql_after = table_sql(pool.clone()).await;
    let widened: Vec<String> = checks(&sql_before)
        .into_iter()
        .map(|c| if c == "(kind IN ('card_bill', 'allocation'))" { "(kind IN ('card_bill', 'allocation', 'take_back'))".to_string() } else { c })
        .collect();
    assert_eq!(checks(&sql_after), widened, "{sql_after}");
    assert!(!sql_after.contains("moves_new"), "the tap key names moves itself: {sql_after}");
    let broken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check").fetch_one(&pool).await.unwrap();
    assert_eq!(broken, 0);

    // A take back's "I moved it" is a move of its own kind; an unknown kind still is not.
    let insert = |kind: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source)
                 VALUES (?, 'u', ?, 'tb-1', 200000, 'moved', 'kotak', 'hdfc', '2026-12-11T05:00:00Z', 'tap')",
            )
            .bind(format!("m-{kind}"))
            .bind(kind)
            .execute(&pool)
            .await
        }
    };
    assert!(insert("take_back").await.is_ok());
    assert!(insert("refund").await.is_err());
    // The idempotency key is still unique per person.
    let dup = sqlx::query("INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, created_at, idempotency_key) VALUES ('dup', 'u', 'allocation', 'x', 1, 'moved', '2026-12-11T05:00:00Z', 'idem-1')")
        .execute(&pool)
        .await;
    assert!(dup.is_err(), "moves_idempotency still holds");
    // Undoing a tap still takes its cover rows with it.
    sqlx::query("DELETE FROM moves WHERE move_id = 'zz-tap'").execute(&pool).await.unwrap();
    let covers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE tap_id IS NOT NULL").fetch_one(&pool).await.unwrap();
    assert_eq!(covers, 0);
}

/// Stage 4's tables (migration 20270101000014): each binds `created_at` from the app clock (no
/// default, `…Z`) and belongs to one person.
const STAGE4_TABLES: &[&str] = &[
    "week_ticks", "week_results", "treats", "treat_claims", "treat_months", "treat_jar", "people", "person_dates", "person_facts", "followups", "catch_ups", "health_marks",
];

#[tokio::test]
async fn stage4_tables_bind_created_at() {
    let db = db().await;
    for t in STAGE4_TABLES {
        assert!(has_table(&db, t).await, "{t} exists");
        let (ty, not_null, default): (String, i64, Option<String>) = sqlx::query_as("SELECT type, \"notnull\", dflt_value FROM pragma_table_info(?) WHERE name = 'created_at'")
            .bind(*t)
            .fetch_one(&db)
            .await
            .unwrap_or_else(|_| panic!("{t}.created_at"));
        assert_eq!((ty.as_str(), not_null, default), ("TEXT", 1, None), "{t}.created_at is TEXT NOT NULL with no default");
        let sql: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?").bind(*t).fetch_one(&db).await.unwrap();
        assert!(sql.contains("created_at GLOB"), "{t}.created_at is checked");
        let user: i64 = sqlx::query_scalar("SELECT \"notnull\" FROM pragma_table_info(?) WHERE name = 'user_id'").bind(*t).fetch_one(&db).await.unwrap();
        assert_eq!(user, 1, "{t} is a person's own");
    }
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    let tick = |at: Option<&'static str>| {
        let db = db.clone();
        async move {
            sqlx::query("INSERT INTO week_ticks (user_id, day, habit, done, source, created_at) VALUES ('u', ?, 'gym', 1, 'tap', ?)")
                .bind("2026-12-09")
                .bind(at)
                .execute(&db)
                .await
        }
    };
    assert!(tick(None).await.is_err(), "created_at must be bound");
    assert!(tick(Some("2026-12-09 10:00:00")).await.is_err(), "not UTC `Z`");
    assert!(tick(Some("2026-12-09T10:00:00Z")).await.is_ok());
    let person = |id: &'static str, at: Option<&'static str>| {
        let db = db.clone();
        async move { sqlx::query("INSERT INTO people (person_id, user_id, name, created_at) VALUES (?, 'u', 'Friend A', ?)").bind(id).bind(at).execute(&db).await }
    };
    assert!(person("p1", None).await.is_err(), "created_at must be bound");
    assert!(person("p2", Some("2026-12-09T10:00:00Z")).await.is_ok());
    // M10: a day column, nullable or not, is a plain `YYYY-MM-DD`.
    let bad_day = sqlx::query("INSERT INTO followups (followup_id, user_id, person_id, text, due_on, created_at) VALUES ('f', 'u', 'p2', 'Call', '10 Dec', '2026-12-09T10:00:00Z')").execute(&db).await;
    assert!(bad_day.is_err(), "due_on is checked");
    let bad_since = sqlx::query("INSERT INTO user_settings (user_id, treat_since) VALUES ('u', '2026-12-1')").execute(&db).await;
    assert!(bad_since.is_err(), "treat_since is checked");
}

async fn insert_treat(db: &SqlitePool, kind: &str, cost: Option<i64>, weeks: Option<i64>, jar: Option<i64>) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
    sqlx::query("INSERT INTO treats (treat_id, user_id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, created_at) VALUES (?, 'u', 'A treat', ?, ?, ?, ?, '2026-12-09T10:00:00Z')")
        .bind(nanoid::nanoid!(8))
        .bind(kind)
        .bind(cost)
        .bind(weeks)
        .bind(jar)
        .execute(db)
        .await
}

/// A money treat has a cost; a free one has none and unlocks by weeks or by the jar; only a free
/// one unlocks by the jar.
#[tokio::test]
async fn treat_kind_checks() {
    let db = db().await;
    sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
    assert!(insert_treat(&db, "money", None, None, None).await.is_err(), "money without a cost");
    assert!(insert_treat(&db, "free", None, None, None).await.is_err(), "free with neither unlock");
    assert!(insert_treat(&db, "free", None, None, Some(50_000)).await.is_ok(), "free unlocked by the jar");
    assert!(insert_treat(&db, "free", None, Some(4), None).await.is_ok(), "free unlocked by weeks");
    assert!(insert_treat(&db, "free", Some(100), Some(4), None).await.is_err(), "free with a cost");
    assert!(insert_treat(&db, "money", Some(50_000), None, Some(1)).await.is_err(), "money unlocked by the jar");
    assert!(insert_treat(&db, "money", Some(50_000), Some(2), None).await.is_ok());
    assert!(insert_treat(&db, "money", Some(50_000), Some(53), None).await.is_err(), "at most 52 weeks");
}

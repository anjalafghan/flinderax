//! `joy import`: copies the old app's database into a new, empty one for this app.
//!
//! The old file is only ever opened read-only. Every table of it is accounted for: the kept ones
//! are copied through their `TableMap` (every column copied, converted or dropped with a reason),
//! removed features and tables that wait for later stages are written to JSON archives, and any
//! other table stops the import. All of the new rows go in one transaction, are read back and
//! compared, and the result must pass `foreign_key_check` and `integrity_check` before it commits.

pub mod archive;
mod convert;
mod kept;
pub mod tables;

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};
use serde_json::{Map, Value};
use sqlx::{
    Row, Sqlite, SqliteConnection,
    pool::PoolConnection,
    sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions},
};

use archive::{Val, quote_ident, typed_select};
use tables::{Conv, DERIVED, Fate, KEPT, NEW_EMPTY, REPLACED, TableMap};

use crate::rules::alerts::Direction;

/// What an import did: per kept table, the old and new row counts; per archived table, its rows.
#[derive(Debug, Default)]
pub struct ImportReport {
    /// (new table, old rows, new rows), parent before child.
    pub tables: Vec<(String, u64, u64)>,
    /// Removed features, and the values of dropped columns (`table.column`), in `removed-<day>.json`.
    pub archived: Vec<(String, u64)>,
    /// Tables later stages import, recorded in `pending-<day>.json`.
    pub pending: Vec<(String, u64)>,
    pub archive_files: Vec<PathBuf>,
    /// `foreign_key_check: …` and `integrity_check: …` on the new database.
    pub integrity: Vec<String>,
    /// Data repairs made while copying (name, rows changed), e.g. CRED credits re-filed `transfer`.
    pub repairs: Vec<(String, u64)>,
    pub notes: Vec<String>,
}

const USER_TABLES: &str = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> '_sqlx_migrations' ORDER BY name";

/// Imports `from` (the old database, read-only) into `to` (created and migrated; refused unless
/// empty), writing the archives into `archive_dir`, named after `today` (the local day).
pub async fn run(from: &Path, to: &Path, archive_dir: &Path, today: time::Date) -> anyhow::Result<ImportReport> {
    if !from.is_file() {
        bail!("old database {} not found", from.display());
    }
    if to.exists() && std::fs::canonicalize(to)? == std::fs::canonicalize(from)? {
        bail!("--from and --to are the same file ({}); the import writes a new database", from.display());
    }
    let mut report = ImportReport::default();
    let (old_pool, how) = open_old(from).await?;
    report.notes.push(format!("old database opened {how}"));
    let result = import(&old_pool, to, archive_dir, today, &mut report).await;
    old_pool.close().await;
    result.map(|()| report)
}

async fn import(old_pool: &SqlitePool, to: &Path, archive_dir: &Path, today: time::Date, report: &mut ImportReport) -> anyhow::Result<()> {
    let mut old = old_pool.acquire().await?;

    // 1. Every old table has a fate, and every kept table is there.
    let old_tables: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name").fetch_all(&mut *old).await?;
    let unknown: Vec<&str> = old_tables.iter().map(String::as_str).filter(|t| tables::fate(t) == Fate::Unknown).collect();
    if !unknown.is_empty() {
        bail!("the old database has tables the importer does not know: {}. Add each to KEPT, REMOVED or PENDING in src/import/tables.rs", unknown.join(", "));
    }
    let missing: Vec<&str> = KEPT.iter().map(|m| m.old).filter(|t| !old_tables.iter().any(|o| o == t)).collect();
    if !missing.is_empty() {
        bail!("the old database has no {} table(s); is it an old joy database?", missing.join(", "));
    }

    // 2. Every old column of a kept table is copied or dropped on purpose.
    let mut old_cols: HashMap<&str, Vec<String>> = HashMap::new();
    let mut problems = Vec::new();
    for m in KEPT {
        let cols = archive::columns(&mut old, m.old).await?;
        for c in &cols {
            if !m.columns.iter().any(|k| !k.derived && k.old == c) && !m.dropped.iter().any(|(d, _)| d == c) {
                problems.push(format!("{}.{c} is neither copied nor dropped", m.old));
            }
        }
        for k in m.columns.iter().filter(|k| !k.derived && !cols.iter().any(|c| c == k.old)) {
            if k.optional {
                report.notes.push(format!("{}.{} is not in this old database (it predates the column); left at its default", m.old, k.old));
            } else {
                problems.push(format!("{}.{} is missing from the old database", m.old, k.old));
            }
        }
        for (d, _) in m.dropped.iter().filter(|(d, _)| !cols.iter().any(|c| c == d)) {
            problems.push(format!("{}.{d} is listed as dropped but is not in the old database", m.old));
        }
        old_cols.insert(m.old, cols);
    }
    if !problems.is_empty() {
        bail!("the column maps do not match the old database: {}", problems.join("; "));
    }

    // 3. The archives, read before anything is written.
    let (mut removed, mut pending) = (Map::new(), Map::new());
    for t in &old_tables {
        let fate = tables::fate(t);
        // A converted table (Stage 4) is also archived whole: what does not convert is kept there.
        if matches!(fate, Fate::Removed | Fate::Converted | Fate::Pending) {
            let rows = archive::rows_as_json(&mut old, t, None).await?;
            let (list, json) = if fate == Fate::Pending { (&mut report.pending, &mut pending) } else { (&mut report.archived, &mut removed) };
            list.push((t.clone(), rows.len() as u64));
            json.insert(t.clone(), Value::Array(rows));
        }
    }
    for m in KEPT {
        let pk: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?) WHERE pk > 0 ORDER BY pk").bind(m.old).fetch_all(&mut *old).await?;
        for (d, why) in m.dropped {
            let mut cols = if pk.is_empty() { vec!["rowid".to_string()] } else { pk.clone() };
            cols.push(d.to_string());
            let rows = archive::rows_as_json(&mut old, m.old, Some(&cols)).await?;
            let key = format!("{}.{d}", m.old);
            report.archived.push((key.clone(), rows.len() as u64));
            report.notes.push(format!("{key} is not in the new schema ({why}); its values are in the removed archive"));
            removed.insert(key, Value::Array(rows));
        }
    }

    // 4. The new rows, in one transaction left open until the archives are on disk.
    let pool = open_target(to).await?;
    let outcome = async {
        let mut conn = pool.acquire().await?;
        check_new_columns(&mut conn).await?;
        sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;
        if let Err(e) = copy_tables(&mut conn, &mut old, &old_cols, today, report).await {
            rollback(&mut conn).await;
            return Err(e);
        }
        // 5. The archives go to disk before the new rows are committed, so no new database
        // exists without the record of what was not copied into it.
        let day = today.to_string().replace('-', "");
        let written = archive::write(archive_dir, "removed", &day, &Value::Object(removed))
            .and_then(|r| Ok(vec![r, archive::write(archive_dir, "pending", &day, &Value::Object(pending))?]));
        match written {
            Ok(files) => report.archive_files = files,
            Err(e) => {
                rollback(&mut conn).await;
                return Err(e);
            }
        }
        sqlx::query("COMMIT").execute(&mut *conn).await.context("committing the import")?;
        anyhow::Ok(())
    }
    .await;
    pool.close().await;
    outcome
}

async fn rollback(conn: &mut PoolConnection<Sqlite>) {
    let _ = sqlx::query("ROLLBACK").execute(&mut **conn).await;
}

/// The old database, read-only. With no `-wal` file beside it everything is in the main file, so
/// it is opened immutable: SQLite then takes no locks and creates no `-wal` / `-shm` files next to
/// it (a plain read-only open of a WAL database does, and leaves them behind). With a `-wal` file
/// (a database still in use) it is opened read-only through it, so no committed row is missed.
/// A `-journal` beside it (a rollback-journal database copied mid-transaction) is refused: an
/// immutable open ignores the journal and would read a half-written file, and a plain open would
/// roll the journal back, writing to the old file.
async fn open_old(from: &Path) -> anyhow::Result<(SqlitePool, &'static str)> {
    if PathBuf::from(format!("{}-journal", from.display())).exists() {
        bail!("{}-journal exists beside the old database: the copy was taken mid-transaction; copy it again", from.display());
    }
    let wal = PathBuf::from(format!("{}-wal", from.display())).exists();
    let opts = SqliteConnectOptions::new().filename(from).read_only(true).create_if_missing(false).immutable(!wal);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.with_context(|| format!("opening {} read-only", from.display()))?;
    sqlx::query("SELECT COUNT(*) FROM sqlite_master").fetch_one(&pool).await.with_context(|| format!("reading {}", from.display()))?;
    Ok((pool, if wal { "read-only, through its -wal file" } else { "read-only and immutable (no -wal file beside it)" }))
}

/// The new database at `to`: refused if any table already has rows, then migrated.
async fn open_target(to: &Path) -> anyhow::Result<SqlitePool> {
    // The path as a file name, not pasted into a URL (where `?` or `#` in it would be read as URL syntax).
    let opts = crate::db::sqlite_file_options(to);
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.with_context(|| format!("opening {}", to.display()))?;
    let checked = async {
        let mut held = Vec::new();
        for t in sqlx::query_scalar::<_, String>(USER_TABLES).fetch_all(&pool).await? {
            if REPLACED.contains(&t.as_str()) {
                continue;
            }
            let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {}", quote_ident(&t)))).fetch_one(&pool).await?;
            if n > 0 {
                held.push(format!("{t} {n}"));
            }
        }
        if !held.is_empty() {
            bail!("the target {} already holds data ({}); import only into a new, empty database", to.display(), held.join(", "));
        }
        sqlx::migrate!().run(&pool).await.with_context(|| format!("migrating {}", to.display()))
    }
    .await;
    match checked {
        Ok(()) => Ok(pool),
        Err(e) => {
            pool.close().await;
            Err(e)
        }
    }
}

/// Every table and column of the new schema is filled by a map, so nothing is silently left at a default.
async fn check_new_columns(conn: &mut SqliteConnection) -> anyhow::Result<()> {
    let mut unfilled = Vec::new();
    for t in sqlx::query_scalar::<_, String>(USER_TABLES).fetch_all(&mut *conn).await? {
        let Some(m) = KEPT.iter().find(|m| m.new == t) else {
            if !NEW_EMPTY.iter().chain(DERIVED).any(|(n, _)| *n == t) {
                unfilled.push(format!("table {t}"));
            }
            continue;
        };
        for c in archive::columns(conn, &t).await? {
            if !m.columns.iter().any(|k| k.new == c) {
                unfilled.push(format!("{t}.{c}"));
            }
        }
    }
    if !unfilled.is_empty() {
        bail!("the new schema has columns no map fills: {}. Map each in src/import/tables.rs", unfilled.join(", "));
    }
    Ok(())
}

async fn copy_tables(conn: &mut SqliteConnection, old: &mut SqliteConnection, old_cols: &HashMap<&str, Vec<String>>, today: time::Date, report: &mut ImportReport) -> anyhow::Result<()> {
    // Foreign keys are checked at commit (and by foreign_key_check below), so an account may name
    // a payout account that comes after it.
    sqlx::query("PRAGMA defer_foreign_keys = ON").execute(&mut *conn).await?;
    // The accounts triggers would write balance_history rows of their own; the old history is
    // copied instead. They are put back, unchanged, before the end.
    let triggers: Vec<(String, String)> = sqlx::query_as("SELECT name, sql FROM sqlite_master WHERE type = 'trigger' ORDER BY name").fetch_all(&mut *conn).await?;
    for (name, _) in &triggers {
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP TRIGGER {}", quote_ident(name)))).execute(&mut *conn).await?;
    }
    for m in KEPT {
        if REPLACED.contains(&m.new) {
            sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {}", quote_ident(m.new)))).execute(&mut *conn).await?;
        }
        let (old_n, new_n) = copy_table(conn, old, m, &old_cols[m.old]).await?;
        if old_n != new_n {
            bail!("{}: {old_n} old rows but {new_n} new ones", m.new);
        }
        report.tables.push((m.new.to_string(), old_n, new_n));
    }
    for (_, sql) in &triggers {
        sqlx::query(sqlx::AssertSqlSafe(sql.clone())).execute(&mut *conn).await?;
    }
    // Each account's real figure starts its figure history (S2-R45), as migration 0010 did (S2-R50:
    // no trigger writes figures any more). Like the rows migration 0011 kept, it takes the instant it
    // speaks for as when it was kept, so importing the same copy twice gives the same rows.
    sqlx::query(
        "INSERT INTO balance_figures (account_id, at, paise, source, created_at)
         SELECT account_id, balance_as_of, base_paise, balance_source, balance_as_of FROM accounts WHERE balance_as_of IS NOT NULL ORDER BY rowid",
    )
    .execute(&mut *conn)
    .await?;
    for (t, how) in DERIVED {
        report.notes.push(format!("{t} is filled from the copied rows ({how})"));
    }
    fill_rails(conn).await?;
    card_emis_to_commitments(conn, report).await?;
    drop_phantom_credits(conn, report).await?;
    drop_wallet_texts(conn, report).await?;
    refile_cred_credits(conn, report).await?;
    merge_tags(conn, report).await?;
    redate_end_of_day_snapshots(conn, report).await?;
    // The import's clock: the last write in the copy, so the same copy always imports to the same rows.
    let now = import_clock(conn).await?;
    relink_taps(conn, today, now, report).await?;
    count_envelopes(conn, report).await?;
    convert::run(conn, old, today, &crate::time::to_rfc3339(now), report).await?;
    for (t, how) in tables::CONVERTED {
        report.notes.push(format!("{t} is converted ({how}) and archived whole"));
    }
    for (t, why) in NEW_EMPTY {
        report.notes.push(format!("{t} starts empty ({why})"));
    }
    carry_sequences(conn, old, report).await?;
    freshness_note(conn, old, report).await?;

    let fk = sqlx::query("PRAGMA foreign_key_check").fetch_all(&mut *conn).await?;
    let fk_line = if fk.is_empty() {
        "ok".to_string()
    } else {
        let one = |r: &sqlx::sqlite::SqliteRow| {
            let (t, rowid, parent): (String, Option<i64>, String) = (r.get(0), r.get(1), r.get(2));
            format!("{t} rowid {} -> {parent}", rowid.map_or("?".into(), |r| r.to_string()))
        };
        fk.iter().map(one).collect::<Vec<_>>().join("; ")
    };
    let integrity: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check").fetch_all(&mut *conn).await?;
    let integrity_line = integrity.join("; ");
    report.integrity = vec![format!("foreign_key_check: {fk_line}"), format!("integrity_check: {integrity_line}")];
    if !fk.is_empty() || integrity_line != "ok" {
        bail!("the new database fails its checks: {}", report.integrity.join(" | "));
    }
    Ok(())
}

/// Copies one table: reads every old row (in rowid order), converts it, inserts it, then reads the
/// new table back and checks each value landed exactly as written. Returns (old rows, new rows).
async fn copy_table(conn: &mut SqliteConnection, old: &mut SqliteConnection, m: &TableMap, old_cols: &[String]) -> anyhow::Result<(u64, u64)> {
    let cols: Vec<_> = m.columns.iter().filter(|k| k.derived || old_cols.iter().any(|c| c == k.old)).collect();
    let exprs: Vec<String> = cols.iter().map(|k| if k.derived { format!("({})", k.old) } else { quote_ident(k.old) }).collect();
    let sql = format!("SELECT rowid, {} FROM {} ORDER BY rowid", typed_select(&exprs), quote_ident(m.old));
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql)).fetch_all(&mut *old).await.with_context(|| format!("reading {}", m.old))?;

    let names: Vec<String> = cols.iter().map(|k| quote_ident(k.new)).collect();
    let insert = format!("INSERT INTO {} ({}) VALUES ({})", quote_ident(m.new), names.join(", "), vec!["?"; names.len()].join(", "));
    let mut written = Vec::with_capacity(rows.len());
    for row in &rows {
        let rowid: i64 = row.try_get(0)?;
        let vals = archive::decode(row, 1, cols.len()).with_context(|| format!("{} rowid {rowid}", m.old))?;
        let vals = cols
            .iter()
            .zip(vals)
            .map(|(k, v)| convert(k.conv, v).map_err(|why| anyhow::anyhow!("{} rowid {rowid} column {}: {why}", m.old, k.new)))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let mut q = sqlx::query(sqlx::AssertSqlSafe(insert.clone()));
        for v in &vals {
            q = match v {
                Val::Null => q.bind(None::<i64>),
                Val::Int(i) => q.bind(*i),
                Val::Real(f) => q.bind(*f),
                Val::Text(s) => q.bind(s.clone()),
                Val::Blob(b) => q.bind(b.clone()),
            };
        }
        q.execute(&mut *conn).await.with_context(|| format!("writing {} rowid {rowid}", m.new))?;
        written.push(vals);
    }

    let back_exprs: Vec<String> = cols.iter().map(|k| quote_ident(k.new)).collect();
    let back = format!("SELECT {} FROM {} ORDER BY rowid", typed_select(&back_exprs), quote_ident(m.new));
    let back_rows = sqlx::query(sqlx::AssertSqlSafe(back)).fetch_all(&mut *conn).await?;
    for (i, (row, want)) in back_rows.iter().zip(&written).enumerate() {
        let got = archive::decode(row, 0, cols.len())?;
        if let Some((k, _)) = cols.iter().zip(got.iter().zip(want)).find(|(_, (g, w))| g != w) {
            bail!("{} row {} column {} reads back differently than it was written", m.new, i + 1, k.new);
        }
    }
    Ok((rows.len() as u64, back_rows.len() as u64))
}

/// One old value as the new column stores it, or why it can't be.
fn convert(conv: Conv, v: Val) -> Result<Val, String> {
    match (conv, v) {
        (Conv::Copy, v) | (_, v @ Val::Null) => Ok(v),
        (Conv::OldTs, Val::Text(s)) => crate::time::parse_old_sqlite_ts(&s).map(Val::Text).ok_or_else(|| format!("{s:?} is not an old timestamp (YYYY-MM-DD HH:MM:SS)")),
        (Conv::UnixTs, Val::Int(i)) => crate::time::unix_to_rfc3339(i).map(Val::Text).ok_or_else(|| format!("{i} is not a unix time")),
        (Conv::OldTs, other) => Err(format!("{other:?} is not an old timestamp (YYYY-MM-DD HH:MM:SS)")),
        (Conv::UnixTs, other) => Err(format!("{other:?} is not unix seconds")),
    }
}

/// A railway wallet's own text as the old app kept it ("debited from your RWallet Account"): it
/// names the wallet and prints no masked digits. The import's own copy of the rule live ingest
/// dropped (a wallet is an account now, found by `accounts.text_names`).
fn is_old_wallet_text(text: &str) -> bool {
    static WALLET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\br-?\s?wallet\b|\birctc\s+e-?wallet\b").expect("a fixed pattern"));
    WALLET.is_match(text) && crate::rules::alerts::masked_digits(text).is_empty()
}

/// The old app kept a railway wallet's own texts as transactions with no account or card. They are
/// money inside the wallet, never bank money, so they go; a row a move points at is left alone.
async fn drop_wallet_texts(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT txn_id, raw_text FROM transactions
          WHERE account_id IS NULL AND card_id IS NULL AND raw_text IS NOT NULL
            AND txn_id NOT IN (SELECT to_txn_id FROM moves WHERE to_txn_id IS NOT NULL)
            AND txn_id NOT IN (SELECT from_txn_id FROM moves WHERE from_txn_id IS NOT NULL)",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut dropped = 0u64;
    for (txn_id, raw) in rows {
        if is_old_wallet_text(&raw) {
            dropped += sqlx::query("DELETE FROM transactions WHERE txn_id = ?").bind(&txn_id).execute(&mut *conn).await?.rows_affected();
        }
    }
    report.repairs.push(("wallet_texts_dropped".to_string(), dropped));
    Ok(())
}

/// Before 11 Nov 2026 (old commit fe499c5) the old app's statement import read the Dr/Cr flag after
/// the balance instead of after the amount, and its 10 Nov Kotak import left credits mirroring real
/// debits (S2-R40). A credit is such a phantom when a debit on the same account has the same day,
/// amount and reference, both rows are statement rows, and the credit was made before the fix. They
/// are dropped (the statement lists only the debits); only their count is reported.
async fn drop_phantom_credits(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    // Compared as instants (`datetime`), never as text, whatever the stored form of the time.
    const PHANTOM: &str = "SELECT c.txn_id FROM transactions AS c
          WHERE c.direction = 'credit' AND c.on_statement = 1 AND c.rrn IS NOT NULL AND c.account_id IS NOT NULL
            AND datetime(c.created_at) < datetime('2026-11-11T00:00:00Z')
            AND EXISTS (SELECT 1 FROM transactions d
                         WHERE d.direction = 'debit' AND d.on_statement = 1 AND d.account_id = c.account_id
                           AND d.occurred_on = c.occurred_on AND d.amount_paise = c.amount_paise AND d.rrn = c.rrn)";
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE TEMP TABLE phantom_credits AS {PHANTOM}"))).execute(&mut *conn).await?;
    // The transfer matching linked some bank moves to a phantom credit. Every one of them goes
    // (S2-R44): even one also linked to a real debit was paired against the phantom, and keeping it
    // would shield that debit from the transfer matching. The debit stays, to be matched again.
    let moves_dropped = sqlx::query(
        "DELETE FROM moves WHERE source = 'bank'
            AND (to_txn_id IN (SELECT txn_id FROM phantom_credits) OR from_txn_id IN (SELECT txn_id FROM phantom_credits))",
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    // A tap linked to one keeps the tap and loses the link.
    let links_cleared = sqlx::query("UPDATE moves SET to_txn_id = NULL WHERE to_txn_id IN (SELECT txn_id FROM phantom_credits)").execute(&mut *conn).await?.rows_affected()
        + sqlx::query("UPDATE moves SET from_txn_id = NULL WHERE from_txn_id IN (SELECT txn_id FROM phantom_credits)").execute(&mut *conn).await?.rows_affected();
    let dropped = sqlx::query("DELETE FROM transactions WHERE txn_id IN (SELECT txn_id FROM phantom_credits)").execute(&mut *conn).await?.rows_affected();
    sqlx::query("DROP TABLE phantom_credits").execute(&mut *conn).await?;
    report.repairs.push(("phantom_bank_moves_dropped".to_string(), moves_dropped));
    report.repairs.push(("phantom_move_links_cleared".to_string(), links_cleared));
    report.repairs.push(("phantom_statement_credits_dropped".to_string(), dropped));
    Ok(())
}

/// Each copied row's structural fact (`transactions.rail`), decided from its text and payee as
/// ingest decides it (`rules::classify::rail_of`). Every later step reads it.
/// S6-R1: every copied card EMI joins the one list of payments, as migration 0032 made the live
/// ones (the same statement).
async fn card_emis_to_commitments(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let n = sqlx::query(crate::db::money::commitments::CARD_EMIS_TO_COMMITMENTS).execute(&mut *conn).await?.rows_affected();
    report.notes.push(format!("card_emis: {n} rows copied into commitments as card-paid savings payments (S6-R1)"));
    Ok(())
}

async fn fill_rails(conn: &mut SqliteConnection) -> anyhow::Result<()> {
    let rows: Vec<(String, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT txn_id, direction, raw_text, merchant FROM transactions ORDER BY rowid").fetch_all(&mut *conn).await?;
    for (txn_id, direction, raw, merchant) in rows {
        if let Some(rail) = crate::rules::classify::rail_of(Direction::parse(&direction), raw.as_deref(), merchant.as_deref()) {
            sqlx::query("UPDATE transactions SET rail = ? WHERE txn_id = ?").bind(rail.as_str()).bind(&txn_id).execute(&mut *conn).await?;
        }
    }
    Ok(())
}

/// S7-T4: the old app's categories merged as migration 0053 merges the live ones (the same SQL).
async fn merge_tags(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let mut n = 0;
    for sql in crate::rules::categories::MERGE_SQL.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        n += sqlx::query(sqlx::AssertSqlSafe(sql.to_string())).execute(&mut *conn).await?.rows_affected();
    }
    report.repairs.push(("tags_merged".to_string(), n));
    Ok(())
}

/// Card bills paid through CRED come back as credits tagged "PAID VIA CRE(D)": money passing
/// through, which the old app often filed as income. Each such credit is re-filed `transfer`, by the
/// same rule ingest uses (its rail, `rules::classify`); one a person locked by hand is left alone and noted.
async fn refile_cred_credits(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let income: Vec<(String, i64)> = sqlx::query_as(
        "SELECT txn_id, category_locked FROM transactions WHERE direction = 'credit' AND category = 'income' AND rail = 'cred' ORDER BY rowid",
    )
    .fetch_all(&mut *conn)
    .await?;
    let (mut refiled, mut locked) = (0u64, 0u64);
    for (txn_id, is_locked) in income {
        if is_locked != 0 {
            locked += 1;
            continue;
        }
        sqlx::query("UPDATE transactions SET category = 'transfer' WHERE txn_id = ?").bind(&txn_id).execute(&mut *conn).await?;
        refiled += 1;
    }
    report.repairs.push(("cred_credits_refiled".to_string(), refiled));
    if locked > 0 {
        report.notes.push(format!("{locked} CRED credit(s) filed income and locked by hand were left as income; re-file them by hand if they were card bills"));
    }
    Ok(())
}

/// The new app reads a card snapshot by its local day; the old app read its UTC day. A snapshot
/// stored at exactly 23:59:00 or 23:59:59 UTC is no time the old app wrote on its own (statement
/// snapshots are 18:29:59 UTC, typed ones the clock's): it was typed by hand for "the end of that
/// UTC day". Read locally it would fall on the next day (05:29 in India), so it is re-dated to the
/// end of the same calendar day in local time, where the old app counted it. Only the count is
/// reported.
async fn redate_end_of_day_snapshots(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT snapshot_id, created_at FROM card_snapshots WHERE substr(created_at, 11) IN ('T23:59:00Z', 'T23:59:59Z') ORDER BY rowid").fetch_all(&mut *conn).await?;
    let mut n = 0u64;
    for (id, at) in rows {
        let Some(day) = crate::rules::dates::parse_ymd_prefix(&at) else { continue };
        let end = crate::time::to_rfc3339(crate::time::end_of_local_day(day, IMPORT_OFFSET_MINUTES));
        n += sqlx::query("UPDATE card_snapshots SET created_at = ? WHERE snapshot_id = ?").bind(&end).bind(&id).execute(&mut *conn).await?.rows_affected();
    }
    report.repairs.push(("card_snapshots_end_of_day_redated".to_string(), n));
    Ok(())
}

/// The links between "I moved" taps and the bank rows are worked out again from the facts once,
/// for every imported tap (S3-R11), so the new rules (S3-R6, S3-R9, S3-R11) apply from cutover and a
/// later write changes nothing. A pair's own moves are dated when the pair was in. Only the count of
/// taps is reported.
async fn relink_taps(conn: &mut SqliteConnection, today: time::Date, now: time::OffsetDateTime, report: &mut ImportReport) -> anyhow::Result<()> {
    // The plan as of the import's day, under the household's offset (the app's default).
    let n = crate::db::money::tap_links::relink_imported(conn, today, IMPORT_OFFSET_MINUTES, now).await.map_err(|e| anyhow::anyhow!("relinking the taps: {}", e.1))?;
    report.repairs.push(("taps_relinked".to_string(), n));
    Ok(())
}

/// The import's "now": the last write in the copy (a move or a bank row), so the same copy always
/// imports to the same rows. Rows the import itself makes (relinked moves, Stage 4's conversions)
/// take it as their time.
async fn import_clock(conn: &mut SqliteConnection) -> anyhow::Result<time::OffsetDateTime> {
    let last: Option<String> = sqlx::query_scalar("SELECT MAX(created_at) FROM (SELECT created_at FROM moves UNION ALL SELECT created_at FROM transactions)").fetch_one(&mut *conn).await?;
    Ok(last.as_deref().and_then(|l| time::OffsetDateTime::parse(l, &time::format_description::well_known::Rfc3339).ok()).unwrap_or(time::OffsetDateTime::UNIX_EPOCH))
}

/// Stage 3: every want goal is an envelope. It arrives unchanged (its monthly amount unset, so it
/// follows its date as before); only the count of live ones is reported (S3-R13: one put away is
/// no envelope).
async fn count_envelopes(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goals WHERE bucket = 'wants' AND archived = 0").fetch_one(&mut *conn).await?;
    report.repairs.push(("want_goals_as_envelopes".to_string(), n as u64));
    Ok(())
}

/// The household's offset from UTC for the import's own working (the app's default, IST).
const IMPORT_OFFSET_MINUTES: i64 = 330;

/// AUTOINCREMENT high-water marks come across, so an id freed by a deleted row (a date someone
/// may still hold a link to) is never given to a new row.
async fn carry_sequences(conn: &mut SqliteConnection, old: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let has_seq: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'sqlite_sequence')").fetch_one(&mut *old).await?;
    if !has_seq {
        return Ok(());
    }
    let old_seq: BTreeMap<String, i64> = sqlx::query_as::<_, (String, i64)>("SELECT name, seq FROM sqlite_sequence").fetch_all(&mut *old).await?.into_iter().collect();
    let mut carried = 0;
    for m in KEPT {
        let Some(seq) = old_seq.get(m.old) else { continue };
        let sql: String = sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?").bind(m.new).fetch_one(&mut *conn).await?;
        if !sql.to_ascii_uppercase().contains("AUTOINCREMENT") {
            continue;
        }
        let done = sqlx::query("UPDATE sqlite_sequence SET seq = MAX(seq, ?) WHERE name = ?").bind(seq).bind(m.new).execute(&mut *conn).await?;
        if done.rows_affected() == 0 {
            sqlx::query("INSERT INTO sqlite_sequence (name, seq) VALUES (?, ?)").bind(m.new).bind(seq).execute(&mut *conn).await?;
        }
        carried += 1;
    }
    report.notes.push(format!("sqlite_sequence carried for {carried} tables: ids freed by deleted rows are never reused"));
    Ok(())
}

/// How the accounts' balance freshness was set, for the report.
async fn freshness_note(conn: &mut SqliteConnection, old: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let by_source: Vec<(Option<String>, i64)> = sqlx::query_as("SELECT balance_source, COUNT(*) FROM accounts GROUP BY 1 ORDER BY 1").fetch_all(&mut *conn).await?;
    let counts = by_source.iter().map(|(s, n)| format!("{} {n}", s.as_deref().unwrap_or("unset"))).collect::<Vec<_>>().join(", ");
    let later: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM accounts a WHERE a.updated_at > (SELECT MAX(s.created_at) FROM balance_snapshots s WHERE s.account_id = a.account_id)")
            .fetch_one(&mut *old)
            .await?;
    report.notes.push(format!("accounts.balance_source: {counts}; {later} account(s) changed after their latest snapshot keep that snapshot's time as balance_as_of"));
    Ok(())
}

impl std::fmt::Display for ImportReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names = self.tables.iter().map(|t| t.0.len()).chain(self.archived.iter().chain(&self.pending).map(|t| t.0.len()));
        let w = names.max().unwrap_or(5).max(5);
        writeln!(f, "  {:<w$} {:>8} {:>8}", "table", "old", "new")?;
        for (t, o, n) in &self.tables {
            writeln!(f, "  {t:<w$} {o:>8} {n:>8}{}", if o == n { "" } else { "  MISMATCH" })?;
        }
        let file = |prefix: &str| {
            let found = self.archive_files.iter().find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix)));
            found.map(|p| p.display().to_string()).unwrap_or_default()
        };
        writeln!(f, "\nRemoved features and dropped columns, archived to {}", file("removed-"))?;
        for (t, n) in &self.archived {
            writeln!(f, "  {t:<w$} {n:>8}")?;
        }
        writeln!(f, "\nWaiting for later stages, recorded in {}", file("pending-"))?;
        for (t, n) in &self.pending {
            writeln!(f, "  {t:<w$} {n:>8}")?;
        }
        writeln!(f, "\nRepairs (rows changed while copying)")?;
        for (r, n) in &self.repairs {
            writeln!(f, "  {r:<w$} {n:>8}")?;
        }
        writeln!(f, "\nChecks on the new database")?;
        for line in &self.integrity {
            writeln!(f, "  {line}")?;
        }
        writeln!(f, "\nNotes")?;
        for n in &self.notes {
            writeln!(f, "  - {n}")?;
        }
        Ok(())
    }
}

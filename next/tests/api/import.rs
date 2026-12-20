//! The importer: the old database in, the new one out, every row accounted for.

use std::path::{Path, PathBuf};

use joy_next::import::{self, ImportReport, tables};
use serde_json::Value;
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions};

const FIXTURE: &str = include_str!("../fixtures/old_small.sql");

/// The day the archives are named after.
fn today() -> time::Date {
    time::macros::date!(2026-12-09)
}

/// A scratch folder of its own.
fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("joy-import-{}-{}", std::process::id(), nanoid::nanoid!(8)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn open(path: &Path) -> SqlitePool {
    sqlx::SqlitePool::connect_with(SqliteConnectOptions::new().filename(path).create_if_missing(true)).await.unwrap()
}

/// An old database at `dir/old.db` built from `sql`, left in WAL mode like production (and closed,
/// so no `-wal` file is left beside it).
async fn old_db_from(dir: &Path, sql: &str) -> PathBuf {
    let path = dir.join("old.db");
    let pool = open(&path).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&pool).await.unwrap();
    sqlx::query("PRAGMA journal_mode = WAL").execute(&pool).await.unwrap();
    pool.close().await;
    path
}

async fn old_db(dir: &Path) -> PathBuf {
    old_db_from(dir, FIXTURE).await
}

/// The fixture as a copy older than old migration 13 (no `accounts.purpose`).
fn older_fixture() -> String {
    FIXTURE.lines().filter(|l| !l.contains("-- newer-schema")).collect::<Vec<_>>().join("\n")
}

async fn alter_old(path: &Path, sql: &str) {
    let pool = open(path).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&pool).await.unwrap();
    pool.close().await;
}

/// Imports a fresh copy of the fixture: (scratch dir, old path, new path, report).
async fn imported() -> (PathBuf, PathBuf, PathBuf, ImportReport) {
    let dir = scratch();
    let old = old_db(&dir).await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    (dir, old, new, report)
}

async fn count(pool: &SqlitePool, table: &str) -> u64 {
    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM \"{table}\""))).fetch_one(pool).await.unwrap() as u64
}

async fn table_names(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name").fetch_all(pool).await.unwrap()
}

/// Every row of `table` in rowid order, each value as SQLite's `quote()` writes it (type and all).
async fn dump(pool: &SqlitePool, table: &str) -> Vec<String> {
    let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?) ORDER BY cid").bind(table).fetch_all(pool).await.unwrap();
    let exprs = cols.iter().map(|c| format!("quote(\"{c}\")")).collect::<Vec<_>>().join(" || '|' || ");
    let order = if table == "sqlite_sequence" { "name" } else { "rowid" };
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT {exprs} FROM \"{table}\" ORDER BY {order}"))).fetch_all(pool).await.unwrap()
}

fn archive(report: &ImportReport, kind: &str) -> serde_json::Map<String, Value> {
    let path = report.archive_files.iter().find(|p| p.file_name().unwrap().to_str().unwrap().starts_with(kind)).expect("archive file");
    let name = path.file_name().unwrap().to_str().unwrap();
    let day = name.trim_start_matches(kind).trim_start_matches('-').trim_end_matches(".json");
    assert!(day.len() == 8 && day.chars().all(|c| c.is_ascii_digit()), "{name} is <kind>-YYYYMMDD.json");
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).unwrap()).unwrap().as_object().unwrap().clone()
}

#[tokio::test]
async fn imports_every_kept_table() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    assert_eq!(report.tables.len(), tables::KEPT.len());
    // A person's note becomes one more fact, and a last_contact_on no touch backs one more catch-up
    // (Stage 4), after the copy.
    let notes: u64 = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM people WHERE trim(note) <> ''").fetch_one(&old).await.unwrap() as u64;
    for m in tables::KEPT {
        let (o, n) = (count(&old, m.old).await, count(&new, m.new).await);
        assert!(o > 0, "the fixture has rows in {}", m.old);
        let added = match m.new {
            "person_facts" => notes,
            "catch_ups" => 1,
            // S6-R1: each card EMI joins the payments list after the copy.
            "commitments" => count(&old, "card_emis").await,
            _ => 0,
        };
        assert_eq!(o + added, n, "{}", m.new);
        assert!(report.tables.contains(&(m.new.to_string(), o, o)), "{} in the report", m.new);
    }
    // The new schema has no table the maps don't fill, but the new ones that start empty.
    let mut kept: Vec<&str> =
        tables::KEPT.iter().map(|m| m.new).chain(tables::NEW_EMPTY.iter().chain(tables::DERIVED).map(|(t, _)| *t)).collect();
    kept.sort();
    for (t, _) in tables::NEW_EMPTY {
        assert_eq!(count(&new, t).await, 0, "{t} starts empty");
    }
    // Each account with a real figure starts its figure history with it (S2-R45).
    let figures: (i64, i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM balance_figures), (SELECT COUNT(*) FROM accounts WHERE balance_as_of IS NOT NULL)").fetch_one(&new).await.unwrap();
    assert_eq!(figures.0, figures.1);
    // Every account's real figure is its old balance; no moves come over.
    let off: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM accounts WHERE base_paise <> balance_paise").fetch_one(&new).await.unwrap();
    assert_eq!(off, 0);
    let new_tables: Vec<String> = table_names(&new).await.into_iter().filter(|t| !tables::is_internal(t)).collect();
    assert_eq!(new_tables, kept);
    // Values come across exactly: money, reals, text.
    let (paise, lat): (i64, f64) = sqlx::query_as("SELECT (SELECT SUM(amount_paise) FROM transactions), (SELECT lat FROM joy_activities WHERE id = 1)").fetch_one(&new).await.unwrap();
    assert_eq!((paise, lat), (17845001, 19.0176));
    // The old app kept no note (money-first cutover, D1): every imported row's note starts blank.
    let notes: (i64, i64) = sqlx::query_as("SELECT COUNT(*), COUNT(note) FROM transactions").fetch_one(&new).await.unwrap();
    assert!(notes.0 > 0 && notes.1 == 0, "{notes:?}");
}

#[tokio::test]
async fn old_timestamps_become_utc() {
    let (_dir, _old, new, _) = imported().await;
    let new = open(&new).await;
    let s = |sql: &'static str| {
        let new = new.clone();
        async move { sqlx::query_scalar::<_, Option<String>>(sql).fetch_one(&new).await.unwrap() }
    };
    assert_eq!(s("SELECT created_at FROM transactions WHERE txn_id = 't1'").await.as_deref(), Some("2026-12-09T04:34:25Z"));
    assert_eq!(s("SELECT created_at FROM users WHERE user_id = 'u3'").await.as_deref(), Some("2026-11-03T23:59:59Z"));
    assert_eq!(s("SELECT updated_at FROM merchant_rules WHERE pattern = 'uber'").await, None, "a NULL stays NULL");
    assert_eq!(s("SELECT recorded_at FROM balance_history ORDER BY history_id LIMIT 1").await.unwrap().len(), 20);
    // Unix seconds become instants.
    assert_eq!(s("SELECT created_at FROM api_tokens WHERE id = 'tok1'").await.as_deref(), Some("2025-11-24T16:00:00Z"));
    assert_eq!(s("SELECT revoked_at FROM api_tokens WHERE id = 'tok2'").await.as_deref(), Some("2025-12-06T05:46:40Z"));
    assert_eq!(s("SELECT transfer_confirmed_at FROM transactions WHERE txn_id = 't2'").await.as_deref(), Some("2025-12-01T13:00:00Z"));
    assert_eq!(s("SELECT created_at FROM audit_log").await.as_deref(), Some("2025-12-01T14:40:00Z"));
    // The Jar keeps its own formats.
    assert_eq!(s("SELECT created_at FROM couples").await.as_deref(), Some("2026-11-04 08:15:00"));
    assert_eq!(s("SELECT created_at FROM joy_settlements").await.as_deref(), Some("2026-12-05 15:00:00"));
    let (picked, kind): (i64, String) = sqlx::query_as("SELECT picked_at, typeof(picked_at) FROM joy_history WHERE id = 1").fetch_one(&new).await.unwrap();
    assert_eq!((picked, kind.as_str()), (1764100000, "integer"));
}

#[tokio::test]
async fn account_freshness_from_latest_snapshot() {
    let (_dir, _old, new, _) = imported().await;
    let new = open(&new).await;
    type Freshness = (String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Freshness> =
        sqlx::query_as("SELECT account_id, balance_as_of, balance_source, purpose FROM accounts ORDER BY account_id").fetch_all(&new).await.unwrap();
    let want = |id: &str, at: &str, src: &str, purpose: Option<&str>| (id.to_string(), Some(at.to_string()), Some(src.to_string()), purpose.map(String::from));
    assert_eq!(
        rows,
        vec![
            want("a_cash", "2026-11-15T10:20:30Z", "estimate", None),
            want("a_hdfc", "2026-12-04T07:30:00Z", "typed", None),
            want("a_kotak", "2026-12-02T06:00:00Z", "statement", None),
            want("a_rd", "2026-12-03T12:00:00Z", "estimate", Some("dates")),
        ]
    );
    let hdfc: (i64, Option<String>) = sqlx::query_as("SELECT balance_paise, payout_account_id FROM accounts WHERE account_id = 'a_hdfc'").fetch_one(&new).await.unwrap();
    assert_eq!(hdfc, (1234567, Some("a_rd".into())));
}

#[tokio::test]
async fn balance_history_is_copied_not_regenerated() {
    let (_dir, old, new, _) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    // The accounts triggers must not add rows of their own during the import…
    assert_eq!(dump(&old, "balance_history").await.len(), dump(&new, "balance_history").await.len());
    let ids: Vec<i64> = sqlx::query_scalar("SELECT history_id FROM balance_history ORDER BY history_id").fetch_all(&new).await.unwrap();
    let old_ids: Vec<i64> = sqlx::query_scalar("SELECT history_id FROM balance_history ORDER BY history_id").fetch_all(&old).await.unwrap();
    assert_eq!(ids, old_ids);
    // …and they are back afterwards.
    let triggers: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'trigger' ORDER BY name").fetch_all(&new).await.unwrap();
    // (The figure history has no triggers since S2-R50: the app writes it.)
    assert_eq!(triggers, ["clear_personal_extra", "clear_savings_spend", "trg_accounts_balance_insert", "trg_accounts_balance_update"]);
    sqlx::query("UPDATE accounts SET balance_paise = balance_paise + 1 WHERE account_id = 'a_cash'").execute(&new).await.unwrap();
    assert_eq!(count(&new, "balance_history").await, old_ids.len() as u64 + 1);
}

#[tokio::test]
async fn ids_are_never_reused() {
    let (_dir, _old, new, report) = imported().await;
    let new = open(&new).await;
    let seq: Vec<(String, i64)> = sqlx::query_as("SELECT name, seq FROM sqlite_sequence WHERE name IN ('joy_history', 'push_subscriptions', 'balance_history', 'goal_contributions') ORDER BY name")
        .fetch_all(&new)
        .await
        .unwrap();
    assert_eq!(seq, [("balance_history".into(), 6), ("goal_contributions".into(), 5), ("joy_history".into(), 3), ("push_subscriptions".into(), 2)]);
    let id: i64 = sqlx::query_scalar("INSERT INTO joy_history (couple_id, activity_id, outcome) VALUES ('c1', 1, 'did_it') RETURNING id").fetch_one(&new).await.unwrap();
    assert_eq!(id, 4, "a deleted date's id (and any link to it) is never given to a new one");
    assert!(report.notes.iter().any(|n| n.contains("sqlite_sequence")), "{:?}", report.notes);
}

#[tokio::test]
async fn removed_features_go_to_archive() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    let removed = archive(&report, "removed");
    let old_tables = table_names(&old).await;
    let mut checked = 0;
    for t in old_tables.iter().filter(|t| tables::fate(t) == tables::Fate::Removed) {
        let rows = removed.get(t.as_str()).unwrap_or_else(|| panic!("{t} archived")).as_array().unwrap();
        assert_eq!(rows.len() as u64, count(&old, t).await, "{t}");
        assert!(report.archived.contains(&(t.clone(), rows.len() as u64)), "{t} in the report");
        assert!(!table_names(&new).await.contains(t), "{t} is not in the new schema");
        checked += 1;
    }
    for t in tables::REMOVED {
        assert!(removed.contains_key(*t), "{t}");
    }
    assert!(removed.contains_key("disciplines") && removed.contains_key("discipline_checks"));
    assert!(checked >= tables::REMOVED.len() + 2);
    // Rows are objects keyed by column, typed as stored; a BLOB is base64 with a marker.
    assert_eq!(removed["joy_savings"][0]["amount"], 500000);
    assert_eq!(removed["joy_savings"][0]["note"], "trip");
    assert_eq!(removed["joy_wants"].as_array().unwrap().len(), 2);
    assert_eq!(removed["activity_log"][0]["ref_id"], serde_json::json!({"$base64": "AP8Q"}));
    // Dropped columns are kept too, by row.
    let from_savings = removed["joy_history.from_savings"].as_array().unwrap();
    assert_eq!(from_savings.len(), 2);
    assert_eq!(from_savings[1]["id"], 2);
    assert_eq!(from_savings[1]["from_savings"], 300000);
    let set_on = removed["accounts.balance_set_on"].as_array().unwrap();
    assert_eq!(set_on.len(), 4);
    assert_eq!(set_on[0], serde_json::json!({"account_id": "a_hdfc", "balance_set_on": "2026-12-05"}));
    assert_eq!(set_on[3]["balance_set_on"], Value::Null);
    assert_eq!(removed["accounts.updated_at"][0]["updated_at"], "2026-12-05 08:00:00");
    assert!(report.archived.contains(&("accounts.updated_at".into(), 4)));
}

#[tokio::test]
async fn later_tables_wait_for_their_stage() {
    let (_dir, old, _new, report) = imported().await;
    let old = open(&old).await;
    let pending = archive(&report, "pending");
    let mut seen = 0;
    for t in table_names(&old).await.iter().filter(|t| tables::fate(t) == tables::Fate::Pending) {
        let rows = pending.get(t.as_str()).unwrap_or_else(|| panic!("{t} recorded")).as_array().unwrap();
        assert_eq!(rows.len() as u64, count(&old, t).await, "{t}");
        assert!(report.pending.contains(&(t.clone(), rows.len() as u64)), "{t} in the report");
        seen += 1;
    }
    assert!(seen >= 3, "the named tables: {seen}");
    for t in ["card_events", "card_running_state", "analyses"] {
        assert!(pending.contains_key(t), "{t}");
    }
    // Stage 4 imports People, Health and the diet tables: nothing of theirs waits any more.
    for t in ["people", "person_facts", "person_dates", "touches", "followups", "health_marks", "diet_weeks", "diet_habits"] {
        assert!(!pending.contains_key(t), "{t} is no longer pending");
    }
    // Verbatim: nothing converted.
    assert_eq!(pending["card_events"][0]["timestamp"], "2026-12-02 10:00:00");
    assert_eq!(pending["analyses"][0]["created_on"], "2026-12-01");
}

/// The Stage 2 money tables: (old table, new table) are the same name.
const MONEY_TABLES: &[&str] = &[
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
];

#[tokio::test]
async fn money_tables_import_one_for_one() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    // S6-R1: the card EMIs that join the payments list after the copy are not counted here
    // (`card_emis_become_card_paid_savings_payments`).
    let emis: Vec<String> = sqlx::query_scalar("SELECT emi_id FROM card_emis").fetch_all(&old).await.unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM commitments WHERE commitment_id IN ('{}')", emis.join("','")))).execute(&new).await.unwrap();
    for t in MONEY_TABLES {
        assert_eq!(tables::fate(t), tables::Fate::Kept, "{t}");
        let (o, n) = (count(&old, t).await, count(&new, t).await);
        assert!(o >= 2, "the fixture has two rows in {t}");
        assert_eq!(o, n, "{t}");
        assert!(report.tables.contains(&(t.to_string(), o, n)), "{t} in the report");
    }
    // The cadence columns survive unchanged.
    type Cadence = (String, String, i64, Option<String>, Option<String>, i64, Option<i64>, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Cadence> = sqlx::query_as(
        "SELECT commitment_id, frequency, every_months, first_month, waiting_from, spread, due_month, to_account_id, start_month, end_month FROM commitments ORDER BY commitment_id",
    )
    .fetch_all(&new)
    .await
    .unwrap();
    let old_rows: Vec<Cadence> = sqlx::query_as(
        "SELECT commitment_id, frequency, every_months, first_month, waiting_from, spread, due_month, to_account_id, start_month, end_month FROM commitments ORDER BY commitment_id",
    )
    .fetch_all(&old)
    .await
    .unwrap();
    assert_eq!(rows, old_rows);
    let perfume = rows.iter().find(|r| r.0 == "com2").unwrap();
    assert_eq!((perfume.2, perfume.3.as_deref()), (4, Some("2026-10")));
    assert_eq!(rows.iter().find(|r| r.0 == "com3").unwrap().5, 1, "spread");
    // Tax is removed: its column is archived, not imported.
    let removed = archive(&report, "removed");
    let tax = removed["commitments.tax_section"].as_array().unwrap();
    assert_eq!(tax.len(), 5);
    assert!(tax.iter().any(|r| r["tax_section"] == "80C"));
    assert!(report.notes.iter().any(|n| n.contains("commitments.tax_section") && n.contains("tax removed")), "{:?}", report.notes);
    // Instants become UTC `Z`, days and months stay as they were.
    let s = |sql: &'static str| {
        let new = new.clone();
        async move { sqlx::query_scalar::<_, Option<String>>(sql).fetch_one(&new).await.unwrap() }
    };
    assert_eq!(s("SELECT created_at FROM commitments WHERE commitment_id = 'com1'").await.as_deref(), Some("2026-11-12T08:00:00Z"));
    assert_eq!(s("SELECT cleared_at FROM pending_charges WHERE charge_id = 'pc2'").await.as_deref(), Some("2026-11-22T09:00:00Z"));
    assert_eq!(s("SELECT created_at FROM goal_contributions WHERE id = 2").await.as_deref(), Some("2026-12-01T10:00:00Z"));
    assert_eq!(s("SELECT on_day FROM goal_contributions WHERE id = 2").await.as_deref(), Some("2026-12-01"));
    assert_eq!(s("SELECT statement_on FROM card_snapshots WHERE snapshot_id = 'cs1'").await.as_deref(), Some("2026-11-12"));
    // Moves keep their links: the tap, its bank credit, and its cover row.
    type Link = (String, Option<String>, Option<String>, Option<String>, Option<String>);
    let links: Vec<Link> = sqlx::query_as("SELECT source, to_txn_id, from_txn_id, tap_id, idempotency_key FROM moves ORDER BY move_id").fetch_all(&new).await.unwrap();
    assert_eq!(
        links,
        vec![
            ("tap".into(), Some("t2".into()), None, None, Some("idem-1".into())),
            ("bank".into(), None, Some("t1".into()), Some("m1".into()), None),
        ]
    );
    // Every money value as it was.
    for t in MONEY_TABLES {
        let cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?) WHERE name LIKE '%paise%' ORDER BY cid").bind(*t).fetch_all(&new).await.unwrap();
        let old_cols: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)").bind(*t).fetch_all(&old).await.unwrap();
        // A column the old app never had (moves.covered_paise, S3-R4) has nothing to compare.
        for c in cols.into_iter().filter(|c| old_cols.contains(c)) {
            let sum = format!("SELECT SUM(\"{c}\") FROM \"{t}\"");
            let (a, b): (Option<i64>, Option<i64>) =
                (sqlx::query_scalar(sqlx::AssertSqlSafe(sum.clone())).fetch_one(&old).await.unwrap(), sqlx::query_scalar(sqlx::AssertSqlSafe(sum)).fetch_one(&new).await.unwrap());
            assert_eq!(a, b, "{t}.{c}");
        }
    }
}

/// S6-R1: an old database's card EMIs join the one list of payments as the migration makes them:
/// savings payments paid by their card, under the EMI's id, running to their last instalment. The
/// card's own EMI table is still copied as it was.
#[tokio::test]
async fn card_emis_become_card_paid_savings_payments() {
    let (_dir, _old, new, _report) = imported().await;
    let new = open(&new).await;
    type Emi = (String, String, i64, i64, Option<String>, String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Emi> = sqlx::query_as(
        "SELECT commitment_id, label, amount_paise, day_of_month, account_id, bucket, start_month, end_month, card_id
           FROM commitments WHERE card_id IS NOT NULL ORDER BY commitment_id",
    )
    .fetch_all(&new)
    .await
    .unwrap();
    let emi = |id: &str, label: &str, paise, start: &str, end: &str| -> Emi {
        (id.into(), label.into(), paise, 2, Some("a_hdfc".into()), "savings".into(), Some(start.into()), Some(end.into()), Some("card1".into()))
    };
    assert_eq!(rows, vec![emi("emi1", "Phone", 250_000, "2026-11", "2027-04"), emi("emi2", "Laptop", 500_000, "2026-11", "2027-07")]);
    assert_eq!(count(&new, "card_emis").await, 2);
}

#[tokio::test]
async fn cred_credits_are_refiled_on_import() {
    let (_dir, _old, new, report) = imported().await;
    let new = open(&new).await;
    let cats: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT txn_id, category, category_locked FROM transactions WHERE txn_id IN ('t4', 't5', 't6') ORDER BY txn_id").fetch_all(&new).await.unwrap();
    assert_eq!(
        cats,
        vec![
            ("t4".into(), "transfer".into(), 0), // CRED pass-through, filed income by the old app
            ("t5".into(), "income".into(), 1),   // locked by hand: left alone
            ("t6".into(), "income".into(), 0),   // a real salary
        ]
    );
    assert_eq!(report.repairs, vec![
            ("phantom_bank_moves_dropped".to_string(), 0),
            ("phantom_move_links_cleared".to_string(), 0),
            ("phantom_statement_credits_dropped".to_string(), 0),
            ("wallet_texts_dropped".to_string(), 0),
            ("cred_credits_refiled".to_string(), 1),
            ("tags_merged".to_string(), 2),
            ("card_snapshots_end_of_day_redated".to_string(), 0),
            ("taps_relinked".to_string(), 1),
            ("want_goals_as_envelopes".to_string(), 2),
            ("week_targets_from_diet".to_string(), 1),
            ("week_ticks_from_diet".to_string(), 17),
            ("week_targets_from_disciplines".to_string(), 0),
            ("week_ticks_from_disciplines".to_string(), 2),
            ("week_ticks_already_ticked".to_string(), 1),
            ("week_ticks_after_import_day_dropped".to_string(), 2),
            ("treats_from_rewards".to_string(), 1),
            ("treats_from_perks".to_string(), 1),
            ("rewards_archived_only".to_string(), 2),
            ("treat_unlock_weeks_capped".to_string(), 0),
            ("treat_names_cut".to_string(), 0),
            ("person_notes_as_facts".to_string(), 1),
            ("last_contacts_as_catch_ups".to_string(), 1),
            ("safety_net_goals".to_string(), 2),
            ("treat_jars_started".to_string(), 2),
            ("discipline_fund_left_as_savings_paise".to_string(), 150000),
        ]);
    assert!(report.notes.iter().any(|n| n.contains("locked")), "the locked one is reported: {:?}", report.notes);
    let printed = report.to_string();
    assert!(printed.contains("cred_credits_refiled"), "{printed}");
}

/// S2-R40: the old app's 10 Nov 2026 statement import read the Dr/Cr flag after the balance and
/// left credits mirroring real debits (same account, day, amount and reference, both on the
/// statement). The import drops a mirror made before 11 Nov 2026, keeps a genuine credit with
/// another reference and a mirror made later, and reports only the count.
#[tokio::test]
async fn phantom_statement_credits_are_dropped() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at, rrn, on_statement) VALUES
        ('pd', 'u1', '2026-10-05', 'debit', 77700, 'Shop', 'shopping', 'a_kotak', 'paste', 'pd', '2026-11-10 10:00:00', 'R1', 1),
        ('pc', 'u1', '2026-10-05', 'credit', 77700, 'Shop', 'income', 'a_kotak', 'paste', 'pc', '2026-11-10 10:00:01', 'R1', 1),
        ('gc', 'u1', '2026-10-05', 'credit', 77700, 'Refund', 'income', 'a_kotak', 'paste', 'gc', '2026-11-10 10:00:02', 'R2', 1),
        ('ld', 'u1', '2026-11-20', 'debit', 88800, 'Shop', 'shopping', 'a_kotak', 'paste', 'ld', '2026-11-21 10:00:00', 'R3', 1),
        ('lc', 'u1', '2026-11-20', 'credit', 88800, 'Shop', 'transfer', 'a_kotak', 'paste', 'lc', '2026-11-21 10:00:01', 'R3', 1),
        -- The cutoff: the last second of 10 Nov (UTC) is before it, midnight is not.
        ('bd', 'u1', '2026-10-06', 'debit', 11100, 'Shop', 'shopping', 'a_kotak', 'paste', 'bd', '2026-11-10 23:59:59', 'R4', 1),
        ('bc', 'u1', '2026-10-06', 'credit', 11100, 'Shop', 'income', 'a_kotak', 'paste', 'bc', '2026-11-10 23:59:59', 'R4', 1),
        ('md', 'u1', '2026-10-07', 'debit', 22200, 'Shop', 'shopping', 'a_kotak', 'paste', 'md', '2026-11-11 00:00:00', 'R5', 1),
        ('mc', 'u1', '2026-10-07', 'credit', 22200, 'Shop', 'income', 'a_kotak', 'paste', 'mc', '2026-11-11 00:00:00', 'R5', 1),
        ('hd', 'u1', '2026-10-05', 'debit', 77700, 'Self', 'transfer', 'a_hdfc', 'paste', 'hd', '2026-11-10 10:00:03', 'R9', 1);
      -- Bank allocation moves the transfer matching linked to a phantom credit: one with nothing else
      -- behind it, one also linked to an HDFC debit. Both are dropped (S2-R44).
      INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id) VALUES
        ('bm1', 'u1', 'allocation', '2026-09-30', 77700, 'moved', 'a_hdfc', 'a_kotak', '2026-11-10 10:00:04', 'bank', 'pc', NULL),
        ('bm2', 'u1', 'allocation', '2026-09-30', 77700, 'moved', 'a_hdfc', 'a_kotak', '2026-11-10 10:00:05', 'bank', 'pc', 'hd')").await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    let new = open(&new).await;
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT txn_id FROM transactions WHERE txn_id IN ('pd', 'pc', 'gc', 'ld', 'lc', 'bd', 'bc', 'md', 'mc') ORDER BY txn_id").fetch_all(&new).await.unwrap();
    assert_eq!(ids, ["bd", "gc", "lc", "ld", "mc", "md", "pd"]);
    assert!(report.repairs.contains(&("phantom_statement_credits_dropped".to_string(), 2)), "{:?}", report.repairs);
    let moves: Vec<(String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT move_id, to_txn_id, from_txn_id FROM moves WHERE move_id IN ('bm1', 'bm2') ORDER BY move_id").fetch_all(&new).await.unwrap();
    // S2-R44: both go, the one also linked to the HDFC debit too (that pairing was made against the
    // phantom); the debit itself stays, for the transfer matching to look at again.
    assert_eq!(moves, Vec::<(String, Option<String>, Option<String>)>::new());
    let debit: i64 = sqlx::query_scalar("SELECT count(*) FROM transactions WHERE txn_id = 'hd'").fetch_one(&new).await.unwrap();
    assert_eq!(debit, 1);
    assert!(report.repairs.contains(&("phantom_bank_moves_dropped".to_string(), 2)), "{:?}", report.repairs);
    assert!(report.repairs.contains(&("phantom_move_links_cleared".to_string(), 0)), "{:?}", report.repairs);
    let printed = report.to_string();
    assert!(printed.contains("phantom_statement_credits_dropped") && !printed.contains("Shop"), "{printed}");
}

/// The old app kept a railway wallet's own texts ("debited from your RWallet Account") as
/// transactions with no account. They are money inside the wallet, never bank money: the import
/// drops them. A top-up debited from a bank account, and any other row with no account, stay.
#[tokio::test]
async fn railway_wallet_texts_are_dropped() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, dedupe_key, created_at, raw_text) VALUES
        ('w1', 'u1', '2026-12-08', 'credit', 30000, NULL, 'income', NULL, 'sms', 'w1', '2026-12-08 03:55:05', 'Rs.300.00 credited to your RWallet Account on Dec  8 2026  9:25AM . Available Balance Rs.300.53. Indian Railway'),
        ('w2', 'u1', '2026-12-08', 'debit', 3000, NULL, 'uncategorized', NULL, 'sms', 'w2', '2026-12-08 03:56:45', 'Rs.30.00 debited from your RWallet Account on Dec  8 2026  9:26AM . Available Balance Rs.270.53. Indian Railway'),
        ('tu', 'u1', '2026-12-08', 'debit', 30000, 'Indian Railways UTS', 'transport', 'a_hdfc', 'sms', 'tu', '2026-12-08 03:55:05', 'Rs.300.00 debited from A/c XX0750 to VPA indianrailways@sbi'),
        ('nx', 'u1', '2026-12-08', 'debit', 5000, 'Someone', 'uncategorized', NULL, 'sms', 'nx', '2026-12-08 04:00:00', 'Rs.50.00 paid to Someone')").await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    let new = open(&new).await;
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT txn_id FROM transactions WHERE txn_id IN ('w1', 'w2', 'tu', 'nx') ORDER BY txn_id").fetch_all(&new).await.unwrap();
    assert_eq!(ids, ["nx", "tu"]);
    assert!(report.repairs.contains(&("wallet_texts_dropped".to_string(), 2)), "{:?}", report.repairs);
}

/// A card figure the old app stored at 23:59 UTC (23:59:00 or 23:59:59) was typed by hand for "the
/// end of that day" (the app's own writes are statement snapshots at 18:29:59 UTC or the clock).
/// The import re-dates it to the end of the same calendar day in India, so it stays on that day
/// now that snapshots are read by their local day; every other time is left as it is.
#[tokio::test]
async fn end_of_day_card_figures_stay_on_their_day() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at, is_starting, statement_on) VALUES
        ('e1', 'card1', 100000, 100000, NULL, NULL, '2026-11-30 23:59:00', 0, NULL),
        ('e2', 'card1', 100000, 100000, NULL, NULL, '2026-10-31 23:59:59', 0, NULL),
        ('k1', 'card1', 100000, 100000, NULL, NULL, '2026-11-30 23:58:59', 0, NULL),
        ('k2', 'card1', 100000, 100000, NULL, NULL, '2026-11-30 23:59:30', 0, NULL),
        ('k3', 'card1', 100000, 100000, NULL, NULL, '2026-11-30 20:00:00', 0, NULL)").await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    let new = open(&new).await;
    let at: Vec<(String, String)> =
        sqlx::query_as("SELECT snapshot_id, created_at FROM card_snapshots WHERE snapshot_id IN ('e1', 'e2', 'k1', 'k2', 'k3', 'cs1') ORDER BY snapshot_id").fetch_all(&new).await.unwrap();
    assert_eq!(
        at,
        [
            ("cs1", "2026-11-12T18:00:00Z"),
            ("e1", "2026-11-30T18:29:59Z"),
            ("e2", "2026-10-31T18:29:59Z"),
            ("k1", "2026-11-30T23:58:59Z"),
            ("k2", "2026-11-30T23:59:30Z"),
            ("k3", "2026-11-30T20:00:00Z"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
    );
    assert!(report.repairs.contains(&("card_snapshots_end_of_day_redated".to_string(), 2)), "{:?}", report.repairs);
}

#[tokio::test]
async fn card_pending_tables_stay_pending() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    let pending = archive(&report, "pending");
    let new_tables = table_names(&new).await;
    for t in ["card_events", "card_running_state"] {
        assert_eq!(tables::fate(t), tables::Fate::Pending, "{t}");
        let n = count(&old, t).await;
        assert!(n > 0, "the fixture has {t} rows");
        assert_eq!(pending[t].as_array().unwrap().len() as u64, n, "{t}");
        assert!(!new_tables.iter().any(|x| x == t), "{t} is not in the new database");
    }
    assert_eq!(pending["card_running_state"][0]["last_delta_paise"], 300000);
}

#[tokio::test]
async fn import_is_repeatable() {
    let dir = scratch();
    let old = old_db(&dir).await;
    let (a, b) = (dir.join("a.db"), dir.join("b.db"));
    let ra = import::run(&old, &a, &dir.join("backups"), today()).await.unwrap();
    let rb = import::run(&old, &b, &dir.join("backups"), today()).await.unwrap();
    assert_eq!(ra.tables, rb.tables);
    assert_eq!(ra.archive_files, rb.archive_files, "the same rows, the same archive file");
    let (a, b) = (open(&a).await, open(&b).await);
    let names = table_names(&a).await;
    assert_eq!(names, table_names(&b).await);
    for t in names.iter().filter(|t| *t != "_sqlx_migrations" && !t.starts_with("sqlite_stat")) {
        assert_eq!(dump(&a, t).await, dump(&b, t).await, "{t}");
    }
}

#[tokio::test]
async fn refuses_non_empty_target() {
    let (dir, old, new, _) = imported().await;
    let err = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("already holds data") && err.contains("users"), "{err}");
    assert_eq!(count(&open(&new).await, "users").await, 3, "untouched");
    let err = import::run(&old, &old, &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("same file"), "{err}");
}

#[tokio::test]
async fn the_old_database_is_only_read() {
    let dir = scratch();
    let old = old_db(&dir).await;
    let before = std::fs::read(&old).unwrap();
    let report = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    assert!(report.notes[0].contains("immutable"), "{:?}", report.notes);
    assert_eq!(std::fs::read(&old).unwrap(), before);
    assert!(!dir.join("old.db-wal").exists() && !dir.join("old.db-shm").exists(), "nothing written beside it");
    // A missing file is an error, never a new empty database.
    let err = import::run(&dir.join("nope.db"), &dir.join("n2.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("nope.db"), "{err}");
    assert!(!dir.join("nope.db").exists() && !dir.join("n2.db").exists());
}

#[tokio::test]
async fn an_unknown_old_table_stops_the_import() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "CREATE TABLE brand_new_feature (x TEXT); CREATE TABLE another_one (y TEXT);").await;
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("brand_new_feature") && err.contains("another_one"), "{err}");
    assert!(!dir.join("new.db").exists(), "nothing written");
    assert!(!dir.join("backups").exists(), "nothing written");
}

#[tokio::test]
async fn an_unmapped_old_column_stops_the_import() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "ALTER TABLE transactions ADD COLUMN note TEXT; ALTER TABLE joy_history ADD COLUMN mood TEXT;").await;
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("transactions.note") && err.contains("joy_history.mood"), "{err}");
}

#[tokio::test]
async fn an_unfilled_new_column_stops_the_import() {
    let dir = scratch();
    let old = old_db(&dir).await;
    let new = dir.join("new.db");
    let pool = open(&new).await;
    sqlx::migrate!().run(&pool).await.unwrap();
    sqlx::query("ALTER TABLE users ADD COLUMN nickname TEXT").execute(&pool).await.unwrap();
    pool.close().await;
    let err = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("users.nickname"), "{err}");
}

#[tokio::test]
async fn a_bad_value_names_table_row_and_column() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "UPDATE transactions SET created_at = 'yesterday' WHERE txn_id = 't2';").await;
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("transactions") && err.contains("rowid 2") && err.contains("created_at") && err.contains("yesterday"), "{err}");
    assert_eq!(count(&open(&dir.join("new.db")).await, "users").await, 0, "one transaction: nothing kept");

    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "UPDATE api_tokens SET expires_at = '2027-01-01' WHERE id = 'tok1';").await;
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("api_tokens") && err.contains("rowid 1") && err.contains("expires_at"), "{err}");
}

#[tokio::test]
async fn an_older_copy_without_purpose_imports() {
    let dir = scratch();
    let old = old_db_from(&dir, &older_fixture()).await;
    let report = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    let new = open(&dir.join("new.db")).await;
    let purposes: Vec<Option<String>> = sqlx::query_scalar("SELECT purpose FROM accounts").fetch_all(&new).await.unwrap();
    assert!(purposes.iter().all(Option::is_none));
    assert!(report.notes.iter().any(|n| n.contains("accounts.purpose")), "{:?}", report.notes);
}

#[tokio::test]
async fn integrity_is_checked_and_reported() {
    let (_dir, _old, new, report) = imported().await;
    assert!(report.integrity.iter().any(|l| l == "foreign_key_check: ok"), "{:?}", report.integrity);
    assert!(report.integrity.iter().any(|l| l == "integrity_check: ok"), "{:?}", report.integrity);
    let new = open(&new).await;
    let fk: Vec<sqlx::sqlite::SqliteRow> = sqlx::query("PRAGMA foreign_key_check").fetch_all(&new).await.unwrap();
    assert!(fk.is_empty());
    let printed = report.to_string();
    assert!(printed.contains("transactions") && printed.contains("removed-"), "{printed}");
    let line = printed.lines().find(|l| l.trim_start().starts_with("transactions ")).unwrap();
    assert_eq!(line.split_whitespace().collect::<Vec<_>>(), ["transactions", "6", "6"]);
}

#[tokio::test]
async fn a_seeded_target_ends_with_exactly_the_old_starter_slips() {
    let dir = scratch();
    let old = old_db(&dir).await;
    let new = dir.join("new.db");
    // A freshly migrated target already holds the starter slips (migration 20270101000001).
    let seeded = joy_next::db::connect_and_migrate(&format!("sqlite://{}?mode=rwc", new.display())).await.unwrap();
    assert!(count(&seeded, "joy_seed_activities").await > 2, "the migration seeds the starter slips");
    seeded.close().await;

    import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    let (old, new) = (open(&old).await, open(&new).await);
    // The old database is authoritative: its rows, and only its rows.
    assert_eq!(dump(&new, "joy_seed_activities").await, dump(&old, "joy_seed_activities").await);
}

/// A made-up 5 Dec, in small: a card bill tapped as ₹137 and the period's ₹25,843, one
/// ₹25,982 transfer for both, and a ₹25,000 transfer the same day that the old app also gave to the
/// ₹25,843 tap (two cover rows with no share: each the whole row).
const FIVE_DEC: &str = "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, source, raw_text, dedupe_key, created_at) VALUES
    ('c25000', 'u1', '2026-12-05', 'credit', 2500000, 'Self', 'transfer', 'a_kotak', 'sms', 'Rs 25000 credited transfer from A KUMAR', 'c25000', '2026-12-05 10:48:00'),
    ('d25000', 'u1', '2026-12-05', 'debit', 2500000, 'Self', 'transfer', 'a_hdfc', 'sms', 'Rs 25000 debited trf to SELF', 'd25000', '2026-12-05 10:47:00'),
    ('c25982', 'u1', '2026-12-05', 'credit', 2598200, 'Self', 'transfer', 'a_kotak', 'sms', 'Rs 25982 credited transfer from A KUMAR', 'c25982', '2026-12-05 10:44:00'),
    ('d25982', 'u1', '2026-12-05', 'debit', 2598200, 'Self', 'transfer', 'a_hdfc', 'sms', 'Rs 25982 debited trf to SELF', 'd25982', '2026-12-05 10:43:00');
  INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id, tap_id) VALUES
    ('tb', 'u1', 'card_bill', 'card1:2027-01-02', 13700, 'moved', 'a_hdfc', 'a_kotak', '2026-12-05 10:41:00', 'tap', 'c25982', 'd25982', NULL),
    ('ts', 'u1', 'allocation', '2026-12-01', 2584300, 'moved', 'a_hdfc', 'a_kotak', '2026-12-05 10:41:01', 'tap', 'c25982', 'd25982', NULL),
    ('cv1', 'u1', 'allocation', '2026-12-01', 0, 'moved', 'a_hdfc', 'a_kotak', '2026-12-05 10:41:01', 'bank', 'c25000', 'd25000', 'ts'),
    ('cv2', 'u1', 'allocation', '2026-12-01', 0, 'moved', 'a_hdfc', 'a_kotak', '2026-12-05 10:41:01', 'bank', 'c25982', 'd25982', 'ts');";

/// Every move of `u1` linked to a row of 5 Dec, as text (ids aside: kind, key, amount, links, share).
async fn five_dec_moves(db: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT kind || ' ' || move_key || ' ' || amount_paise || ' ' || source || ' ' || IFNULL(to_txn_id, '-') || ' ' || IFNULL(from_txn_id, '-') || ' ' || IFNULL(tap_id, '-') || ' ' || IFNULL(covered_paise, '-') || ' ' || created_at
           FROM moves WHERE user_id = 'u1' AND (to_txn_id LIKE '%2500%' OR to_txn_id LIKE '%2598%' OR from_txn_id LIKE '%2500%' OR from_txn_id LIKE '%2598%') ORDER BY 1",
    )
    .fetch_all(db)
    .await
    .unwrap()
}

/// S3-R11: the importer works the links out again for every imported tap, once, so the rework of 5
/// Dec (the ₹25,000 transfer and the ₹2 past the taps become their own money, never card money with
/// no bill) happens at cutover; a write afterwards changes nothing there.
#[tokio::test]
async fn imported_taps_are_relinked_once_and_stay() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, FIVE_DEC).await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    assert!(report.repairs.iter().any(|(n, c)| n == "taps_relinked" && *c > 0), "{:?}", report.repairs);
    let db = open(&new).await;
    let after_import = five_dec_moves(&db).await;
    // Both taps are the ₹25,982 transfer; nothing is card money on a key with no bill.
    let links: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as("SELECT move_id, to_txn_id, from_txn_id FROM moves WHERE move_id IN ('tb', 'ts') ORDER BY move_id").fetch_all(&db).await.unwrap();
    assert_eq!(links, [("tb".into(), Some("c25982".into()), Some("d25982".into())), ("ts".into(), Some("c25982".into()), Some("d25982".into()))]);
    let covers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE tap_id IN ('tb', 'ts')").fetch_one(&db).await.unwrap();
    assert_eq!(covers, 0, "{after_import:?}");
    let own: Vec<(String, i64)> = sqlx::query_as("SELECT to_txn_id, SUM(amount_paise) FROM moves WHERE source = 'bank' AND tap_id IS NULL AND to_txn_id IN ('c25000', 'c25982') GROUP BY 1 ORDER BY 1").fetch_all(&db).await.unwrap();
    assert_eq!(own, [("c25000".into(), 2_500_000), ("c25982".into(), 200)]);
    let none: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE move_key LIKE '%:none'").fetch_one(&db).await.unwrap();
    assert_eq!(none, 0);
    // A write afterwards works 5 Dec out again: nothing changes.
    let mut conn = db.acquire().await.unwrap();
    joy_next::db::money::tap_links::relink_days(&mut conn, "u1", [time::macros::date!(2026-12-05)].into_iter(), &[], today(), 330, time::macros::datetime!(2026-12-09 10:00:00 UTC)).await.map_err(|e| e.1).unwrap();
    drop(conn);
    assert_eq!(five_dec_moves(&db).await, after_import, "a write after the import changes nothing on 5 Dec");
}

/// The import works each pair out as it stood when the pair came in: a card spend read after the
/// pair never takes part of it as card money. On 5 Dec the card's next bill (₹137) is all moved by
/// the ₹137 tap and the top-up is met, so the ₹25,000 transfer is extra savings; a ₹49 spend read
/// on 8 Dec leaves ₹49 still to move for that bill, not paid by the 5 Dec transfer.
#[tokio::test]
async fn a_later_card_spend_takes_nothing_of_an_earlier_pair() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, FIVE_DEC).await;
    alter_old(
        &old,
        "DELETE FROM card_snapshots WHERE card_id = 'card1';
         DELETE FROM card_emis WHERE card_id = 'card1';
         DELETE FROM pending_charges WHERE card_id = 'card1';
         INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at, is_starting, statement_on) VALUES
           ('s5', 'card1', 0, 13700, NULL, NULL, '2026-12-05 09:00:00', 1, NULL),
           ('s8', 'card1', 0, 18600, NULL, NULL, '2026-12-08 09:00:00', 0, NULL);
         INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source) VALUES
           ('met', 'u1', 'allocation', '2026-12-01', 100000000, 'already_covered', 'a_hdfc', 'a_kotak', '2026-12-01 09:00:00', 'tap');",
    )
    .await;
    let new = dir.join("new.db");
    import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    let db = open(&new).await;
    let own: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT to_txn_id, kind, move_key, SUM(amount_paise) FROM moves WHERE source = 'bank' AND tap_id IS NULL AND to_txn_id IN ('c25000', 'c25982') GROUP BY 1, 2, 3 ORDER BY 1, 2, 3",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    let savings = |txn: &str, paise: i64| (txn.to_string(), "allocation".to_string(), "2026-12-01".to_string(), paise);
    assert_eq!(own, [savings("c25000", 2_500_000), savings("c25982", 200)], "{:?}", five_dec_moves(&db).await);
}

/// Stage 3: every want goal arrives as an envelope, unchanged. Its target, date, priority, repeat,
/// money and skips are the old ones; its monthly amount is unset ("follow the date", the Stage 2
/// pace); the report only counts them.
#[tokio::test]
async fn want_goals_arrive_as_envelopes_unchanged() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    type Shape = (String, i64, Option<String>, i64, Option<i64>, i64);
    const SHAPE: &str = "SELECT g.goal_id, g.target_paise, g.target_date, g.priority, g.repeat_months,
            COALESCE((SELECT SUM(c.amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0)
       FROM goals g WHERE g.bucket = 'wants' ORDER BY g.goal_id";
    let (was, now): (Vec<Shape>, Vec<Shape>) = (sqlx::query_as(SHAPE).fetch_all(&old).await.unwrap(), sqlx::query_as(SHAPE).fetch_all(&new).await.unwrap());
    assert_eq!(was.len(), 2, "the fixture has two want goals");
    assert!(was.iter().any(|g| g.4 == Some(4)), "one repeats every 4 months");
    assert_eq!(now, was);
    const SKIPS: &str = "SELECT k.goal_id, k.period_key FROM goal_skips k JOIN goals g ON g.goal_id = k.goal_id WHERE g.bucket = 'wants' ORDER BY 1, 2";
    let was: Vec<(String, String)> = sqlx::query_as(SKIPS).fetch_all(&old).await.unwrap();
    let now: Vec<(String, String)> = sqlx::query_as(SKIPS).fetch_all(&new).await.unwrap();
    assert_eq!(was.len(), 2, "both envelopes have a skip");
    assert_eq!(now, was);
    let set: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goals WHERE monthly_paise IS NOT NULL").fetch_one(&new).await.unwrap();
    assert_eq!(set, 0, "every envelope follows its date");
    let stamped: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goals WHERE archived_at IS NOT NULL").fetch_one(&new).await.unwrap();
    assert_eq!(stamped, 0, "S3-R34: the old app kept no time a goal was put away");
    assert!(report.repairs.contains(&("want_goals_as_envelopes".to_string(), 2)), "{:?}", report.repairs);
    assert_eq!(count(&new, "take_backs").await, 0);
}

/// S3-R13 (2): an envelope put away is not counted among the envelopes the import brings.
#[tokio::test]
async fn archived_want_goals_are_not_counted_as_envelopes() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "UPDATE goals SET archived = 1 WHERE goal_id = (SELECT MIN(goal_id) FROM goals WHERE bucket = 'wants')").await;
    let new = dir.join("new.db");
    let report = import::run(&old, &new, &dir.join("backups"), today()).await.unwrap();
    assert!(report.repairs.contains(&("want_goals_as_envelopes".to_string(), 1)), "{:?}", report.repairs);
}

/// Stage 4: People and Health come across. A touch is a catch-up (one tap: its kind and cost are
/// archived), a person's circle and note and a date's gift budget are archived, and the note is
/// also one fact.
#[tokio::test]
async fn people_and_health_come_across() {
    let (_dir, old, new, report) = imported().await;
    let (old, new) = (open(&old).await, open(&new).await);
    for (o, n) in [("people", "people"), ("person_dates", "person_dates"), ("followups", "followups"), ("health_marks", "health_marks")] {
        assert_eq!(tables::fate(o), tables::Fate::Kept, "{o}");
        assert_eq!(count(&old, o).await, count(&new, n).await, "{o} -> {n}");
    }
    // Every touch is a catch-up, and a person's last_contact_on that no touch backs (Friend C) gets
    // one of its own, so the day survives an undo.
    assert_eq!(count(&old, "touches").await + 1, count(&new, "catch_ups").await);
    let backed: (String, String) = sqlx::query_as("SELECT person_id, on_day FROM catch_ups WHERE person_id = 'p3'").fetch_one(&new).await.unwrap();
    assert_eq!(backed, ("p3".into(), "2026-11-20".into()));
    let catch_up: (String, String, String) = sqlx::query_as("SELECT catch_up_id, on_day, note FROM catch_ups WHERE person_id = 'p2'").fetch_one(&new).await.unwrap();
    let touch: (String, String, String) = sqlx::query_as("SELECT touch_id, on_day, note FROM touches").fetch_one(&old).await.unwrap();
    assert_eq!(catch_up, touch);
    let facts: Vec<(String, String)> = sqlx::query_as("SELECT f.text, f.created_at FROM person_facts f JOIN people p USING (person_id) WHERE p.name = 'Friend A' ORDER BY f.rowid").fetch_all(&new).await.unwrap();
    assert_eq!(facts.len(), 2, "{facts:?}");
    assert_eq!(facts[0].0, "Has a dog");
    assert_eq!(facts[1].0, "Likes tea", "the note is a fact");
    assert!(facts[1].1.ends_with('Z') && facts[1].1.len() == 20, "{}", facts[1].1);
    let none: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM person_facts f JOIN people p USING (person_id) WHERE p.name = 'Friend B'").fetch_one(&new).await.unwrap();
    assert_eq!(none, 0, "an empty note is no fact");
    let removed = archive(&report, "removed");
    // A person's circle and a touch's kind and cost come across (restored, batch C); the note is a
    // fact, so the person's own note starts empty.
    let circles: Vec<(String, String)> = sqlx::query_as("SELECT person_id, circle FROM people ORDER BY person_id").fetch_all(&old).await.unwrap();
    let new_circles: Vec<(String, String)> = sqlx::query_as("SELECT person_id, circle FROM people ORDER BY person_id").fetch_all(&new).await.unwrap();
    assert_eq!(circles, new_circles);
    assert!(new_circles.iter().any(|(_, c)| c == "friend"));
    let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM people WHERE note <> ''").fetch_one(&new).await.unwrap();
    assert_eq!(notes, 0);
    assert!(removed.get("people.circle").is_none());
    assert!(removed["people.note"].as_array().unwrap().iter().any(|r| r["note"] == "Likes tea"));
    assert_eq!(removed["person_dates.gift_budget_paise"][0]["gift_budget_paise"], 200000);
    let how: (Option<String>, Option<i64>) = sqlx::query_as("SELECT kind, cost_paise FROM catch_ups WHERE person_id = 'p2'").fetch_one(&new).await.unwrap();
    assert_eq!(how, (Some("met".into()), Some(80000)));
    assert!(removed.get("touches.kind").is_none() && removed.get("touches.cost_paise").is_none());
    let marks: Vec<(String, Option<i64>, String)> = sqlx::query_as("SELECT kind, value_x10, created_at FROM health_marks ORDER BY mark_id").fetch_all(&new).await.unwrap();
    assert_eq!(marks, [("weight".into(), Some(725), "2026-11-15T08:00:00Z".into()), ("waist".into(), Some(840), "2026-11-15T08:01:00Z".into()), ("checkup".into(), None, "2026-10-01T12:00:00Z".into())]);
}

async fn ticks(db: &SqlitePool, habit: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT day FROM week_ticks WHERE user_id = 'u1' AND habit = ? AND done = 1 AND source = 'import' ORDER BY day").bind(habit).fetch_all(db).await.unwrap()
}

async fn targets(db: &SqlitePool) -> (i64, i64) {
    sqlx::query_as("SELECT gym_days, healthy_days FROM user_settings WHERE user_id = 'u1'").fetch_one(db).await.unwrap()
}

/// Stage 4: the diet's workout habit and first healthy habit give the targets, each logged week's
/// count becomes ticks on its first days (never after the import day), and a gym discipline's
/// exact days are gym ticks too, each day once.
#[tokio::test]
async fn weekly_check_comes_from_diet_and_disciplines() {
    let (_dir, _old, new, report) = imported().await;
    let new = open(&new).await;
    assert_eq!(targets(&new).await, (3, 5));
    // Week 1 (23 Nov): 2 workouts; week 2 (30 Nov): 3, one of them 2 Dec, also a discipline day;
    // week 3 (7 Dec): 5, cut at 9 Dec. The discipline adds 4 and 6 Dec.
    assert_eq!(ticks(&new, "gym").await, ["2026-11-23", "2026-11-24", "2026-11-30", "2026-12-01", "2026-12-02", "2026-12-04", "2026-12-06", "2026-12-07", "2026-12-08", "2026-12-09"]);
    assert_eq!(ticks(&new, "healthy").await, ["2026-11-23", "2026-11-24", "2026-11-25", "2026-11-26", "2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"]);
    let all: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM week_ticks").fetch_one(&new).await.unwrap();
    assert_eq!(all, 19, "one row per habit and day, nothing else");
    let created: Vec<String> = sqlx::query_scalar("SELECT DISTINCT created_at FROM week_ticks").fetch_all(&new).await.unwrap();
    assert_eq!(created.len(), 1, "the import clock: {created:?}");
    // The water habit is only in the archive, with the weeks' feel and notes.
    let removed = archive(&report, "removed");
    for t in ["diet_habits", "diet_weeks", "diet_week_habits", "disciplines", "discipline_checks"] {
        assert_eq!(tables::fate(t), tables::Fate::Converted, "{t}");
    }
    assert_eq!(removed["diet_habits"].as_array().unwrap().len(), 3);
    assert!(removed["diet_habits"].as_array().unwrap().iter().any(|r| r["preset_key"] == "water"));
    assert_eq!(removed["diet_week_habits"].as_array().unwrap().len(), 7);
    assert_eq!(removed["diet_weeks"][0]["note"], "a fine week");
    assert_eq!(removed["discipline_checks"].as_array().unwrap().len(), 3);
    assert!(report.archived.contains(&("diet_week_habits".to_string(), 7)), "{:?}", report.archived);

    // With no workout habit, the gym discipline's own target; the healthy target is the first
    // healthy habit's, whatever its number.
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "DELETE FROM diet_habits WHERE habit_id = 'dh1'; UPDATE diet_habits SET target_days = 6 WHERE habit_id = 'dh2';
        INSERT INTO diet_habits (habit_id, user_id, label, preset_key, target_days, active, sort) VALUES ('dh4', 'u1', 'Fruit', 'fruit_veg', 2, 1, 9), ('dh5', 'u1', 'Early', 'early_dinner', 1, 0, -1);").await;
    import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    let new = open(&dir.join("new.db")).await;
    assert_eq!(targets(&new).await, (4, 6));
    assert_eq!(ticks(&new, "gym").await, ["2026-12-02", "2026-12-04", "2026-12-06"]);
}

/// Stage 4: an unclaimed treat reward is a treat (money when it cost money), a perk is a free treat
/// unlocked by its stars; partner rewards, claimed ones and the old reward fund stay archived only.
#[tokio::test]
async fn rewards_are_archived_and_treats_converted() {
    let (_dir, _old, new, report) = imported().await;
    let new = open(&new).await;
    type Treat = (String, String, String, Option<i64>, Option<i64>, Option<i64>, i64);
    let treats: Vec<Treat> = sqlx::query_as("SELECT user_id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, archived FROM treats ORDER BY kind DESC").fetch_all(&new).await.unwrap();
    assert_eq!(
        treats,
        [("u1".into(), "Treat A".into(), "money".into(), Some(50000), Some(4), None, 0), ("u1".into(), "Perk A".into(), "free".into(), None, Some(3), None, 0)]
    );
    assert_eq!(count(&new, "treat_claims").await, 0);
    assert_eq!(count(&new, "treat_jar").await, 0);
    let removed = archive(&report, "removed");
    for t in ["discipline_rewards", "discipline_perks"] {
        assert_eq!(tables::fate(t), tables::Fate::Converted, "{t}");
    }
    assert_eq!(removed["discipline_rewards"].as_array().unwrap().len(), 3, "every reward is archived whole");
    assert_eq!(removed["reward_months"].as_array().unwrap().len(), 1);
    assert!(removed.contains_key("discipline_fund") && removed.contains_key("discipline_fund_months"));
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table'").fetch_all(&new).await.unwrap();
    assert!(!names.iter().any(|t| t.starts_with("reward") || t.starts_with("discipline")), "{names:?}");

    // Weeks past 52 are capped, and a long name is cut to 80 characters (whole in the archive).
    let dir = scratch();
    let old = old_db(&dir).await;
    let long = "x".repeat(100);
    alter_old(&old, &format!("UPDATE discipline_rewards SET weeks_target = 80, name = '{long}' WHERE reward_id = 'rw1'")).await;
    let report = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    let new = open(&dir.join("new.db")).await;
    let (name, weeks): (String, i64) = sqlx::query_as("SELECT name, unlock_weeks FROM treats WHERE kind = 'money'").fetch_one(&new).await.unwrap();
    assert_eq!((name.chars().count(), weeks), (80, 52));
    assert!(report.repairs.contains(&("treat_unlock_weeks_capped".to_string(), 1)), "{:?}", report.repairs);
    assert!(report.repairs.contains(&("treat_names_cut".to_string(), 1)), "{:?}", report.repairs);
}

/// Stage 4: the emergency goal and an unarchived need goal named for a backup are the safety net;
/// each person with an income starts a treat jar at the first pay period after the import day, so
/// no figure on or before it changes. A person with no settings row gets one.
#[tokio::test]
async fn safety_net_and_treat_jar_start() {
    let (_dir, _old, new, _report) = imported().await;
    let new = open(&new).await;
    let net: Vec<(String, i64)> = sqlx::query_as("SELECT name, safety_net FROM goals ORDER BY goal_id").fetch_all(&new).await.unwrap();
    assert_eq!(
        net,
        [("Emergency fund".into(), 1), ("Want B".into(), 0), ("Want C".into(), 0), ("Backup fund".into(), 1), ("Old backup".into(), 0)]
    );
    // u1 is paid on the 1st, u2 on the 15th; the import day is 9 Dec. u3 has no income.
    let since: Vec<(String, Option<String>)> = sqlx::query_as("SELECT user_id, treat_since FROM user_settings ORDER BY user_id").fetch_all(&new).await.unwrap();
    assert_eq!(since, [("u1".into(), Some("2027-01-01".into())), ("u2".into(), Some("2026-12-15".into()))]);
    // The import day being a payday: the next one.
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "DELETE FROM user_settings WHERE user_id = 'u2'; UPDATE income_sources SET day_of_month = 9 WHERE income_id = 'inc2';").await;
    import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    let new = open(&dir.join("new.db")).await;
    let u2: (Option<String>, i64, i64, i64) = sqlx::query_as("SELECT treat_since, gym_days, healthy_days, treat_budget_paise FROM user_settings WHERE user_id = 'u2'").fetch_one(&new).await.unwrap();
    assert_eq!(u2, (Some("2027-01-09".into()), 3, 5, 100000), "upserted with the defaults");
}

/// S4-R4: an imported day is "ate healthy" when any old healthy habit was met that day (the union),
/// one tick per day; the target is still the first healthy habit's, and a habit that is neither
/// workout nor healthy stays in the archive only.
#[tokio::test]
async fn healthy_ticks_are_the_union_of_healthy_habits() {
    let dir = scratch();
    let old = old_db(&dir).await;
    // Home dinner (sort 1): 4 days in week 1, 5 in week 2. No sugary drinks (sort 5): 6 and 2.
    alter_old(&old, "INSERT INTO diet_habits (habit_id, user_id, label, preset_key, target_days, active, sort) VALUES ('dh6', 'u1', 'No sugary drinks', 'no_sugary', 6, 1, 5);
        INSERT INTO diet_week_habits (user_id, week_start, habit_id, days_hit) VALUES ('u1', '2026-11-23', 'dh6', 6), ('u1', '2026-11-30', 'dh6', 2);").await;
    let report = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap();
    let new = open(&dir.join("new.db")).await;
    assert_eq!(targets(&new).await, (3, 5), "the target is still home dinner's");
    assert_eq!(
        ticks(&new, "healthy").await,
        ["2026-11-23", "2026-11-24", "2026-11-25", "2026-11-26", "2026-11-27", "2026-11-28", "2026-11-30", "2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"]
    );
    let water: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM week_ticks WHERE day = '2026-12-05'").fetch_one(&new).await.unwrap();
    assert_eq!(water, 0, "the water habit (6 days in week 2) ticks nothing");
    assert!(report.repairs.contains(&("week_ticks_from_diet".to_string(), 19)), "{:?}", report.repairs);
}

/// A `-journal` beside the copy means it was taken mid-transaction: an immutable open would read a
/// half-written database, so the import refuses before it opens anything else.
#[tokio::test]
async fn a_hot_journal_is_refused() {
    let dir = scratch();
    let old = old_db(&dir).await;
    let journal = dir.join("old.db-journal");
    std::fs::write(&journal, b"half a transaction").unwrap();
    let before = std::fs::read(&old).unwrap();
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err().to_string();
    assert!(err.contains("-journal exists beside the old database: the copy was taken mid-transaction; copy it again"), "{err}");
    assert!(!dir.join("new.db").exists() && !dir.join("backups").exists(), "nothing written");
    assert_eq!(std::fs::read(&old).unwrap(), before, "the copy is untouched");
    assert_eq!(std::fs::read(&journal).unwrap(), b"half a transaction", "the journal is untouched");
}

/// JSON has no infinity, and the read-back would compare a value that can't round-trip: a non-finite
/// REAL stops the import, naming the table, whether the table is copied or archived.
#[tokio::test]
async fn a_non_finite_real_stops_the_import() {
    let dir = scratch();
    let old = old_db(&dir).await;
    alter_old(&old, "UPDATE joy_activities SET lat = 9e999 WHERE id = 1;").await;
    let err = import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err();
    let err = format!("{err:#}");
    assert!(err.contains("joy_activities") && err.contains("rowid 1") && err.contains("a non-finite number (NaN or infinity) in column"), "{err}");
    assert_eq!(count(&open(&dir.join("new.db")).await, "users").await, 0, "one transaction: nothing kept");

    // An archived table (its rows go to JSON) is refused the same way, before anything is written.
    let dir = scratch();
    let old = old_db(&dir).await;
    assert!(tables::PENDING.contains(&"card_events"));
    alter_old(&old, "UPDATE card_events SET total_due_input_paise = 9e999;").await;
    assert_eq!(count(&open(&old).await, "card_events").await, 1, "the fixture has a card_events row");
    let err = format!("{:#}", import::run(&old, &dir.join("new.db"), &dir.join("backups"), today()).await.unwrap_err());
    assert!(err.contains("card_events") && err.contains("row 1") && err.contains("non-finite"), "{err}");
    assert!(!dir.join("new.db").exists() && !dir.join("backups").exists(), "nothing written");
}

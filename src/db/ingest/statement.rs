//! The statement import's SQL (from the old `handlers/ingest/statement.rs`): finding the row a
//! statement line confirms, storing new lines, the import record, and saved column layouts.

use sqlx::{SqliteConnection, SqlitePool};

use crate::rules::{
    alerts::{normalize, Direction},
    classify::{Rail, rail_of},
    money::{account::sql::DATES, duplicates::names_a_date},
    statement::StatementRow,
};

/// Rows this statement row can confirm, nearest date first. Each is either a bank-alert row, or a
/// row an earlier statement import confirmed from the same narration (so re-imports are duplicates).
/// Bare rows from the statement itself (keyed 'stmt:') are never candidates: their own key already
/// answers "seen before". A hand-typed card row a card statement confirmed keeps the day typed,
/// so it is found within three days (ruling T12-m1: a card posts a few days after the day typed).
pub async fn find_by_reference(conn: &mut SqliteConnection, user_id: &str, row: &StatementRow, rrn: Option<&str>) -> sqlx::Result<Vec<(String, i64, String)>> {
    let on = row.date.to_string();
    sqlx::query_as(
        "SELECT txn_id, on_statement, category FROM transactions
         WHERE user_id = ?1 AND direction = ?2 AND amount_paise = ?3
           AND dedupe_key NOT LIKE 'stmt:%'
           AND ((source != 'manual' AND occurred_on BETWEEN date(?4, '-1 day') AND date(?4, '+1 day')
                 AND (rrn = ?5 OR (on_statement = 1 AND raw_text = ?6)))
                OR (source = 'manual' AND on_statement = 1 AND raw_text = ?6
                    AND occurred_on BETWEEN date(?4, '-3 day') AND date(?4, '+3 day')))
         ORDER BY on_statement ASC, ABS(julianday(occurred_on) - julianday(?4)) ASC, created_at ASC",
    )
    .bind(user_id)
    .bind(row.direction.as_str())
    .bind(row.amount_paise)
    .bind(&on)
    .bind(rrn)
    .bind(&row.narration)
    .fetch_all(conn)
    .await
}

/// The same statement line stored by an earlier import under the day beside this one: a bank prints
/// a line under its transaction date in one export and its value date in another (ruling
/// 2026-12-22-duplicates). Only a line that names itself is matched: by its bank reference, or by
/// words that hold their own dates. `(txn_id, dedupe_key)`, nearest first.
pub async fn under_other_day(conn: &mut SqliteConnection, user_id: &str, key: &str, row: &StatementRow, rrn: Option<&str>, account_id: Option<&str>, card_id: Option<&str>) -> sqlx::Result<Vec<(String, String)>> {
    let rrn = rrn.filter(|r| r.len() >= 8);
    let dated = names_a_date(&normalize(&row.narration));
    if rrn.is_none() && !dated {
        return Ok(Vec::new());
    }
    sqlx::query_as(
        "SELECT txn_id, dedupe_key FROM transactions
          WHERE user_id = ?1 AND direction = ?2 AND amount_paise = ?3 AND dedupe_key LIKE 'stmt:%'
            AND occurred_on IN (date(?4, '-1 day'), date(?4, '+1 day'))
            AND (rrn = ?5 OR (?6 AND substr(dedupe_key, 17) = substr(?7, 17)))
            AND ((account_id IS NULL AND card_id IS NULL) OR account_id IS ?8 AND card_id IS ?9)
          ORDER BY occurred_on, created_at",
    )
    .bind(user_id)
    .bind(row.direction.as_str())
    .bind(row.amount_paise)
    .bind(row.date.to_string())
    .bind(rrn)
    .bind(dated)
    .bind(key)
    .bind(account_id)
    .bind(card_id)
    .fetch_all(conn)
    .await
}

/// Bank-alert rows on this card or account, same direction and amount, within a day of the row,
/// that no statement has confirmed yet. An alert on one card must not swallow a row on another
/// account. An import with no target matches any alert. A card statement also confirms a row
/// typed by hand on that card, within three days (ruling T12-m1: a card posts a few days after the day typed), so it gets no twin; no
/// other import ever does (a bank account takes no hand-typed rows, F-I6).
pub async fn find_alert_to_confirm(
    conn: &mut SqliteConnection,
    user_id: &str,
    row: &StatementRow,
    account_id: Option<&str>,
    card_id: Option<&str>,
) -> sqlx::Result<Vec<(String, i64, String)>> {
    let on = row.date.to_string();
    sqlx::query_as(
        "SELECT txn_id, on_statement, category FROM transactions
         WHERE user_id = ?1 AND direction = ?2 AND amount_paise = ?3
           AND on_statement = 0 AND dedupe_key NOT LIKE 'stmt:%'
           AND ((source != 'manual' AND occurred_on BETWEEN date(?4, '-1 day') AND date(?4, '+1 day')
                 -- A targeted import matches alerts on the same card/account, plus alerts that never got one.
                 AND ((?5 = '' AND ?6 = '')
                      OR ((account_id IS NULL OR account_id = ?5) AND (card_id IS NULL OR card_id = ?6))))
                OR (source = 'manual' AND ?6 <> '' AND card_id = ?6
                    AND occurred_on BETWEEN date(?4, '-3 day') AND date(?4, '+3 day')))
         ORDER BY ABS(julianday(occurred_on) - julianday(?4)) ASC, created_at ASC",
    )
    .bind(user_id)
    .bind(row.direction.as_str())
    .bind(row.amount_paise)
    .bind(&on)
    .bind(account_id.unwrap_or(""))
    .bind(card_id.unwrap_or(""))
    .fetch_all(conn)
    .await
}

pub async fn txn_by_key(conn: &mut SqliteConnection, user_id: &str, dedupe_key: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? AND dedupe_key = ?").bind(user_id).bind(dedupe_key).fetch_optional(conn).await
}

/// Puts a row with no account or card on this one. Returns how many rows it moved (0 or 1).
pub async fn link(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, account_id: Option<&str>, card_id: Option<&str>, last4: Option<&str>) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE transactions SET account_id = ?, card_id = ?, last4 = COALESCE(last4, ?)
         WHERE txn_id = ? AND user_id = ? AND account_id IS NULL AND card_id IS NULL",
    )
    .bind(account_id)
    .bind(card_id)
    .bind(last4)
    .bind(txn_id)
    .bind(user_id)
    .execute(conn)
    .await?
    .rows_affected())
}

/// What a statement line puts on the alert it confirms.
pub struct Confirm<'a> {
    pub on: &'a str,
    pub rrn: Option<&'a str>,
    pub merchant: Option<&'a str>,
    pub raw: &'a str,
    /// The statement's category replaces the alert's even when the alert had one (a card credit).
    pub forced: bool,
    pub category: &'a str,
}

pub async fn confirm(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, c: &Confirm<'_>) -> sqlx::Result<()> {
    sqlx::query(
        // The statement is the source of truth for a bank text: its posting date replaces the
        // alert's (±1 day). A row typed by hand keeps its day and payee: the statement fills only
        // what is blank (T12-m1).
        "UPDATE transactions SET on_statement = 1,
             occurred_on = CASE WHEN source = 'manual' THEN occurred_on ELSE ?1 END,
             rrn = COALESCE(?2, rrn),
             merchant = CASE WHEN source = 'manual' THEN COALESCE(merchant, ?3) ELSE COALESCE(?3, merchant) END,
             raw_text = CASE WHEN source = 'manual' THEN COALESCE(raw_text, ?4) ELSE ?4 END,
             category = CASE WHEN category_locked = 1 THEN category
                             WHEN ?5 = 0 AND category <> 'uncategorized' THEN category
                             ELSE ?6 END
         WHERE txn_id = ?7 AND user_id = ?8",
    )
    .bind(c.on)
    .bind(c.rrn)
    .bind(c.merchant)
    .bind(c.raw)
    .bind(c.forced as i64)
    .bind(c.category)
    .bind(txn_id)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    // Its text (and maybe its payee) is the statement's now.
    crate::db::ledger::refresh_rail(conn, txn_id).await
}

/// A statement line no alert recorded.
pub struct NewRow<'a> {
    pub txn_id: &'a str,
    pub on: &'a str,
    pub direction: &'a str,
    pub amount_paise: i64,
    pub merchant: Option<&'a str>,
    pub category: &'a str,
    pub card_id: Option<&'a str>,
    pub account_id: Option<&'a str>,
    pub last4: Option<&'a str>,
    pub raw: &'a str,
    pub dedupe_key: &'a str,
    pub rrn: Option<&'a str>,
    /// The person's UPI note, cleaned (`rules::notes::clean_note`).
    pub note: Option<&'a str>,
}

pub async fn insert(conn: &mut SqliteConnection, user_id: &str, r: &NewRow<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO transactions
            (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, card_id, account_id, last4, source, raw_text, dedupe_key, rrn, on_statement, note, rail)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'paste', ?, ?, ?, 1, ?, ?)",
    )
    .bind(r.txn_id)
    .bind(user_id)
    .bind(r.on)
    .bind(r.direction)
    .bind(r.amount_paise)
    .bind(r.merchant)
    .bind(r.category)
    .bind(r.card_id)
    .bind(r.account_id)
    .bind(r.last4)
    .bind(r.raw)
    .bind(r.dedupe_key)
    .bind(r.rrn)
    .bind(r.note)
    .bind(rail_of(Direction::parse(r.direction), Some(r.raw), r.merchant).map(Rail::as_str))
    .execute(conn)
    .await?;
    Ok(())
}

/// Puts the statement's note on a row that has none (enrichment only fills blanks). Whether it did.
pub async fn fill_note(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, note: &str) -> sqlx::Result<bool> {
    let done = sqlx::query("UPDATE transactions SET note = ? WHERE txn_id = ? AND user_id = ? AND note IS NULL")
        .bind(note)
        .bind(txn_id)
        .bind(user_id)
        .execute(conn)
        .await?
        .rows_affected();
    Ok(done == 1)
}

/// Files a row as `category` by its note. The caller decided it with `rules::notes::note_refiles`;
/// the SQL refuses again what it can see: a credit, a hand-locked row, a row already in Dates or a
/// transfer, a row linked to a date. Whether it did.
pub async fn file_by_note(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, category: &str) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE transactions SET category = ?1
         WHERE txn_id = ?2 AND user_id = ?3 AND direction = 'debit' AND category_locked = 0 AND category <> ?1
           AND category NOT IN ('dates', 'date_travel', 'transfer')
           AND txn_id NOT IN (SELECT txn_id FROM joy_history_txns)",
    )
    .bind(category)
    .bind(txn_id)
    .bind(user_id)
    .execute(conn)
    .await?
    .rows_affected();
    Ok(done == 1)
}

/// What the note rule needs to know about a stored row (F-C3, M-T1a).
#[derive(sqlx::FromRow, Debug)]
pub struct NoteRow {
    pub category: String,
    pub note: Option<String>,
    pub debit: bool,
    pub amount_paise: i64,
    pub occurred_on: String,
    pub account_id: Option<String>,
    pub locked: bool,
    pub linked_to_date: bool,
    /// A reserve withdrawal answered as a fixed payment.
    pub answered_as_bill: bool,
    /// Money moved into an account kept for Dates, or a row on one.
    pub dates_account: bool,
}

pub async fn note_row(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<Option<NoteRow>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.category, t.note, t.direction = 'debit' AS debit, t.amount_paise, t.occurred_on, t.account_id,
                t.category_locked = 1 AS locked,
                EXISTS (SELECT 1 FROM joy_history_txns h WHERE h.txn_id = t.txn_id) AS linked_to_date,
                EXISTS (SELECT 1 FROM reserve_answers r WHERE r.txn_id = t.txn_id AND r.commitment_id IS NOT NULL) AS answered_as_bill,
                (EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = t.account_id AND a.purpose = {DATES})
                 OR EXISTS (SELECT 1 FROM moves m JOIN accounts a ON a.account_id = m.to_account_id
                             WHERE m.from_txn_id = t.txn_id AND a.purpose = {DATES})) AS dates_account
           FROM transactions t WHERE t.txn_id = ? AND t.user_id = ?"
    )))
    .bind(txn_id)
    .bind(user_id)
    .fetch_optional(conn)
    .await
}

/// The account's name, balance and the local day that balance was known, when one is known.
pub async fn known_balance(conn: &mut SqliteConnection, user_id: &str, account_id: &str, utc_offset_minutes: i64) -> sqlx::Result<Option<(String, i64, String)>> {
    sqlx::query_as(
        "SELECT name, balance_paise, date(balance_as_of, ?) FROM accounts
          WHERE account_id = ? AND user_id = ? AND balance_as_of IS NOT NULL",
    )
    .bind(format!("{utc_offset_minutes:+} minutes"))
    .bind(account_id)
    .bind(user_id)
    .fetch_optional(conn)
    .await
}

/// Bank-alert rows on this account or card, inside the statement's dates, that the statement never confirmed.
pub async fn count_unconfirmed(conn: &mut SqliteConnection, user_id: &str, account_id: Option<&str>, card_id: Option<&str>, first: &str, last: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions
         WHERE user_id = ?1 AND on_statement = 0 AND dedupe_key NOT LIKE 'stmt:%' AND source != 'manual'
           AND occurred_on BETWEEN ?2 AND ?3
           AND ((?4 IS NOT NULL AND account_id = ?4) OR (?5 IS NOT NULL AND card_id = ?5))",
    )
    .bind(user_id)
    .bind(first)
    .bind(last)
    .bind(account_id)
    .bind(card_id)
    .fetch_one(conn)
    .await
}

/// Statement rows (`on_statement = 1`) on this account or card inside the statement's dates: a
/// later statement of the same dates that does not list one counts it as not on the statement
/// (S2-R41; counted only, nothing is deleted).
pub async fn statement_rows(conn: &mut SqliteConnection, user_id: &str, account_id: Option<&str>, card_id: Option<&str>, first: &str, last: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT txn_id FROM transactions
         WHERE user_id = ?1 AND on_statement = 1 AND occurred_on BETWEEN ?2 AND ?3
           AND ((?4 IS NOT NULL AND account_id = ?4) OR (?5 IS NOT NULL AND card_id = ?5))",
    )
    .bind(user_id)
    .bind(first)
    .bind(last)
    .bind(account_id)
    .bind(card_id)
    .fetch_all(conn)
    .await
}

/// One import, as `statement_imports` keeps it.
pub struct ImportRecord<'a> {
    pub account_id: Option<&'a str>,
    pub card_id: Option<&'a str>,
    pub first_date: Option<&'a str>,
    pub last_date: Option<&'a str>,
    pub rows: i64,
    pub opening_paise: Option<i64>,
    pub closing_paise: Option<i64>,
    pub chain_ok: bool,
}

pub async fn record_import(conn: &mut SqliteConnection, user_id: &str, r: &ImportRecord<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO statement_imports (import_id, user_id, account_id, card_id, first_date, last_date, rows, opening_paise, closing_paise, chain_ok)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(nanoid::nanoid!())
    .bind(user_id)
    .bind(r.account_id)
    .bind(r.card_id)
    .bind(r.first_date)
    .bind(r.last_date)
    .bind(r.rows)
    .bind(r.opening_paise)
    .bind(r.closing_paise)
    .bind(r.chain_ok as i64)
    .execute(conn)
    .await?;
    Ok(())
}

/// The user's statement rows a re-check may change: (txn_id, direction, narration, category, on a
/// card, note, rail).
pub async fn rows_to_recheck(db: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<(String, String, String, String, bool, Option<String>, Option<String>, i64)>> {
    sqlx::query_as(
        // The saved payee stands in for a missing narration: before the Kotak formats were read,
        // a narration this code did not know was stored whole as the payee. A transfer the
        // matching found (a tap, the other half, a "Moved to HDFC" landing) is not the narration's
        // to undo.
        "SELECT t.txn_id, t.direction, COALESCE(t.raw_text, t.merchant), t.category, t.card_id IS NOT NULL, t.note, t.rail, t.amount_paise FROM transactions t
         WHERE t.user_id = ? AND t.on_statement = 1 AND t.category_locked = 0
           AND COALESCE(t.raw_text, t.merchant) IS NOT NULL
           AND NOT (t.category = 'transfer' AND (EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id)
                                                 OR EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = t.txn_id)))",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// The user's saved layouts: (header signature, mapping JSON).
pub async fn layouts(db: &SqlitePool, user_id: &str) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT signature, mapping_json FROM statement_profiles WHERE user_id = ?").bind(user_id).fetch_all(db).await
}

/// Keeps a layout under its header signature, replacing any saved one for it.
pub async fn save_layout(db: &mut SqliteConnection, user_id: &str, signature: &str, mapping_json: &str, label: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO statement_profiles (user_id, signature, mapping_json, label) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, signature) DO UPDATE SET mapping_json = excluded.mapping_json, label = excluded.label",
    )
    .bind(user_id)
    .bind(signature)
    .bind(mapping_json)
    .bind(label)
    .execute(db)
    .await?;
    Ok(())
}

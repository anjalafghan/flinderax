//! The ledger's SQL: account balances and how fresh they are, the bank's balance snapshots, and the
//! transaction rows the ingest reads and corrects.
//!
//! A balance is a *real figure* plus the moves since it (controller ruling R17). The real figure (the
//! bank's "Avl Bal" in a text, a statement's closing balance, a typed balance) is the truth at its
//! instant: `base_paise` at `balance_as_of` (RFC 3339 UTC), of kind `balance_source`. An amount-only
//! move (a text without "Avl Bal", a hand entry, cash into the wallet) is a `balance_moves` row
//! dated by the instant it speaks for. The balance shown, `balance_paise`, is always the real figure
//! plus the moves dated after it (every move, while there is no real figure), so nothing is counted
//! twice whatever order things arrive in. A newer real figure supersedes the stored one; an older one
//! is refused; a move never touches `balance_as_of`.

use serde::Serialize;
use sqlx::{SqliteConnection, SqliteExecutor};
use time::{Date, OffsetDateTime};

use crate::rules::{
    alerts::Direction,
    classify::{Rail, rail_of},
    money::account::{sql::{CASH, RESERVE, SPENDING}, Account},
};

/// How an account's balance came to be known (`accounts.balance_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceSource {
    /// The bank's own "Avl Bal" in a text.
    BankText,
    /// A statement's closing balance.
    Statement,
    /// Typed in by the person.
    Typed,
}

impl BalanceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            BalanceSource::BankText => "bank_text",
            BalanceSource::Statement => "statement",
            BalanceSource::Typed => "typed",
        }
    }
}

/// The moves that count on top of an account's real figure: dated after it, or at its very instant
/// and recorded after it (`after_figure`), or all of them while there is none. `m` is
/// `balance_moves`, `a` the account.
const COUNTED: &str = "m.account_id = a.account_id AND (a.balance_as_of IS NULL OR m.at > a.balance_as_of OR (m.at = a.balance_as_of AND m.after_figure = 1))";

/// Sets `balance_paise` to the real figure plus the moves that count on top of it.
async fn recompute(db: &mut SqliteConnection, account_id: &str) -> sqlx::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE accounts AS a SET balance_paise = a.base_paise + COALESCE((SELECT SUM(m.amount_paise) FROM balance_moves m WHERE {COUNTED}), 0)
          WHERE a.account_id = ?"
    )))
    .bind(account_id)
    .execute(db)
    .await?;
    Ok(())
}

/// The account's name and balance.
async fn name_and_balance(db: &mut SqliteConnection, account_id: &str) -> sqlx::Result<(String, i64)> {
    sqlx::query_as("SELECT name, balance_paise FROM accounts WHERE account_id = ?").bind(account_id).fetch_one(db).await
}

/// A real figure for `account_id`: `paise` at `as_of` (RFC 3339 UTC, `…Z`), unless the stored real
/// figure is newer. One from the same instant is replaced (the later arrival wins, as the old app's
/// same-day rule did). The moves dated after it still count. The figure joins the account's figure
/// history (`balance_figures`, S2-R45) with `now` (the app clock) as its `created_at`. Returns the
/// account's name and new balance when it was taken.
pub async fn set_balance(db: &mut SqliteConnection, account_id: &str, paise: i64, as_of: &str, source: BalanceSource, now: OffsetDateTime) -> sqlx::Result<Option<(String, i64)>> {
    let created_at = crate::time::to_rfc3339(now);
    // The figure about to be superseded stays in the history even when it was not written here (an
    // account given its figure some other way): kept now, as of the instant it speaks for.
    sqlx::query(
        "INSERT INTO balance_figures (account_id, at, paise, source, created_at)
         SELECT a.account_id, a.balance_as_of, a.base_paise, a.balance_source, ?2 FROM accounts a
          WHERE a.account_id = ?1 AND a.balance_as_of IS NOT NULL AND a.balance_as_of <= ?3
            AND NOT EXISTS (SELECT 1 FROM balance_figures f WHERE f.account_id = a.account_id AND f.at = a.balance_as_of AND f.paise = a.base_paise)",
    )
    .bind(account_id)
    .bind(&created_at)
    .bind(as_of)
    .execute(&mut *db)
    .await?;
    let done = sqlx::query(
        "UPDATE accounts SET base_paise = ?, balance_as_of = ?, balance_source = ?
          WHERE account_id = ? AND (balance_as_of IS NULL OR balance_as_of <= ?)",
    )
    .bind(paise)
    .bind(as_of)
    .bind(source.as_str())
    .bind(account_id)
    .bind(as_of)
    .execute(&mut *db)
    .await?;
    if done.rows_affected() == 0 {
        return Ok(None);
    }
    // The moves of its own instant were recorded before it: the figure has them in it.
    sqlx::query("UPDATE balance_moves SET after_figure = 0 WHERE account_id = ? AND at = ? AND after_figure = 1").bind(account_id).bind(as_of).execute(&mut *db).await?;
    sqlx::query("INSERT INTO balance_figures (account_id, at, paise, source, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(account_id)
        .bind(as_of)
        .bind(paise)
        .bind(source.as_str())
        .bind(&created_at)
        .execute(&mut *db)
        .await?;
    recompute(&mut *db, account_id).await?;
    Ok(Some(name_and_balance(db, account_id).await?))
}

/// The balance joy knew for `account_id` at the instant `at` (RFC 3339 UTC): its real figure plus
/// the moves dated after it and no later than `at`. `None` while there is no real figure, or when
/// `at` is not after it (the figure already speaks for that instant): nothing to check against.
pub async fn expected_at(db: &mut SqliteConnection, account_id: &str, at: &str) -> sqlx::Result<Option<i64>> {
    let row: Option<(i64, Option<String>)> = sqlx::query_as("SELECT base_paise, balance_as_of FROM accounts WHERE account_id = ?").bind(account_id).fetch_optional(&mut *db).await?;
    let Some((base, Some(as_of))) = row else { return Ok(None) };
    if at <= as_of.as_str() {
        return Ok(None);
    }
    let moved: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(amount_paise), 0) FROM balance_moves WHERE account_id = ?1 AND (at > ?2 OR (at = ?2 AND after_figure = 1)) AND at <= ?3")
        .bind(account_id)
        .bind(&as_of)
        .bind(at)
        .fetch_one(db)
        .await?;
    Ok(Some(base.saturating_add(moved)))
}

/// Moves `account_id` by `signed` for money that moved at `at` (made by `txn_id`). It counts when
/// it is dated after the real figure (always, while there is none); one dated before, or at the
/// figure's very instant, is already in that figure and is kept only as a record. Returns the
/// account's name and new balance when it counted.
pub async fn add_move(db: &mut SqliteConnection, account_id: &str, signed: i64, at: &str, txn_id: Option<&str>, now: OffsetDateTime) -> sqlx::Result<Option<(String, i64)>> {
    add_move_as(db, &nanoid::nanoid!(), account_id, signed, at, txn_id, now).await
}

/// [`add_move`] under a chosen id: an "I moved" tap names its two moves after itself
/// (`<move_id>:from`, `<move_id>:to`), so undoing the tap finds them.
pub async fn add_move_as(db: &mut SqliteConnection, move_id: &str, account_id: &str, signed: i64, at: &str, txn_id: Option<&str>, now: OffsetDateTime) -> sqlx::Result<Option<(String, i64)>> {
    insert_move(db, move_id, account_id, signed, at, txn_id, now, false).await
}

/// A hand-typed entry's move (`txn_id`, `source = 'manual'`), recorded at `now` (the app's clock).
/// As [`add_move`], except at the real figure's very instant (instants are whole seconds): typed in
/// the same second the figure was set, or after it, it is not in that figure, so it counts on top
/// (`after_figure`, ruling A-R1). A correction of the row at the same instant (an amount or day
/// fixed) follows the row's move there, so it moves the balance by the difference only. Only hand
/// entries do this: a bank text, a statement row, a tap or an auto-posting at a figure's instant is
/// the bank's own word for that moment and is in the figure.
pub async fn add_hand_move(db: &mut SqliteConnection, account_id: &str, signed: i64, at: &str, txn_id: &str, now: OffsetDateTime) -> sqlx::Result<Option<(String, i64)>> {
    let after_figure: bool = sqlx::query_scalar(
        "SELECT COALESCE(
            (SELECT after_figure FROM balance_moves WHERE account_id = ?1 AND txn_id = ?2 AND at = ?3 ORDER BY rowid LIMIT 1),
            (SELECT a.balance_as_of = ?3 AND ?4 >= (SELECT f.created_at FROM balance_figures f WHERE f.account_id = a.account_id AND f.at = a.balance_as_of ORDER BY f.rowid DESC LIMIT 1)
               FROM accounts a WHERE a.account_id = ?1),
            0)",
    )
    .bind(account_id)
    .bind(txn_id)
    .bind(at)
    .bind(crate::time::to_rfc3339(now))
    .fetch_one(&mut *db)
    .await?;
    insert_move(db, &nanoid::nanoid!(), account_id, signed, at, Some(txn_id), now, after_figure).await
}

#[allow(clippy::too_many_arguments)]
async fn insert_move(db: &mut SqliteConnection, move_id: &str, account_id: &str, signed: i64, at: &str, txn_id: Option<&str>, now: OffsetDateTime, after_figure: bool) -> sqlx::Result<Option<(String, i64)>> {
    sqlx::query("INSERT INTO balance_moves (move_id, account_id, at, amount_paise, txn_id, created_at, after_figure) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(move_id)
        .bind(account_id)
        .bind(at)
        .bind(signed)
        .bind(txn_id)
        .bind(crate::time::to_rfc3339(now))
        .bind(after_figure)
        .execute(&mut *db)
        .await?;
    let counts: bool = sqlx::query_scalar("SELECT balance_as_of IS NULL OR balance_as_of < ? OR ? FROM accounts WHERE account_id = ?")
        .bind(at)
        .bind(after_figure)
        .bind(account_id)
        .fetch_one(&mut *db)
        .await?;
    if !counts {
        return Ok(None);
    }
    recompute(&mut *db, account_id).await?;
    Ok(Some(name_and_balance(db, account_id).await?))
}

/// Deletes the move `move_id` and brings its account's balance back in step. Whether there was one.
pub async fn remove_move(db: &mut SqliteConnection, move_id: &str) -> sqlx::Result<bool> {
    let account: Option<String> = sqlx::query_scalar("DELETE FROM balance_moves WHERE move_id = ? RETURNING account_id").bind(move_id).fetch_optional(&mut *db).await?;
    match account {
        Some(a) => {
            recompute(db, &a).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Shrinks the move `move_id` to `keep` (its sign stays; at 0 it stays as a zero row, so an undo
/// still finds it) and brings its
/// account's balance back in step: an "I moved" tap gives way to the bank rows that show its money.
/// How much it shrank by (never negative; 0 when there is no such move).
pub async fn shrink_move(db: &mut SqliteConnection, move_id: &str, keep: i64) -> sqlx::Result<i64> {
    let row: Option<(String, i64)> = sqlx::query_as("SELECT account_id, amount_paise FROM balance_moves WHERE move_id = ?").bind(move_id).fetch_optional(&mut *db).await?;
    let Some((account, amount)) = row else { return Ok(0) };
    let keep = keep.max(0);
    if amount.abs() <= keep {
        return Ok(0);
    }
    sqlx::query("UPDATE balance_moves SET amount_paise = ? WHERE move_id = ?").bind(amount.signum() * keep).bind(move_id).execute(&mut *db).await?;
    recompute(db, &account).await?;
    Ok(amount.abs() - keep)
}

/// Sets the move `move_id` to `signed` (an "I moved" tap's move standing for what the bank has not
/// shown, S3-R6: it can grow back when a row is no longer the tap's) and brings its account's
/// balance back in step. Whether there was such a move.
pub async fn set_move(db: &mut SqliteConnection, move_id: &str, signed: i64) -> sqlx::Result<bool> {
    let row: Option<(String, i64)> = sqlx::query_as("SELECT account_id, amount_paise FROM balance_moves WHERE move_id = ?").bind(move_id).fetch_optional(&mut *db).await?;
    let Some((account, amount)) = row else { return Ok(false) };
    if amount != signed {
        sqlx::query("UPDATE balance_moves SET amount_paise = ? WHERE move_id = ?").bind(signed).bind(move_id).execute(&mut *db).await?;
        recompute(db, &account).await?;
    }
    Ok(true)
}

/// The moves whose id starts with `prefix`: (move_id, amount).
pub async fn moves_named(db: &mut SqliteConnection, prefix: &str) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as("SELECT move_id, amount_paise FROM balance_moves WHERE substr(move_id, 1, length(?1)) = ?1").bind(prefix).fetch_all(db).await
}

/// The instant (`at`) of the first move `txn_id` made on `account_id`, if it made one: a reversal
/// is dated there, so it counts against the same real figure the move did (R19).
pub async fn move_at_of(db: &mut SqliteConnection, account_id: &str, txn_id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT at FROM balance_moves WHERE account_id = ? AND txn_id = ? ORDER BY created_at, rowid LIMIT 1")
        .bind(account_id)
        .bind(txn_id)
        .fetch_optional(db)
        .await
}

/// The instant an entry dated `on` (`YYYY-MM-DD`, local) and made at `entered_at` speaks for: when
/// it was made, but never later than the end of its own day. A real figure known since then (made
/// after the entry, and on its day or later) already counts it; the old app's `shift_unless_covered`.
pub fn entry_instant(on: Date, entered_at: OffsetDateTime, utc_offset_minutes: i64) -> String {
    crate::time::to_rfc3339(entered_at.min(crate::time::end_of_local_day(on, utc_offset_minutes)))
}

/// An account as `GET /api/accounts` shows it: the balance, and how fresh it is.
#[derive(Serialize, sqlx::FromRow, Debug)]
pub struct AccountRow {
    pub account_id: String,
    pub name: String,
    pub kind: String,
    pub role: String,
    pub institution: Option<String>,
    pub last_4_digits: Option<String>,
    /// The words its texts call it by when they print no digits (a wallet's).
    pub text_names: Option<String>,
    /// The category its debits take when nothing else names one.
    pub default_category: Option<String>,
    /// The real figure plus the moves since it.
    pub balance_paise: i64,
    /// When the real figure was known (`…Z`), or none yet.
    pub balance_as_of: Option<String>,
    /// bank_text | statement | typed (estimate: a figure carried over from the old app).
    pub balance_source: Option<String>,
    /// How many amount-only moves count on top of the real figure.
    pub moves_since: i64,
}

/// The user's accounts, by name.
pub async fn list_accounts<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Vec<AccountRow>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT a.account_id, a.name, a.kind, a.role, a.institution, a.last_4_digits, a.text_names, a.default_category, a.balance_paise, a.balance_as_of, a.balance_source,
                (SELECT COUNT(*) FROM balance_moves m WHERE {COUNTED}) AS moves_since
           FROM accounts a WHERE a.user_id = ? ORDER BY a.name, a.account_id"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Keeps the bank's balance for a day (`as_of` is `YYYY-MM-DD`), whether or not the account's own
/// balance moves. `source` is `alert`, `statement` or `typed`; the same figure twice is one row.
pub async fn record_snapshot<'e>(db: impl SqliteExecutor<'e>, user_id: &str, account_id: &str, as_of: &str, paise: i64, source: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO balance_snapshots (snapshot_id, user_id, account_id, as_of, balance_paise, source)
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(nanoid::nanoid!())
    .bind(user_id)
    .bind(account_id)
    .bind(as_of)
    .bind(paise)
    .bind(source)
    .execute(db)
    .await?;
    Ok(())
}

/// The account's name.
pub async fn account_name<'e>(db: impl SqliteExecutor<'e>, account_id: &str) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT name FROM accounts WHERE account_id = ?").bind(account_id).fetch_one(db).await
}

/// The user's cash wallet, when they keep exactly one.
pub async fn only_cash_account<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Option<String>> {
    let ids: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT account_id FROM accounts WHERE user_id = ? AND kind = {CASH} LIMIT 2")))
        .bind(user_id)
        .fetch_all(db)
        .await?;
    Ok(if ids.len() == 1 { ids.into_iter().next() } else { None })
}

// ---------- transactions ----------

/// A transaction as the web shows it (the old `TxnRow`).
#[derive(Serialize, sqlx::FromRow, Debug, ts_rs::TS)]
pub struct TxnRow {
    pub txn_id: String,
    pub occurred_on: String,
    pub direction: String,
    pub amount_paise: i64,
    pub merchant: Option<String>,
    pub category: String,
    pub card_id: Option<String>,
    pub account_id: Option<String>,
    /// The card's or account's name.
    pub source_name: Option<String>,
    pub last4: Option<String>,
    pub source: String,
    pub created_at: String,
    /// The category was set by hand, so automatic re-checks leave it alone.
    pub category_locked: bool,
    /// A statement listed it (a bank text it confirmed, or a line it added), preflight M13.
    pub on_statement: bool,
    /// The person's own UPI note ("CAB RIDE TO METRO"): the `note` column a statement filled, else
    /// the remark in the row's raw narration. Never the narration itself (it carries the payee's VPA).
    pub note: Option<String>,
    /// The raw text the row was read from, only to find a remark when `note` is blank. Never sent.
    #[serde(skip)]
    #[ts(skip)]
    pub raw: Option<String>,
    /// Where the money left from or came into (PF-I9): `spending` (HDFC), `reserve` (Kotak: its
    /// withdrawals are answered through their question, S5-R1/R7), `card`, or `other` (an RD, a
    /// locked account, none).
    pub account_side: String,
    #[ts(as = "Option<bool>", optional)]
    pub personal_extra: bool,
    #[ts(as = "Option<bool>", optional)]
    pub savings_funded: bool,
    /// A category the page offers for it with one tap (O-5: "Office travel?" for a metro, train,
    /// bus or UTS payee). Only a suggestion: nothing refiles the row until that tap.
    #[sqlx(skip)]
    pub suggested_category: Option<String>,
    /// A debit's "what was it?" pot to start on (`rules::money::picker::row_guess`): set by the
    /// transactions list for HDFC, card and Kotak rows.
    #[sqlx(skip)]
    pub guess: Option<crate::rules::money::picker::PickerPot>,
    /// An HDFC or card debit's "what was it?" ready to show (`rules::money::picker::bank_picker`),
    /// set by the transactions list. A Kotak row uses its question's.
    #[sqlx(skip)]
    pub picker: Option<Vec<crate::rules::money::picker::PotChoice>>,
}

impl TxnRow {
    /// Keeps the `note` column when set, else the remark parsed from the raw narration (D1).
    fn with_note(mut self) -> Self {
        if self.note.is_none() {
            self.note = self.raw.as_deref().and_then(|raw| crate::rules::narration::parse(raw).remark);
        }
        self
    }
}

fn txn_cols() -> String {
    format!(
        "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.merchant, t.category,
        t.card_id, t.account_id, COALESCE(c.card_name, a.name) AS source_name, t.last4, t.source,
        t.created_at, t.category_locked, (t.on_statement = 1 OR t.dedupe_key LIKE 'stmt:%') AS on_statement, t.note AS note, t.raw_text AS raw,
        CASE WHEN t.card_id IS NOT NULL THEN 'card' WHEN a.role IN ({SPENDING}, {RESERVE}) AND a.locked = 0 THEN a.role ELSE 'other' END AS account_side,
        EXISTS(SELECT 1 FROM personal_extras e WHERE e.txn_id=t.txn_id AND e.category=t.category AND t.direction='debit' AND a.role='spending' AND a.locked=0) AS personal_extra,
        EXISTS(SELECT 1 FROM savings_spends s WHERE s.txn_id=t.txn_id AND s.category=t.category AND t.direction='debit' AND a.role='spending' AND a.locked=0) AS savings_funded
   FROM transactions t
   LEFT JOIN cards c ON c.card_id = t.card_id
   LEFT JOIN accounts a ON a.account_id = t.account_id"
    )
}

pub async fn load_txn<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str) -> sqlx::Result<Option<TxnRow>> {
    Ok(sqlx::query_as::<_, TxnRow>(sqlx::AssertSqlSafe(format!("{} WHERE t.user_id = ? AND t.txn_id = ?", txn_cols())))
        .bind(user_id)
        .bind(txn_id)
        .fetch_optional(db)
        .await?
        .map(TxnRow::with_note))
}

/// The user's transactions dated in `[from, to)`, newest first.
pub async fn list_txns<'e>(db: impl SqliteExecutor<'e>, user_id: &str, from: &str, to: &str) -> sqlx::Result<Vec<TxnRow>> {
    Ok(sqlx::query_as::<_, TxnRow>(sqlx::AssertSqlSafe(format!(
        "{} WHERE t.user_id = ? AND t.occurred_on >= ? AND t.occurred_on < ?
          ORDER BY t.occurred_on DESC, t.created_at DESC",
        txn_cols()
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?
    .into_iter()
    .map(TxnRow::with_note)
    .collect())
}

/// The structural fact stored on a row (`transactions.rail`, `rules::classify`).
pub async fn rail<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str) -> sqlx::Result<Option<Rail>> {
    let stored: Option<String> =
        sqlx::query_scalar("SELECT rail FROM transactions WHERE txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).fetch_optional(db).await?.flatten();
    Ok(Rail::parse(stored.as_deref()))
}

/// Every row's rail decided again by `rules::classify::rail_of`, written only where it differs: the
/// one authority, run when the database is opened. Migration 0030's SQL fill only approximates it,
/// so a text stored before that deploy may carry the SQL's answer until this runs. Returns how many
/// rows changed.
pub async fn recompute_rails(db: &sqlx::SqlitePool) -> sqlx::Result<u64> {
    type Stored = (String, String, Option<String>, Option<String>, Option<String>);
    let rows: Vec<Stored> = sqlx::query_as("SELECT txn_id, direction, raw_text, merchant, rail FROM transactions").fetch_all(db).await?;
    let mut changed = 0;
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    for (txn_id, direction, raw, merchant, stored) in rows {
        let rail = rail_of(Direction::parse(&direction), raw.as_deref(), merchant.as_deref());
        if rail != Rail::parse(stored.as_deref()) {
            sqlx::query("UPDATE transactions SET rail = ? WHERE txn_id = ?").bind(rail.map(Rail::as_str)).bind(&txn_id).execute(&mut *tx).await?;
            changed += 1;
        }
    }
    tx.commit().await?;
    Ok(changed)
}

/// Decides a row's rail again from its stored direction, text and payee: after a statement line
/// replaced its text, or its payee was renamed (the CRED tag is read from the payee too).
pub async fn refresh_rail(db: &mut SqliteConnection, txn_id: &str) -> sqlx::Result<()> {
    let row: Option<(String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT direction, raw_text, merchant FROM transactions WHERE txn_id = ?").bind(txn_id).fetch_optional(&mut *db).await?;
    if let Some((direction, raw, merchant)) = row {
        let rail = rail_of(Direction::parse(&direction), raw.as_deref(), merchant.as_deref()).map(Rail::as_str);
        sqlx::query("UPDATE transactions SET rail = ? WHERE txn_id = ?").bind(rail).bind(txn_id).execute(&mut *db).await?;
    }
    Ok(())
}

/// A category set by hand: locked, so automatic re-checks leave it alone.
pub async fn set_category_by_hand(db: &mut SqliteConnection, user_id: &str, txn_id: &str, category: &str, merchant: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET category = ?, merchant = ?, category_locked = 1 WHERE txn_id = ? AND user_id = ?")
        .bind(category)
        .bind(merchant)
        .bind(txn_id)
        .bind(user_id)
        .execute(&mut *db)
        .await?;
    refresh_rail(db, txn_id).await
}

pub async fn set_merchant(db: &mut SqliteConnection, user_id: &str, txn_id: &str, merchant: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET merchant = ? WHERE txn_id = ? AND user_id = ?").bind(merchant).bind(txn_id).bind(user_id).execute(&mut *db).await?;
    refresh_rail(db, txn_id).await
}

pub async fn set_amount_and_day<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, amount: i64, day: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET amount_paise = ?, occurred_on = ? WHERE txn_id = ? AND user_id = ?")
        .bind(amount)
        .bind(day)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// The user's uncategorised rows that name a payee: (txn_id, merchant).
pub async fn uncategorized_with_merchant<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT txn_id, merchant FROM transactions WHERE user_id = ? AND category = 'uncategorized' AND merchant IS NOT NULL")
        .bind(user_id)
        .fetch_all(db)
        .await
}

/// Sets a row's category without locking it (an automatic re-check).
pub async fn set_category<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, category: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("UPDATE transactions SET category = ? WHERE txn_id = ? AND user_id = ?")
        .bind(category)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?
        .rows_affected())
}

/// A row typed by hand (D21): `source = 'manual'`, its category locked, made at `now`.
pub struct NewManual<'a> {
    pub user_id: &'a str,
    pub occurred_on: &'a str,
    pub direction: &'a str,
    pub amount_paise: i64,
    pub merchant: Option<&'a str>,
    pub category: &'a str,
    pub account_id: Option<&'a str>,
    pub card_id: Option<&'a str>,
}

/// Inserts a hand-typed row; its id. The dedupe key is its own (`manual:<id>`): two equal hand
/// entries are two payments, and a statement never matches one (`find_alert_to_confirm`).
pub async fn insert_manual(db: &mut SqliteConnection, t: &NewManual<'_>, now: OffsetDateTime) -> sqlx::Result<String> {
    let txn_id = nanoid::nanoid!();
    sqlx::query(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, account_id, card_id, source, dedupe_key, category_locked, created_at, rail)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'manual', ?, 1, ?, ?)",
    )
    .bind(&txn_id)
    .bind(t.user_id)
    .bind(t.occurred_on)
    .bind(t.direction)
    .bind(t.amount_paise)
    .bind(t.merchant)
    .bind(t.category)
    .bind(t.account_id)
    .bind(t.card_id)
    .bind(format!("manual:{txn_id}"))
    .bind(crate::time::to_rfc3339(now))
    // A hand entry has no text: only its payee can say anything (`rules::classify::rail_of`).
    .bind(rail_of(Direction::parse(t.direction), None, t.merchant).map(Rail::as_str))
    .execute(db)
    .await?;
    Ok(txn_id)
}

/// Deletes the user's row `txn_id` with every balance move it made, each account brought back in
/// step. Whether there was such a row.
pub async fn delete_manual(db: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<bool> {
    let moves: Vec<String> = sqlx::query_scalar(
        "SELECT m.move_id FROM balance_moves m JOIN transactions t ON t.txn_id = m.txn_id WHERE t.txn_id = ? AND t.user_id = ?",
    )
    .bind(txn_id)
    .bind(user_id)
    .fetch_all(&mut *db)
    .await?;
    for m in moves {
        remove_move(&mut *db, &m).await?;
    }
    Ok(sqlx::query("DELETE FROM transactions WHERE txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).execute(db).await?.rows_affected() > 0)
}

/// Whether a date (`joy_history_txns`) holds the row.
pub async fn linked_to_date<'e>(db: impl SqliteExecutor<'e>, txn_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM joy_history_txns WHERE txn_id = ?)").bind(txn_id).fetch_one(db).await
}

/// The user's account as its columns say, when it is theirs.
pub async fn account<'e>(db: impl SqliteExecutor<'e>, user_id: &str, account_id: &str) -> sqlx::Result<Option<Account>> {
    let row: Option<(String, String, bool, Option<String>)> =
        sqlx::query_as("SELECT kind, role, locked, purpose FROM accounts WHERE account_id = ? AND user_id = ?").bind(account_id).bind(user_id).fetch_optional(db).await?;
    Ok(row.map(|(kind, role, locked, purpose)| Account::from_columns(&kind, &role, locked, purpose.as_deref())))
}

/// Whether the card is the user's.
pub async fn owns_card<'e>(db: impl SqliteExecutor<'e>, user_id: &str, card_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cards WHERE card_id = ? AND user_id = ?)").bind(card_id).bind(user_id).fetch_one(db).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{SqlitePool, pool::PoolConnection, Sqlite};
    use time::macros::{date, datetime};

    async fn db_with_account(as_of: Option<&str>) -> SqlitePool {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, balance_as_of, balance_source) VALUES ('a', 'u', 'HDFC', 'bank', 100, 100, ?, ?)",
        )
        .bind(as_of)
        .bind(as_of.map(|_| "typed"))
        .execute(&db)
        .await
        .unwrap();
        db
    }

    async fn conn(db: &SqlitePool) -> PoolConnection<Sqlite> {
        db.acquire().await.unwrap()
    }

    /// (balance, as_of, source, moves since).
    async fn state(c: &mut SqliteConnection) -> (i64, Option<String>, Option<String>, i64) {
        let a = list_accounts(&mut *c, "u").await.unwrap().remove(0);
        (a.balance_paise, a.balance_as_of, a.balance_source, a.moves_since)
    }

    fn now() -> OffsetDateTime {
        datetime!(2026-11-09 00:00:00 UTC)
    }

    #[tokio::test]
    async fn a_real_figure_gives_way_only_to_one_at_least_as_new() {
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        let c = &mut conn(&db).await;
        assert_eq!(set_balance(c, "a", 1, "2026-11-05T09:59:59Z", BalanceSource::BankText, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap(), None, "an older figure is refused");
        assert_eq!(state(c).await, (100, Some("2026-11-05T10:00:00Z".into()), Some("typed".into()), 0));
        assert_eq!(set_balance(c, "a", 2, "2026-11-05T10:00:00Z", BalanceSource::BankText, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap(), Some(("HDFC".into(), 2)), "the later arrival of the same instant wins");
        set_balance(c, "a", 3, "2026-11-08T18:29:59Z", BalanceSource::Statement, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap().unwrap();
        assert_eq!(state(c).await, (3, Some("2026-11-08T18:29:59Z".into()), Some("statement".into()), 0));
    }

    #[tokio::test]
    async fn a_move_counts_only_after_the_real_figure_and_never_dates_it() {
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        let c = &mut conn(&db).await;
        assert_eq!(add_move(c, "a", -40, "2026-11-05T09:00:00Z", None, now()).await.unwrap(), None, "already in the figure");
        assert_eq!(add_move(c, "a", -40, "2026-11-05T10:00:00Z", None, now()).await.unwrap(), None, "the figure's own instant counts it");
        assert_eq!(add_move(c, "a", -40, "2026-11-05T11:00:00Z", None, now()).await.unwrap(), Some(("HDFC".into(), 60)));
        assert_eq!(state(c).await, (60, Some("2026-11-05T10:00:00Z".into()), Some("typed".into()), 1));
    }

    #[tokio::test]
    async fn moves_without_a_real_figure_all_count_until_one_arrives() {
        let db = db_with_account(None).await;
        let c = &mut conn(&db).await;
        add_move(c, "a", -10, "2026-11-05T11:00:00Z", None, now()).await.unwrap().unwrap();
        add_move(c, "a", -20, "2026-11-06T11:00:00Z", None, now()).await.unwrap().unwrap();
        assert_eq!(state(c).await, (70, None, None, 2), "the estimate never dates the balance");
        // A figure printed between the two: the later move still counts on top of it.
        assert_eq!(set_balance(c, "a", 500, "2026-11-06T09:00:00Z", BalanceSource::BankText, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap(), Some(("HDFC".into(), 480)));
        assert_eq!(state(c).await, (480, Some("2026-11-06T09:00:00Z".into()), Some("bank_text".into()), 1));
        // A newer one supersedes it, and the earlier moves are not added again.
        set_balance(c, "a", 900, "2026-11-07T09:00:00Z", BalanceSource::BankText, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap().unwrap();
        assert_eq!(state(c).await, (900, Some("2026-11-07T09:00:00Z".into()), Some("bank_text".into()), 0));
        // A late older one is refused.
        assert_eq!(set_balance(c, "a", 1, "2026-11-06T23:00:00Z", BalanceSource::BankText, datetime!(2026-12-10 00:00:00 UTC)).await.unwrap(), None);
        assert_eq!(state(c).await.0, 900);
    }

    #[tokio::test]
    async fn expected_is_the_figure_plus_the_moves_up_to_then() {
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        let c = &mut conn(&db).await;
        add_move(c, "a", -10, "2026-11-05T11:00:00Z", None, now()).await.unwrap();
        add_move(c, "a", -20, "2026-11-05T13:00:00Z", None, now()).await.unwrap();
        assert_eq!(expected_at(c, "a", "2026-11-05T12:00:00Z").await.unwrap(), Some(90), "only the moves up to then");
        assert_eq!(expected_at(c, "a", "2026-11-05T13:00:00Z").await.unwrap(), Some(70), "one at that instant counts");
        assert_eq!(expected_at(c, "a", "2026-11-05T10:00:00Z").await.unwrap(), None, "the figure's own instant");
        assert_eq!(expected_at(c, "a", "2026-11-05T09:00:00Z").await.unwrap(), None, "older than the figure");
        let none = db_with_account(None).await;
        assert_eq!(expected_at(&mut *conn(&none).await, "a", "2026-11-05T12:00:00Z").await.unwrap(), None, "no real figure yet");
    }

    #[tokio::test]
    async fn a_row_shows_its_own_note_else_the_remark_in_its_raw_text() {
        let db = db_with_account(None).await;
        for (id, raw, note) in [
            ("t1", "UPI-CAFE EXAMPLE-CAFE.EXAMPLE@OKBANK-BANK0000001-600000000001-FOR WATCH", None),
            ("t2", "UPI-CAFE EXAMPLE-CAFE.EXAMPLE@OKBANK-BANK0000001-600000000002-FOR WATCH", Some("DATE FOOD")),
            ("t3", "Rs 250 spent at CAFE EXAMPLE", None),
        ] {
            sqlx::query(
                "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, raw_text, dedupe_key, note)
                 VALUES (?, 'u', '2026-11-05', 'debit', 10000, 'sms', ?, ?, ?)",
            )
            .bind(id)
            .bind(raw)
            .bind(id)
            .bind(note)
            .execute(&db)
            .await
            .unwrap();
        }
        let note = async |id: &str| load_txn(&db, "u", id).await.unwrap().unwrap().note;
        assert_eq!(note("t1").await.as_deref(), Some("FOR WATCH"), "no note yet: the remark in the raw text");
        assert_eq!(note("t2").await.as_deref(), Some("DATE FOOD"), "the note column wins");
        assert_eq!(note("t3").await, None, "a bank text has no remark");
        let listed: Vec<_> = list_txns(&db, "u", "2026-11-01", "2026-12-01").await.unwrap().into_iter().map(|t| (t.txn_id, t.note)).collect();
        assert!(listed.contains(&("t2".into(), Some("DATE FOOD".into()))));
        let json = serde_json::to_value(load_txn(&db, "u", "t2").await.unwrap().unwrap()).unwrap();
        assert!(json.get("raw").is_none(), "the raw text never goes out with a row");
    }

    #[test]
    fn an_entry_speaks_for_when_it_was_made_but_not_past_its_own_day() {
        // Made at 16:30 IST on 5 Nov, dated that day: then.
        assert_eq!(entry_instant(date!(2026-11-05), datetime!(2026-11-05 11:00:00 UTC), 330), "2026-11-05T11:00:00Z");
        // Dated the day before: the end of that day.
        assert_eq!(entry_instant(date!(2026-11-04), datetime!(2026-11-05 11:00:00 UTC), 330), "2026-11-04T18:29:59Z");
    }
}

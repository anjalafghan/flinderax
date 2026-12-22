//! A statement into the ledger (the old `handlers/ingest/statement.rs`): every row stored once, a
//! row a bank text already recorded confirmed rather than doubled, and the closing balance applied
//! unless a newer one is known. It is a balance as of the end of the statement's last day (local
//! time, and never later than now), since a statement row carries a day and no time.
//!
//! Left for Stage 2: a card statement's summary box (card snapshots) and the transfers to the
//! reserve the statement shows.

use std::collections::{BTreeMap, HashSet};

use nanoid::nanoid;
use serde::Serialize;
use sqlx::{SqliteConnection, SqlitePool};

use super::text::{BalanceUpdated, Received};
use crate::{
    db::{
        ingest as store,
        ledger::{self, BalanceSource},
        money::{checks, commitments::load_commitments, transfers},
    },
    http::error::{AppError, bad_request, not_found},
    rules::{
        alerts::{rules_for, Direction, PayeeRule},
        dates::parse_ymd_prefix,
        ingest::{balance_chain, holder_suggestion, statement_key},
        classify::Rail,
        money::input::CommitmentIn,
        narration::{self, Owner},
        notes::clean_note,
        statement::{self as parser, Mapping, StatementRow},
    },
    time::{end_of_local_day, to_rfc3339},
};

pub const MAX_STATEMENT_ROWS: usize = 5_000;

/// A newer balance the account already had, kept over the statement's closing balance.
#[derive(Serialize, ts_rs::TS)]
pub struct BalanceKept {
    pub account_name: String,
    pub balance_paise: i64,
    /// The local day the kept balance was known (`YYYY-MM-DD`).
    pub set_on: String,
    pub statement_paise: i64,
    pub statement_on: String,
}

#[derive(Serialize, ts_rs::TS)]
pub struct StatementResult {
    pub total: usize,
    pub added: usize,
    /// Already recorded: the same file or an overlapping one imported before.
    pub duplicates: usize,
    /// Alert rows this statement confirmed. Same number as `upgraded`; kept for older clients.
    pub matched_alerts: usize,
    /// Bank-alert transactions that the statement confirmed (kept, with the statement's reference and text).
    pub upgraded: usize,
    /// Rows already in joy with no account or card that this import put on its account or card.
    pub linked: usize,
    /// Rows under the header that could not be read.
    pub skipped: usize,
    /// Rows this import left without a category.
    pub uncategorized: usize,
    /// Rows this import added or confirmed that got a category from structure, rules or keywords.
    pub categorized: usize,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
    pub balance_updated: Option<BalanceUpdated>,
    /// The account kept a balance known after this statement ends, so the statement's closing one wasn't applied.
    pub balance_kept: Option<BalanceKept>,
    /// Rows from earlier imports whose category changed when this import re-checked them.
    pub older_recategorized: usize,
    /// Each row's balance follows from the one before it (in file order, or reversed).
    pub chain_ok: bool,
    pub opening_paise: Option<i64>,
    pub closing_paise: Option<i64>,
    /// Bank-alert transactions on this account or card inside the statement's dates that the statement never confirmed.
    pub not_on_statement: usize,
    /// A payee the user seems to pay and receive from, when no holder names are saved.
    pub holder_name_suggestion: Option<String>,
    /// What a card statement's summary box did to the card's bill: always empty until card bills
    /// come back in Stage 2.
    #[ts(type = "unknown")]
    pub card_bill: Option<serde_json::Value>,
    /// Notes this import put on rows that had none (added, confirmed or already there).
    pub notes_added: usize,
    /// Rows this import filed by their note ("DATE FOOD" is Dates), added or already there.
    pub filed_by_note: usize,
}

/// What one statement import asks for. The bytes of an uploaded file are read into `csv` and dropped.
pub struct StatementInput {
    pub csv: String,
    pub account_id: Option<String>,
    pub card_id: Option<String>,
    /// The columns the user mapped. Without one, the layout is auto-detected.
    pub mapping: Option<Mapping>,
}

/// The bank account or card a statement is imported to, and its last digits.
#[derive(Default)]
struct Target {
    account_id: Option<String>,
    card_id: Option<String>,
    last4: Option<String>,
}

impl Target {
    async fn resolve(db: &mut SqliteConnection, user_id: &str, input: &StatementInput) -> Result<Self, AppError> {
        let given = |id: &Option<String>| id.clone().filter(|s| !s.is_empty());
        async fn find(db: &mut SqliteConnection, sql: &'static str, id: String, user_id: &str, missing: &'static str) -> Result<(String, Option<String>), AppError> {
            sqlx::query_as::<_, (String, Option<String>)>(sql).bind(id).bind(user_id).fetch_optional(db).await?.ok_or_else(|| not_found(missing))
        }
        if let Some(id) = given(&input.account_id) {
            let (account_id, last4) =
                find(db, "SELECT account_id, last_4_digits FROM accounts WHERE account_id = ? AND user_id = ?", id, user_id, "Account not found").await?;
            // The account's own digits, not its debit card's.
            let last4 = last4.as_deref().and_then(|d| store::digit_groups(d).next()).map(str::to_string);
            return Ok(Target { account_id: Some(account_id), card_id: None, last4 });
        }
        if let Some(id) = given(&input.card_id) {
            let (card_id, last4) = find(db, "SELECT card_id, last_4_digits FROM cards WHERE card_id = ? AND user_id = ?", id, user_id, "Card not found").await?;
            return Ok(Target { account_id: None, card_id: Some(card_id), last4 });
        }
        Ok(Target::default())
    }
}

/// Reads the statement with the user's mapping, or auto-detects the layout. Empty and oversized files are refused.
fn parse_statement(input: &StatementInput, card: bool) -> Result<parser::Parsed, AppError> {
    let parsed = match &input.mapping {
        Some(mapping) => parser::parse_with(&input.csv, mapping),
        None => parser::parse_for(&input.csv, card)
            .ok_or_else(|| bad_request("Couldn't find the transaction table. The file needs a Date column and Debit/Credit or Amount columns."))?,
    };
    if parsed.rows.is_empty() {
        return Err(bad_request(if input.mapping.is_some() {
            "Couldn't read any transactions with these columns. Check the column mapping."
        } else {
            "No transactions found in that file."
        }));
    }
    if parsed.rows.len() > MAX_STATEMENT_ROWS {
        return Err(bad_request(format!("Too many rows (limit {MAX_STATEMENT_ROWS}). Import one period at a time.")));
    }
    Ok(parsed)
}

/// What is worked out about a statement row before it is matched or stored.
struct Prepared {
    on: String,
    credit: bool,
    /// The row's category, a Dates filing by its note aside.
    category: String,
    structural: bool,
    by_note: Option<(&'static str, notes::NoteBy)>,
    /// The person's UPI note, cleaned.
    note: Option<String>,
    merchant: Option<String>,
    raw: String,
    rrn: Option<String>,
}

/// An import in progress: the counts so far, and the rows this import has already used.
struct Importer<'a> {
    user_id: &'a str,
    target: &'a Target,
    card: bool,
    rules: &'a [PayeeRule],
    owner: &'a Owner<'a>,
    /// The person's fixed payments: a row that may pay one is never filed by its note (F-C3).
    commitments: &'a [CommitmentIn],
    /// How many times each statement key has appeared in this file.
    seen: BTreeMap<String, u32>,
    /// The key of every row in this file.
    file_keys: HashSet<String>,
    /// Rows this import has already confirmed or added: a second identical row must not claim them.
    claimed: HashSet<String>,
    /// Every row this statement lists (added, confirmed or already there): the statement rows of
    /// its dates it does not list are counted as not on it (S2-R41).
    listed: HashSet<String>,
    /// The rows this import added (day, signed amount): their money is in the closing balance but
    /// moved no balance in joy, so the bank check adds them to what joy expected (S2-R24).
    added_rows: Vec<(time::Date, i64)>,
    res: StatementResult,
}

impl Importer<'_> {
    fn tally(&mut self, category: &str) {
        if category == "uncategorized" {
            self.res.uncategorized += 1;
        } else {
            self.res.categorized += 1;
        }
    }

    /// Two identical rows on one day are two purchases; the n-th gets its own key.
    fn dedupe_key(&mut self, row: &StatementRow) -> String {
        let base = statement_key(row);
        let n = self.seen.entry(base.clone()).and_modify(|n| *n += 1).or_insert(1);
        format!("{base}:{n}")
    }

    fn prepare(&self, row: &StatementRow) -> Prepared {
        let parts = narration::parse(&row.narration);
        let note = parts.remark.as_deref().and_then(clean_note);
        let filing = notes::row_category(&row.narration, row.direction, self.card, &parts, note.as_deref(), self.owner, &rules_for(self.rules, row.amount_paise));
        Prepared {
            on: row.date.to_string(),
            credit: row.direction == Direction::Credit,
            category: filing.category,
            structural: filing.structural,
            by_note: filing.by_note,
            note,
            merchant: parts.payee.clone().or_else(|| parser::merchant_of(&row.narration)),
            raw: row.narration.chars().take(500).collect(),
            rrn: parts.rrn,
        }
    }

    /// The row this statement row confirms, if any.
    /// (1) An existing row with the same reference (or the same narration, already confirmed by an
    /// earlier statement), same direction and amount, date within a day. References are not unique,
    /// so the amount and date must agree too.
    /// (2) Otherwise a bank-alert row on the same card or account, within a day.
    async fn find_existing(&self, conn: &mut SqliteConnection, row: &StatementRow, rrn: Option<&str>) -> Result<Option<(String, i64, String)>, AppError> {
        let unclaimed = |found: Vec<(String, i64, String)>| found.into_iter().find(|(id, _, _)| !self.claimed.contains(id));
        let by_reference = unclaimed(store::statement::find_by_reference(conn, self.user_id, row, rrn).await?);
        if by_reference.is_some() {
            return Ok(by_reference);
        }
        let alerts = store::statement::find_alert_to_confirm(conn, self.user_id, row, self.target.account_id.as_deref(), self.target.card_id.as_deref()).await?;
        Ok(unclaimed(alerts))
    }

    async fn row(&mut self, conn: &mut SqliteConnection, row: &StatementRow) -> Result<(), AppError> {
        let on = row.date.to_string();
        self.res.first_date = Some(self.res.first_date.take().map_or(on.clone(), |d| d.min(on.clone())));
        self.res.last_date = Some(self.res.last_date.take().map_or(on.clone(), |d| d.max(on)));

        let dedupe_key = self.dedupe_key(row);
        let prepared = self.prepare(row);
        if let Some(txn_id) = store::statement::txn_by_key(&mut *conn, self.user_id, &dedupe_key).await? {
            self.res.duplicates += 1;
            self.listed.insert(txn_id.clone());
            self.link(conn, &txn_id).await?;
            // D2: a row already here still takes its note, and the note rule (never a word in it).
            return self.annotate(conn, &txn_id, &prepared, None).await;
        }
        // The same line, stored under the day beside this one by an earlier import: never one this
        // file lists too (then the bank counts two).
        let t = self.target;
        let beside = store::statement::under_other_day(conn, self.user_id, &dedupe_key, row, prepared.rrn.as_deref(), t.account_id.as_deref(), t.card_id.as_deref()).await?;
        if let Some((txn_id, _)) = beside.into_iter().find(|(id, key)| !self.listed.contains(id) && !self.file_keys.contains(key.rsplit_once(':').map_or(key.as_str(), |(base, _)| base))) {
            self.res.duplicates += 1;
            self.listed.insert(txn_id.clone());
            self.link(conn, &txn_id).await?;
            return self.annotate(conn, &txn_id, &prepared, None).await;
        }
        match self.find_existing(conn, row, prepared.rrn.as_deref()).await? {
            Some((txn_id, on_statement, existing)) => self.confirm(conn, &prepared, txn_id, on_statement == 1, &existing).await,
            None => self.insert(conn, row, &prepared, &dedupe_key).await,
        }
    }

    /// A row this import found already in joy but on no account or card (an earlier import with no
    /// target, or an alert without the last digits) goes on this import's account or card. A row
    /// already on one is never moved.
    async fn link(&mut self, conn: &mut SqliteConnection, txn_id: &str) -> Result<(), AppError> {
        let t = self.target;
        if t.account_id.is_none() && t.card_id.is_none() {
            return Ok(());
        }
        self.res.linked += store::statement::link(conn, self.user_id, txn_id, t.account_id.as_deref(), t.card_id.as_deref(), t.last4.as_deref()).await? as usize;
        Ok(())
    }

    /// The statement is the source of truth for a row a bank alert recorded: its posting date,
    /// reference and narration replace the alert's, which is kept rather than doubled.
    async fn confirm(&mut self, conn: &mut SqliteConnection, p: &Prepared, txn_id: String, on_statement: bool, existing: &str) -> Result<(), AppError> {
        self.claimed.insert(txn_id.clone());
        self.listed.insert(txn_id.clone());
        self.link(conn, &txn_id).await?;
        if on_statement {
            // Already confirmed by an earlier import of this statement.
            self.res.duplicates += 1;
            return self.annotate(conn, &txn_id, p, None).await;
        }
        // A card credit is never income: the statement's category replaces an alert's, unless the user locked it.
        let forced = self.card && p.credit;
        let kept = if forced || existing == "uncategorized" { p.category.as_str() } else { existing };
        let confirm = store::statement::Confirm {
            on: &p.on,
            rrn: p.rrn.as_deref(),
            merchant: p.merchant.as_deref(),
            raw: &p.raw,
            forced,
            category: &p.category,
        };
        store::statement::confirm(conn, self.user_id, &txn_id, &confirm).await?;
        self.res.upgraded += 1;
        self.res.matched_alerts += 1;
        self.tally(kept);
        self.annotate(conn, &txn_id, p, Some(existing)).await
    }

    async fn insert(&mut self, conn: &mut SqliteConnection, row: &StatementRow, p: &Prepared, dedupe_key: &str) -> Result<(), AppError> {
        let by_note = self.new_row_by_note(row, p);
        let category = by_note.unwrap_or(p.category.as_str());
        self.tally(category);
        let txn_id = nanoid!();
        let new = store::statement::NewRow {
            txn_id: &txn_id,
            on: &p.on,
            direction: row.direction.as_str(),
            amount_paise: row.amount_paise,
            merchant: p.merchant.as_deref(),
            category,
            card_id: self.target.card_id.as_deref(),
            account_id: self.target.account_id.as_deref(),
            last4: self.target.last4.as_deref(),
            raw: &p.raw,
            dedupe_key,
            rrn: p.rrn.as_deref(),
            note: p.note.as_deref(),
        };
        store::statement::insert(conn, self.user_id, &new).await?;
        self.res.notes_added += usize::from(p.note.is_some());
        self.res.filed_by_note += usize::from(by_note.is_some());
        let signed = if p.credit { row.amount_paise } else { -row.amount_paise };
        self.added_rows.push((row.date, signed));
        self.listed.insert(txn_id.clone());
        self.claimed.insert(txn_id);
        self.res.added += 1;
        Ok(())
    }
}

/// (chain_ok, opening, closing), from `balance_chain`.
type Chain = (bool, Option<i64>, Option<i64>);

/// The statement's own balance, from its newest line, becomes the account balance unless a newer one is known.
async fn apply_closing_balance(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    parsed: &parser::Parsed,
    // (chain_ok, opening, closing) from `balance_chain`, and the rows this import added.
    (chain, added_rows): (Chain, &[(time::Date, i64)]),
    received: Received,
    res: &mut StatementResult,
) -> Result<(), AppError> {
    let utc_offset_minutes = received.utc_offset_minutes;
    let newest = parsed.rows.iter().enumerate().filter(|(_, r)| r.balance_paise.is_some()).max_by_key(|(i, r)| (r.date, *i));
    let Some((_, r)) = newest else { return Ok(()) };
    // When every balance follows from the one before, the chain's closing balance is the real last
    // one. Taking "the last row of the latest day" in file order is wrong for a newest-first export
    // with several lines on its last day (it picks the day's first).
    let (chain_ok, opening, closing) = chain;
    let bal = match (chain_ok, closing) {
        (true, Some(c)) => c,
        _ => r.balance_paise.expect("filtered"),
    };
    let on = r.date.to_string();
    // Statement balances are end-of-day figures. Kept whether or not the account itself moves.
    // Only a chain that holds makes them exact.
    if chain_ok {
        ledger::record_snapshot(&mut *conn, user_id, account_id, &on, bal, "statement").await?;
        let day_before = parsed.rows.iter().map(|r| r.date).min().and_then(|d| d.previous_day());
        if let (Some(open), Some(day_before)) = (opening, day_before) {
            ledger::record_snapshot(&mut *conn, user_id, account_id, &day_before.to_string(), open, "statement").await?;
        }
    }
    // The end of the last day, but never later than now: a statement ending today must not hold
    // the balance against the rest of today's texts.
    let as_of = to_rfc3339(end_of_local_day(r.date, utc_offset_minutes).min(received.at));
    let expected = statement_expectation(conn, account_id, &as_of, added_rows, utc_offset_minutes).await?;
    if let Some((account_name, balance_paise)) = ledger::set_balance(&mut *conn, account_id, bal, &as_of, BalanceSource::Statement, received.at).await? {
        // S2-R24: the closing figure is checked against what joy expected; agreeing clears an
        // open check, a difference is recorded. S2-R26: agreeing with either reading of a
        // same-day row agrees; a difference is recorded with the row counted. Never superseded
        // without a verdict.
        if let Some((counted, not_counted)) = expected {
            let expected_paise = if bal == not_counted { not_counted } else { counted };
            let check = checks::NewCheck { account_id, txn_id: None, at: &as_of, expected_paise, bank_paise: bal };
            checks::record(&mut *conn, &check, received.at).await?;
        }
        // The closing balance, plus any move dated after the statement's end.
        res.balance_updated = Some(BalanceUpdated { account_name, balance_paise });
    } else {
        // Older than the account's figure: not applied, but it may explain that figure's check
        // (item 9: a credit joy heard of only from this statement).
        // Only an exact figure: one whose balances chain (n2).
        if chain_ok {
            checks::rejudge(&mut *conn, account_id, bal, &as_of, received.at).await?;
        }
        if let Some((name, kept, set_on)) = store::statement::known_balance(conn, user_id, account_id, utc_offset_minutes).await?
            // Same number: nothing to point out.
            && kept != bal
        {
            res.balance_kept = Some(BalanceKept { account_name: name, balance_paise: kept, set_on, statement_paise: bal, statement_on: on });
        }
    }
    Ok(())
}

/// What joy expected the account to hold at `as_of` (S2-R24): its real figure plus the moves since,
/// plus the net of the rows this import added dated after that figure (they moved no balance).
/// A row added on the figure's own local day may have come before or after it, so there are two
/// expectations (S2-R26): `(counted, not_counted)`, the same when no row falls on that day. `None`
/// when there is no earlier real figure.
async fn statement_expectation(conn: &mut SqliteConnection, account_id: &str, as_of: &str, added: &[(time::Date, i64)], offset_minutes: i64) -> Result<Option<(i64, i64)>, AppError> {
    let Some(before) = ledger::expected_at(&mut *conn, account_id, as_of).await? else { return Ok(None) };
    let prev: Option<String> = sqlx::query_scalar("SELECT balance_as_of FROM accounts WHERE account_id = ?").bind(account_id).fetch_one(&mut *conn).await?;
    let Some(prev_day) = prev.as_deref().and_then(|p| crate::db::money::cards::local_day_of(p, offset_minutes)) else { return Ok(None) };
    let net = |pick: fn(time::Date, time::Date) -> bool| added.iter().filter(|(d, _)| pick(*d, prev_day)).fold(before, |sum, (_, s)| sum.saturating_add(*s));
    Ok(Some((net(|d, prev| d >= prev), net(|d, prev| d > prev))))
}

/// Stores a parsed statement for `user_id`, in one transaction. Nothing is stored twice: a row
/// already imported is a duplicate; a row a bank alert recorded is confirmed (kept, with the
/// statement's reference and narration) rather than doubled; every other row is added.
pub async fn import_statement(db: &SqlitePool, user_id: &str, input: StatementInput, received: Received) -> Result<StatementResult, AppError> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let res = import_in(&mut tx, user_id, input, received).await?;
    crate::db::money::settle::lower_undated_for(&mut tx, user_id, received.today(), received.utc_offset_minutes).await?;
    tx.commit().await?;
    Ok(res)
}

async fn import_in(tx: &mut SqliteConnection, user_id: &str, input: StatementInput, received: Received) -> Result<StatementResult, AppError> {
    let target = Target::resolve(&mut *tx, user_id, &input).await?;
    let card = target.card_id.is_some();
    let parsed = parse_statement(&input, card)?;

    let rules = store::load_rules(&mut *tx, user_id).await?;
    let holder_names = store::holder_names(&mut *tx, user_id).await?;
    let owner = Owner { holder_names: &holder_names };
    let commitments = load_commitments(&mut *tx, user_id).await?;
    let (chain_ok, opening_paise, closing_paise) = balance_chain(&parsed.rows);

    let mut import = Importer {
        user_id,
        target: &target,
        card,
        rules: &rules,
        owner: &owner,
        commitments: &commitments,
        seen: BTreeMap::new(),
        file_keys: parsed.rows.iter().map(statement_key).collect(),
        claimed: HashSet::new(),
        listed: HashSet::new(),
        added_rows: Vec::new(),
        res: StatementResult {
            total: parsed.rows.len(),
            added: 0,
            duplicates: 0,
            matched_alerts: 0,
            linked: 0,
            upgraded: 0,
            skipped: parsed.skipped,
            uncategorized: 0,
            categorized: 0,
            first_date: None,
            last_date: None,
            balance_updated: None,
            balance_kept: None,
            older_recategorized: 0,
            chain_ok,
            opening_paise,
            closing_paise,
            not_on_statement: 0,
            holder_name_suggestion: None,
            card_bill: None,
            notes_added: 0,
            filed_by_note: 0,
        },
    };
    for row in &parsed.rows {
        import.row(&mut *tx, row).await?;
    }
    let added_rows = std::mem::take(&mut import.added_rows);
    let listed = std::mem::take(&mut import.listed);
    let mut res = import.res;
    // Card payments passing through CRED among its rows (S2-R4).
    if let (Some(first), Some(last)) = (res.first_date.as_deref().and_then(parse_ymd_prefix), res.last_date.as_deref().and_then(parse_ymd_prefix)) {
        store::file_cred_pairs(&mut *tx, user_id, first, last).await?;
    }
    // A wallet's top-ups among this account's rows (section 2).
    if let (Some(account_id), Some(first), Some(last)) = (&target.account_id, &res.first_date, &res.last_date) {
        let ids: Vec<String> = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE user_id = ? AND account_id = ? AND occurred_on >= ? AND occurred_on <= ? ORDER BY occurred_on, rowid")
            .bind(user_id)
            .bind(account_id)
            .bind(first)
            .bind(last)
            .fetch_all(&mut *tx)
            .await?;
        store::file_top_ups(&mut *tx, user_id, &ids).await?;
    }
    // The transfers this statement shows (the spending account's or the reserve's).
    if let (Some(account_id), Some(first), Some(last)) = (&target.account_id, &res.first_date, &res.last_date)
        && transfers::moves_money_between(&mut *tx, account_id).await?
    {
        let mut ctx = transfers::Ctx::load(&mut *tx, user_id, received.today(), received.utc_offset_minutes).await?;
        transfers::observe_range(&mut *tx, &mut ctx, user_id, account_id, first, last, received.at).await?;
    }
    if let Some(account_id) = &target.account_id {
        apply_closing_balance(&mut *tx, user_id, account_id, &parsed, ((chain_ok, opening_paise, closing_paise), &added_rows), received, &mut res).await?;
    }
    if let (Some(first), Some(last)) = (&res.first_date, &res.last_date) {
        let (account, card) = (target.account_id.as_deref(), target.card_id.as_deref());
        let alerts = store::statement::count_unconfirmed(&mut *tx, user_id, account, card, first, last).await? as usize;
        // S2-R41: statement rows of these dates (an earlier statement's) this one does not list.
        let unlisted = store::statement::statement_rows(&mut *tx, user_id, account, card, first, last).await?.into_iter().filter(|id| !listed.contains(id)).count();
        res.not_on_statement = alerts + unlisted;
    }
    if holder_names.is_empty() {
        res.holder_name_suggestion = holder_suggestion(&parsed.rows);
    }
    let import = store::statement::ImportRecord {
        account_id: target.account_id.as_deref(),
        card_id: target.card_id.as_deref(),
        first_date: res.first_date.as_deref(),
        last_date: res.last_date.as_deref(),
        rows: parsed.rows.len() as i64,
        opening_paise,
        closing_paise,
        chain_ok,
    };
    store::statement::record_import(&mut *tx, user_id, &import).await?;
    Ok(res)
}

/// Re-runs the import's categories on the statement rows; the rows changed (id, day).
pub(super) async fn recategorize_in(tx: &mut SqliteConnection, user_id: &str) -> Result<Vec<(String, String)>, AppError> {
    let names = store::holder_names(&mut *tx, user_id).await?;
    let owner = Owner { holder_names: &names };
    let rules = store::load_rules(&mut *tx, user_id).await?;
    let commitments = load_commitments(&mut *tx, user_id).await?;
    let rows = store::statement::rows_to_recheck(&mut *tx, user_id).await?;
    let mut changed = Vec::new();
    for (txn_id, direction, raw, current, on_card, note, rail, amount) in rows {
        let parts = narration::parse(&raw);
        let dir = if direction == Direction::Credit.as_str() { Direction::Credit } else { Direction::Debit };
        // The row's own note, else the remark in its narration (D1).
        let note = note.or_else(|| parts.remark.as_deref().and_then(clean_note));
        let filing = notes::row_category(&raw, dir, on_card, &parts, note.as_deref(), &owner, &rules_for(&rules, amount));
        if let Some(by) = filing.by_note {
            // A Dates filing by the note: its refusals decide (F-C3), and nothing else moves the row.
            if notes::refile(&mut *tx, user_id, &txn_id, by, notes::Context { structural: false, note: note.as_deref(), commitments: &commitments }).await? {
                changed.push((txn_id.clone(), notes::day_of(&mut *tx, user_id, &txn_id).await?));
            }
            continue;
        }
        let category = filing.category;
        if category == current || (category == "uncategorized" && current != "uncategorized") {
            continue;
        }
        // Office travel pays down a spread fixed payment: a re-check never moves an older row
        // into it (O-5); only a new row, or one filed by hand, is.
        if category == crate::rules::alerts::OFFICE_TRAVEL {
            continue;
        }
        // A card payment passing through CRED was filed `transfer` with its debit (S2-R4, and the
        // import's repair): the narration alone does not undo it.
        if current == "transfer" && Rail::parse(rail.as_deref()) == Some(Rail::CredPassThrough) {
            continue;
        }
        ledger::set_category(&mut *tx, user_id, &txn_id, &category).await?;
        let on: Option<String> = sqlx::query_scalar("SELECT occurred_on FROM transactions WHERE txn_id = ?").bind(&txn_id).fetch_optional(&mut *tx).await?;
        changed.push((txn_id, on.unwrap_or_default()));
    }
    Ok(changed)
}

/// A column layout to keep under its header signature with the import that used it.
pub struct Layout {
    pub signature: String,
    pub mapping_json: String,
    pub label: String,
}

/// Imports, then re-checks the user's older statement rows against the current rules and
/// keywords, and keeps the layout it was read with when one is given: all in one transaction, so
/// a failed import keeps no layout (R19).
pub async fn import_and_catch_up(db: &SqlitePool, user_id: &str, input: StatementInput, received: Received, layout: Option<Layout>) -> Result<StatementResult, AppError> {
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let mut result = import_in(&mut tx, user_id, input, received).await?;
    let older = recategorize_in(&mut tx, user_id).await?;
    result.older_recategorized = older.len();
    // S3-R8: an older row re-filed may now be, or no longer be, a tap's.
    let days = older.iter().filter_map(|(_, on)| crate::rules::dates::parse_ymd_prefix(on));
    let ids: Vec<String> = older.iter().map(|(id, _)| id.clone()).collect();
    crate::db::money::tap_links::relink_days(&mut tx, user_id, days, &ids, received.today(), received.utc_offset_minutes, received.at).await?;
    // S2-R25: a closing balance or matched transfers that closed a reserve gap lower what
    // before-answers saw, in this transaction.
    crate::db::money::settle::lower_undated_for(&mut tx, user_id, received.today(), received.utc_offset_minutes).await?;
    if let Some(l) = layout {
        store::statement::save_layout(&mut tx, user_id, &l.signature, &l.mapping_json, &l.label).await?;
    }
    tx.commit().await?;
    Ok(result)
}

mod notes;

#[cfg(test)]
mod golden;

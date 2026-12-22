//! Bank texts and statements into the ledger: `/api/ingest/*` (signed in) and `/api/hook/ingest`
//! (the phone's SMS forwarder, authenticated by its own long-lived key). The paths are the old
//! app's, so its web and the Jar keep working.

mod manual;
pub(crate) mod payees;
mod spending;
mod statement;
mod text;
mod upload;

pub use manual::{CreateTxn, Created, TxnId};
pub use payees::{Categorized, CategorizePayee};
pub use statement::{BalanceKept, StatementInput, StatementResult, import_and_catch_up, import_statement};
pub use text::{BalanceUpdated, IngestResult, Received, ingest_text};

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use time::Duration;

use crate::{
    db::{
        ingest as store, ledger,
        ledger::TxnRow,
        merchant_rules,
        money::{
            commitments::{list_commitments, load_incomes},
            plan_for, tap_links,
        },
    },
    http::{
        auth::{User, protected},
        error::{AppError, bad_request, not_found},
        idempotency::NoReplay,
        ratelimit,
    },
    rules::{
        alerts::{self, Direction, categorize, normalize},
        classify::Rail,
        dates::{month_key_of, month_key_of_index, parse_year_month, parse_ymd_prefix},
        money::{
            input::{GoalBucket, IncomeIn},
            period::Period,
            picker,
        },
    },
    state::AppState,
};

const HOOK_CALLS_PER_MINUTE: u32 = 120;
/// The whole statement file is held in memory for the import, so the upload is capped at 5 MB.
const STATEMENT_LIMIT: usize = 5 * 1024 * 1024;

fn received(state: &AppState) -> Received {
    Received { at: state.now(), utc_offset_minutes: state.utc_offset_minutes }
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

// ---------- the phone's webhook ----------

#[derive(Deserialize)]
pub struct HookPayload {
    pub text: String,
    /// sms (default) | email
    pub source: Option<String>,
}

/// `POST /api/hook/ingest` with header `X-Ingest-Key`. No bearer token: phones can't refresh one.
pub async fn hook(State(state): State<AppState>, headers: HeaderMap, Json(p): Json<HookPayload>) -> Result<Json<IngestResult>, AppError> {
    let unauthorized = || AppError(StatusCode::UNAUTHORIZED, "Invalid ingest key".into());
    let key = headers.get("x-ingest-key").and_then(|v| v.to_str().ok()).ok_or_else(unauthorized)?;
    let too_many = || AppError(StatusCode::TOO_MANY_REQUESTS, "Too many requests".into());
    if !state.limiter.allow(&format!("hook-ip:{}", ratelimit::client_key(&headers)), HOOK_CALLS_PER_MINUTE * 2) {
        return Err(too_many());
    }
    let user_id = store::key_owner(&state.db, key).await?.ok_or_else(unauthorized)?;
    if !state.limiter.allow(&format!("hook-user:{user_id}"), HOOK_CALLS_PER_MINUTE) {
        return Err(too_many());
    }
    store::key_used(&state.db, &user_id, state.now()).await?;
    let source = if p.source.as_deref() == Some("email") { "email" } else { "sms" };
    Ok(Json(ingest_text(&state.db, &user_id, &p.text, source, received(&state)).await?))
}

// ---------- key management ----------

/// The bank-texts key as Me shows it (never the key: only its hash is kept).
#[derive(Serialize, ts_rs::TS)]
pub struct KeyStatus {
    pub has_key: bool,
    pub created_at: Option<String>,
    pub last_used_at: Option<String>,
}

/// A new bank-texts key: the only time it is ever shown.
#[derive(Serialize, ts_rs::TS)]
pub struct NewKey {
    pub key: String,
}

pub async fn key_status(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<KeyStatus>, AppError> {
    Ok(Json(match store::key_status(&state.db, &user_id).await? {
        Some((created_at, last_used_at)) => KeyStatus { has_key: true, created_at: Some(created_at), last_used_at },
        None => KeyStatus { has_key: false, created_at: None, last_used_at: None },
    }))
}

/// Makes a new key (the old one stops working). The key itself is only ever returned here: never
/// kept for an `Idempotency-Key` replay (`NoReplay`).
pub async fn key_rotate(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<(Extension<NoReplay>, Json<NewKey>), AppError> {
    Ok((Extension(NoReplay), Json(NewKey { key: store::rotate_key(&state.db, &user_id, state.now()).await? })))
}

// ---------- texts ----------

#[derive(Deserialize, ts_rs::TS)]
pub struct ParsePayload {
    pub text: String,
}

/// `POST /api/ingest/parse`: a pasted bank text.
pub async fn parse(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<ParsePayload>) -> Result<Json<IngestResult>, AppError> {
    Ok(Json(ingest_text(&state.db, &user_id, &p.text, "paste", received(&state)).await?))
}

#[derive(Serialize, ts_rs::TS)]
pub struct InboxItem {
    pub alert_id: String,
    pub text: String,
    pub source: String,
    pub received_at: String,
}

#[derive(Serialize, ts_rs::TS)]
pub struct BankCount {
    pub bank: &'static str,
    pub count: usize,
}

#[derive(Serialize, ts_rs::TS)]
pub struct Inbox {
    pub count: usize,
    pub items: Vec<InboxItem>,
    /// How many unread texts name each bank, most first: the bank whose template keeps failing
    /// is the one the parser should learn next.
    pub by_bank: Vec<BankCount>,
}

/// `GET /api/ingest/unrecognized`: alert texts the parser could not read, newest first.
pub async fn unrecognized(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Inbox>, AppError> {
    let items: Vec<InboxItem> = store::unrecognized(&state.db, &user_id, state.now())
        .await?
        .into_iter()
        .map(|(alert_id, text, source, received_at)| InboxItem { alert_id, text, source, received_at })
        .collect();
    let mut tally: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for i in &items {
        *tally.entry(alerts::bank_named(&i.text)).or_default() += 1;
    }
    let mut by_bank: Vec<BankCount> = tally.into_iter().map(|(bank, count)| BankCount { bank, count }).collect();
    by_bank.sort_by(|a, b| b.count.cmp(&a.count).then(a.bank.cmp(b.bank)));
    Ok(Json(Inbox { count: items.len(), items, by_bank }))
}

#[derive(Deserialize)]
pub struct DismissAlert {
    pub alert_id: String,
}

/// `POST /api/ingest/unrecognized/dismiss`: done with it (added by hand, or not a transaction).
pub async fn unrecognized_dismiss(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<DismissAlert>) -> Result<Json<Done>, AppError> {
    store::dismiss_unrecognized(&state.db, &user_id, &p.alert_id).await?;
    Ok(Json(Done { status: true }))
}

// ---------- transactions ----------

#[derive(Deserialize)]
pub struct MonthQuery {
    /// YYYY-MM; default the current month.
    pub month: Option<String>,
}

/// First day of `YYYY-MM` and of the month after.
fn month_bounds(ym: &str) -> Option<(String, String)> {
    let idx = parse_year_month(ym)?;
    Some((format!("{}-01", month_key_of_index(idx)), format!("{}-01", month_key_of_index(idx + 1))))
}

/// `GET /api/ingest/transactions?month=YYYY-MM`: the month's transactions, newest first.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<MonthQuery>) -> Result<Json<Vec<TxnRow>>, AppError> {
    let ym = q.month.unwrap_or_else(|| month_key_of(received(&state).today()));
    let (from, to) = month_bounds(&ym).ok_or_else(|| bad_request("month must look like 2026-11"))?;
    let mut rows = ledger::list_txns(&state.db, &user_id, &from, &to).await?;
    // O-5: with an office travel fixed payment, a commute payee filed as my travel (or not filed)
    // is offered "Office travel?". A row locked by hand is the owner's word and is left alone.
    let commute: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM commitments WHERE user_id = ? AND active = 1 AND category = ?)")
        .bind(&user_id)
        .bind(alerts::OFFICE_TRAVEL)
        .fetch_one(&state.db)
        .await?;
    if commute {
        // Minor 5: only rows of this pay period, which is what the fixed payment pays down.
        let mut conn = state.db.acquire().await?;
        let incomes: Vec<IncomeIn> = load_incomes(&mut conn, &user_id).await?.into_iter().map(|(_, i)| i).collect();
        let start = Period::of(received(&state).today(), &incomes).start.to_string();
        for t in rows.iter_mut().filter(|t| t.occurred_on.as_str() >= start.as_str()) {
            t.suggested_category = office_travel_suggestion(t).map(str::to_string);
        }
    }
    with_pickers(&state, &user_id, &mut rows).await?;
    Ok(Json(rows))
}

/// Each debit's "what was it?" pot to start on, and an HDFC or card debit's ready picker, built
/// from the want goals (in plan order) and the fixed payments (in their list's order) by
/// `rules::money::picker`. The plan is read only when a bank debit is listed.
async fn with_pickers(state: &AppState, user_id: &str, rows: &mut [TxnRow]) -> Result<(), AppError> {
    let bank = |t: &TxnRow| t.direction == "debit" && matches!(t.account_side.as_str(), "spending" | "card");
    for t in rows.iter_mut().filter(|t| t.direction == "debit") {
        t.guess = picker::row_guess(&t.account_side, t.note.as_deref(), t.merchant.as_deref());
    }
    if !rows.iter().any(bank) {
        return Ok(());
    }
    let (_, plan) = plan_for(state, user_id).await?;
    let mut conn = state.db.acquire().await?;
    let commitments = list_commitments(&mut conn, user_id).await?;
    let goals: Vec<(&str, &str, GoalBucket)> = plan.budget.goals.iter().map(|g| (g.id.as_str(), g.name.as_str(), g.bucket)).collect();
    let fixed: Vec<(&str, &str, bool)> = commitments.iter().map(|c| (c.label.as_str(), c.category.as_str(), c.active)).collect();
    let choices = picker::bank_choices(&goals, &fixed);
    for t in rows.iter_mut().filter(|t| bank(t)) {
        t.picker = Some(picker::bank_picker(&picker::BankRowRef { txn_id: &t.txn_id, category: &t.category, amount_paise: t.amount_paise }, &choices));
    }
    Ok(())
}

/// "Office travel?" for an unlocked debit filed as my travel, other or not filed whose payee reads
/// as the commute (O-5).
fn office_travel_suggestion(t: &TxnRow) -> Option<&'static str> {
    let open = t.direction == "debit" && !t.category_locked && matches!(t.category.as_str(), "travel" | "other" | "uncategorized");
    (open && t.merchant.as_deref().is_some_and(alerts::suggests_office_travel)).then_some(alerts::OFFICE_TRAVEL)
}

fn check_category(c: &str) -> Result<(), AppError> {
    if crate::rules::categories::is_category(c) { Ok(()) } else { Err(crate::http::error::unprocessable("unknown category")) }
}

/// `POST /api/ingest/transactions/update`.
#[derive(Deserialize, ts_rs::TS)]
pub struct UpdateTxn {
    #[ts(optional)]
    pub personal_extra: Option<bool>,
    #[ts(optional)]
    pub savings_funded: Option<bool>,
    pub txn_id: String,
    /// Left out: the category stays (to fix only the amount or day).
    #[serde(default)]
    #[ts(optional)]
    pub category: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub merchant: Option<String>,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub remember: bool,
    /// A new amount or day: only for a row typed in by hand. The bank's own rows keep the bank's.
    #[serde(default)]
    #[ts(optional)]
    pub amount_paise: Option<i64>,
    /// The new amount as typed in rupees ("1,200.50"): the server turns it into paise
    /// (`validate::paise_from_text`). Not with `amount_paise`.
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub occurred_on: Option<String>,
}

impl UpdateTxn {
    /// The new amount in paise, from `amount_paise` or the rupees typed in `amount`.
    fn new_amount(&self) -> Result<Option<i64>, AppError> {
        match (self.amount_paise, self.amount.as_deref().map(str::trim)) {
            (Some(_), Some(_)) => Err(bad_request("Give the amount once: amount or amount_paise.")),
            (paise, None) => Ok(paise),
            (None, Some(text)) => crate::validate::paise_from_text(text).and_then(crate::validate::positive_amount).map(Some).map_err(bad_request),
        }
    }
}

#[derive(Serialize, ts_rs::TS)]
pub struct UpdateResult {
    pub status: bool,
    /// Other uncategorised transactions the new rule also applied to.
    pub recategorized: u64,
}

/// How far back a transaction typed in by hand may be dated.
const MAX_MANUAL_AGE_DAYS: i64 = 3 * 366;

fn signed(direction: &str, amount: i64) -> i64 {
    if direction == "credit" { amount } else { -amount }
}

/// A new amount or day for a row typed in by hand; its account's balance moves by the difference.
async fn fix_amount_or_day(db: &mut SqliteConnection, state: &AppState, user_id: &str, current: &TxnRow, amount_paise: Option<i64>, occurred_on: Option<&str>) -> Result<(), AppError> {
    let new_amount = amount_paise.filter(|a| *a != current.amount_paise);
    let new_day = occurred_on.map(str::trim).filter(|d| *d != current.occurred_on);
    if new_amount.is_none() && new_day.is_none() {
        return Ok(());
    }
    if current.source != "manual" {
        return Err(bad_request("This came from your bank, so its amount and day stay the bank's. If it's wrong, delete it and add it by hand."));
    }
    if current.card_id.is_some() {
        return Err(bad_request("A card entry's amount can't change: delete it and add it again."));
    }
    // The date's cost was taken from it when it was linked (Kept), so it stays as it was.
    if ledger::linked_to_date(&mut *db, &current.txn_id).await? {
        return Err(crate::http::error::unprocessable("This payment belongs to a date, so its amount and day stay. Unlink it on Kept first to change them."));
    }
    let amount = new_amount.unwrap_or(current.amount_paise);
    // A hand-typed amount and day: positive and not absurd, not in the future, not years back.
    if amount <= 0 {
        return Err(bad_request("amount_paise must be positive"));
    }
    crate::validate::bounded_amount(amount).map_err(bad_request)?;
    let today = state.today();
    let day = parse_ymd_prefix(new_day.unwrap_or(&current.occurred_on)).ok_or_else(|| bad_request("occurred_on must look like 2026-11-02"))?;
    if day > today {
        return Err(bad_request("occurred_on can't be in the future"));
    }
    if day < today - Duration::days(MAX_MANUAL_AGE_DAYS) {
        return Err(bad_request("occurred_on is too far back"));
    }
    let day = day.to_string();
    ledger::set_amount_and_day(&mut *db, user_id, &current.txn_id, amount, &day).await?;
    // Undo the entry as it was, then make it as it is: a new day may fall on the other side
    // of the time the balance was known.
    if let Some(acct) = &current.account_id {
        let (old, new) = (signed(&current.direction, current.amount_paise), signed(&current.direction, amount));
        let entered = entered_at(current)?;
        let (was, is) = (entry_instant_of(state, &current.occurred_on, entered)?, entry_instant_of(state, &day, entered)?);
        ledger::add_hand_move(&mut *db, acct, -old, &was, &current.txn_id, state.now()).await?;
        ledger::add_hand_move(&mut *db, acct, new, &is, &current.txn_id, state.now()).await?;
    }
    Ok(())
}

/// When a row was made (`created_at`).
fn entered_at(t: &TxnRow) -> Result<time::OffsetDateTime, AppError> {
    time::OffsetDateTime::parse(&t.created_at, &time::format_description::well_known::Rfc3339).map_err(crate::http::error::internal)
}

/// The instant an entry dated `on` and made at `entered` speaks for (`ledger::entry_instant`).
fn entry_instant_of(state: &AppState, on: &str, entered: time::OffsetDateTime) -> Result<String, AppError> {
    let on = parse_ymd_prefix(on).ok_or_else(|| bad_request("occurred_on must look like 2026-11-02"))?;
    Ok(ledger::entry_instant(on, entered, state.utc_offset_minutes))
}

/// The cash wallet an ATM text moved money into while it is filed as a transfer (see
/// `ingest_text`), so that re-filing the withdrawal can take it back out or put it in.
async fn atm_wallet_of(db: &mut SqliteConnection, user_id: &str, t: &TxnRow) -> Result<Option<String>, AppError> {
    if t.source == "manual" || t.direction != "debit" || t.account_id.is_none() {
        return Ok(None);
    }
    if ledger::rail(&mut *db, user_id, &t.txn_id).await? != Some(Rail::Atm) {
        return Ok(None);
    }
    // A stale text (filed long after its day) moved no balance.
    let (Some(on), Some(read)) = (parse_ymd_prefix(&t.occurred_on), parse_ymd_prefix(&t.created_at)) else {
        return Ok(None);
    };
    if on < read - Duration::days(90) {
        return Ok(None);
    }
    Ok(ledger::only_cash_account(&mut *db, user_id).await?)
}

/// `POST /api/ingest/transactions/update`: a category set by hand (locked, and remembered for the
/// payee), a payee's name, or a hand entry's amount or day. All of it or none: one transaction.
pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<UpdateTxn>) -> Result<Json<UpdateResult>, AppError> {
    let (mut tx, _) = crate::http::money::begin_write_settled(&state, &user_id).await?;
    // The row's day before and after: a re-filed row may now be, or no longer be, a tap's (S3-R8).
    let before = ledger::load_txn(&mut *tx, &user_id, &p.txn_id).await?.and_then(|t| parse_ymd_prefix(&t.occurred_on));
    let txn_id = p.txn_id.clone();
    let out = update_in(&mut tx, &state, &user_id, p).await?;
    let after = ledger::load_txn(&mut *tx, &user_id, &txn_id).await?.and_then(|t| parse_ymd_prefix(&t.occurred_on));
    tap_links::relink_days(&mut tx, &user_id, before.into_iter().chain(after), &[txn_id], state.today(), state.utc_offset_minutes, state.now()).await?;
    // S2-R25: a hand entry's new amount or day moves a balance, which can close a reserve gap.
    crate::db::money::settle::lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    crate::http::money::finish_write(&state, &user_id, tx).await?;
    Ok(Json(out))
}

/// `POST /api/ingest/transactions/file`: several payments under one category.
#[derive(Deserialize, ts_rs::TS)]
pub struct FileTxns {
    pub txn_ids: Vec<String>,
    pub category: String,
}

/// The most payments one request may file.
const FILE_AT_ONCE: usize = 200;

/// Files each payment as `update` files one: all of them or none.
pub async fn file_many(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<FileTxns>) -> Result<Json<UpdateResult>, AppError> {
    let mut ids = p.txn_ids;
    ids.sort();
    ids.dedup();
    if ids.is_empty() || ids.len() > FILE_AT_ONCE {
        return Err(crate::http::error::unprocessable(format!("Choose 1 to {FILE_AT_ONCE} payments")));
    }
    let (mut tx, _) = crate::http::money::begin_write_settled(&state, &user_id).await?;
    let mut days = Vec::new();
    for txn_id in &ids {
        days.extend(ledger::load_txn(&mut *tx, &user_id, txn_id).await?.and_then(|t| parse_ymd_prefix(&t.occurred_on)));
        let one = UpdateTxn { personal_extra: None, savings_funded: None, txn_id: txn_id.clone(), category: Some(p.category.clone()), merchant: None, remember: false, amount_paise: None, amount: None, occurred_on: None };
        update_in(&mut tx, &state, &user_id, one).await?;
    }
    tap_links::relink_days(&mut tx, &user_id, days.into_iter(), &ids, state.today(), state.utc_offset_minutes, state.now()).await?;
    crate::db::money::settle::lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    crate::http::money::finish_write(&state, &user_id, tx).await?;
    Ok(Json(UpdateResult { status: true, recategorized: ids.len() as u64 }))
}

/// Files `current` under `category` by hand (locked), under `merchant`. An ATM withdrawal re-filed
/// as spending: the cash is not in the wallet after all (and back in it when filed as a transfer).
async fn file_by_hand(db: &mut SqliteConnection, state: &AppState, user_id: &str, current: &TxnRow, category: &str, merchant: Option<&str>) -> Result<(), AppError> {
    if (category == "transfer") != (current.category == "transfer")
        && let Some(wallet) = atm_wallet_of(&mut *db, user_id, current).await?
    {
        let into_wallet = if category == "transfer" { current.amount_paise } else { -current.amount_paise };
        // Dated when the text moved the cash (R19), so it counts against the same real figure.
        let at = match ledger::move_at_of(&mut *db, &wallet, &current.txn_id).await? {
            Some(at) => at,
            None => entry_instant_of(state, &current.occurred_on, entered_at(current)?)?,
        };
        ledger::add_move(&mut *db, &wallet, into_wallet, &at, Some(&current.txn_id), state.now()).await?;
    }
    ledger::set_category_by_hand(&mut *db, user_id, &current.txn_id, category, merchant).await?;
    Ok(())
}

async fn update_in(db: &mut SqliteConnection, state: &AppState, user_id: &str, mut p: UpdateTxn) -> Result<UpdateResult, AppError> {
    p.amount_paise = p.new_amount()?;
    let current = ledger::load_txn(&mut *db, user_id, &p.txn_id).await?.ok_or_else(|| not_found("Transaction not found"))?;
    if let Some(saved) = p.savings_funded {
        if p.personal_extra.is_some()
            || p.category.is_some()
            || p.amount_paise.is_some()
            || p.occurred_on.is_some()
            || p.merchant.is_some()
            || p.remember
        {
            return Err(bad_request(
                "Change funding separately from transaction details.",
            ));
        }
        if saved {
            if current.account_side != "spending"
                || current.direction != "debit"
                || !matches!(
                    current.category.as_str(),
                    "gifts" | "travel" | "personal_care" | "shopping" | "food" | "household" | "health"
                )
            {
                return Err(bad_request(
                    "Choose a personal debit in your spending account.",
                ));
            }
            sqlx::query("INSERT OR IGNORE INTO savings_spends(txn_id, category) VALUES (?, ?)")
                .bind(&current.txn_id)
                .bind(&current.category)
                .execute(&mut *db)
                .await?;
        } else {
            sqlx::query("DELETE FROM savings_spends WHERE txn_id = ?")
                .bind(&current.txn_id)
                .execute(&mut *db)
                .await?;
        }
        return Ok(UpdateResult {
            status: true,
            recategorized: 0,
        });
    }
    if let Some(extra) = p.personal_extra {
        if p.category.is_some() || p.amount_paise.is_some() || p.occurred_on.is_some() || p.merchant.is_some() || p.remember {
            return Err(bad_request("Change funding separately from transaction details."));
        }
        if extra {
            if current.account_side != "spending" || current.direction != "debit" || !matches!(current.category.as_str(), "donation" | "office_travel" | "bills" | "fees") {
                return Err(bad_request("Choose an eligible spending-account debit."));
            }
            sqlx::query("INSERT OR IGNORE INTO personal_extras(txn_id, category) VALUES (?, ?)").bind(&current.txn_id).bind(&current.category).execute(&mut *db).await?;
        } else {
            sqlx::query("DELETE FROM personal_extras WHERE txn_id = ?").bind(&current.txn_id).execute(&mut *db).await?;
        }
        return Ok(UpdateResult { status: true, recategorized: 0 });
    }
    let Some(category) = p.category.clone() else {
        let merchant = p.merchant.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if p.amount_paise.is_none() && p.occurred_on.is_none() && merchant.is_none() {
            return Err(bad_request("Nothing to change."));
        }
        if p.remember {
            return Err(bad_request("To remember a payee's category, give the category."));
        }
        fix_amount_or_day(&mut *db, state, user_id, &current, p.amount_paise, p.occurred_on.as_deref()).await?;
        if let Some(m) = merchant {
            ledger::set_merchant(&mut *db, user_id, &current.txn_id, m).await?;
        }
        return Ok(UpdateResult { status: true, recategorized: 0 });
    };
    check_category(&category)?;
    fix_amount_or_day(&mut *db, state, user_id, &current, p.amount_paise, p.occurred_on.as_deref()).await?;
    let merchant = p.merchant.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).or_else(|| current.merchant.clone());
    file_by_hand(&mut *db, state, user_id, &current, &category, merchant.as_deref()).await?;

    // Every correction is remembered under the merchant's key, so the next text or statement line
    // from the same merchant comes in categorised. A payee with no key, or "uncategorized", is not.
    let now = state.now();
    if let Some(m) = merchant.as_deref() {
        merchant_rules::remember(&mut *db, user_id, m, &category, now).await?;
    }
    let mut recategorized = 0;
    if let Some(pattern) = merchant.as_deref().map(normalize).filter(|m| p.remember && !m.is_empty()) {
        merchant_rules::upsert_pattern(&mut *db, user_id, &pattern, &category, now).await?;
        let rule = [(pattern, category.clone())];
        // Office travel pays down a spread fixed payment: older rows are never moved into it (O-5).
        let older = if category == crate::rules::alerts::OFFICE_TRAVEL { Vec::new() } else { ledger::uncategorized_with_merchant(&mut *db, user_id).await? };
        for (txn_id, merchant) in older {
            if categorize(Some(&merchant), Direction::Debit, false, &rule) == category {
                recategorized += ledger::set_category(&mut *db, user_id, &txn_id, &category).await?;
            }
        }
    }
    Ok(UpdateResult { status: true, recategorized })
}

#[derive(Serialize)]
pub struct Recategorized {
    pub status: bool,
    /// Statement rows whose category changed.
    pub recategorized: usize,
}

/// `POST /api/ingest/recategorize`: re-runs the import's categories on the user's statement rows.
pub async fn recategorize(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Recategorized>, AppError> {
    let (mut tx, _) = crate::http::money::begin_write_settled(&state, &user_id).await?;
    let changed = statement::recategorize_in(&mut tx, &user_id).await?;
    if !changed.is_empty() {
        let days = changed.iter().filter_map(|(_, on)| parse_ymd_prefix(on));
        let ids: Vec<String> = changed.iter().map(|(id, _)| id.clone()).collect();
        tap_links::relink_days(&mut tx, &user_id, days, &ids, state.today(), state.utc_offset_minutes, state.now()).await?;
        crate::db::money::settle::lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    }
    crate::http::money::finish_write(&state, &user_id, tx).await?;
    Ok(Json(Recategorized { status: true, recategorized: changed.len() }))
}

/// Everything behind login: mounted at `/api/ingest`.
fn signed_in(state: AppState) -> Router {
    Router::new()
        .route("/parse", post(parse))
        .route("/statement", post(upload::statement))
        .route("/statement/upload", post(upload::statement_upload).layer(DefaultBodyLimit::max(STATEMENT_LIMIT)))
        .route("/statement/preview", post(upload::statement_preview).layer(DefaultBodyLimit::max(STATEMENT_LIMIT)))
        .route("/recategorize", post(recategorize))
        .route("/transactions", get(list))
        .route("/transactions/update", post(update))
        .route("/transactions/file", post(file_many))
        .route("/transactions/create", post(manual::create))
        .route("/transactions/delete", post(manual::delete))
        .route("/payees", get(payees::list))
        .route("/spending", get(spending::get))
        .route("/payees/categorize", post(payees::categorize))
        .route("/rules", get(payees::rules))
        .route("/rules/set", post(payees::set_rule))
        .route("/rules/forget", post(payees::forget_rule))
        .route("/unrecognized", get(unrecognized))
        .route("/unrecognized/dismiss", post(unrecognized_dismiss))
        .route("/key/status", get(key_status))
        .route("/key/rotate", post(key_rotate))
        .with_state(state)
}

pub fn routes(state: &AppState) -> Router {
    // A bank alert is a few hundred bytes; refuse anything big before it is parsed.
    let hook = Router::new().route("/api/hook/ingest", post(hook)).layer(DefaultBodyLimit::max(16 * 1024)).with_state(state.clone());
    Router::new().nest("/api/ingest", protected(state, signed_in(state.clone()))).merge(hook)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_bounds_cross_the_year() {
        assert_eq!(month_bounds("2026-12"), Some(("2026-12-01".into(), "2027-01-01".into())));
        assert_eq!(month_bounds("2026-13"), None);
    }
}

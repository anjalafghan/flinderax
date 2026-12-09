//! Transactions from bank alerts: the phone forwards SMS / emails to `POST /api/hook/ingest`
//! (authenticated by a long-lived per-user key), or the user pastes one. `crate::alerts` reads
//! the text; this file matches it to a card or account, stores it once, keeps the account balance
//! in step when the alert carries "Avl Bal" (and a card's dues, in `card_alert`), and learns merchant categories from corrections.

use std::collections::{BTreeMap, HashSet};

use axum::{
    extract::{multipart::MultipartError, Multipart, Query, State},
    http::{HeaderMap, StatusCode},
    body::Bytes,
    response::{IntoResponse, Response},
    Extension, Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use nanoid::nanoid;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::{Date, Duration};

use crate::{
    alerts::{self, categorize, normalize, Alert, Direction, CATEGORIES},
    handlers::common::{bad_request, not_found, today_local, AppError},
    models::AppState,
    planner::cycle::add_months,
    ratelimit,
    statement::{Mapping, StatementRow},
};

mod card_alert;
mod follow_up;
mod statement;
pub use statement::*;


use crate::handlers::common::User;

const MAX_TEXT: usize = 2_000;
const HOOK_CALLS_PER_MINUTE: u32 = 120;
/// Alert dates further back than this are filed on their own day but move no balance: the
/// balance has long since been set past them.
const MAX_ALERT_AGE_DAYS: i64 = 90;
/// Alert dates further back than this (or in the future) are misread: treated as "today".
const MAX_ALERT_DATE_DAYS: i64 = 400;

#[derive(Serialize)]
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
    /// The person's own UPI note ("CAB RIDE TO METRO"), read from the statement narration. Never the
    /// narration itself (it carries the payee's VPA).
    pub note: Option<String>,
}

impl TxnRow {
    /// Turns the raw narration selected into `note` into just the person's remark.
    fn with_note(mut self) -> Self {
        self.note = self.note.as_deref().and_then(|raw| crate::narration::parse(raw).remark);
        self
    }
}

#[derive(Serialize)]
pub struct BalanceUpdated {
    pub account_name: String,
    pub balance_paise: i64,
}

/// A newer balance the account already had, kept over the statement's closing balance.
#[derive(Serialize)]
pub struct BalanceKept {
    pub account_name: String,
    pub balance_paise: i64,
    pub set_on: String,
    pub statement_paise: i64,
    pub statement_on: String,
}

/// What a card statement's summary box did to the card's bill.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct CardBillFromStatement {
    pub card_name: String,
    /// recorded: the card's bill now comes from this statement. already: this statement was
    /// recorded before. kept_newer: a snapshot newer than the statement was kept.
    pub status: &'static str,
    pub total_due_paise: i64,
    pub minimum_due_paise: Option<i64>,
    /// "YYYY-MM-DD"
    pub statement_date: String,
    pub due_date: Option<String>,
    /// kept_newer: the date of the snapshot that was kept.
    pub kept_since: Option<String>,
}

#[derive(Serialize)]
pub struct IngestResult {
    /// created | duplicate | unrecognized
    pub status: &'static str,
    pub transaction: Option<TxnRow>,
    pub balance_updated: Option<BalanceUpdated>,
    /// A word for the phone about what the text meant (an EMI booked, a payback matched, a date's
    /// spend, a big card buy), when there is one.
    pub hint: Option<String>,
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

use crate::planner::dates::parse_ymd_prefix as parse_date;

fn hash_key(key: &str) -> String {
    crate::handlers::common::hex(&Sha256::digest(key.trim().as_bytes()))
}

async fn load_txn(db: &sqlx::SqlitePool, user_id: &str, txn_id: &str) -> Result<Option<TxnRow>, AppError> {
    Ok(sqlx::query_as!(
        TxnRow,
        r#"SELECT t.txn_id AS "txn_id!", t.occurred_on, t.direction, t.amount_paise, t.merchant, t.category,
                  t.card_id, t.account_id, COALESCE(c.card_name, a.name) AS "source_name?: String", t.last4, t.source,
                  t.created_at AS "created_at!: String", t.category_locked AS "category_locked: bool",
                  t.raw_text AS note
           FROM transactions t
           LEFT JOIN cards c ON c.card_id = t.card_id
           LEFT JOIN accounts a ON a.account_id = t.account_id
           WHERE t.user_id = ? AND t.txn_id = ?"#,
        user_id,
        txn_id
    )
    .fetch_optional(db)
    .await?
    .map(TxnRow::with_note))
}

async fn load_rules(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<(String, String)>, AppError> {
    Ok(sqlx::query!("SELECT pattern, category FROM merchant_rules WHERE user_id = ?", user_id)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|r| (r.pattern, r.category))
        .collect())
}

/// An account's digits: its own, then any debit cards' ("4821, 5310").
pub(crate) fn digit_groups(d: &str) -> impl Iterator<Item = &str> {
    d.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty())
}

/// Which of the user's cards / accounts an alert is about. Banks print 3 or 4 digits, so the
/// stored digits only have to end with the alert's.
async fn match_instrument(
    db: &sqlx::SqlitePool,
    user_id: &str,
    alert: &Alert,
    mentions_card: bool,
) -> Result<(Option<String>, Option<String>), AppError> {
    let Some(l4) = alert.last4.as_deref() else { return Ok((None, None)) };
    let card = sqlx::query!(
        r#"SELECT card_id AS "card_id!", last_4_digits FROM cards WHERE user_id = ? AND last_4_digits IS NOT NULL"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .find(|c| c.last_4_digits.as_deref().is_some_and(|d| d.ends_with(l4)))
    .map(|c| c.card_id);
    let account = sqlx::query!(
        r#"SELECT account_id AS "account_id!", last_4_digits FROM accounts WHERE user_id = ? AND last_4_digits IS NOT NULL"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .find(|a| a.last_4_digits.as_deref().is_some_and(|d| digit_groups(d).any(|g| g.ends_with(l4))))
    .map(|a| a.account_id);
    Ok(match (card, account) {
        (Some(c), Some(_)) if mentions_card => (Some(c), None),
        (_, Some(a)) => (None, Some(a)),
        (c, None) => (c, None),
    })
}

/// How long an unreadable alert stays in the inbox, and how many a person can have at once.
const INBOX_DAYS: i64 = 30;
const INBOX_MAX: i64 = 200;

async fn keep_unrecognized(db: &sqlx::SqlitePool, user_id: &str, text: &str, source: &str) -> Result<(), AppError> {
    sqlx::query("DELETE FROM unrecognized_alerts WHERE received_at < datetime('now', ?)")
        .bind(format!("-{INBOX_DAYS} days"))
        .execute(db)
        .await?;
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM unrecognized_alerts WHERE user_id = ?").bind(user_id).fetch_one(db).await?;
    if held >= INBOX_MAX {
        return Ok(());
    }
    sqlx::query("INSERT OR IGNORE INTO unrecognized_alerts (alert_id, user_id, text, source) VALUES (?, ?, ?, ?)")
        .bind(nanoid!())
        .bind(user_id)
        .bind(text)
        .bind(source)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(Serialize)]
pub struct InboxItem {
    pub alert_id: String,
    pub text: String,
    pub source: String,
    pub received_at: String,
}

#[derive(Serialize)]
pub struct BankCount {
    pub bank: &'static str,
    pub count: usize,
}

#[derive(Serialize)]
pub struct Inbox {
    pub count: usize,
    pub items: Vec<InboxItem>,
    /// How many unread texts name each bank, most first: the bank whose template keeps failing
    /// is the one the parser should learn next.
    pub by_bank: Vec<BankCount>,
}

/// `GET /api/ingest/unrecognized`: alert texts the parser could not read, newest first.
pub async fn unrecognized(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Inbox>, AppError> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT alert_id, text, source, received_at FROM unrecognized_alerts
         WHERE user_id = ? AND received_at >= datetime('now', ?) ORDER BY received_at DESC, rowid DESC",
    )
    .bind(&user_id)
    .bind(format!("-{INBOX_DAYS} days"))
    .fetch_all(&state.db)
    .await?;
    let items: Vec<InboxItem> =
        rows.into_iter().map(|(alert_id, text, source, received_at)| InboxItem { alert_id, text, source, received_at }).collect();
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
pub async fn unrecognized_dismiss(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<DismissAlert>,
) -> Result<Json<Done>, AppError> {
    sqlx::query("DELETE FROM unrecognized_alerts WHERE alert_id = ? AND user_id = ?")
        .bind(&p.alert_id)
        .bind(&user_id)
        .execute(&state.db)
        .await?;
    Ok(Json(Done { status: true }))
}

/// Reads `text` and stores it for `user_id`.
pub async fn ingest_text(
    db: &sqlx::SqlitePool,
    user_id: &str,
    text: &str,
    source: &str,
    today: Date,
) -> Result<IngestResult, AppError> {
    if text.len() > MAX_TEXT {
        return Err(bad_request("text is too long"));
    }
    // A card buy turned into an EMI: the EMI goes on the card and the buy counts monthly.
    if let Some(booking) = alerts::parse_emi_booking(text)
        && let Some((bought, hint)) = follow_up::book_emi(db, user_id, &booking, today).await?
    {
        let transaction = match bought {
            Some(id) => load_txn(db, user_id, &id).await?,
            None => None,
        };
        return Ok(IngestResult { status: "created", transaction, balance_updated: None, hint: Some(hint) });
    }
    let Some(alert) = alerts::parse(text) else {
        // Texts from the phone are kept for a month so the transaction is not silently missing.
        // A paste shows its answer on the spot, so it is not kept; nor is an OTP, a declined
        // payment or a reminder, which are known not to be transactions.
        if source != "paste" && !alerts::is_not_a_transaction(text) {
            keep_unrecognized(db, user_id, text, source).await?;
        }
        return Ok(IngestResult { status: "unrecognized", transaction: None, balance_updated: None, hint: None });
    };
    let mentions_card = alert.card_payment || text.to_ascii_lowercase().contains("card");
    let (card_id, account_id) = match_instrument(db, user_id, &alert, mentions_card).await?;
    let dated = alert.date.filter(|d| *d <= today && *d >= today - Duration::days(MAX_ALERT_DATE_DAYS));
    let on = dated.unwrap_or(today);
    // An old text forwarded late is filed on its day but leaves today's balances alone.
    let stale = dated.is_some_and(|d| d < today - Duration::days(MAX_ALERT_AGE_DAYS));
    let mut category = categorize(alert.merchant.as_deref(), alert.direction, alert.card_payment, &load_rules(db, user_id).await?);
    // Money coming back for something you bought is not income; nor is any credit on a credit
    // card that is not a bill payment (a merchant's credit, a reversal).
    if category == "income" && alert.direction == Direction::Credit && (alerts::is_refund_text(text) || card_id.is_some()) {
        category = "refund".into();
    }
    // A card's own charges name no merchant: the month's EMI instalment, a fee.
    if category == "uncategorized" && alert.merchant.is_none() && alert.direction == Direction::Debit
        && let Some(c) = alerts::charge_category(text)
    {
        category = c.into();
    }
    // The wording says what the payee could not: a card bill paid from the bank, a SIP, an ATM.
    if category == "uncategorized" && alert.direction == Direction::Debit
        && let Some(c) = alerts::debit_kind(text)
    {
        category = c.into();
    }
    // Money to or from the account holder's own name is a move between their accounts.
    if matches!(category.as_str(), "uncategorized" | "income" | "people")
        && let Some(payee) = alert.merchant.as_deref()
        && statement::load_holder_names(db, user_id).await?.iter().any(|h| crate::narration::same_person(payee, h))
    {
        category = "transfer".into();
    }
    // Cash from an ATM moves into the cash wallet, when there is one: the spending is what is
    // later paid from it, so the withdrawal itself is not counted twice.
    let cash_wallet = match (category.as_str(), alert.direction) {
        ("cash", Direction::Debit) if account_id.is_some() && alerts::is_atm_text(text) => only_cash_account(db, user_id).await?,
        _ => None,
    };
    if cash_wallet.is_some() {
        category = "transfer".into();
    }
    let direction = alert.direction.as_str();
    // Without a bank reference, the time the bank printed tells two same-sized buys at the same
    // place apart (two chais, at 09:10 and 16:40); the text forwarded twice still matches itself.
    let dedupe_key = match &alert.reference {
        Some(r) => format!("ref:{r}:{direction}"),
        None => format!(
            "fp:{on}{}:{direction}:{}:{}:{}",
            alert.time.as_deref().map(|t| format!("T{t}")).unwrap_or_default(),
            alert.amount_paise,
            alert.last4.as_deref().unwrap_or(""),
            alert.merchant.as_deref().map(normalize).unwrap_or_default()
        ),
    };
    // The bank's time, else (for a text the phone forwarded as it came) the time it arrived.
    let occurred_time = alert.time.clone().or_else(|| (source != "paste" && on == today).then(crate::handlers::common::now_local_hm));

    let txn_id = nanoid!();
    let on_s = on.to_string();
    let inserted = sqlx::query!(
        "INSERT INTO transactions
            (txn_id, user_id, occurred_on, occurred_time, direction, amount_paise, merchant, category, card_id, account_id, last4, source, raw_text, dedupe_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id, dedupe_key) DO NOTHING",
        txn_id,
        user_id,
        on_s,
        occurred_time,
        direction,
        alert.amount_paise,
        alert.merchant,
        category,
        card_id,
        account_id,
        alert.last4,
        source,
        text,
        dedupe_key
    )
    .execute(db)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(IngestResult { status: "duplicate", transaction: None, balance_updated: None, hint: None });
    }
    // The bank reference lets a later statement row find this alert (the query above is unchanged).
    if let Some(rrn) = crate::narration::rrn_of(text) {
        sqlx::query("UPDATE transactions SET rrn = ? WHERE txn_id = ? AND user_id = ?")
            .bind(rrn)
            .bind(&txn_id)
            .bind(user_id)
            .execute(db)
            .await?;
    }

    // Money between the spending account and the reserve: link it to an "I moved" tap, or record
    // what it was for. A tap already moved the balance, so this row must not move it again.
    let tap_took_it = match &account_id {
        Some(acct) => {
            let role: Option<String> = sqlx::query_scalar("SELECT role FROM accounts WHERE account_id = ?").bind(acct).fetch_optional(db).await?;
            if matches!(role.as_deref(), Some("spending" | "reserve")) {
                let mut ctx = crate::handlers::transfers::Ctx::load(db, user_id, today).await?;
                let mut conn = db.acquire().await?;
                crate::handlers::transfers::observe(&mut conn, &mut ctx, user_id, &txn_id).await?
            } else {
                false
            }
        }
        None => false,
    };

    // "Avl Bal" is the bank's own figure: it becomes the typed-in balance, unless a newer one exists.
    let mut balance_updated = None;
    if let (Some(acct), None, false, false) = (&account_id, alert.balance_paise, tap_took_it, stale) {
        balance_updated = move_balance(db, user_id, acct, &txn_id, &alert, &on_s).await?;
    }
    if let (Some(wallet), false, false) = (&cash_wallet, stale, tap_took_it) {
        shift_balance(db, user_id, wallet, alert.amount_paise, &on_s).await?;
    }
    let own_transfer = match &account_id {
        Some(acct) if !tap_took_it => pair_own_transfer(db, user_id, &txn_id, acct, &category, &alert, text, on).await?,
        _ => false,
    };
    // Rent or a flat share sent to a person: the fixed payment it is gives it a category.
    let fixed_hint = match alert.direction {
        Direction::Debit if !own_transfer => follow_up::fixed_payment_category(db, user_id, &txn_id, alert.amount_paise, on).await?,
        _ => None,
    };
    if let (Some(acct), Some(bal)) = (&account_id, alert.balance_paise) {
        // Kept even when an out-of-order alert is too old to change the account balance.
        crate::handlers::account::record_snapshot(db, user_id, acct, &on_s, bal, "alert").await?;
        let res = sqlx::query!(
            "UPDATE accounts SET balance_paise = ?, balance_set_on = ?, updated_at = CURRENT_TIMESTAMP
             WHERE account_id = ? AND user_id = ? AND (balance_set_on IS NULL OR balance_set_on <= ?)",
            bal,
            on_s,
            acct,
            user_id,
            on_s
        )
        .execute(db)
        .await?;
        if res.rows_affected() == 1 {
            let name = sqlx::query_scalar!("SELECT name FROM accounts WHERE account_id = ?", acct).fetch_one(db).await?;
            balance_updated = Some(BalanceUpdated { account_name: name, balance_paise: bal });
        }
    }

    // A card alert moves the card's dues on, as the "Avl Bal" above does for an account.
    if let (Some(card), false) = (&card_id, stale) {
        card_alert::update_card(db, user_id, card, &alert, today).await;
    }

    let hint = if stale {
        Some(format!("This text is from {on_s}: it is filed on that day, and today's balances were left alone."))
    } else if own_transfer {
        Some("Money between your own accounts: it counts as neither spending nor income.".to_string())
    } else if fixed_hint.is_some() {
        fixed_hint
    } else if cash_wallet.is_some() {
        Some(format!("{} is now in your cash wallet: what you pay from it is the spending.", crate::planner::format_inr(alert.amount_paise)))
    } else {
        None
    };
    let hint = if hint.is_some() { hint } else { match alert.direction {
        // Spent during a planned date (only a spend with a time of day can be placed in it): it
        // goes with the date, not personal money.
        Direction::Debit => match occurred_time {
            Some(_) => crate::joy::db::auto_link_date(db, user_id, &txn_id).await?.map(|title| format!("Counted with your date: {title}.")),
            None => None,
        }
        .or_else(|| {
            follow_up::debit_hint(
                card_id.is_some(),
                alert.amount_paise,
                &category,
                balance_updated.as_ref().map(|b| (b.account_name.as_str(), b.balance_paise)),
            )
        }),
        Direction::Credit => follow_up::match_payback(db, user_id, &txn_id, alert.amount_paise, text).await?,
    } };

    crate::handlers::activity::note(db, user_id, crate::planner::activity::Kind::Txn, &txn_id, 1).await;
    Ok(IngestResult { status: "created", transaction: load_txn(db, user_id, &txn_id).await?, balance_updated, hint })
}

/// A salary credit is never one half of a move between the user's own accounts.
fn regex_salary(text: &str) -> bool {
    text.to_ascii_lowercase().contains("salary")
}

/// The user's cash wallet, when they keep exactly one.
async fn only_cash_account(db: &sqlx::SqlitePool, user_id: &str) -> Result<Option<String>, AppError> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT account_id FROM accounts WHERE user_id = ? AND kind = 'cash' LIMIT 2")
        .bind(user_id)
        .fetch_all(db)
        .await?;
    Ok(if ids.len() == 1 { ids.into_iter().next() } else { None })
}

/// The cash wallet an ATM text moves money into while it is filed as a transfer (see
/// `ingest_text`), so that deleting or re-filing the withdrawal can take it back out or put it in.
async fn atm_wallet_of(db: &sqlx::SqlitePool, user_id: &str, t: &TxnRow) -> Result<Option<String>, AppError> {
    if t.source == "manual" || t.direction != "debit" || t.account_id.is_none() {
        return Ok(None);
    }
    let raw: Option<String> = sqlx::query_scalar("SELECT raw_text FROM transactions WHERE txn_id = ? AND user_id = ?")
        .bind(&t.txn_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .flatten();
    if !raw.as_deref().is_some_and(alerts::is_atm_text) {
        return Ok(None);
    }
    // A stale text (filed long after its day) moved no balance.
    let (Some(on), Some(read)) = (parse_date(&t.occurred_on), crate::planner::dates::parse_ymd_prefix(&t.created_at)) else {
        return Ok(None);
    };
    if on < read - Duration::days(MAX_ALERT_AGE_DAYS) {
        return Ok(None);
    }
    only_cash_account(db, user_id).await
}

/// Moves an account's estimated balance by `signed`, unless it was set from the bank after `on`.
/// `balance_set_on` and `updated_at` are left alone, as for an alert without "Avl Bal".
async fn shift_balance(db: &sqlx::SqlitePool, user_id: &str, account_id: &str, signed: i64, on: &str) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE accounts SET balance_paise = balance_paise + ?
          WHERE account_id = ? AND user_id = ? AND (balance_set_on IS NULL OR balance_set_on <= ?)",
    )
    .bind(signed)
    .bind(account_id)
    .bind(user_id)
    .bind(on)
    .execute(db)
    .await?;
    Ok(())
}

/// Moves an account by a hand entry made at `entered_at`, unless a balance typed in already
/// counts it: one set after the entry's day, or on that day after the entry was made. Used with
/// the entry's own sign to make it and the opposite sign to take it back, so both agree.
async fn shift_unless_covered(
    db: &sqlx::SqlitePool,
    user_id: &str,
    account_id: &str,
    signed: i64,
    on: &str,
    entered_at: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE accounts SET balance_paise = balance_paise + ?
          WHERE account_id = ? AND user_id = ?
            AND (balance_set_on IS NULL OR balance_set_on < ? OR (balance_set_on = ? AND updated_at <= ?))",
    )
    .bind(signed)
    .bind(account_id)
    .bind(user_id)
    .bind(on)
    .bind(on)
    .bind(entered_at)
    .execute(db)
    .await?;
    Ok(())
}

/// The same amount left one of the user's accounts and reached another within a day: a move
/// between their own accounts, so both rows become `transfer`. Only rows still unsure of what
/// they are (uncategorized, income, people) and not set by hand are paired.
async fn pair_own_transfer(
    db: &sqlx::SqlitePool,
    user_id: &str,
    txn_id: &str,
    account_id: &str,
    category: &str,
    alert: &Alert,
    text: &str,
    on: Date,
) -> Result<bool, AppError> {
    // A transfer already known for something else (a card bill) is not one half of a pair.
    let unsure = |cat: &str, text: &str| match cat {
        "uncategorized" | "income" | "people" => true,
        "transfer" => alerts::debit_kind(text).is_none() && alerts::parse(text).is_some_and(|a| !a.card_payment),
        _ => false,
    };
    if !unsure(category, text) || regex_salary(text) {
        return Ok(false);
    }
    let other_direction = match alert.direction {
        Direction::Credit => "debit",
        Direction::Debit => "credit",
    };
    let (from, to) = ((on - Duration::days(1)).to_string(), (on + Duration::days(1)).to_string());
    let candidates: Vec<(String, String, Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT t.txn_id, t.category, t.raw_text, t.merchant, t.account_id FROM transactions t
          WHERE t.user_id = ? AND t.account_id <> ? AND t.direction = ? AND t.amount_paise = ?
            AND t.occurred_on BETWEEN ? AND ? AND t.category_locked = 0
            AND t.category IN ('uncategorized', 'income', 'people', 'transfer') AND t.account_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM transactions p WHERE p.user_id = t.user_id AND p.txn_id <> ?
                              AND p.account_id IS NOT NULL AND p.account_id <> t.account_id AND p.direction <> t.direction
                              AND p.amount_paise = t.amount_paise AND p.category = 'transfer'
                              AND abs(julianday(p.occurred_on) - julianday(t.occurred_on)) <= 1)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?)), t.created_at DESC LIMIT 5",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(other_direction)
    .bind(alert.amount_paise)
    .bind(&from)
    .bind(&to)
    .bind(txn_id)
    .bind(on.to_string())
    .fetch_all(db)
    .await?;
    if candidates.is_empty() {
        return Ok(false);
    }
    // The amount and the day alone are not enough (a friend's ₹500 in, another ₹500 out): the
    // two texts must also share something only one movement of money has.
    let holders = statement::load_holder_names(db, user_id).await?;
    let is_holder = |name: Option<&str>| name.is_some_and(|n| holders.iter().any(|h| crate::narration::same_person(n, h)));
    let digits: Vec<(String, String)> = sqlx::query_as(
        "SELECT account_id, last_4_digits FROM accounts WHERE user_id = ? AND last_4_digits IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let names_account = |text: &str, account: &str| {
        let printed = alerts::masked_digits(text);
        digits
            .iter()
            .filter(|(id, _)| id == account)
            .any(|(_, d)| digit_groups(d).any(|g| printed.iter().any(|p| g.ends_with(p.as_str()))))
    };
    let linked = |raw: &str, merchant: Option<&str>, other_account: &str| {
        alerts::same_money(text, raw)
            || is_holder(alert.merchant.as_deref())
            || is_holder(merchant)
            || names_account(text, other_account)
            || names_account(raw, account_id)
    };
    let Some((other, ..)) = candidates.into_iter().find(|(_, cat, raw, merchant, acct)| {
        let raw = raw.as_deref().unwrap_or("");
        unsure(cat, raw) && linked(raw, merchant.as_deref(), acct)
    }) else {
        return Ok(false);
    };
    sqlx::query("UPDATE transactions SET category = 'transfer' WHERE user_id = ? AND txn_id IN (?, ?)")
        .bind(user_id)
        .bind(txn_id)
        .bind(&other)
        .execute(db)
        .await?;
    Ok(true)
}

/// An alert without "Avl Bal" still moves the account by its amount, unless an auto-posting of the
/// same salary or bill already did, or the balance was set from the bank after this alert's day.
/// A salary may arrive up to a week off payday (`INCOME_WINDOW_DAYS`); a bill within two days.
/// Each auto-posting stands for one alert: a second same-sized credit is other money.
/// The balance stays an estimate: `balance_set_on` and `updated_at` are left alone.
async fn move_balance(
    db: &sqlx::SqlitePool,
    user_id: &str,
    account_id: &str,
    txn_id: &str,
    alert: &Alert,
    on: &str,
) -> Result<Option<BalanceUpdated>, AppError> {
    use crate::planner::autopost::{tolerance, INCOME_WINDOW_DAYS, MATCH_WINDOW_DAYS};
    let signed = match alert.direction {
        Direction::Credit => alert.amount_paise,
        Direction::Debit => -alert.amount_paise,
    };
    // Auto-postings this alert may be, and how many other alerts already stand for them.
    let window = "CASE p.source_kind WHEN 'income' THEN ? ELSE ? END";
    let posted: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM auto_postings p
          WHERE p.user_id = ? AND p.account_id = ? AND (p.amount_paise > 0) = (? > 0) AND abs(p.amount_paise - ?) <= ?
            AND abs(julianday(p.occurs_on) - julianday(?)) <= {window}"
    )))
    .bind(user_id)
    .bind(account_id)
    .bind(signed)
    .bind(signed)
    .bind(tolerance(signed))
    .bind(on)
    .bind(INCOME_WINDOW_DAYS)
    .bind(MATCH_WINDOW_DAYS)
    .fetch_one(db)
    .await?;
    if posted > 0 {
        // Only other bank texts can have stood for a posting: a hand entry or a statement row
        // never absorbed one (a hand entry moves the balance itself).
        let taken: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM transactions t
              WHERE t.user_id = ? AND t.account_id = ? AND t.txn_id <> ? AND t.direction = ?
                AND abs(t.amount_paise - ?) <= ?
                AND t.source <> 'manual' AND t.raw_text IS NOT NULL AND t.dedupe_key NOT LIKE 'stmt:%'
                AND EXISTS (SELECT 1 FROM auto_postings p
                             WHERE p.user_id = t.user_id AND p.account_id = t.account_id AND (p.amount_paise > 0) = (? > 0)
                               AND abs(p.amount_paise - ?) <= ?
                               AND abs(julianday(p.occurs_on) - julianday(?)) <= {window}
                               AND abs(julianday(p.occurs_on) - julianday(t.occurred_on)) <= {window})"
        )))
        .bind(user_id)
        .bind(account_id)
        .bind(txn_id)
        .bind(alert.direction.as_str())
        .bind(alert.amount_paise)
        .bind(tolerance(signed))
        .bind(signed)
        .bind(signed)
        .bind(tolerance(signed))
        .bind(on)
        .bind(INCOME_WINDOW_DAYS)
        .bind(MATCH_WINDOW_DAYS)
        .bind(INCOME_WINDOW_DAYS)
        .bind(MATCH_WINDOW_DAYS)
        .fetch_one(db)
        .await?;
        if taken < posted {
            return Ok(None);
        }
    }
    let moved: Option<(String, i64)> = sqlx::query_as(
        "UPDATE accounts SET balance_paise = balance_paise + ?
          WHERE account_id = ? AND user_id = ? AND (balance_set_on IS NULL OR balance_set_on <= ?)
          RETURNING name, balance_paise",
    )
    .bind(signed)
    .bind(account_id)
    .bind(user_id)
    .bind(on)
    .fetch_optional(db)
    .await?;
    Ok(moved.map(|(account_name, balance_paise)| BalanceUpdated { account_name, balance_paise }))
}

// ---------- the phone's webhook ----------

#[derive(Deserialize)]
pub struct HookPayload {
    pub text: String,
    /// sms (default) | email
    pub source: Option<String>,
}

/// `POST /api/hook/ingest` with header `X-Ingest-Key`. No bearer token: phones can't refresh one.
pub async fn hook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(p): Json<HookPayload>,
) -> Result<Json<IngestResult>, AppError> {
    let unauthorized = || AppError(StatusCode::UNAUTHORIZED, "Invalid ingest key".into());
    let key = headers.get("x-ingest-key").and_then(|v| v.to_str().ok()).ok_or_else(unauthorized)?;
    if !ratelimit::allow(&format!("hook-ip:{}", ratelimit::client_key(&headers)), HOOK_CALLS_PER_MINUTE * 2) {
        return Err(AppError(StatusCode::TOO_MANY_REQUESTS, "Too many requests".into()));
    }
    let hash = hash_key(key);
    let user_id = sqlx::query_scalar!(r#"SELECT user_id AS "user_id!" FROM ingest_keys WHERE key_hash = ?"#, hash)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(unauthorized)?;
    if !ratelimit::allow(&format!("hook-user:{user_id}"), HOOK_CALLS_PER_MINUTE) {
        return Err(AppError(StatusCode::TOO_MANY_REQUESTS, "Too many requests".into()));
    }
    sqlx::query!("UPDATE ingest_keys SET last_used_at = CURRENT_TIMESTAMP WHERE user_id = ?", user_id)
        .execute(&state.db)
        .await?;
    let source = if p.source.as_deref() == Some("email") { "email" } else { "sms" };
    Ok(Json(ingest_text(&state.db, &user_id, &p.text, source, today_local()).await?))
}

// ---------- key management ----------

#[derive(Serialize)]
pub struct KeyStatus {
    pub has_key: bool,
    pub created_at: Option<String>,
    pub last_used_at: Option<String>,
}

#[derive(Serialize)]
pub struct NewKey {
    pub key: String,
}

pub async fn key_status(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<KeyStatus>, AppError> {
    let row = sqlx::query!(
        r#"SELECT created_at AS "created_at?: String", last_used_at AS "last_used_at: String" FROM ingest_keys WHERE user_id = ?"#,
        user_id
    )
    .fetch_optional(&state.db)
    .await?;
    Ok(Json(match row {
        Some(r) => KeyStatus { has_key: true, created_at: r.created_at, last_used_at: r.last_used_at },
        None => KeyStatus { has_key: false, created_at: None, last_used_at: None },
    }))
}

/// Makes a new key (the old one stops working). The key itself is only ever returned here.
pub async fn key_rotate(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<NewKey>, AppError> {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let key = format!("fx_{}", URL_SAFE_NO_PAD.encode(bytes));
    let hash = hash_key(&key);
    sqlx::query!(
        "INSERT INTO ingest_keys (user_id, key_hash) VALUES (?, ?)
         ON CONFLICT(user_id) DO UPDATE SET key_hash = excluded.key_hash, created_at = CURRENT_TIMESTAMP, last_used_at = NULL",
        user_id,
        hash
    )
    .execute(&state.db)
    .await?;
    Ok(Json(NewKey { key }))
}

// ---------- transactions ----------

#[derive(Deserialize)]
pub struct ParsePayload {
    pub text: String,
}

pub async fn parse(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<ParsePayload>,
) -> Result<Json<IngestResult>, AppError> {
    Ok(Json(ingest_text(&state.db, &user_id, &p.text, "paste", today_local()).await?))
}

#[derive(Deserialize)]
pub struct MonthQuery {
    /// YYYY-MM; default the current month.
    pub month: Option<String>,
}

/// First day of `YYYY-MM` and of the month after.
fn month_bounds(ym: &str) -> Option<(String, String)> {
    let idx = crate::planner::parse_year_month(ym)?;
    let (y, m) = (idx.div_euclid(12), idx.rem_euclid(12) + 1);
    let (ny, nm) = add_months(y, time::Month::try_from(m as u8).ok()?, 1);
    Some((format!("{y:04}-{m:02}-01"), format!("{ny:04}-{:02}-01", nm as u8)))
}

pub async fn list(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Query(q): Query<MonthQuery>,
) -> Result<Json<Vec<TxnRow>>, AppError> {
    let today = today_local();
    let ym = q.month.unwrap_or_else(|| crate::planner::dates::month_key(today.year(), today.month() as u8));
    let (from, to) = month_bounds(&ym).ok_or_else(|| bad_request("month must look like 2026-11"))?;
    Ok(Json(
        sqlx::query_as!(
            TxnRow,
            r#"SELECT t.txn_id AS "txn_id!", t.occurred_on, t.direction, t.amount_paise, t.merchant, t.category,
                      t.card_id, t.account_id, COALESCE(c.card_name, a.name) AS "source_name?: String", t.last4, t.source,
                      t.created_at AS "created_at!: String", t.category_locked AS "category_locked: bool",
                      t.raw_text AS note
               FROM transactions t
               LEFT JOIN cards c ON c.card_id = t.card_id
               LEFT JOIN accounts a ON a.account_id = t.account_id
               WHERE t.user_id = ? AND t.occurred_on >= ? AND t.occurred_on < ?
               ORDER BY t.occurred_on DESC, t.created_at DESC"#,
            user_id,
            from,
            to
        )
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .map(TxnRow::with_note)
        .collect(),
    ))
}

fn check_category(c: &str) -> Result<(), AppError> {
    if CATEGORIES.contains(&c) { Ok(()) } else { Err(bad_request("unknown category")) }
}

#[derive(Deserialize)]
pub struct UpdateTxn {
    pub txn_id: String,
    /// Left out: the category stays (to fix only the amount or day).
    pub category: Option<String>,
    pub merchant: Option<String>,
    #[serde(default)]
    pub remember: bool,
    /// A new amount or day: only for a row typed in by hand. The bank's own rows keep the bank's.
    pub amount_paise: Option<i64>,
    pub occurred_on: Option<String>,
}

/// How far back a transaction typed in by hand may be dated.
const MAX_MANUAL_AGE_DAYS: i64 = 3 * 366;

/// A hand-typed amount and day: positive and not absurd, not in the future, not years back.
fn check_manual(amount: i64, on: &str, today: Date) -> Result<Date, AppError> {
    if amount <= 0 {
        return Err(bad_request("amount_paise must be positive"));
    }
    crate::validate::bounded_amount(amount).map_err(bad_request)?;
    let day = parse_date(on).ok_or_else(|| bad_request("occurred_on must look like 2026-11-02"))?;
    if day > today {
        return Err(bad_request("occurred_on can't be in the future"));
    }
    if day < today - Duration::days(MAX_MANUAL_AGE_DAYS) {
        return Err(bad_request("occurred_on is too far back"));
    }
    Ok(day)
}

fn signed(direction: &str, amount: i64) -> i64 {
    if direction == "credit" { amount } else { -amount }
}

#[derive(Serialize)]
pub struct UpdateResult {
    pub status: bool,
    /// Other uncategorised transactions the new rule also applied to.
    pub recategorized: u64,
}

struct UpdateCategory {
    txn_id: String,
    category: String,
    remember: bool,
}

/// A new amount or day for a row typed in by hand; its account's balance moves by the difference.
async fn fix_amount_or_day(
    db: &sqlx::SqlitePool,
    user_id: &str,
    current: &TxnRow,
    amount_paise: Option<i64>,
    occurred_on: Option<&str>,
) -> Result<(), AppError> {
    let new_amount = amount_paise.filter(|a| *a != current.amount_paise);
    let new_day = occurred_on.map(str::trim).filter(|d| *d != current.occurred_on);
    if new_amount.is_some() || new_day.is_some() {
        if current.source != "manual" {
            return Err(bad_request("This came from your bank, so its amount and day stay the bank's. If it's wrong, delete it and add it by hand."));
        }
        if current.card_id.is_some() {
            return Err(bad_request("A card entry's amount can't change: delete it and add it again."));
        }
        let amount = new_amount.unwrap_or(current.amount_paise);
        let day = check_manual(amount, new_day.unwrap_or(&current.occurred_on), today_local())?.to_string();
        sqlx::query("UPDATE transactions SET amount_paise = ?, occurred_on = ? WHERE txn_id = ? AND user_id = ?")
            .bind(amount)
            .bind(&day)
            .bind(&current.txn_id)
            .bind(user_id)
            .execute(db)
            .await?;
        // Undo the entry as it was, then make it as it is: a new day may fall on the other side
        // of the day the balance was set.
        if let Some(acct) = &current.account_id {
            let (old, new) = (signed(&current.direction, current.amount_paise), signed(&current.direction, amount));
            shift_unless_covered(db, user_id, acct, -old, &current.occurred_on, &current.created_at).await?;
            shift_unless_covered(db, user_id, acct, new, &day, &current.created_at).await?;
        }
    }
    Ok(())
}

pub async fn update(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<UpdateTxn>,
) -> Result<Json<UpdateResult>, AppError> {
    let db = &state.db;
    let current = load_txn(db, &user_id, &p.txn_id).await?.ok_or_else(|| not_found("Transaction not found"))?;
    let Some(category) = p.category.clone() else {
        let merchant = p.merchant.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if p.amount_paise.is_none() && p.occurred_on.is_none() && merchant.is_none() {
            return Err(bad_request("Nothing to change."));
        }
        if p.remember {
            return Err(bad_request("To remember a payee's category, give the category."));
        }
        fix_amount_or_day(db, &user_id, &current, p.amount_paise, p.occurred_on.as_deref()).await?;
        if let Some(m) = merchant {
            sqlx::query("UPDATE transactions SET merchant = ? WHERE txn_id = ? AND user_id = ?")
                .bind(m)
                .bind(&current.txn_id)
                .bind(&user_id)
                .execute(db)
                .await?;
        }
        return Ok(Json(UpdateResult { status: true, recategorized: 0 }));
    };
    check_category(&category)?;
    fix_amount_or_day(db, &user_id, &current, p.amount_paise, p.occurred_on.as_deref()).await?;
    // An ATM withdrawal re-filed as spending: the cash is not in the wallet after all (and back
    // in it when filed as a transfer again).
    if (category == "transfer") != (current.category == "transfer")
        && let Some(wallet) = atm_wallet_of(db, &user_id, &current).await?
    {
        let into_wallet = if category == "transfer" { current.amount_paise } else { -current.amount_paise };
        shift_unless_covered(db, &user_id, &wallet, into_wallet, &current.occurred_on, &current.created_at).await?;
    }
    let merchant_in = p.merchant;
    let p = UpdateCategory { txn_id: p.txn_id, category, remember: p.remember };
    let merchant = merchant_in.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).or(current.merchant);
    sqlx::query!(
        "UPDATE transactions SET category = ?, merchant = ?, category_locked = 1 WHERE txn_id = ? AND user_id = ?",
        p.category,
        merchant,
        p.txn_id,
        user_id
    )
    .execute(db)
    .await?;

    // Every correction is remembered under the merchant's key, so the next text or statement line
    // from the same merchant comes in categorised. A payee with no key, or "uncategorized", is not.
    if let Some(m) = merchant.as_deref() {
        crate::merchant_rules::remember(db, &user_id, m, &p.category).await?;
    }

    let mut recategorized = 0;
    if let Some(pattern) = merchant.as_deref().map(normalize).filter(|m| p.remember && !m.is_empty()) {
        crate::merchant_rules::upsert_pattern(db, &user_id, &pattern, &p.category).await?;
        let rule = [(pattern, p.category.clone())];
        let others = sqlx::query!(
            r#"SELECT txn_id AS "txn_id!", merchant AS "merchant!" FROM transactions
               WHERE user_id = ? AND category = 'uncategorized' AND merchant IS NOT NULL"#,
            user_id
        )
        .fetch_all(db)
        .await?;
        for o in others {
            if categorize(Some(&o.merchant), Direction::Debit, false, &rule) == p.category {
                recategorized += sqlx::query!("UPDATE transactions SET category = ? WHERE txn_id = ?", p.category, o.txn_id)
                    .execute(db)
                    .await?
                    .rows_affected();
            }
        }
    }
    Ok(Json(UpdateResult { status: true, recategorized }))
}

#[derive(Deserialize)]
pub struct TxnId {
    pub txn_id: String,
}

pub async fn delete(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<TxnId>,
) -> Result<Json<Done>, AppError> {
    let current = load_txn(&state.db, &user_id, &p.txn_id).await?;
    let wallet = match &current {
        Some(t) if t.category == "transfer" => atm_wallet_of(&state.db, &user_id, t).await?,
        _ => None,
    };
    let res = sqlx::query!("DELETE FROM transactions WHERE txn_id = ? AND user_id = ?", p.txn_id, user_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Transaction not found"));
    }
    // A hand entry on an account moved its balance: deleting it moves it back.
    if let Some(t) = current.as_ref().filter(|t| t.source == "manual")
        && let Some(acct) = &t.account_id
    {
        shift_unless_covered(&state.db, &user_id, acct, -signed(&t.direction, t.amount_paise), &t.occurred_on, &t.created_at).await?;
    }
    // An ATM withdrawal put its cash in the wallet: deleting it takes the cash back out.
    if let (Some(wallet), Some(t)) = (&wallet, &current) {
        shift_unless_covered(&state.db, &user_id, wallet, -t.amount_paise, &t.occurred_on, &t.created_at).await?;
    }
    Ok(Json(Done { status: true }))
}

#[derive(Deserialize)]
pub struct CreateTxn {
    pub occurred_on: String,
    pub direction: String,
    pub amount_paise: i64,
    pub merchant: Option<String>,
    pub category: String,
    /// Paid from (or into) this account: its balance moves, as a bank text without "Avl Bal" does.
    pub account_id: Option<String>,
    /// Paid on this card: its dues move, as a card text does.
    pub card_id: Option<String>,
}

#[derive(Serialize)]
pub struct Created {
    pub txn_id: String,
    pub status: bool,
}

pub async fn create(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<CreateTxn>,
) -> Result<Json<Created>, AppError> {
    check_category(&p.category)?;
    let today = today_local();
    let day = check_manual(p.amount_paise, &p.occurred_on, today)?;
    if !matches!(p.direction.as_str(), "debit" | "credit") {
        return Err(bad_request("direction must be debit or credit"));
    }
    let given = |id: &Option<String>| id.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (account_id, card_id) = (given(&p.account_id), given(&p.card_id));
    if account_id.is_some() && card_id.is_some() {
        return Err(bad_request("Give an account or a card, not both."));
    }
    if let Some(a) = &account_id {
        let owned: Option<String> = sqlx::query_scalar("SELECT account_id FROM accounts WHERE account_id = ? AND user_id = ?")
            .bind(a)
            .bind(&user_id)
            .fetch_optional(&state.db)
            .await?;
        owned.ok_or_else(|| not_found("Account not found"))?;
    }
    if let Some(c) = &card_id {
        let owned: Option<String> = sqlx::query_scalar("SELECT card_id FROM cards WHERE card_id = ? AND user_id = ?")
            .bind(c)
            .bind(&user_id)
            .fetch_optional(&state.db)
            .await?;
        owned.ok_or_else(|| not_found("Card not found"))?;
    }
    let occurred_on = day.to_string();
    let txn_id = nanoid!();
    let key = format!("manual:{txn_id}");
    let merchant = p.merchant.map(|m| m.trim().to_string()).filter(|m| !m.is_empty());
    sqlx::query!(
        "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, source, dedupe_key)
         VALUES (?, ?, ?, ?, ?, ?, ?, 'manual', ?)",
        txn_id,
        user_id,
        occurred_on,
        p.direction,
        p.amount_paise,
        merchant,
        p.category,
        key
    )
    .execute(&state.db)
    .await?;
    if account_id.is_some() || card_id.is_some() {
        sqlx::query("UPDATE transactions SET account_id = ?, card_id = ? WHERE txn_id = ? AND user_id = ?")
            .bind(&account_id)
            .bind(&card_id)
            .bind(&txn_id)
            .bind(&user_id)
            .execute(&state.db)
            .await?;
    }
    if let Some(acct) = &account_id {
        shift_balance(&state.db, &user_id, acct, signed(&p.direction, p.amount_paise), &occurred_on).await?;
    }
    if let Some(card) = &card_id {
        let alert = Alert {
            direction: if p.direction == "credit" { Direction::Credit } else { Direction::Debit },
            amount_paise: p.amount_paise,
            last4: None,
            merchant: None,
            date: Some(day),
            time: None,
            balance_paise: None,
            available_limit_paise: None,
            reference: None,
            card_payment: false,
        };
        card_alert::update_card(&state.db, &user_id, card, &alert, today).await;
    }
    crate::handlers::activity::note(&state.db, &user_id, crate::planner::activity::Kind::Txn, &txn_id, 1).await;
    Ok(Json(Created { txn_id, status: true }))
}

// ---------- summary and rules ----------

#[derive(Deserialize)]
pub struct SummaryQuery {
    pub months: Option<u32>,
}

#[derive(Serialize)]
pub struct CategoryAmount {
    pub category: String,
    pub amount_paise: i64,
}

#[derive(Serialize)]
pub struct MonthSpend {
    pub month: String,
    pub spent_paise: i64,
    pub by_category: Vec<CategoryAmount>,
}

#[derive(Serialize)]
pub struct MerchantSpend {
    pub merchant: String,
    pub amount_paise: i64,
    pub count: i64,
}

#[derive(Serialize)]
pub struct SpendSummary {
    pub months: Vec<MonthSpend>,
    pub top_merchants: Vec<MerchantSpend>,
    pub uncategorized_count: i64,
}

pub async fn summary(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Query(q): Query<SummaryQuery>,
) -> Result<Json<SpendSummary>, AppError> {
    let today = today_local();
    let n = q.months.unwrap_or(6).clamp(1, 24) as i32;
    let month_keys: Vec<String> = (0..n)
        .rev()
        .map(|back| {
            let (y, m) = add_months(today.year(), today.month(), -back);
            crate::planner::dates::month_key(y, m as u8)
        })
        .collect();
    let from = format!("{}-01", month_keys[0]);
    let rows = sqlx::query!(
        "SELECT occurred_on, amount_paise, merchant, category FROM transactions
         WHERE user_id = ? AND direction = 'debit' AND occurred_on >= ?",
        user_id,
        from
    )
    .fetch_all(&state.db)
    .await?;

    let current = month_keys.last().cloned().unwrap_or_default();
    let mut per_month: BTreeMap<String, BTreeMap<String, i64>> = month_keys.iter().map(|k| (k.clone(), BTreeMap::new())).collect();
    let mut merchants: BTreeMap<String, (String, i64, i64)> = BTreeMap::new();
    for r in rows.iter().filter(|r| alerts::is_spending(&r.category)) {
        let ym = r.occurred_on.get(..7).unwrap_or_default().to_string();
        if let Some(cats) = per_month.get_mut(&ym) {
            *cats.entry(r.category.clone()).or_default() += r.amount_paise;
        }
        if ym == current
            && let Some(m) = &r.merchant {
                let e = merchants.entry(normalize(m)).or_insert_with(|| (m.clone(), 0, 0));
                e.1 += r.amount_paise;
                e.2 += 1;
            }
    }
    let months = per_month
        .into_iter()
        .map(|(month, cats)| {
            let mut by_category: Vec<CategoryAmount> =
                cats.into_iter().map(|(category, amount_paise)| CategoryAmount { category, amount_paise }).collect();
            by_category.sort_by_key(|a| std::cmp::Reverse(a.amount_paise));
            MonthSpend { spent_paise: by_category.iter().map(|c| c.amount_paise).sum(), month, by_category }
        })
        .collect();
    let mut top_merchants: Vec<MerchantSpend> =
        merchants.into_values().map(|(merchant, amount_paise, count)| MerchantSpend { merchant, amount_paise, count }).collect();
    top_merchants.sort_by_key(|a| std::cmp::Reverse(a.amount_paise));
    top_merchants.truncate(8);

    let uncategorized_count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM transactions WHERE user_id = ? AND category = 'uncategorized'"#,
        user_id
    )
    .fetch_one(&state.db)
    .await?;
    Ok(Json(SpendSummary { months, top_merchants, uncategorized_count }))
}

#[derive(Serialize)]
pub struct RuleRow {
    pub pattern: String,
    pub category: String,
}

pub async fn rules(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<RuleRow>>, AppError> {
    Ok(Json(
        sqlx::query_as!(RuleRow, "SELECT pattern, category FROM merchant_rules WHERE user_id = ? ORDER BY pattern", user_id)
            .fetch_all(&state.db)
            .await?,
    ))
}

#[derive(Deserialize)]
pub struct RulePattern {
    pub pattern: String,
}

pub async fn rule_delete(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<RulePattern>,
) -> Result<Json<Done>, AppError> {
    sqlx::query!("DELETE FROM merchant_rules WHERE user_id = ? AND pattern = ?", user_id, p.pattern)
        .execute(&state.db)
        .await?;
    Ok(Json(Done { status: true }))
}

#[derive(Serialize)]
pub struct Cleared {
    pub status: bool,
    pub removed: u64,
}

/// `POST /api/ingest/rules/clear`: forgets every category you taught it. Rows already sorted keep
/// the category they have; new ones go back to the automatic keywords.
pub async fn rules_clear(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Cleared>, AppError> {
    let removed = sqlx::query("DELETE FROM merchant_rules WHERE user_id = ?").bind(&user_id).execute(&state.db).await?.rows_affected();
    Ok(Json(Cleared { status: true, removed }))
}

/// `POST /api/ingest/statement/layouts/clear`: forgets the column layouts saved for statements, so
/// the next upload of each is detected afresh.
pub async fn layouts_clear(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Cleared>, AppError> {
    let removed = sqlx::query("DELETE FROM statement_profiles WHERE user_id = ?").bind(&user_id).execute(&state.db).await?.rows_affected();
    Ok(Json(Cleared { status: true, removed }))
}

#[derive(Serialize)]
pub struct Unlocked {
    pub status: bool,
    pub category: String,
}

/// `POST /api/ingest/transactions/unlock`: hands a hand-set category back to the automatic one.
/// The row works out its category again from your rules and the keywords (a statement row also from
/// its structure), and later re-checks may change it as they do for any other row.
pub async fn unlock(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<TxnId>) -> Result<Json<Unlocked>, AppError> {
    let db = &state.db;
    let row: Option<(Option<String>, String, Option<String>, bool, bool)> = sqlx::query_as(
        "SELECT merchant, direction, raw_text, on_statement = 1, card_id IS NOT NULL FROM transactions WHERE txn_id = ? AND user_id = ?",
    )
    .bind(&p.txn_id)
    .bind(&user_id)
    .fetch_optional(db)
    .await?;
    let (merchant, direction, raw, on_statement, on_card) = row.ok_or_else(|| not_found("Transaction not found"))?;
    let credit = direction == Direction::Credit.as_str();
    let dir = if credit { Direction::Credit } else { Direction::Debit };
    let rules = load_rules(db, &user_id).await?;
    let category = match (&raw, on_statement) {
        (Some(raw), true) => {
            let names = load_holder_names(db, &user_id).await?;
            let owner = crate::narration::Owner { holder_names: &names };
            let parts = crate::narration::parse(raw);
            match statement_structure(raw, credit, on_card, &parts, &owner).or_else(|| parts.remark.as_deref().and_then(crate::narration::remark_category).filter(|_| !credit)) {
                Some(c) => c.to_string(),
                None => categorize(parts.payee.as_deref(), dir, false, &rules),
            }
        }
        _ => categorize(merchant.as_deref(), dir, false, &rules),
    };
    sqlx::query("UPDATE transactions SET category = ?, category_locked = 0 WHERE txn_id = ? AND user_id = ?")
        .bind(&category)
        .bind(&p.txn_id)
        .bind(&user_id)
        .execute(db)
        .await?;
    Ok(Json(Unlocked { status: true, category }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_bounds_cross_the_year() {
        assert_eq!(month_bounds("2026-12"), Some(("2026-12-01".into(), "2027-01-01".into())));
        assert_eq!(month_bounds("2026-13"), None);
    }

    #[test]
    fn key_hash_ignores_surrounding_whitespace() {
        assert_eq!(hash_key(" fx_abc\n"), hash_key("fx_abc"));
        assert_eq!(hash_key("fx_abc").len(), 64);
    }

    fn statement_row(amount_paise: i64) -> StatementRow {
        use time::macros::date;
        StatementRow {
            date: date!(2026 - 11 - 01),
            direction: Direction::Debit,
            amount_paise,
            narration: "UPI-SWIGGY-swiggy@icici-4305".into(),
            reference: None,
            balance_paise: None,
        }
    }

    #[test]
    fn statement_key_has_no_target_so_reimports_match_across_targets() {
        // The key is built from the row alone: the same row from the same file gets the same key
        // whichever card or account the file is imported to.
        let row = statement_row(145_000);
        assert_eq!(statement_key(&row), statement_key(&row.clone()));
        assert_eq!(statement_key(&row), "stmt:2026-11-01:debit:145000:upi swiggy swiggy icici 4305");
        // Different day, direction or amount is a different row.
        assert_ne!(statement_key(&row), statement_key(&statement_row(145_001)));
        let credit = StatementRow { direction: Direction::Credit, ..row.clone() };
        assert_ne!(statement_key(&row), statement_key(&credit));
    }
}

// ---------- holder names and recategorising ----------

#[derive(Serialize, Deserialize)]
pub struct HolderNames {
    pub names: Vec<String>,
}

/// `GET /api/ingest/holder-names`: the names the user holds accounts under (empty when none are saved).
pub async fn holder_names(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<HolderNames>, AppError> {
    Ok(Json(HolderNames { names: load_holder_names(&state.db, &user_id).await? }))
}

/// `POST /api/ingest/holder-names`: replaces the saved names. Up to 5, each 2 to 60 characters, no
/// line breaks, no repeats (ignoring case).
pub async fn set_holder_names(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<HolderNames>,
) -> Result<Json<HolderNames>, AppError> {
    if p.names.len() > MAX_HOLDER_NAMES {
        return Err(bad_request(format!("Save up to {MAX_HOLDER_NAMES} names.")));
    }
    let mut kept: Vec<String> = Vec::new();
    for name in &p.names {
        let name = name.trim();
        if name.contains(['\n', '\r']) {
            return Err(bad_request("Names can't contain line breaks."));
        }
        let len = name.chars().count();
        if !(2..=60).contains(&len) {
            return Err(bad_request("Each name needs 2 to 60 characters."));
        }
        if !kept.iter().any(|k| k.eq_ignore_ascii_case(name)) {
            kept.push(name.to_string());
        }
    }
    sqlx::query(
        "INSERT INTO user_settings (user_id, holder_names) VALUES (?, ?)
         ON CONFLICT(user_id) DO UPDATE SET holder_names = excluded.holder_names",
    )
    .bind(&user_id)
    .bind(kept.join("\n"))
    .execute(&state.db)
    .await?;
    Ok(Json(HolderNames { names: kept }))
}

#[derive(Serialize)]
pub struct Recategorized {
    pub status: bool,
    /// Statement rows whose category changed.
    pub recategorized: usize,
}

/// `POST /api/ingest/recategorize`: re-runs the import's categories on the user's statement rows: the
/// structure (own accounts, SIPs, salary, fees...), then the user's rules and the shop keywords, so
/// rows imported before a rule or keyword existed catch up. Rows the user set by hand stay as they
/// are, and a row that already has a category is never put back to uncategorized.
pub async fn recategorize(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Recategorized>, AppError> {
    let changed = recategorize_rows(&state.db, &user_id).await?;
    Ok(Json(Recategorized { status: true, recategorized: changed }))
}

/// The work behind [`recategorize`]; also run after each statement import so older rows catch up.
async fn recategorize_rows(db: &sqlx::SqlitePool, user_id: &str) -> Result<usize, AppError> {
    let user_id = user_id.to_string();
    let names = load_holder_names(db, &user_id).await?;
    let owner = crate::narration::Owner { holder_names: &names };
    let rules = load_rules(db, &user_id).await?;
    let rows: Vec<(String, String, String, String, bool)> = sqlx::query_as(
        // The saved payee stands in for a missing narration: before the Kotak formats were read,
        // a narration this code did not know was stored whole as the payee.
        "SELECT txn_id, direction, COALESCE(raw_text, merchant), category, card_id IS NOT NULL FROM transactions
         WHERE user_id = ? AND on_statement = 1 AND category_locked = 0
           AND COALESCE(raw_text, merchant) IS NOT NULL",
    )
    .bind(&user_id)
    .fetch_all(db)
    .await?;
    let mut tx = db.begin().await?;
    let mut changed = 0;
    for (txn_id, direction, raw, current, on_card) in rows {
        let parts = crate::narration::parse(&raw);
        let credit = direction == Direction::Credit.as_str();
        let dir = if credit { Direction::Credit } else { Direction::Debit };
        let category = match statement_structure(&raw, credit, on_card, &parts, &owner).or_else(|| parts.remark.as_deref().and_then(crate::narration::remark_category).filter(|_| !credit)) {
            Some(c) => c.to_string(),
            None => categorize(parts.payee.as_deref(), dir, false, &rules),
        };
        if category == current || (category == "uncategorized" && current != "uncategorized") {
            continue;
        }
        sqlx::query("UPDATE transactions SET category = ? WHERE txn_id = ? AND user_id = ?")
            .bind(category)
            .bind(&txn_id)
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        changed += 1;
    }
    tx.commit().await?;
    Ok(changed)
}

/// Imports, then re-checks the user's older statement rows against the current rules and keywords.
async fn import_and_catch_up(db: &sqlx::SqlitePool, user_id: &str, input: StatementInput) -> Result<StatementResult, AppError> {
    let mut result = import_statement(db, user_id, input).await?;
    result.older_recategorized = recategorize_rows(db, user_id).await?;
    Ok(result)
}


#[cfg(test)]
mod import_golden;

/// Regressions from the June 2026 month-long stress test (`reports/arjun-june-2026`).
#[cfg(test)]
mod month_regressions;

#[cfg(test)]
mod statement_tests {
    use super::*;
    use axum::{body::Body, http::Request, http::StatusCode};
    use tower::ServiceExt;

    /// HDFC's delimited export: an empty first line, then the header.
    const HEADER: &str = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n";
    /// Six synthetic rows, oldest first. Opening balance 10,000.00, closing 55,130.50. Row 3's narration has a comma.
    const ROWS: &str = "01/11/26,UPI-RAVI KUMAR-RAVIK123@OKAXIS-SBIN0001234-612345678901-PAID VIA CRED,01/11/26,250.00,,612345678901,9750.00\r\n\
02/11/26,UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI,02/11/26,120.50,,612345678902,9629.50\r\n\
03/11/26,UPI-ACME, PUNE-ACME@OKAXIS-SBIN0001234-612345678903-PAYMENT ON CRED,03/11/26,1000.00,,612345678903,8629.50\r\n\
04/11/26,SALARYFORTHEMONTHOFOCT2026,04/11/26,,50000.00,,58629.50\r\n\
05/11/26,UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED,05/11/26,3000.00,,612345678904,55629.50\r\n\
06/11/26,UPI-STREAMCO-STREAMCO@YBL-YESB0YBLUPI-612345678905-SUBSCRIPTION DEBIT,06/11/26,499.00,,612345678905,55130.50\r\n";
    const BOUNDARY: &str = "XSTATEMENTX";

    fn csv(rows: &str) -> String {
        format!("{HEADER}{rows}")
    }

    async fn test_state() -> AppState {
        let db = crate::test_support::db().await;
        for q in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color) VALUES ('cardA', 'u', 'A', 'HDFC', 0, 0)",
            "INSERT INTO accounts (account_id, user_id, name, kind) VALUES ('acctB', 'u', 'B', 'bank')",
        ] {
            sqlx::query(q).execute(&db).await.unwrap();
        }
        crate::test_support::state(db)
    }

    async fn import(state: &AppState, csv: &str, account: Option<&str>) -> StatementResult {
        let input = StatementInput { csv: csv.to_string(), account_id: account.map(str::to_string), card_id: None, mapping: None, card_summary: None };
        import_statement(&state.db, "u", input).await.unwrap_or_else(|e| panic!("import failed: {}", e.1))
    }

    /// An import against the card `cardA`, where a single amount column is spending.
    async fn import_card(state: &AppState, csv: &str) -> StatementResult {
        let input = StatementInput { csv: csv.to_string(), account_id: None, card_id: Some("cardA".into()), mapping: None, card_summary: None };
        import_statement(&state.db, "u", input).await.unwrap_or_else(|e| panic!("import failed: {}", e.1))
    }

    async fn category_of(db: &sqlx::SqlitePool, raw: &str) -> String {
        sqlx::query_scalar("SELECT category FROM transactions WHERE raw_text = ?").bind(raw).fetch_one(db).await.unwrap()
    }

    /// Synthetic card export: purchases unsigned, payments and refunds marked "Cr".
    const CARD_CSV: &str = "Date,Description,Amount\n\
12-11-2026,AMAZON PAY,\"2,000.00\"\n\
13-11-2026,PAYMENT RECEIVED,\"5,000.00 Cr\"\n\
14-11-2026,REFUND FLIPKART,\"300.00 Cr\"\n\
15-11-2026,SALARY PAYMENT CREDIT,\"1,000.00 Cr\"\n";

    /// Synthetic layout no detector reads: no column says date or amount.
    const UNKNOWN_CSV: &str = "Posted On,Memo,Out,In\n03/11/2026,Coffee shop,120.00,\n04/11/2026,Salary,,5000.00\n";

    /// The same layout as `UNKNOWN_CSV`, with other rows.
    const LATER_CSV: &str = "Posted On,Memo,Out,In\n10/11/2026,Taxi,250.00,\n11/11/2026,Refund,,80.00\n";

    const UNKNOWN_MAPPING: &str = r#"{"header_row":0,"date":0,"narration":1,"debit":2,"credit":3,"amount":null,"sign":{"kind":"separate_columns"},"balance":null,"reference":null,"date_order":"dmy"}"#;

    async fn count_where(db: &sqlx::SqlitePool, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(db).await.unwrap()
    }

    fn user() -> Extension<(String, String)> {
        Extension(("u".to_string(), "user".to_string()))
    }

    /// The bank's alerts for three of the rows, one for an unrelated row (never on the statement), and
    /// one on another card that carries row 6's reference.
    async fn seed_alerts(db: &sqlx::SqlitePool) {
        for q in [
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, account_id, source, dedupe_key)
             VALUES ('alert-asha', 'u', '2026-11-02', 'debit', 12050, 'ASHA STORES', 'acctB', 'sms', 'fp:asha')",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, account_id, source, dedupe_key)
             VALUES ('alert-salary', 'u', '2026-11-04', 'credit', 5000000, 'acctB', 'sms', 'fp:salary')",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, account_id, source, dedupe_key)
             VALUES ('alert-unmatched', 'u', '2026-11-03', 'debit', 99900, 'acctB', 'sms', 'fp:unmatched')",
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, card_id, source, dedupe_key, rrn)
             VALUES ('alert-streamco', 'u', '2026-11-06', 'debit', 49900, 'cardA', 'sms', 'fp:stream', '612345678905')",
        ] {
            sqlx::query(q).execute(db).await.unwrap();
        }
    }

    async fn count(db: &sqlx::SqlitePool, sql: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_one(db).await.unwrap()
    }

    #[tokio::test]
    async fn reimporting_with_an_account_links_rows_an_untargeted_import_left_unlinked() {
        let rows = "05/11/26,SALARYFORTHEMONTHOFOCT2026,05/11/26,,5000.00,,5000.00\r\n\
06/11/26,UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED,06/11/26,3000.00,,612345678904,2000.00\r\n";
        let state = test_state().await;
        sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind) VALUES ('acctC', 'u', 'C', 'bank')").execute(&state.db).await.unwrap();
        let first = import(&state, &csv(rows), None).await;
        assert_eq!((first.added, first.linked), (2, 0));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE account_id IS NULL AND card_id IS NULL").await, 2);

        let again = import(&state, &csv(rows), Some("acctB")).await;
        assert_eq!((again.added, again.duplicates, again.linked), (0, 2, 2));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE account_id = 'acctB'").await, 2);

        // A row already on an account is never moved, by a later import to another one or to none.
        let other = import(&state, &csv(rows), Some("acctC")).await;
        assert_eq!((other.duplicates, other.linked), (2, 0));
        import(&state, &csv(rows), None).await;
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE account_id = 'acctB'").await, 2);
    }

    #[tokio::test]
    async fn a_targeted_import_links_the_alert_it_confirms_when_the_alert_had_no_account() {
        let state = test_state().await;
        sqlx::query(
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, source, dedupe_key)
             VALUES ('alert-bare', 'u', '2026-11-05', 'credit', 500000, 'sms', 'fp:bare')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        let res = import(&state, &csv("05/11/26,SALARYFORTHEMONTHOFOCT2026,05/11/26,,5000.00,,5000.00\r\n"), Some("acctB")).await;
        assert_eq!((res.upgraded, res.added, res.linked), (1, 0, 1));
        let acct: Option<String> = sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = 'alert-bare'").fetch_one(&state.db).await.unwrap();
        assert_eq!(acct.as_deref(), Some("acctB"));
    }

    #[tokio::test]
    async fn newest_first_statement_sets_the_real_closing_balance() {
        // Newest first, two lines on the last day: the day's first line (listed last) is not the closing one.
        let rows = "06/11/26,UPI-STREAMCO-STREAMCO@YBL-YESB0YBLUPI-612345678905-SUBSCRIPTION DEBIT,06/11/26,499.00,,612345678905,500.00\r\n\
06/11/26,UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED,06/11/26,3000.00,,612345678904,999.00\r\n\
05/11/26,SALARYFORTHEMONTHOFOCT2026,05/11/26,,5000.00,,3999.00\r\n";
        let state = test_state().await;
        let res = import(&state, &csv(rows), Some("acctB")).await;
        assert!(res.chain_ok);
        assert_eq!(res.balance_updated.map(|b| b.balance_paise), Some(50_000));
        let bal: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = 'acctB'").fetch_one(&state.db).await.unwrap();
        assert_eq!(bal, 50_000);
    }

    #[tokio::test]
    async fn six_row_delimited_file_imports() {
        let state = test_state().await;
        let res = import(&state, &csv(ROWS), Some("acctB")).await;
        assert_eq!((res.total, res.added, res.duplicates, res.skipped), (6, 6, 0, 0));
        assert!(res.chain_ok);
        assert_eq!((res.opening_paise, res.closing_paise), (Some(1_000_000), Some(5_513_050)));
        assert_eq!(res.balance_updated.map(|b| b.balance_paise), Some(5_513_050));
        assert_eq!((res.first_date.as_deref(), res.last_date.as_deref()), (Some("2026-11-01"), Some("2026-11-06")));
        // The comma inside the narration is kept, and the row is stored once with its reference.
        let acme: String = sqlx::query_scalar("SELECT raw_text FROM transactions WHERE rrn = '612345678903'").fetch_one(&state.db).await.unwrap();
        assert_eq!(acme, "UPI-ACME, PUNE-ACME@OKAXIS-SBIN0001234-612345678903-PAYMENT ON CRED");
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE on_statement = 1").await, 6);
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM statement_imports WHERE chain_ok = 1 AND rows = 6").await, 1);
    }

    #[tokio::test]
    async fn an_out_of_order_alert_is_kept_as_a_snapshot_without_moving_the_balance() {
        let state = test_state().await;
        sqlx::query("UPDATE accounts SET last_4_digits = '1234', balance_paise = 700, balance_set_on = '2026-11-20' WHERE account_id = 'acctB'")
            .execute(&state.db)
            .await
            .unwrap();
        let today = time::macros::date!(2026 - 11 - 22);
        let text = "Dear Customer, Rs.2000 withdrawn from SBI ATM using A/c X1234 on 08Nov26. Avl Bal Rs.8,500.25 -SBI";
        let r = ingest_text(&state.db, "u", text, "sms", today).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(r.status, "created");
        assert!(r.balance_updated.is_none());
        let bal: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = 'acctB'").fetch_one(&state.db).await.unwrap();
        assert_eq!(bal, 700);
        let snap: (String, i64, String) =
            sqlx::query_as("SELECT as_of, balance_paise, source FROM balance_snapshots WHERE account_id = 'acctB'").fetch_one(&state.db).await.unwrap();
        assert_eq!(snap, ("2026-11-08".to_string(), 850_025, "alert".to_string()));
    }

    /// Card A ends in 1234 with a typed-in snapshot: 10,000 due, 5,000 unbilled, 15,000 owed.
    async fn card_with_snapshot(state: &AppState, credit_limit: Option<i64>) {
        sqlx::query("UPDATE cards SET last_4_digits = '1234', credit_limit_paise = ? WHERE card_id = 'cardA'")
            .bind(credit_limit)
            .execute(&state.db)
            .await
            .unwrap();
        for q in [
            "INSERT INTO card_running_state (card_id, last_total_due_paise, last_delta_paise) VALUES ('cardA', 1500000, 0)",
            "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at)
             VALUES ('typed', 'cardA', 1000000, 1500000, 500000, 0, '2026-11-01 09:00:00')",
        ] {
            sqlx::query(q).execute(&state.db).await.unwrap();
        }
    }

    /// The latest card snapshot: (total due, outstanding, unbilled spent, unbilled credit).
    async fn latest_card_snapshot(db: &sqlx::SqlitePool) -> (i64, i64, Option<i64>, Option<i64>) {
        sqlx::query_as(
            "SELECT total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise FROM card_snapshots
             WHERE card_id = 'cardA' ORDER BY created_at DESC, rowid DESC LIMIT 1",
        )
        .fetch_one(db)
        .await
        .unwrap()
    }

    async fn sms(state: &AppState, text: &str) -> IngestResult {
        let today = time::macros::date!(2026 - 11 - 22);
        ingest_text(&state.db, "u", text, "sms", today).await.unwrap_or_else(|e| panic!("{}", e.1))
    }

    #[tokio::test]
    async fn card_alerts_move_the_cards_dues_on() {
        let state = test_state().await;
        card_with_snapshot(&state, None).await;

        let spend = "INR 1,200.00 spent on HDFC Bank Card XX1234 at AMAZON on 20-11-26.";
        assert_eq!(sms(&state, spend).await.transaction.unwrap().card_id.as_deref(), Some("cardA"));
        assert_eq!(latest_card_snapshot(&state.db).await, (1_000_000, 1_620_000, Some(620_000), Some(0)));

        // The same alert again is a duplicate and moves nothing.
        assert_eq!(sms(&state, spend).await.status, "duplicate");
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM card_snapshots WHERE card_id = 'cardA'").await, 2);

        sms(&state, "Refund of Rs 200.00 credited to your HDFC Bank Card XX1234 from AMAZON on 21-11-26.").await;
        assert_eq!(latest_card_snapshot(&state.db).await, (1_000_000, 1_600_000, Some(620_000), Some(20_000)));

        sms(&state, "Payment of Rs 10,000.00 received towards your HDFC Bank Credit Card ending 1234 on 22-11-2026. Thank you.").await;
        assert_eq!(latest_card_snapshot(&state.db).await, (0, 600_000, Some(620_000), Some(20_000)));

        // The older card history follows too.
        let last: i64 = sqlx::query_scalar("SELECT last_total_due_paise FROM card_running_state WHERE card_id = 'cardA'")
            .fetch_one(&state.db)
            .await
            .unwrap();
        assert_eq!(last, 600_000);
    }

    #[tokio::test]
    async fn the_banks_available_limit_sets_what_the_card_owes() {
        let state = test_state().await;
        card_with_snapshot(&state, Some(10_000_000)).await;
        // 1,00,000 limit with 83,000 left: the bank says 17,000 is owed, not Joy's 16,200.
        sms(&state, "INR 1,200.00 spent on HDFC Bank Card XX1234 at AMAZON on 20-11-26. Avl Limit: INR 83,000.00.").await;
        assert_eq!(latest_card_snapshot(&state.db).await, (1_000_000, 1_700_000, Some(700_000), Some(0)));
    }

    #[tokio::test]
    async fn a_card_without_a_snapshot_only_gets_the_transaction() {
        let state = test_state().await;
        sqlx::query("UPDATE cards SET last_4_digits = '1234' WHERE card_id = 'cardA'").execute(&state.db).await.unwrap();
        let r = sms(&state, "INR 1,200.00 spent on HDFC Bank Card XX1234 at AMAZON on 20-11-26.").await;
        assert_eq!(r.status, "created");
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM card_snapshots").await, 0);
    }

    #[tokio::test]
    async fn an_account_alert_leaves_the_cards_alone() {
        let state = test_state().await;
        card_with_snapshot(&state, None).await;
        sqlx::query("UPDATE accounts SET last_4_digits = '5678' WHERE account_id = 'acctB'").execute(&state.db).await.unwrap();
        sms(&state, "Rs.500 debited from A/c X5678 on 20Nov26 trf to SWIGGY Refno 430512345678.").await;
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM card_snapshots").await, 1);
    }

    #[tokio::test]
    async fn a_statement_import_keeps_closing_and_opening_snapshots_even_when_a_newer_balance_wins() {
        let state = test_state().await;
        sqlx::query("UPDATE accounts SET balance_paise = 7000000, balance_set_on = '2026-11-20' WHERE account_id = 'acctB'")
            .execute(&state.db)
            .await
            .unwrap();
        import(&state, &csv(ROWS), Some("acctB")).await;
        let snaps: Vec<(String, i64, String)> =
            sqlx::query_as("SELECT as_of, balance_paise, source FROM balance_snapshots WHERE account_id = 'acctB' ORDER BY as_of")
                .fetch_all(&state.db)
                .await
                .unwrap();
        assert_eq!(
            snaps,
            vec![
                ("2026-10-31".to_string(), 1_000_000, "statement".to_string()),
                ("2026-11-06".to_string(), 5_513_050, "statement".to_string()),
            ]
        );
        // Importing the same file again adds nothing.
        import(&state, &csv(ROWS), Some("acctB")).await;
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM balance_snapshots").await, 2);
    }

    #[tokio::test]
    async fn a_typed_balance_is_recorded_only_when_the_account_exists() {
        let state = test_state().await;
        let pay = |id: &str| axum::Json(crate::handlers::account::UpdateBalancePayload { account_id: id.into(), balance_paise: 123_400 });
        assert!(crate::handlers::account::update_balance(State(state.clone()), user(), pay("nope")).await.is_err());
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM balance_snapshots").await, 0);
        let _ = crate::handlers::account::update_balance(State(state.clone()), user(), pay("acctB")).await.unwrap_or_else(|e| panic!("{}", e.1));
        let snap: (i64, String) = sqlx::query_as("SELECT balance_paise, source FROM balance_snapshots WHERE account_id = 'acctB'").fetch_one(&state.db).await.unwrap();
        assert_eq!(snap, (123_400, "typed".to_string()));
    }

    #[tokio::test]
    async fn past_alerts_are_backfilled_once() {
        let state = test_state().await;
        sqlx::query(
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, account_id, source, raw_text, dedupe_key)
             VALUES ('old', 'u', '2026-11-08', 'debit', 200000, 'acctB', 'sms', 'Dear Customer, Rs.2000 withdrawn from SBI ATM using A/c X1234 on 08Nov26. Avl Bal Rs.8,500.25 -SBI', 'fp:old')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        assert_eq!(crate::handlers::account::backfill_alert_snapshots(&state.db).await.unwrap_or_else(|e| panic!("{}", e.1)), 1);
        assert_eq!(crate::handlers::account::backfill_alert_snapshots(&state.db).await.unwrap_or_else(|e| panic!("{}", e.1)), 0);
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM balance_snapshots WHERE balance_paise = 850025 AND as_of = '2026-11-08'").await, 1);
    }

    #[tokio::test]
    async fn newer_typed_balance_is_kept_and_reported() {
        let state = test_state().await;
        sqlx::query("UPDATE accounts SET balance_paise = 7000000, balance_set_on = '2026-11-20' WHERE account_id = 'acctB'")
            .execute(&state.db)
            .await
            .unwrap();
        let res = import(&state, &csv(ROWS), Some("acctB")).await;
        assert!(res.balance_updated.is_none());
        let kept = res.balance_kept.expect("kept balance reported");
        assert_eq!((kept.balance_paise, kept.set_on.as_str()), (7_000_000, "2026-11-20"));
        assert_eq!((kept.statement_paise, kept.statement_on.as_str()), (5_513_050, "2026-11-06"));
        let bal: i64 = sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = 'acctB'").fetch_one(&state.db).await.unwrap();
        assert_eq!(bal, 7_000_000);
    }

    #[tokio::test]
    async fn older_typed_balance_gives_way_to_the_statement() {
        let state = test_state().await;
        sqlx::query("UPDATE accounts SET balance_paise = 7000000, balance_set_on = '2026-10-01' WHERE account_id = 'acctB'")
            .execute(&state.db)
            .await
            .unwrap();
        let res = import(&state, &csv(ROWS), Some("acctB")).await;
        assert_eq!(res.balance_updated.map(|b| b.balance_paise), Some(5_513_050));
        assert!(res.balance_kept.is_none());
    }

    #[tokio::test]
    async fn re_import_is_all_duplicates() {
        let state = test_state().await;
        seed_alerts(&state.db).await;
        let first = import(&state, &csv(ROWS), Some("acctB")).await;
        // Confirmed alerts keep their own keys, so a second import has to recognise them another way.
        assert_eq!((first.added, first.upgraded, first.not_on_statement), (3, 3, 1));
        let total = count(&state.db, "SELECT COUNT(*) FROM transactions").await;

        let second = import(&state, &csv(ROWS), Some("acctB")).await;
        assert_eq!((second.added, second.upgraded, second.duplicates), (0, 0, 6));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions").await, total);
    }

    #[tokio::test]
    async fn alert_with_the_same_rrn_is_upgraded_not_duplicated() {
        let state = test_state().await;
        seed_alerts(&state.db).await;
        // The streamco alert sits on another card, so only the reference can match it.
        import(&state, &csv(ROWS), Some("acctB")).await;
        let (on_statement, rrn, merchant): (i64, Option<String>, Option<String>) =
            sqlx::query_as("SELECT on_statement, rrn, merchant FROM transactions WHERE txn_id = 'alert-streamco'")
                .fetch_one(&state.db)
                .await
                .unwrap();
        assert_eq!(on_statement, 1);
        assert_eq!(rrn.as_deref(), Some("612345678905"));
        assert_eq!(merchant.as_deref(), Some("STREAMCO"));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE rrn = '612345678905'").await, 1);
    }

    #[tokio::test]
    async fn own_transfer_is_a_transfer_once_the_holder_name_is_saved() {
        let state = test_state().await;
        import(&state, &csv(ROWS), Some("acctB")).await;
        let before: String = sqlx::query_scalar("SELECT category FROM transactions WHERE rrn = '612345678904'").fetch_one(&state.db).await.unwrap();
        assert_ne!(before, "transfer");

        let saved = set_holder_names(State(state.clone()), user(), Json(HolderNames { names: vec!["Asha Rao".into()] })).await;
        assert_eq!(saved.map(|j| j.0.names).map_err(|e| e.1), Ok(vec!["Asha Rao".to_string()]));
        let changed = recategorize(State(state.clone()), user()).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert!(changed.0.recategorized >= 1);
        let after: String = sqlx::query_scalar("SELECT category FROM transactions WHERE rrn = '612345678904'").fetch_one(&state.db).await.unwrap();
        assert_eq!(after, "transfer");

        // A fresh import with the name already saved categorises the row as a transfer straight away.
        let fresh = test_state().await;
        sqlx::query("INSERT INTO user_settings (user_id, holder_names) VALUES ('u', 'ASHA RAO')").execute(&fresh.db).await.unwrap();
        import(&fresh, &csv(ROWS), Some("acctB")).await;
        let direct: String = sqlx::query_scalar("SELECT category FROM transactions WHERE rrn = '612345678904'").fetch_one(&fresh.db).await.unwrap();
        assert_eq!(direct, "transfer");
    }

    #[tokio::test]
    async fn recategorize_applies_rules_added_after_the_import_but_keeps_hand_set_rows() {
        let state = test_state().await;
        import(&state, &csv(ROWS), Some("acctB")).await;
        let cat = |db: sqlx::SqlitePool| async move {
            sqlx::query_scalar::<_, String>("SELECT category FROM transactions WHERE rrn = '612345678903'").fetch_one(&db).await.unwrap()
        };
        sqlx::query("UPDATE transactions SET category = 'uncategorized' WHERE rrn = '612345678903'").execute(&state.db).await.unwrap();
        sqlx::query("INSERT INTO merchant_rules (user_id, pattern, category) VALUES ('u', 'acme', 'shopping')").execute(&state.db).await.unwrap();
        let _ = recategorize(State(state.clone()), user()).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(cat(state.db.clone()).await, "shopping");

        // A row the user set by hand stays.
        sqlx::query("UPDATE transactions SET category = 'gifts', category_locked = 1 WHERE rrn = '612345678903'").execute(&state.db).await.unwrap();
        let _ = recategorize(State(state.clone()), user()).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(cat(state.db.clone()).await, "gifts");
    }

    #[tokio::test]
    async fn rows_filed_as_income_before_the_kotak_formats_were_read_are_sorted_from_the_saved_payee() {
        let state = test_state().await;
        sqlx::query("INSERT INTO user_settings (user_id, holder_names) VALUES ('u', 'RAVI KUMAR SHARMA')").execute(&state.db).await.unwrap();
        // Older rows: no raw text, the unread narration stored whole as the payee, filed as income.
        for (id, merchant) in [
            ("k1", "UPI/RAVI KUMAR S/5731242052"),
            ("k2", "TD PREMAT PROCEEDS OF 3750996500"),
            ("k3", "UPI/CRED CLUB/648011099143/PAY"),
            ("k4", "SALARYFORTHEMONTHOFAUG2026ACME"),
        ] {
            sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, source, dedupe_key, on_statement) VALUES (?, 'u', '2026-10-01', 'credit', 1000, ?, 'income', 'paste', ?, 1)")
                .bind(id).bind(merchant).bind(id)
                .execute(&state.db).await.unwrap();
        }
        let done = recategorize(State(state.clone()), user()).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(done.0.recategorized, 3);
        for (id, expected) in [("k1", "transfer"), ("k2", "transfer"), ("k3", "transfer"), ("k4", "income")] {
            let got: String = sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = ?").bind(id).fetch_one(&state.db).await.unwrap();
            assert_eq!(got, expected, "{id}");
        }
    }

    #[tokio::test]
    async fn correcting_a_category_is_remembered_and_applied_to_the_next_statement_import() {
        let state = test_state().await;
        sqlx::query("INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, source, dedupe_key) VALUES ('t1', 'u', '2026-11-01', 'debit', 1000, 'ACME', 'uncategorized', 'manual', 'k1')")
            .execute(&state.db)
            .await
            .unwrap();
        let body = UpdateTxn { txn_id: "t1".into(), category: Some("gifts".into()), merchant: None, remember: false, amount_paise: None, occurred_on: None };
        // Unknown category: refused, nothing remembered.
        let bad = UpdateTxn { category: Some("nope".into()), ..body_clone(&body) };
        assert!(update(State(state.clone()), user(), Json(bad)).await.is_err());
        assert!(crate::merchant_rules::lookup(&state.db, "u", "acme").await.unwrap().is_none());
        let ok = UpdateTxn { category: Some("shopping".into()), ..body_clone(&body) };
        let _ = update(State(state.clone()), user(), Json(ok)).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(crate::merchant_rules::lookup(&state.db, "u", "acme").await.unwrap().as_deref(), Some("shopping"));

        // The rule is read back for ingest, so ACME rows from now on come in categorised.
        import(&state, &csv(ROWS), Some("acctB")).await;
        let cat: String = sqlx::query_scalar("SELECT category FROM transactions WHERE rrn = '612345678903'").fetch_one(&state.db).await.unwrap();
        assert_eq!(cat, "shopping");
    }

    fn body_clone(b: &UpdateTxn) -> UpdateTxn {
        UpdateTxn {
            txn_id: b.txn_id.clone(),
            category: b.category.clone(),
            merchant: b.merchant.clone(),
            remember: b.remember,
            amount_paise: b.amount_paise,
            occurred_on: b.occurred_on.clone(),
        }
    }

    #[tokio::test]
    async fn tampered_balance_fails_the_chain_check() {
        let state = test_state().await;
        let res = import(&state, &csv(&ROWS.replace("9629.50", "9629.00")), Some("acctB")).await;
        assert!(!res.chain_ok);
        assert!(res.opening_paise.is_some());
    }

    #[tokio::test]
    async fn holder_names_are_validated_and_stored_without_duplicates() {
        let state = test_state().await;
        let names = |r: Result<Json<HolderNames>, AppError>| r.map(|j| j.0.names).map_err(|e| e.1);
        let too_many = vec!["Aa", "Bb", "Cc", "Dd", "Ee", "Ff"].into_iter().map(String::from).collect();
        assert!(names(set_holder_names(State(state.clone()), user(), Json(HolderNames { names: too_many })).await).is_err());
        assert!(names(set_holder_names(State(state.clone()), user(), Json(HolderNames { names: vec!["A".into()] })).await).is_err());
        assert!(names(set_holder_names(State(state.clone()), user(), Json(HolderNames { names: vec!["Ab\nCd".into()] })).await).is_err());
        assert_eq!(names(holder_names(State(state.clone()), user()).await), Ok(vec![]));
        let saved = names(set_holder_names(State(state.clone()), user(), Json(HolderNames { names: vec!["Asha Rao".into(), "asha rao".into(), "Ravi K".into()] })).await);
        assert_eq!(saved, Ok(vec!["Asha Rao".to_string(), "Ravi K".to_string()]));
        assert_eq!(names(holder_names(State(state.clone()), user()).await), Ok(vec!["Asha Rao".to_string(), "Ravi K".to_string()]));
    }

    #[test]
    fn holder_suggestion_needs_a_large_debit_and_a_large_credit() {
        use time::macros::date;
        let row = |direction, amount_paise| StatementRow {
            date: date!(2026 - 11 - 05),
            direction,
            amount_paise,
            narration: "UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED".into(),
            reference: None,
            balance_paise: None,
        };
        assert_eq!(holder_suggestion(&[row(Direction::Debit, 600_000), row(Direction::Credit, 800_000)]).as_deref(), Some("ASHA RAO"));
        assert_eq!(holder_suggestion(&[row(Direction::Debit, 600_000), row(Direction::Credit, 1_000)]), None);
    }

    #[tokio::test]
    async fn card_payments_are_transfers_refunds_are_refunds_and_nothing_is_income() {
        let state = test_state().await;
        let res = import_card(&state, CARD_CSV).await;
        assert_eq!((res.added, res.total), (4, 4));
        assert_eq!(category_of(&state.db, "AMAZON PAY").await, "shopping");
        assert_eq!(category_of(&state.db, "PAYMENT RECEIVED").await, "transfer");
        assert_eq!(category_of(&state.db, "REFUND FLIPKART").await, "refund");
        // The salary-looking narration is a card credit first: a payment in, not income.
        assert_eq!(category_of(&state.db, "SALARY PAYMENT CREDIT").await, "transfer");
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions WHERE card_id = 'cardA' AND category = 'income'").await, 0);
        // Payments and refunds are not spending; the purchase is.
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions WHERE card_id = 'cardA' AND direction = 'debit' AND amount_paise = 200000").await, 1);
    }

    #[tokio::test]
    async fn a_card_payment_that_matches_an_alert_takes_the_statement_category_not_income() {
        let state = test_state().await;
        sqlx::query(
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, card_id, source, dedupe_key, category)
             VALUES ('alert-pay', 'u', '2026-11-13', 'credit', 500000, 'cardA', 'sms', 'fp:pay', 'income')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        let res = import_card(&state, CARD_CSV).await;
        assert_eq!(res.upgraded, 1);
        let category: String = sqlx::query_scalar("SELECT category FROM transactions WHERE txn_id = 'alert-pay'").fetch_one(&state.db).await.unwrap();
        assert_eq!(category, "transfer");
    }

    #[tokio::test]
    async fn bank_debits_that_pay_a_card_bill_are_transfers() {
        let state = test_state().await;
        // Synthetic: a bill paid through a bill-payment app, and an NEFT to a card issuer.
        let bills = "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n\
07/11/26,UPI-CRED CLUB-CREDCLUB@ICICI-ICIC0000001-612345678906-CRED CLUB,07/11/26,15000.00,,612345678906,40129.50\r\n\
08/11/26,NEFT-HDFC CARDS-PAYMENT-HDFC0000001-N7654321,08/11/26,2500.00,,N7654321,37629.50\r\n";
        import(&state, bills, Some("acctB")).await;
        assert_eq!(category_of(&state.db, "UPI-CRED CLUB-CREDCLUB@ICICI-ICIC0000001-612345678906-CRED CLUB").await, "transfer");
        assert_eq!(category_of(&state.db, "NEFT-HDFC CARDS-PAYMENT-HDFC0000001-N7654321").await, "transfer");
        // The app tags on ordinary rows ("PAID VIA CRED") must not make them transfers.
        import(&state, &csv(ROWS), Some("acctB")).await;
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions WHERE raw_text LIKE '%PAID VIA CRED' AND category = 'transfer'").await, 0);
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions WHERE raw_text LIKE '%PAYMENT ON CRED' AND category = 'transfer'").await, 0);
    }

    #[tokio::test]
    async fn unknown_layout_is_422_needs_mapping_with_a_preview() {
        let state = test_state().await;
        let (status, body) = post_form(&state, "/statement/upload", multipart_fields(&[("account_id", "acctB")], UNKNOWN_CSV.as_bytes())).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["error"], "needs_mapping");
        assert_eq!(json["preview"]["header_row"], 0);
        assert_eq!(json["preview"]["rows"][0], serde_json::json!(["Posted On", "Memo", "Out", "In"]));
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions").await, 0);
    }

    #[tokio::test]
    async fn preview_shows_the_header_and_whether_a_layout_is_known() {
        let state = test_state().await;
        let (status, body) = post_form(&state, "/statement/preview", multipart_fields(&[], UNKNOWN_CSV.as_bytes())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["known_profile"], false);
        assert_eq!(json["preview"]["guessed"], serde_json::Value::Null);
        assert_eq!(json["signature"].as_str().map(str::len), Some(16));
        // Nothing is stored by a preview.
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM statement_profiles").await, 0);
    }

    #[tokio::test]
    async fn a_saved_layout_is_reused_by_its_header_signature() {
        let state = test_state().await;
        let (status, body) = post_form(
            &state,
            "/statement/upload",
            multipart_fields(
                &[("account_id", "acctB"), ("mapping", UNKNOWN_MAPPING), ("save_profile", "true"), ("label", "Posted layout")],
                UNKNOWN_CSV.as_bytes(),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM statement_profiles WHERE label = 'Posted layout'").await, 1);
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM transactions WHERE on_statement = 1 AND direction = 'debit' AND amount_paise = 12000").await, 1);

        // Another file with the same header, and no mapping: the preview knows it, and the import reads it.
        let (_, body) = post_form(&state, "/statement/preview", multipart_fields(&[], LATER_CSV.as_bytes())).await;
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["known_profile"], true);
        let (status, body) = post_form(&state, "/statement/upload", multipart_fields(&[("account_id", "acctB")], LATER_CSV.as_bytes())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["added"], 2);
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM statement_profiles").await, 1);
    }

    #[tokio::test]
    async fn a_mapping_that_reads_no_rows_is_a_bad_request_and_saves_nothing() {
        let state = test_state().await;
        let wrong = r#"{"header_row":0,"date":0,"narration":1,"debit":9,"credit":9,"amount":null,"sign":{"kind":"separate_columns"},"balance":null,"reference":null,"date_order":"dmy"}"#;
        let (status, body) = post_form(
            &state,
            "/statement/upload",
            multipart_fields(&[("account_id", "acctB"), ("mapping", wrong), ("save_profile", "true")], UNKNOWN_CSV.as_bytes()),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("Check the column mapping"), "{body}");
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM statement_profiles").await, 0);
    }

    #[tokio::test]
    async fn excel_export_is_rejected_by_its_magic_bytes() {
        let state = test_state().await;
        let (status, body) = upload(&state, multipart_body(None, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["message"], "This is the Excel export. Download the Delimited (.txt) format instead.");
    }

    #[tokio::test]
    async fn upload_route_imports_a_multipart_file() {
        let state = test_state().await;
        let (status, body) = upload(&state, multipart_body(Some("acctB"), csv(ROWS).as_bytes())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!((json["added"].as_u64(), json["total"].as_u64(), json["chain_ok"].as_bool()), (Some(6), Some(6), Some(true)));
        assert_eq!(count(&state.db, "SELECT COUNT(*) FROM transactions WHERE on_statement = 1").await, 6);
    }

    fn multipart_body(account_id: Option<&str>, file: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        if let Some(account) = account_id {
            body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"account_id\"\r\n\r\n{account}\r\n").as_bytes());
        }
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"statement.txt\"\r\nContent-Type: text/plain\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    async fn upload(state: &AppState, body: Vec<u8>) -> (StatusCode, String) {
        post_form(state, "/statement/upload", body).await
    }

    /// A multipart body with text fields before the file, for the mapping and profile fields.
    fn multipart_fields(fields: &[(&str, &str)], file: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        for (name, value) in fields {
            body.extend_from_slice(format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"statement.txt\"\r\nContent-Type: text/plain\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        body
    }

    async fn post_form(state: &AppState, path: &str, body: Vec<u8>) -> (StatusCode, String) {
        let app = crate::routes::ingest::routes(state.clone()).layer(user());
        let req = Request::builder()
            .method("POST")
            .uri(path)
            .header("content-type", format!("multipart/form-data; boundary={BOUNDARY}"))
            .body(Body::from(body))
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    // ---------- a card statement's summary box ----------

    fn nov_summary() -> CardSummaryText {
        CardSummaryText {
            total_due: "C58,239.00".into(),
            minimum_due: Some("C2,920.00".into()),
            statement_date: "24 Nov, 2026".into(),
            due_date: Some("14 Dec, 2026".into()),
        }
    }

    async fn import_card_with(state: &AppState, csv: &str, summary: Option<CardSummaryText>) -> StatementResult {
        let input = StatementInput { csv: csv.to_string(), account_id: None, card_id: Some("cardA".into()), mapping: None, card_summary: summary };
        import_statement(&state.db, "u", input).await.unwrap_or_else(|e| panic!("import failed: {}", e.1))
    }

    #[test]
    fn a_summary_box_reads_with_the_row_rules() {
        let s = nov_summary().read().unwrap();
        assert_eq!((s.total_due, s.minimum_due), (5_823_900, Some(292_000)));
        assert_eq!((s.statement_date.to_string(), s.due_date.map(|d| d.to_string())), ("2026-11-24".into(), Some("2026-12-14".into())));
        // A credit balance owes nothing; a missing total or date reads as no summary at all.
        assert_eq!(CardSummaryText { total_due: "1,200.00 Cr".into(), ..nov_summary() }.read().unwrap().total_due, 0);
        assert_eq!(CardSummaryText { total_due: "C0.00".into(), ..nov_summary() }.read().unwrap().total_due, 0);
        assert!(CardSummaryText { total_due: "".into(), ..nov_summary() }.read().is_none());
        assert!(CardSummaryText { statement_date: "soon".into(), ..nov_summary() }.read().is_none());
    }

    #[tokio::test]
    async fn a_card_statement_summary_becomes_the_cards_bill_once() {
        let state = test_state().await;
        let today = today_local();
        // An EMI on the card: its unbilled principal stays in outstanding, so the next bill keeps it.
        sqlx::query(
            "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month)
             VALUES ('e1', 'cardA', 'Phone', 300000, 1500000, 5, ?)",
        )
        .bind(crate::planner::dates::month_key(today.year(), today.month() as u8))
        .execute(&state.db)
        .await
        .unwrap();

        let res = import_card_with(&state, CARD_CSV, Some(nov_summary())).await;
        let bill = res.card_bill.expect("a card import with a summary reports it");
        assert_eq!((bill.status, bill.total_due_paise, bill.card_name.as_str()), ("recorded", 5_823_900, "A"));
        let (total, outstanding, on, created, starting): (i64, i64, String, String, bool) = sqlx::query_as(
            "SELECT total_due_paise, outstanding_paise, statement_on, created_at, is_starting FROM card_snapshots WHERE card_id = 'cardA'",
        )
        .fetch_one(&state.db)
        .await
        .unwrap();
        assert_eq!((total, outstanding), (5_823_900, 5_823_900 + 1_500_000));
        assert_eq!(on, "2026-11-24");
        assert!(created.starts_with("2026-11-24"), "dated on the statement, not the import: {created}");
        assert!(starting, "the card's first snapshot is what was owed when tracking began");
        // The card had no billing cycle saved: it now has the statement's.
        let cycle: (Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT statement_day, due_day FROM cards WHERE card_id = 'cardA'").fetch_one(&state.db).await.unwrap();
        assert_eq!(cycle, (Some(24), Some(14)));
        let card = crate::handlers::card_cycle::load_breakdowns(&state.db, "u", Some("cardA"), today).await.unwrap_or_else(|e| panic!("{}", e.1)).remove(0);
        assert_eq!(card.due_now_paise, 5_823_900);
        assert_eq!(card.next_bill_est_paise, 300_000, "next bill: the EMI instalment, nothing unbilled yet");

        // The same statement again: nothing new.
        let again = import_card_with(&state, CARD_CSV, Some(nov_summary())).await;
        assert_eq!(again.card_bill.unwrap().status, "already");
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM card_snapshots").await, 1);
    }

    #[tokio::test]
    async fn a_newer_snapshot_is_kept_and_a_cycle_already_saved_is_not_changed() {
        let state = test_state().await;
        for q in [
            "UPDATE cards SET statement_day = 20, due_day = 8 WHERE card_id = 'cardA'",
            "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, created_at) VALUES ('typed', 'cardA', 100, 200, '2026-11-26 10:00:00')",
        ] {
            sqlx::query(q).execute(&state.db).await.unwrap();
        }
        let bill = import_card_with(&state, CARD_CSV, Some(nov_summary())).await.card_bill.unwrap();
        assert_eq!((bill.status, bill.kept_since.as_deref()), ("kept_newer", Some("2026-11-26")));
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM card_snapshots").await, 1);

        // An older typed one is replaced as the latest; the saved cycle stays.
        sqlx::query("UPDATE card_snapshots SET created_at = '2026-11-02 10:00:00'").execute(&state.db).await.unwrap();
        let bill = import_card_with(&state, CARD_CSV, Some(nov_summary())).await.card_bill.unwrap();
        assert_eq!(bill.status, "recorded");
        let starting: bool = sqlx::query_scalar("SELECT is_starting FROM card_snapshots WHERE statement_on IS NOT NULL").fetch_one(&state.db).await.unwrap();
        assert!(!starting, "not the card's first snapshot");
        let cycle: (Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT statement_day, due_day FROM cards WHERE card_id = 'cardA'").fetch_one(&state.db).await.unwrap();
        assert_eq!(cycle, (Some(20), Some(8)));
    }

    #[tokio::test]
    async fn a_summary_is_ignored_without_a_card_or_when_it_cant_be_read() {
        let state = test_state().await;
        let unreadable = CardSummaryText { statement_date: "".into(), ..nov_summary() };
        assert!(import_card_with(&state, CARD_CSV, Some(unreadable)).await.card_bill.is_none());
        let input = StatementInput { csv: csv(ROWS), account_id: Some("acctB".into()), card_id: None, mapping: None, card_summary: Some(nov_summary()) };
        let res = import_statement(&state.db, "u", input).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert!(res.card_bill.is_none());
        assert_eq!(count_where(&state.db, "SELECT COUNT(*) FROM card_snapshots").await, 0);
    }

    #[tokio::test]
    async fn the_upload_form_carries_the_summary_and_a_bad_one_does_not_fail_the_import() {
        let state = test_state().await;
        let summary = serde_json::to_string(&serde_json::json!({
            "total_due": "C58,239.00", "minimum_due": null, "statement_date": "24 Nov, 2026", "due_date": "14 Dec, 2026"
        }))
        .unwrap();
        let (status, body) = post_form(&state, "/statement/upload", multipart_fields(&[("card_id", "cardA"), ("card_summary", &summary)], CARD_CSV.as_bytes())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["card_bill"]["status"], "recorded", "{v}");
        assert_eq!(v["card_bill"]["due_date"], "2026-12-14");

        let (status, body) = post_form(&state, "/statement/upload", multipart_fields(&[("card_id", "cardA"), ("card_summary", "not json")], CARD_CSV.as_bytes())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["card_bill"], serde_json::Value::Null);
    }
}

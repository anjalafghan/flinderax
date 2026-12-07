//! Money accounts: bank, cash, FD, RD. Adding a new kind is a CHECK-constraint change only.

use axum::{extract::State, Extension, Json};
use nanoid::nanoid;
use serde::{Deserialize, Serialize};

use crate::{
    handlers::{
        autopost,
        common::{bad_request, not_found, today_local, AppError},
    },
    models::AppState,
};

use crate::handlers::common::User;

/// Keeps a balance the bank (or the person) reported, so reconciliation can compare it with the
/// transactions. `as_of` is the bank's date. Repeats are ignored.
pub(crate) async fn record_snapshot<'c>(
    conn: impl sqlx::SqliteExecutor<'c>,
    user_id: &str,
    account_id: &str,
    as_of: &str,
    balance_paise: i64,
    source: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO balance_snapshots (snapshot_id, user_id, account_id, as_of, balance_paise, source)
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(nanoid!())
    .bind(user_id)
    .bind(account_id)
    .bind(as_of)
    .bind(balance_paise)
    .bind(source)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Serialize)]
pub struct AccountRow {
    pub account_id: String,
    pub name: String,
    pub kind: String,
    pub balance_paise: i64,
    pub locked: bool,
    pub interest_bps: Option<i64>,
    pub maturity_date: Option<String>,
    /// spending | reserve | other
    pub role: String,
    /// Where an FD / RD is held.
    pub institution: Option<String>,
    /// payout | renew_principal | renew_all
    pub renewal: String,
    pub payout_account_id: Option<String>,
    /// Matches bank alerts ("A/c XX1234") to this account.
    pub last_4_digits: Option<String>,
    /// dates: an RD / FD kept for Dates (a trips RD); payments into it come out of the Dates pot.
    pub purpose: Option<String>,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct AccountIdResponse {
    pub account_id: String,
    pub status: bool,
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub status: bool,
}

#[derive(Deserialize)]
pub struct CreateAccountPayload {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub balance_paise: i64,
    /// Defaults to locked for `fd` / `rd`, unlocked otherwise.
    pub locked: Option<bool>,
    pub interest_bps: Option<i64>,
    pub maturity_date: Option<String>,
    pub role: Option<String>,
    pub institution: Option<String>,
    pub renewal: Option<String>,
    pub payout_account_id: Option<String>,
    pub last_4_digits: Option<String>,
    /// dates (an RD / FD kept for Dates) | none.
    #[serde(default)]
    pub purpose: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateAccountPayload {
    pub account_id: String,
    pub name: String,
    pub kind: String,
    pub locked: bool,
    pub interest_bps: Option<i64>,
    pub maturity_date: Option<String>,
    pub role: Option<String>,
    pub institution: Option<String>,
    pub renewal: Option<String>,
    pub payout_account_id: Option<String>,
    pub last_4_digits: Option<String>,
    /// dates (an RD / FD kept for Dates) | none.
    #[serde(default)]
    pub purpose: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateBalancePayload {
    pub account_id: String,
    pub balance_paise: i64,
}

#[derive(Deserialize)]
pub struct DeleteAccountPayload {
    pub account_id: String,
}

/// Only a deposit (RD / FD) can be kept for Dates.
fn validate_purpose(kind: &str, purpose: &Option<String>) -> Result<(), AppError> {
    match purpose.as_deref() {
        None => Ok(()),
        Some("dates") if matches!(kind, "rd" | "fd") => Ok(()),
        Some("dates") => Err(bad_request("Only an RD or FD can be kept for Dates")),
        Some(_) => Err(bad_request("purpose must be dates")),
    }
}

fn validate_extras(role: &Option<String>, renewal: &Option<String>) -> Result<(), AppError> {
    if role.as_deref().is_some_and(|r| !matches!(r, "spending" | "reserve" | "other")) {
        return Err(bad_request("role must be spending, reserve or other"));
    }
    if renewal.as_deref().is_some_and(|r| !matches!(r, "payout" | "renew_principal" | "renew_all")) {
        return Err(bad_request("renewal must be payout, renew_principal or renew_all"));
    }
    Ok(())
}

/// `Some("1234")` for 3-4 digits, `None` for blank. An account's debit card prints its own digits
/// on alerts, so a few groups may be given ("4821, 5310"): the account's first, then its cards'.
/// Anything else is a 400.
fn clean_last4(v: Option<String>) -> Result<Option<String>, AppError> {
    let Some(text) = v.as_deref().map(str::trim).filter(|t| !t.is_empty()) else { return Ok(None) };
    let groups: Vec<&str> = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|g| !g.is_empty()).collect();
    let valid = |g: &&str| (3..=4).contains(&g.len()) && g.chars().all(|c| c.is_ascii_digit());
    if groups.is_empty() || groups.len() > 4 || !groups.iter().all(valid) {
        return Err(bad_request("last_4_digits must be 3 or 4 digits (a few groups may be separated by commas)"));
    }
    Ok(Some(groups.join(", ")))
}

fn validate(name: &str, kind: &str, maturity: &Option<String>) -> Result<(), AppError> {
    if name.trim().is_empty() {
        return Err(bad_request("name is required"));
    }
    if !matches!(kind, "bank" | "fd" | "rd" | "cash") {
        return Err(bad_request("kind must be one of bank, fd, rd, cash"));
    }
    if let Some(m) = maturity {
        crate::planner::dates::parse_ymd(m).ok_or_else(|| bad_request("maturity_date must look like 2027-03-31"))?;
    }
    Ok(())
}

/// One-off at startup: past bank alerts kept their text, so their "Avl Bal" becomes 'alert'
/// snapshots. Skipped once any alert snapshot exists (new alerts record their own).
pub async fn backfill_alert_snapshots(db: &sqlx::SqlitePool) -> Result<usize, AppError> {
    let done: i64 = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM balance_snapshots WHERE source = 'alert')").fetch_one(db).await?;
    if done == 1 {
        return Ok(0);
    }
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT user_id, account_id, occurred_on, raw_text FROM transactions
         WHERE account_id IS NOT NULL AND source != 'manual' AND dedupe_key NOT LIKE 'stmt:%' AND raw_text IS NOT NULL",
    )
    .fetch_all(db)
    .await?;
    let mut n = 0;
    let mut tx = db.begin().await?;
    for (user_id, account_id, on, raw) in rows {
        let Some(bal) = crate::alerts::parse(&raw).and_then(|a| a.balance_paise) else { continue };
        record_snapshot(&mut *tx, &user_id, &account_id, &on, bal, "alert").await?;
        n += 1;
    }
    tx.commit().await?;
    Ok(n)
}

pub async fn create(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<CreateAccountPayload>,
) -> Result<Json<AccountIdResponse>, AppError> {
    validate(&p.name, &p.kind, &p.maturity_date)?;
    crate::validate::bounded_amount(p.balance_paise).map_err(bad_request)?;
    validate_extras(&p.role, &p.renewal)?;
    validate_purpose(&p.kind, &p.purpose)?;
    ensure_account_owned(&state.db, &p.payout_account_id, &user_id).await?;
    let account_id = nanoid!();
    let locked = p.locked.unwrap_or(matches!(p.kind.as_str(), "fd" | "rd"));
    let role = p.role.unwrap_or_else(|| "other".into());
    let renewal = p.renewal.unwrap_or_else(|| "payout".into());
    let today = today_local().to_string();
    let last4 = clean_last4(p.last_4_digits)?;
    sqlx::query!(
        "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, locked, interest_bps, maturity_date, role, institution, renewal, payout_account_id, balance_set_on, last_4_digits, purpose)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        account_id,
        user_id,
        p.name,
        p.kind,
        p.balance_paise,
        locked,
        p.interest_bps,
        p.maturity_date,
        role,
        p.institution,
        renewal,
        p.payout_account_id,
        today,
        last4,
        p.purpose
    )
    .execute(&state.db)
    .await?;
    record_snapshot(&state.db, &user_id, &account_id, &today, p.balance_paise, "typed").await?;
    Ok(Json(AccountIdResponse { account_id, status: true }))
}

pub async fn update(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<UpdateAccountPayload>,
) -> Result<Json<StatusResponse>, AppError> {
    validate(&p.name, &p.kind, &p.maturity_date)?;
    validate_extras(&p.role, &p.renewal)?;
    validate_purpose(&p.kind, &p.purpose)?;
    ensure_account_owned(&state.db, &p.payout_account_id, &user_id).await?;
    let role = p.role.unwrap_or_else(|| "other".into());
    let renewal = p.renewal.unwrap_or_else(|| "payout".into());
    let last4 = clean_last4(p.last_4_digits)?;
    let res = sqlx::query!(
        "UPDATE accounts SET name = ?, kind = ?, locked = ?, interest_bps = ?, maturity_date = ?,
                role = ?, institution = ?, renewal = ?, payout_account_id = ?, last_4_digits = ?, purpose = ?
         WHERE account_id = ? AND user_id = ?",
        p.name,
        p.kind,
        p.locked,
        p.interest_bps,
        p.maturity_date,
        role,
        p.institution,
        renewal,
        p.payout_account_id,
        last4,
        p.purpose,
        p.account_id,
        user_id
    )
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Account not found"));
    }
    Ok(Json(StatusResponse { status: true }))
}

pub async fn update_balance(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<UpdateBalancePayload>,
) -> Result<Json<StatusResponse>, AppError> {
    // Typing a balance makes it the new baseline for auto-posting.
    crate::validate::bounded_amount(p.balance_paise).map_err(bad_request)?;
    let today = today_local().to_string();
    let res = sqlx::query!(
        "UPDATE accounts SET balance_paise = ?, balance_set_on = ?, updated_at = CURRENT_TIMESTAMP
         WHERE account_id = ? AND user_id = ?",
        p.balance_paise,
        today,
        p.account_id,
        user_id
    )
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Account not found"));
    }
    record_snapshot(&state.db, &user_id, &p.account_id, &today, p.balance_paise, "typed").await?;
    Ok(Json(StatusResponse { status: true }))
}

pub async fn list(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
) -> Result<Json<Vec<AccountRow>>, AppError> {
    autopost::apply(&state.db, &user_id, today_local()).await?;
    let rows = sqlx::query_as!(
        AccountRow,
        r#"SELECT account_id AS "account_id!", name, kind, balance_paise,
                  locked AS "locked: bool", interest_bps, maturity_date, role, institution, renewal,
                  payout_account_id, last_4_digits, purpose, updated_at AS "updated_at: String"
           FROM accounts WHERE user_id = ? ORDER BY rowid"#,
        user_id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows))
}

pub async fn delete(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<DeleteAccountPayload>,
) -> Result<Json<StatusResponse>, AppError> {
    // commitments / income that pointed here keep existing with account_id = NULL (ON DELETE SET NULL)
    let res = sqlx::query!(
        "DELETE FROM accounts WHERE account_id = ? AND user_id = ?",
        p.account_id,
        user_id
    )
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Account not found"));
    }
    Ok(Json(StatusResponse { status: true }))
}

/// 400s unless `account_id` (when given) belongs to the user.
pub async fn ensure_account_owned(
    db: &sqlx::SqlitePool,
    account_id: &Option<String>,
    user_id: &str,
) -> Result<(), AppError> {
    if let Some(id) = account_id {
        let found = sqlx::query!(
            "SELECT account_id FROM accounts WHERE account_id = ? AND user_id = ?",
            id,
            user_id
        )
        .fetch_optional(db)
        .await?;
        if found.is_none() {
            return Err(bad_request("account_id does not exist"));
        }
    }
    Ok(())
}

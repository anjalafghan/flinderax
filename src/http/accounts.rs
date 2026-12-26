//! `GET /api/accounts`: the signed-in person's accounts, each with its balance and earmarks from the
//! same plan the summary shows (so the two screens always agree), plus how fresh the balance is:
//! the real figure's kind and how many amount-only moves count on top of it, so a page can say
//! "₹X · bank text 5 min ago · 2 moves since".
//!
//! `POST /api/account/update_balance` (the old app's path; the old web and the MCP's
//! `money_set_balance` call it): a typed balance (S2-R32). See [`update_balance`].

use axum::{
    Extension, Json, Router,
    extract::State,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    http::money::duplicates::{guard, Anyway, Refused},
    rules::money::duplicates::{Record, RecordKind},
    db::{
        ledger::{self, BalanceSource},
        money::{checks, open_plan, settle::lower_undated_for},
    },
    http::{
        auth::{User, protected},
        error::{bad_request, invalid_field, not_found, AppError},
        money::{begin_write, finish_write},
    },
    rules::money::{
        account::{Kind, Role},
        earmarks::AccountEarmarks,
    },
    state::AppState,
    time::{local_date, to_rfc3339},
    validate,
};

/// One account: the plan's earmarks and free money, and the ledger's freshness.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct AccountOut {
    #[serde(flatten)]
    pub plan: AccountEarmarks,
    pub kind: String,
    pub institution: Option<String>,
    pub last_4_digits: Option<String>,
    /// The words its texts call it by when they print no digits ("RWallet, IRCTC eWallet").
    pub text_names: Option<String>,
    /// The category its debits take when nothing else names one (a wallet's fares).
    pub default_category: Option<String>,
    /// How many amount-only moves count on top of the real figure.
    pub moves_since: i64,
}

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<AccountOut>>, AppError> {
    // Freshness is read in the plan's own transaction, so it and the balances are one snapshot.
    let mut p = open_plan(&state, &user_id).await?;
    let rows = ledger::list_accounts(&mut *p.tx, &user_id).await?;
    p.tx.commit().await?;
    let plan = p.plan;
    let mut out: Vec<AccountOut> = plan
        .accounts
        .into_iter()
        .filter_map(|a| {
            let row = rows.iter().find(|r| r.account_id == a.account_id)?;
            Some(AccountOut {
                kind: row.kind.clone(),
                institution: row.institution.clone(),
                last_4_digits: row.last_4_digits.clone(),
                text_names: row.text_names.clone(),
                default_category: row.default_category.clone(),
                moves_since: row.moves_since,
                plan: a,
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.plan.name, &a.plan.account_id).cmp(&(&b.plan.name, &b.plan.account_id)));
    Ok(Json(out))
}

/// A typed balance: rupees as typed (`balance`, through `validate::paise_from_text`), or the old
/// body's integer `balance_paise`.
#[derive(Debug, Deserialize)]
pub struct TypedBalance {
    pub account_id: String,
    #[serde(default)]
    pub balance: Option<String>,
    #[serde(default)]
    pub balance_paise: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct TypedBalanceOut {
    pub status: bool,
    pub account_name: String,
    pub balance_paise: i64,
}

/// `POST /api/account/update_balance`: the typed figure becomes the account's real figure now
/// (`BalanceSource::Typed`, R17), checked like a statement's closing balance (S2-R21/R24): what joy
/// expected at this instant is kept beside it, so an agreeing figure clears an open check and a
/// different one records one. Typed again over a typed figure (a typo fixed), it is checked against
/// what that one was checked against (S2-R37, [`typed_expectation`]). In one write transaction with the
/// settle and the S2-R25 ratchet. Someone else's account is 404; a figure that can't be used 422.
pub async fn update_balance(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<TypedBalance>) -> Result<Response, AppError> {
    let paise = match typed_paise(body.balance.as_deref(), body.balance_paise) {
        Ok(Some(p)) => p,
        Ok(None) => return Ok(invalid_field("balance", "Type the balance.")),
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let owned: Option<(Option<String>, Option<String>, i64)> = sqlx::query_as("SELECT balance_as_of, balance_source, base_paise FROM accounts WHERE account_id = ? AND user_id = ?")
        .bind(&body.account_id)
        .bind(&user_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((prev_as_of, prev_source, prev_base)) = owned else { return Err(not_found("Account not found")) };
    let now = state.now();
    let at = to_rfc3339(now);
    let expected = typed_expectation(&mut tx, &body.account_id, &at, prev_as_of.as_deref(), prev_source.as_deref(), prev_base).await?;
    let Some((account_name, balance_paise)) = ledger::set_balance(&mut tx, &body.account_id, paise, &at, BalanceSource::Typed, now).await? else {
        return Err(AppError(axum::http::StatusCode::CONFLICT, "The bank has given a newer balance than now.".into()));
    };
    if let Some(expected_paise) = expected {
        checks::record(&mut tx, &checks::NewCheck { account_id: &body.account_id, txn_id: None, at: &at, expected_paise, bank_paise: paise }, now).await?;
    }
    let day = local_date(now, state.utc_offset_minutes).to_string();
    ledger::record_snapshot(&mut *tx, &user_id, &body.account_id, &day, paise, "typed").await?;
    lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(TypedBalanceOut { status: true, account_name, balance_paise }).into_response())
}

/// What joy expected the account to hold at `at`, for a typed figure arriving then (S2-R24/R37).
/// Over a previous *typed* figure (a typo fixed), or a figure from this very instant, it is what
/// that figure was checked against plus the moves since it: the earlier figure leaves the chain and
/// its check is removed (the new one takes its place, so there is always a verdict). Otherwise (no
/// such check: a figure carried over from the old app, or an account's first), it is the real
/// figure plus the moves since (`ledger::expected_at`).
async fn typed_expectation(tx: &mut sqlx::SqliteConnection, account_id: &str, at: &str, prev_as_of: Option<&str>, prev_source: Option<&str>, prev_base: i64) -> Result<Option<i64>, AppError> {
    let Some(prev_at) = prev_as_of else { return Ok(None) };
    let since = ledger::expected_at(&mut *tx, account_id, at).await?;
    if prev_source != Some(BalanceSource::Typed.as_str()) && prev_at != at {
        return Ok(since);
    }
    let earlier: Option<(String, i64)> = sqlx::query_as("SELECT check_id, expected_paise FROM balance_checks WHERE account_id = ? AND at = ? ORDER BY created_at DESC, rowid DESC LIMIT 1")
        .bind(account_id)
        .bind(prev_at)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((check_id, expected)) = earlier else { return Ok(since) };
    sqlx::query("DELETE FROM balance_checks WHERE check_id = ?").bind(&check_id).execute(&mut *tx).await?;
    // The moves dated after the earlier figure, up to now.
    let moved = since.map_or(0, |e| e.saturating_sub(prev_base));
    Ok(Some(expected.saturating_add(moved)))
}

/// A typed figure: rupees as typed, through `validate::paise_from_text`, or the old integer paise.
fn typed_paise(text: Option<&str>, paise: Option<i64>) -> Result<Option<i64>, Response> {
    match (text, paise) {
        (Some(t), _) => validate::paise_from_text(t).map(Some).map_err(|msg| invalid_field("balance", msg)),
        (None, Some(p)) => validate::non_negative_amount(p).map(Some).map_err(|msg| invalid_field("balance", msg)),
        (None, None) => Ok(None),
    }
}

/// `Some("1234")` for 3-4 digits, none for blank; a debit card's own digits may follow the
/// account's ("4821, 5310", up to four groups), as the old app allowed.
fn clean_last4(v: Option<&str>) -> Result<Option<String>, Response> {
    let Some(text) = v.map(str::trim).filter(|t| !t.is_empty()) else { return Ok(None) };
    let groups: Vec<&str> = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|g| !g.is_empty()).collect();
    let valid = |g: &&str| (3..=4).contains(&g.len()) && g.chars().all(|c| c.is_ascii_digit());
    if groups.is_empty() || groups.len() > 4 || !groups.iter().all(valid) {
        return Err(invalid_field("last_4_digits", "last_4_digits must be 3 or 4 digits (a few groups may be separated by commas)"));
    }
    Ok(Some(groups.join(", ")))
}

/// A new account (the old body).
#[derive(Debug, Deserialize)]
pub struct NewAccount {
    pub name: String,
    /// bank | fd | rd | cash | wallet
    pub kind: String,
    /// spending | reserve | other (default)
    pub role: Option<String>,
    pub institution: Option<String>,
    pub last_4_digits: Option<String>,
    /// Defaults to locked for an FD or RD.
    pub locked: Option<bool>,
    /// An FD or RD's yearly rate in basis points (informational).
    pub interest_bps: Option<i64>,
    /// `YYYY-MM-DD` (informational).
    pub maturity_date: Option<String>,
    /// payout (default) | renew_principal | renew_all
    pub renewal: Option<String>,
    /// Where a deposit pays out: one of the person's accounts.
    pub payout_account_id: Option<String>,
    /// dates: an RD or FD kept for Dates (its payments come out of the Dates pot).
    pub purpose: Option<String>,
    #[serde(default)]
    pub balance: Option<String>,
    #[serde(default)]
    pub balance_paise: Option<i64>,
    /// The words its texts call it by when they print no digits, comma-separated.
    #[serde(default)]
    pub text_names: Option<String>,
    /// The category its debits take when nothing else names one.
    #[serde(default)]
    pub default_category: Option<String>,
}

/// A text's names and a default category, as typed: names trimmed (blank is none), the category
/// one of the app's.
fn clean_filing(text_names: Option<&str>, default_category: Option<&str>) -> Result<(Option<String>, Option<String>), Response> {
    let names = text_names.map(|n| crate::db::ingest::split_names(n).join(", ")).filter(|n| !n.is_empty());
    if names.as_ref().is_some_and(|n| n.chars().count() > 200) {
        return Err(invalid_field("text_names", "Keep the names under 200 letters."));
    }
    let category = default_category.map(str::trim).filter(|c| !c.is_empty());
    if category.is_some_and(|c| !crate::rules::categories::is_category(c)) {
        return Err(invalid_field("default_category", "default_category must be one of the categories"));
    }
    Ok((names, category.map(str::to_string)))
}

#[derive(Debug, Serialize)]
pub struct NewAccountOut {
    pub account_id: String,
    pub status: bool,
}

/// `POST /api/account/create` (the old path): the account, and when a balance is typed, that
/// figure as its real figure from now (`BalanceSource::Typed`; nothing to check it against yet).
pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<NewAccount>) -> Result<Response, Refused> {
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Ok(invalid_field("name", "Give the account a name (up to 60 letters)."));
    }
    let Some(kind) = Kind::parse(&p.kind) else {
        return Ok(invalid_field("kind", "kind must be bank, fd, rd, cash or wallet"));
    };
    let role = p.role.as_deref().unwrap_or("other");
    let Some(role) = Role::ALL.into_iter().find(|r| r.as_str() == role) else {
        return Ok(invalid_field("role", "role must be spending, reserve or other"));
    };
    // A wallet is spent from beside the spending account, never one side of a transfer.
    if kind == Kind::Wallet && role != Role::Other {
        return Ok(invalid_field("role", "A wallet is neither the spending account nor the reserve: role must be other"));
    }
    let last4 = match clean_last4(p.last_4_digits.as_deref()) {
        Ok(l) => l,
        Err(r) => return Ok(r),
    };
    let renewal = p.renewal.as_deref().unwrap_or("payout");
    if !matches!(renewal, "payout" | "renew_principal" | "renew_all") {
        return Ok(invalid_field("renewal", "renewal must be payout, renew_principal or renew_all"));
    }
    match p.purpose.as_deref() {
        None => {}
        Some("dates") if matches!(kind, Kind::Rd | Kind::Fd) => {}
        Some("dates") => return Ok(invalid_field("purpose", "Only an RD or FD can be kept for Dates")),
        Some(_) => return Ok(invalid_field("purpose", "purpose must be dates")),
    }
    if p.maturity_date.as_deref().is_some_and(|m| crate::rules::dates::parse_ymd(m).is_none()) {
        return Ok(invalid_field("maturity_date", "maturity_date must look like 2027-03-31"));
    }
    if p.interest_bps.is_some_and(|b| !(0..=10_000).contains(&b)) {
        return Ok(invalid_field("interest_bps", "interest_bps must be 0 to 10000"));
    }
    let (text_names, default_category) = match clean_filing(p.text_names.as_deref(), p.default_category.as_deref()) {
        Ok(f) => f,
        Err(r) => return Ok(r),
    };
    let balance = match typed_paise(p.balance.as_deref(), p.balance_paise) {
        Ok(b) => b,
        Err(r) => return Ok(r),
    };
    let locked = p.locked.unwrap_or(matches!(kind, Kind::Fd | Kind::Rd));
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if let Some(payout) = &p.payout_account_id {
        let theirs: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM accounts WHERE account_id = ? AND user_id = ?)").bind(payout).bind(&user_id).fetch_one(&mut *tx).await?;
        if !theirs {
            return Err(bad_request("payout_account_id is not one of your accounts").into());
        }
    }
    let account_id = nanoid::nanoid!();
    let new = Record { digits: last4.clone(), ..Record::new(RecordKind::Account, &account_id, name, 0) };
    guard(&mut tx, &state, &user_id, &new, anyway, "name").await?;
    sqlx::query(
        "INSERT INTO accounts (account_id, user_id, name, kind, role, institution, last_4_digits, locked, interest_bps, maturity_date, renewal, payout_account_id, purpose,
                               text_names, default_category)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
        .bind(&account_id)
        .bind(&user_id)
        .bind(name)
        .bind(kind.as_str())
        .bind(role.as_str())
        .bind(p.institution.as_deref().map(str::trim).filter(|i| !i.is_empty()))
        .bind(last4)
        .bind(locked)
        .bind(p.interest_bps)
        .bind(&p.maturity_date)
        .bind(renewal)
        .bind(&p.payout_account_id)
        .bind(&p.purpose)
        .bind(&text_names)
        .bind(&default_category)
        .execute(&mut *tx)
        .await?;
    if let Some(paise) = balance {
        let now = state.now();
        ledger::set_balance(&mut tx, &account_id, paise, &to_rfc3339(now), BalanceSource::Typed, now).await?;
        let day = local_date(now, state.utc_offset_minutes).to_string();
        ledger::record_snapshot(&mut *tx, &user_id, &account_id, &day, paise, "typed").await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(NewAccountOut { account_id, status: true }).into_response())
}

/// What its texts call an account and the category its debits take (`POST /api/account/update`).
#[derive(Debug, Deserialize)]
pub struct AccountFiling {
    pub account_id: String,
    #[serde(default)]
    pub text_names: Option<String>,
    #[serde(default)]
    pub default_category: Option<String>,
}

/// `POST /api/account/update`: sets an account's text names and default category (none clears
/// them). Rows already filed stay as they are.
pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<AccountFiling>) -> Result<Response, AppError> {
    let (text_names, default_category) = match clean_filing(p.text_names.as_deref(), p.default_category.as_deref()) {
        Ok(f) => f,
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let done = sqlx::query("UPDATE accounts SET text_names = ?, default_category = ? WHERE account_id = ? AND user_id = ?")
        .bind(&text_names)
        .bind(&default_category)
        .bind(&p.account_id)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(not_found("Account not found"));
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(serde_json::json!({ "status": true })).into_response())
}

/// `GET /api/accounts`, a new account and a typed balance, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new().route("/api/accounts", get(list)).route("/api/account/create", post(create)).route("/api/account/update_balance", post(update_balance)).route("/api/account/update", post(update)).with_state(state.clone()),
    )
}

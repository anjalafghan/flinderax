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
    db::{
        ledger::{self, BalanceSource},
        money::{checks, open_plan, settle::lower_undated_for},
    },
    http::{
        auth::{User, protected},
        error::{invalid_field, not_found, AppError},
        money::{begin_write, finish_write},
    },
    rules::money::earmarks::AccountEarmarks,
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
    /// bank_text | statement | typed (estimate: a figure carried over from the old app).
    pub balance_source: Option<String>,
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
                balance_source: row.balance_source.clone(),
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
/// different one records one. Typed again at the same instant (a typo fixed), it replaces that
/// check, still against what joy expected before either. In one write transaction with the
/// settle and the S2-R25 ratchet. Someone else's account is 404; a figure that can't be used 422.
pub async fn update_balance(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<TypedBalance>) -> Result<Response, AppError> {
    let paise = match typed_paise(body.balance.as_deref(), body.balance_paise) {
        Ok(Some(p)) => p,
        Ok(None) => return Ok(invalid_field("balance", "Type the balance.")),
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let owned: Option<Option<String>> = sqlx::query_scalar("SELECT balance_as_of FROM accounts WHERE account_id = ? AND user_id = ?")
        .bind(&body.account_id)
        .bind(&user_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(prev_as_of) = owned else { return Err(not_found("Account not found")) };
    let now = state.now();
    let at = to_rfc3339(now);
    // What joy expected now. Retyped at the same instant, that is what the check made then expected.
    let expected = if prev_as_of.as_deref() == Some(at.as_str()) {
        let same: Option<(String, i64)> = sqlx::query_as("SELECT check_id, expected_paise FROM balance_checks WHERE account_id = ? AND at = ? ORDER BY created_at DESC, rowid DESC LIMIT 1")
            .bind(&body.account_id)
            .bind(&at)
            .fetch_optional(&mut *tx)
            .await?;
        match same {
            Some((check_id, expected)) => {
                sqlx::query("DELETE FROM balance_checks WHERE check_id = ?").bind(&check_id).execute(&mut *tx).await?;
                Some(expected)
            }
            None => None,
        }
    } else {
        ledger::expected_at(&mut tx, &body.account_id, &at).await?
    };
    let Some((account_name, balance_paise)) = ledger::set_balance(&mut tx, &body.account_id, paise, &at, BalanceSource::Typed).await? else {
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

/// A typed figure: rupees as typed, through `validate::paise_from_text`, or the old integer paise.
fn typed_paise(text: Option<&str>, paise: Option<i64>) -> Result<Option<i64>, Response> {
    match (text, paise) {
        (Some(t), _) => validate::paise_from_text(t).map(Some).map_err(|msg| invalid_field("balance", msg)),
        (None, Some(p)) => validate::bounded_amount(p).map(Some).map_err(|msg| invalid_field("balance", msg)),
        (None, None) => Ok(None),
    }
}

/// A new account (the old body, its essentials).
#[derive(Debug, Deserialize)]
pub struct NewAccount {
    pub name: String,
    /// bank | fd | rd | cash
    pub kind: String,
    /// spending | reserve | other (default)
    pub role: Option<String>,
    pub institution: Option<String>,
    pub last_4_digits: Option<String>,
    /// Defaults to locked for an FD or RD.
    pub locked: Option<bool>,
    #[serde(default)]
    pub balance: Option<String>,
    #[serde(default)]
    pub balance_paise: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct NewAccountOut {
    pub account_id: String,
    pub status: bool,
}

/// `POST /api/account/create` (the old path): the account, and when a balance is typed, that
/// figure as its real figure from now (`BalanceSource::Typed`; nothing to check it against yet).
pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<NewAccount>) -> Result<Response, AppError> {
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Ok(invalid_field("name", "Give the account a name (up to 60 letters)."));
    }
    if !matches!(p.kind.as_str(), "bank" | "fd" | "rd" | "cash") {
        return Ok(invalid_field("kind", "kind must be bank, fd, rd or cash"));
    }
    let role = p.role.as_deref().unwrap_or("other");
    if !matches!(role, "spending" | "reserve" | "other") {
        return Ok(invalid_field("role", "role must be spending, reserve or other"));
    }
    let last4 = p.last_4_digits.as_deref().map(str::trim).filter(|d| !d.is_empty());
    if last4.is_some_and(|d| d.len() != 4 || !d.chars().all(|c| c.is_ascii_digit())) {
        return Ok(invalid_field("last_4_digits", "The last 4 digits are four numbers."));
    }
    let balance = match typed_paise(p.balance.as_deref(), p.balance_paise) {
        Ok(b) => b,
        Err(r) => return Ok(r),
    };
    let locked = p.locked.unwrap_or(matches!(p.kind.as_str(), "fd" | "rd"));
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let account_id = nanoid::nanoid!();
    sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, role, institution, last_4_digits, locked) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(&account_id)
        .bind(&user_id)
        .bind(name)
        .bind(&p.kind)
        .bind(role)
        .bind(p.institution.as_deref().map(str::trim).filter(|i| !i.is_empty()))
        .bind(last4)
        .bind(locked)
        .execute(&mut *tx)
        .await?;
    if let Some(paise) = balance {
        let now = state.now();
        ledger::set_balance(&mut tx, &account_id, paise, &to_rfc3339(now), BalanceSource::Typed).await?;
        let day = local_date(now, state.utc_offset_minutes).to_string();
        ledger::record_snapshot(&mut *tx, &user_id, &account_id, &day, paise, "typed").await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(NewAccountOut { account_id, status: true }).into_response())
}

/// `GET /api/accounts`, a new account and a typed balance, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new().route("/api/accounts", get(list)).route("/api/account/create", post(create)).route("/api/account/update_balance", post(update_balance)).with_state(state.clone()),
    )
}

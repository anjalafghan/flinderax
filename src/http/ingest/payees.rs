//! Untagged spending by payee (restored for the connector's `money_uncategorized_payees` and
//! `money_categorize_payee`; the old app's `handlers/payees.rs`, grouping in `rules::payees`).
//!
//! * `GET /api/ingest/payees?status=uncategorized&days=365&limit=40` → `PayeeList`.
//! * `POST /api/ingest/payees/categorize {payee, category, remember?, days?}` → `{updated}`: exactly
//!   the rows the list counts (untagged, unlocked debits of that payee in the same `days` window) get
//!   the category (never locked: an automatic fill, so imports may still refine it); `remember`
//!   keeps a rule so the next text or statement line comes in tagged. Office travel is refused (O-5:
//!   older rows never move into it) and so is transfer (an ATM row filed as one moves the cash
//!   wallet, which only a hand correction does).

use axum::{
    Extension, Json,
    extract::{Query, State},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use time::Duration;

use crate::{
    db::{ledger, merchant_rules, money::tap_links},
    http::{
        auth::User,
        error::{AppError, bad_request, invalid_field, not_found},
    },
    rules::{
        alerts::{OFFICE_TRAVEL, normalize},
        dates::parse_ymd_prefix,
        payees::{PayeeList, UntaggedRow, group, payee_key},
    },
    state::AppState,
    validate::{paise_from_text, positive_amount},
};

const DEFAULT_DAYS: i64 = 365;
const MAX_DAYS: i64 = 3650;
const DEFAULT_LIMIT: i64 = 40;
const MAX_LIMIT: i64 = 200;

/// The first day of the window: `days` back (365 by default), the same for the list and the write.
fn since(state: &AppState, days: Option<i64>) -> String {
    (state.today() - Duration::days(days.unwrap_or(DEFAULT_DAYS).clamp(1, MAX_DAYS))).to_string()
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub days: Option<i64>,
    pub limit: Option<i64>,
}

/// `GET /api/ingest/payees`. Locked rows stay untagged on purpose and are left out.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<ListQuery>) -> Result<Json<PayeeList>, AppError> {
    if q.status.as_deref().is_some_and(|s| s != "uncategorized") {
        return Err(bad_request("status must be 'uncategorized'"));
    }
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT) as usize;
    let since = since(&state, q.days);
    let rows: Vec<(String, i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT occurred_on, amount_paise, merchant, raw_text FROM transactions
         WHERE user_id = ? AND direction = 'debit' AND category = 'uncategorized' AND category_locked = 0 AND occurred_on >= ?
         ORDER BY occurred_on DESC, txn_id DESC",
    )
    .bind(&user_id)
    .bind(since)
    .fetch_all(&state.db)
    .await?;
    let rows: Vec<UntaggedRow> = rows.into_iter().map(|(on, paise, merchant, raw)| UntaggedRow { on, paise, merchant, raw }).collect();
    Ok(Json(group(&rows, limit)))
}

#[derive(Deserialize, ts_rs::TS)]
pub struct CategorizePayee {
    pub payee: String,
    pub category: String,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub remember: bool,
    /// The list's window, so the write re-files what was shown (365 by default).
    #[serde(default)]
    #[ts(optional)]
    pub days: Option<i64>,
}

#[derive(Serialize, ts_rs::TS)]
pub struct Categorized {
    pub updated: u64,
}

/// `POST /api/ingest/payees/categorize`: one write that ends with a settle, like a hand correction.
pub async fn categorize(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CategorizePayee>) -> Result<Json<Categorized>, AppError> {
    if !crate::rules::categories::is_category(&p.category) || p.category == "uncategorized" {
        return Err(crate::http::error::unprocessable("unknown category"));
    }
    if p.category == OFFICE_TRAVEL || p.category == "transfer" {
        return Err(bad_request("Office travel and transfers are filed one row at a time, in Transactions."));
    }
    let key = payee_key(Some(&p.payee), None).ok_or_else(|| bad_request("payee is required"))?;
    let (mut tx, _) = crate::http::money::begin_write_settled(&state, &user_id).await?;
    let candidates: Vec<(String, String, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT txn_id, occurred_on, merchant, raw_text FROM transactions
             WHERE user_id = ? AND direction = 'debit' AND category = 'uncategorized' AND category_locked = 0 AND occurred_on >= ?",
        )
        .bind(&user_id)
        .bind(since(&state, p.days))
            .fetch_all(&mut *tx)
            .await?;
    let mut updated = 0u64;
    let mut changed: Vec<(String, String)> = Vec::new();
    for (txn_id, on, merchant, raw) in candidates {
        if payee_key(merchant.as_deref(), raw.as_deref()).as_deref() == Some(key.as_str()) {
            updated += ledger::set_category(&mut *tx, &user_id, &txn_id, &p.category).await?;
            changed.push((txn_id, on));
        }
    }
    if p.remember {
        let pattern = normalize(&p.payee);
        if !pattern.is_empty() {
            merchant_rules::upsert_pattern(&mut *tx, &user_id, &pattern, &p.category, state.now()).await?;
        }
    }
    if !changed.is_empty() {
        // A re-filed row may now be, or no longer be, a tap's (as a hand correction).
        let days = changed.iter().filter_map(|(_, on)| parse_ymd_prefix(on));
        let ids: Vec<String> = changed.iter().map(|(id, _)| id.clone()).collect();
        tap_links::relink_days(&mut tx, &user_id, days, &ids, state.today(), state.utc_offset_minutes, state.now()).await?;
        crate::db::money::settle::lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    }
    crate::http::money::finish_write(&state, &user_id, tx).await?;
    Ok(Json(Categorized { updated }))
}

/// `GET /api/ingest/rules`: the payees joy remembers, so a correction it took too far can be undone.
pub async fn rules(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<merchant_rules::RememberedPayee>>, AppError> {
    Ok(Json(merchant_rules::list(&state.db, &user_id).await?))
}

#[derive(Deserialize, ts_rs::TS)]
pub struct SetPayeeRule {
    pub pattern: String,
    /// A category, or `uncategorized`: ask me each time.
    pub category: String,
    /// Rupees as typed; empty or left out: any amount.
    #[serde(default)]
    #[ts(optional)]
    pub up_to: Option<String>,
}

/// `POST /api/ingest/rules/set`: only payments still to come are filed by it.
pub async fn set_rule(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SetPayeeRule>) -> Result<Response, AppError> {
    if !crate::rules::categories::is_category(&p.category) {
        return Ok(invalid_field("category", "unknown category"));
    }
    let max_paise = match p.up_to.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(|t| paise_from_text(t).and_then(positive_amount)).transpose() {
        Ok(m) => m,
        Err(e) => return Ok(invalid_field("up_to", e)),
    };
    let rule = merchant_rules::RememberedPayee { pattern: p.pattern, category: p.category, max_paise };
    if !merchant_rules::set(&state.db, &user_id, &rule, state.now()).await? {
        return Err(not_found("That payee isn't remembered"));
    }
    Ok(Json(rule).into_response())
}

#[derive(Deserialize)]
pub struct ForgetPayee {
    pub pattern: String,
}

/// `POST /api/ingest/rules/forget`.
pub async fn forget_rule(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<ForgetPayee>) -> Result<Json<super::Done>, AppError> {
    if !merchant_rules::forget(&state.db, &user_id, &p.pattern).await? {
        return Err(not_found("That payee isn't remembered"));
    }
    Ok(Json(super::Done { status: true }))
}

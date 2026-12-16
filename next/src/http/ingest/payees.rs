//! Sort by payee (restore A9, the old `handlers/payees.rs`): `GET /api/ingest/payees` lists the payees
//! behind the last year's uncategorised debits (`rules::payees`), and
//! `POST /api/ingest/payees/categorize` files every one of a payee's listed rows by hand (locked, as a
//! row's own filing is), optionally remembering the payee for the next texts and statements.

use axum::{
    Extension, Json,
    extract::{Query, State},
};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use time::Duration;

use super::{check_category, file_by_hand};
use crate::{
    db::{ledger, merchant_rules, money::tap_links},
    http::{
        auth::User,
        error::{AppError, bad_request},
    },
    rules::{
        alerts::normalize,
        dates::parse_ymd_prefix,
        payees::{self, PayeeList, Uncategorised},
    },
    state::AppState,
};

/// A row as read: id, day, paise, merchant, raw text.
type RowCols = (String, String, i64, Option<String>, Option<String>);

/// How far back the list looks.
const DAYS: i64 = 365;

#[derive(Deserialize)]
pub struct ListQuery {
    pub limit: Option<usize>,
}

/// The rows the list counts: this user's uncategorised, unlocked debits of the last year, newest
/// first, with their ids. A locked row stays uncategorised on purpose.
async fn uncategorised(db: &mut SqliteConnection, state: &AppState, user_id: &str) -> Result<Vec<(String, Uncategorised)>, AppError> {
    let since = (state.today() - Duration::days(DAYS)).to_string();
    let rows: Vec<RowCols> = sqlx::query_as(
        "SELECT txn_id, occurred_on, amount_paise, merchant, raw_text FROM transactions
         WHERE user_id = ? AND direction = 'debit' AND category = 'uncategorized' AND category_locked = 0 AND occurred_on >= ?
         ORDER BY occurred_on DESC, txn_id DESC",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&mut *db)
    .await?;
    Ok(rows.into_iter().map(|(id, on, amount_paise, merchant, raw)| (id, Uncategorised { on: on.chars().take(10).collect(), amount_paise, merchant, raw })).collect())
}

/// `GET /api/ingest/payees?limit=40`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<ListQuery>) -> Result<Json<PayeeList>, AppError> {
    let mut conn = state.db.acquire().await?;
    let rows: Vec<Uncategorised> = uncategorised(&mut conn, &state, &user_id).await?.into_iter().map(|(_, r)| r).collect();
    Ok(Json(payees::list(&rows, q.limit.unwrap_or(payees::DEFAULT_LIMIT))))
}

#[derive(Deserialize, ts_rs::TS)]
pub struct CategorizePayee {
    /// The payee as the list names it (case and spaces don't matter).
    pub payee: String,
    pub category: String,
    /// Also keep a rule, so the payee's next texts and statement lines come in filed.
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub remember: bool,
}

#[derive(Serialize, ts_rs::TS)]
pub struct Categorized {
    /// How many rows were filed.
    pub updated: u64,
}

/// `POST /api/ingest/payees/categorize`: one write, settled like a row's own filing.
pub async fn categorize(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CategorizePayee>) -> Result<Json<Categorized>, AppError> {
    check_category(&p.category)?;
    if p.category == "uncategorized" {
        return Err(bad_request("Pick a category to file them under."));
    }
    let key = payees::payee_key(Some(p.payee.as_str()), None).ok_or_else(|| bad_request("payee is required"))?;
    let (mut tx, _) = crate::http::money::begin_write_settled(&state, &user_id).await?;
    let mut ids = Vec::new();
    for (id, r) in uncategorised(&mut tx, &state, &user_id).await? {
        if payees::payee_key(r.merchant.as_deref(), r.raw.as_deref()).as_deref() != Some(key.as_str()) {
            continue;
        }
        let Some(current) = ledger::load_txn(&mut *tx, &user_id, &id).await? else { continue };
        file_by_hand(&mut tx, &state, &user_id, &current, &p.category, current.merchant.as_deref()).await?;
        ids.push((id, r.on));
    }
    if p.remember {
        let pattern = normalize(&p.payee);
        if !pattern.is_empty() {
            merchant_rules::upsert_pattern(&mut *tx, &user_id, &pattern, &p.category, state.now()).await?;
        }
    }
    if !ids.is_empty() {
        let days = ids.iter().filter_map(|(_, on)| parse_ymd_prefix(on));
        let txn_ids: Vec<String> = ids.iter().map(|(id, _)| id.clone()).collect();
        tap_links::relink_days(&mut tx, &user_id, days, &txn_ids, state.today(), state.utc_offset_minutes, state.now()).await?;
        crate::db::money::settle::lower_undated_for(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
    }
    crate::http::money::finish_write(&state, &user_id, tx).await?;
    Ok(Json(Categorized { updated: ids.len() as u64 }))
}

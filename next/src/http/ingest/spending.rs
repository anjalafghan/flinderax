//! `GET /api/ingest/spending` (restore A7): Money › Spending's breakdown, summed by
//! `rules::spending_breakdown` from the user's transactions. Reads only.

use axum::{Extension, Json, extract::State};
use time::{Date, Duration};

use crate::{
    db::money::commitments::load_incomes,
    http::{auth::User, error::AppError},
    rules::{
        dates::{month_index, month_key_of_index, parse_ymd_prefix},
        money::period::Period,
        narration,
        spending_breakdown::{MONTHS, Row, SpendingBreakdown, breakdown},
    },
    state::AppState,
};

/// A row as read: day, direction, paise, category, merchant, raw text.
type RowCols = (String, String, i64, String, Option<String>, Option<String>);

fn first_of(idx: i32) -> Option<Date> {
    parse_ymd_prefix(&format!("{}-01", month_key_of_index(idx)))
}

pub async fn get(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<SpendingBreakdown>, AppError> {
    let today = state.today();
    let mut conn = state.db.acquire().await?;
    let incomes: Vec<_> = load_incomes(&mut conn, &user_id).await?.into_iter().map(|(_, i)| i).collect();
    // This pay period; with no pay set up yet, the calendar month.
    let (start, until) = if incomes.is_empty() {
        let now = month_index(today);
        (first_of(now).unwrap_or(today), first_of(now + 1).unwrap_or(today + Duration::days(31)))
    } else {
        let p = Period::of(today, &incomes);
        (p.start, p.payday1)
    };
    let since = first_of(month_index(today) - MONTHS + 1).unwrap_or(today).min(start);
    let rows: Vec<RowCols> = sqlx::query_as(
        "SELECT occurred_on, direction, amount_paise, category, merchant, raw_text FROM transactions
         WHERE user_id = ? AND occurred_on >= ? ORDER BY occurred_on DESC, txn_id DESC",
    )
    .bind(&user_id)
    .bind(since.to_string())
    .fetch_all(&mut *conn)
    .await?;
    let rows: Vec<Row> = rows
        .into_iter()
        .filter_map(|(on, direction, amount_paise, category, merchant, raw)| {
            let payee = merchant.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).or_else(|| raw.and_then(|r| narration::parse(&r).payee));
            Some(Row { on: parse_ymd_prefix(&on)?, debit: direction == "debit", amount_paise, category, payee })
        })
        .collect();
    Ok(Json(breakdown(&rows, start, until, today)))
}

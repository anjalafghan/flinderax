//! `GET /api/ingest/spending` (restore A7): Money › Spending's breakdown, summed by
//! `rules::spending_breakdown`. "Spent" and its categories are the plan's own spending for this pay
//! period plus what went on office travel (`rules::money::spending::shown_spent`, S7-T1), so they
//! never disagree with the allowance;
//! payees and the six months read the user's transactions (so the page calls those bars "Money
//! out", not "Spent"). Reads (settling first, as every plan read).

use axum::{Extension, Json, extract::State};
use time::Date;

use crate::{
    db::money::open_plan,
    http::{auth::User, error::AppError},
    rules::{
        dates::{month_index, month_key_of_index, parse_ymd_prefix},
        money::spending::shown_spent,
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
    let mut planned = open_plan(&state, &user_id).await?;
    // The plan's pay period (with no pay set up yet, 30 days from today: `pay_period`).
    let (start, until) = (planned.plan.period.start, planned.plan.period.until);
    let (spent_paise, spent) = shown_spent(&planned.input, &planned.plan.spending, start, planned.input.today);
    let since = first_of(month_index(today) - MONTHS + 1).unwrap_or(today).min(start);
    let rows: Vec<RowCols> = sqlx::query_as(
        "SELECT occurred_on, direction, amount_paise, category, merchant, raw_text FROM transactions
         WHERE user_id = ? AND occurred_on >= ? ORDER BY occurred_on DESC, txn_id DESC",
    )
    .bind(&user_id)
    .bind(since.to_string())
    .fetch_all(&mut *planned.tx)
    .await?;
    planned.tx.commit().await?;
    let rows: Vec<Row> = rows
        .into_iter()
        .filter_map(|(on, direction, amount_paise, category, merchant, raw)| {
            let payee = merchant.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).or_else(|| raw.and_then(|r| narration::parse(&r).payee));
            Some(Row { on: parse_ymd_prefix(&on)?, debit: direction == "debit", amount_paise, category, payee })
        })
        .collect();
    Ok(Json(breakdown(&rows, start, until, today, spent_paise, &spent)))
}

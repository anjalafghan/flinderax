//! `GET /api/ingest/spending` (restore A7): Money › Spending's breakdown, summed by
//! `rules::spending_breakdown`. "Spent" and its categories are the plan's own spending for this pay
//! period plus what went on office travel (`rules::money::spending::shown_spent`, S7-T1), so they
//! never disagree with the allowance;
//! payees and the six months read the user's transactions (so the page calls those bars "Money
//! out", not "Spent"). Reads (settling first, as every plan read).

use axum::{Extension, Json, extract::State};
use time::{Date, Duration};

use crate::{
    db::{money::{cards::local_day_of, load_input_with, open_plan}, review::first_recorded_day},
    http::{auth::User, error::AppError},
    rules::{
        dates::{month_index, month_key_of_index, parse_ymd_prefix},
        money::{input::IncomeIn, period::Period, plan_unforecast, spending::shown_spent},
        narration,
        spending_breakdown::{EARLIER, Earlier, MONTHS, Row, SpendingBreakdown, breakdown, compared},
    },
    state::AppState,
};

/// A row as read: day, direction, paise, category, merchant, raw text.
type RowCols = (String, String, i64, String, Option<String>, Option<String>);

fn first_of(idx: i32) -> Option<Date> {
    parse_ymd_prefix(&format!("{}-01", month_key_of_index(idx)))
}

/// The last periods up to the day this one has got to, newest first: each is the plan as at that day,
/// so "Spent" means what it meant then. One the records don't reach the start of is left out.
async fn earlier(state: &AppState, user_id: &str, incomes: &[IncomeIn], start: Date, today: Date) -> Result<Vec<Earlier>, AppError> {
    // Without pay set up a period is just "from today": there is nothing to compare.
    if incomes.is_empty() {
        return Ok(Vec::new());
    }
    let mut conn = state.db.acquire().await?;
    let mut out = Vec::new();
    let Some(first) = first_recorded_day(&mut conn, user_id).await? else { return Ok(out) };
    let gone = today - start;
    let mut next = start;
    while out.len() < EARLIER {
        let last_day = next - Duration::days(1);
        let from = Period::of(last_day, incomes).start;
        if from >= next || first > from {
            break;
        }
        let by = (from + gone).min(last_day);
        let input = load_input_with(&mut conn, user_id, by, state.utc_offset_minutes, false).await?;
        let (spent_paise, spent) = shown_spent(&input, &plan_unforecast(&input).spending, from, by);
        out.push(Earlier { from, by, spent_paise, spent });
        next = from;
    }
    Ok(out)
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
    let earlier = earlier(&state, &user_id, &planned.input.incomes, start, today).await?;
    let cards_from: Option<String> = sqlx::query_scalar("SELECT MIN(s.created_at) FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id WHERE c.user_id = ?").bind(&user_id).fetch_one(&state.db).await?;
    let cards_from = cards_from.and_then(|at| local_day_of(&at, state.utc_offset_minutes));
    Ok(Json(compared(breakdown(&rows, start, until, today, spent_paise, &spent), &earlier, cards_from)))
}

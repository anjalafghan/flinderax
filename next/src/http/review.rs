//! `GET /api/review/month` (Stage 5): one finished pay period said in money in and out. It reads
//! the money engine's plan as at the period's last day and writes nothing (no settling): only
//! flows are shown, never balances. A person only ever reviews their own money.

use axum::{extract::{Query, State}, routing::get, Extension, Json, Router};
use serde::Deserialize;
use time::{Date, Duration};

use crate::{
    db::{money::{commitments::load_incomes, load_input}, review as store},
    http::{
        auth::{protected, User},
        error::{not_found, unprocessable, AppError},
    },
    rules::{
        money::{calendar::pay_period, plan},
        review::{review, MonthReview},
        dates::{month_key_of, parse_ymd_prefix},
    },
    state::AppState,
};

/// How many finished periods back the walk goes at most.
const MAX_BACK: usize = 240;

#[derive(Deserialize)]
pub struct MonthQuery {
    /// A pay period's first day; the last finished period when left out.
    start: Option<String>,
}

pub async fn month(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<MonthQuery>) -> Result<Json<MonthReview>, AppError> {
    // A read-only transaction: nothing here settles or writes, and it is dropped without a commit.
    let mut tx = state.db.begin().await?;
    let incomes: Vec<_> = load_incomes(&mut tx, &user_id).await?.into_iter().map(|(_, i)| i).collect();
    if incomes.is_empty() {
        return Err(not_found("There is no pay to review a month of yet"));
    }
    let current = pay_period(state.today(), &incomes).start;
    // The finished periods' starts, newest first: each is the period the day before the one after it.
    let mut starts: Vec<Date> = Vec::new();
    let mut at = current;
    while starts.len() < MAX_BACK {
        let before = pay_period(at - Duration::days(1), &incomes).start;
        if before >= at {
            break;
        }
        starts.push(before);
        at = before;
    }
    let asked = match q.start.as_deref() {
        None => None,
        Some(text) => Some(parse_ymd_prefix(text).filter(|_| text.len() == 10).ok_or_else(|| unprocessable("start is a day, YYYY-MM-DD"))?),
    };
    if asked.is_some_and(|d| d >= current) {
        return Err(not_found("That pay period is not finished yet"));
    }
    let i = match asked {
        None => 0,
        Some(d) => starts.iter().position(|s| *s == d).ok_or_else(|| unprocessable("start is not the first day of a pay period"))?,
    };
    let start = *starts.get(i).ok_or_else(|| not_found("There is no finished pay period yet"))?;
    let after = if i == 0 { current } else { starts[i - 1] };
    let end = after - Duration::days(1);
    let first = store::first_recorded_day(&mut tx, &user_id).await?;
    let previous = starts.get(i + 1).copied().filter(|_| first.is_some_and(|f| f <= start - Duration::days(1)));
    let next = (i > 0).then_some(after);

    let input = load_input(&mut tx, &user_id, end, state.utc_offset_minutes).await?;
    let plan = plan(&input);
    let goals = store::goal_steps(&mut tx, &user_id, start, end).await?;
    let mut out = review(&input, &plan, start, end, goals, previous, next);
    // A surprise sealed for this person keeps its cost to itself, as Today keeps its count: the
    // Dates month includes it (so the budget adds up), the review does not show it.
    let sealed = store::sealed_dates_cost(&mut tx, &user_id, &month_key_of(end), state.utc_offset_minutes).await?;
    if sealed > 0 {
        out.dates_spent_paise = out.dates_spent_paise.map(|s| s.saturating_sub(sealed).max(0));
    }
    Ok(Json(out))
}

/// The review route, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/review/month", get(month)).with_state(state.clone()))
}

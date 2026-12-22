//! `GET /api/bills?from&to` (or the old caller's `?days=`): every fixed payment, card bill and
//! planned date due in `[from, to)`, soonest first, from the engine's own calendar
//! (`rules::money::bills::calendar`) over the settled input (`plan_for`). With neither, the next 30
//! days from today; `from` alone runs 30 days; `to` alone starts today. A window is at most
//! [`MAX_DAYS`] long. Bad values answer 422 (S2-R27).
//!
//! The old body (`{bills, total_paise, sinking_funds}`) is not ported: the new shape is the list
//! (R2), each bill with what is already covered.
//!
//! `GET /api/bills/overview`: the Bills page's figures for the next 30 days (tiles, weeks, saving
//! up), worked out by `rules::money::bills::overview`.
//!
//! `GET /api/bills/soon`: what leaves in the next two weeks and what the bank has not shown leaving
//! (`rules::money::soon`), for the top of Spending.
//!
//! Repeating payments that are not fixed payments yet (the old suggestions, restored):
//! * `GET /api/bills/suggestions` → `{spotted, dismissed}` (`rules::money::recurring`).
//! * `POST /api/bills/suggestions/add {merchant}`: the spotted one becomes a fixed payment, as the
//!   rules say (`Recurring::as_payment`: its category, and its card when the card charged it every
//!   month); 404 when nothing by that name is spotted any more, 422 when it must be added by hand.
//! * `POST /api/bills/suggestions/dismiss {merchant}`: "not a subscription", never offered again.
//! * `POST /api/bills/suggestions/restore`: brings every dismissed one back.

use axum::{
    extract::{Query, State},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use super::{duplicates::Anyway, plan::{save_commitment, with_field, CommitmentPayload, IdOut}};
use crate::{
    db::money::{plan_for, recurring},
    http::{
        auth::User,
        error::{bad_request, not_found, unprocessable, AppError},
    },
    rules::{
        dates::parse_ymd,
        money::{
            bills::{calendar, overview as bills_overview, Bill, BillsOverview},
            recurring::Recurring,
            soon::{soon as soon_bills, Soon},
        },
    },
    state::AppState,
};

/// The longest window one request may ask for (a bit over a year, for yearly bills).
pub const MAX_DAYS: i64 = 400;
const DEFAULT_DAYS: i64 = 30;

#[derive(Deserialize)]
pub struct BillsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    /// The old caller's window: this many days from today.
    pub days: Option<i64>,
}

/// The window `[from, to)` a query asks for, from `today`.
pub fn window(q: &BillsQuery, today: Date) -> Result<(Date, Date), AppError> {
    let day = |s: &Option<String>, name: &str| -> Result<Option<Date>, AppError> {
        s.as_deref().filter(|s| !s.is_empty()).map(|s| parse_ymd(s).ok_or_else(|| unprocessable(format!("{name} must look like 2026-10-01")))).transpose()
    };
    let (from, to) = (day(&q.from, "from")?, day(&q.to, "to")?);
    if let Some(days) = q.days {
        if from.is_some() || to.is_some() {
            return Err(unprocessable("Ask for days, or from and to, not both"));
        }
        if !(1..=MAX_DAYS).contains(&days) {
            return Err(unprocessable(format!("days must be between 1 and {MAX_DAYS}")));
        }
        return Ok((today, today + Duration::days(days)));
    }
    let from = from.unwrap_or(today);
    let to = to.unwrap_or(from + Duration::days(DEFAULT_DAYS));
    if to <= from {
        return Err(unprocessable("to must be after from"));
    }
    if (to - from).whole_days() > MAX_DAYS {
        return Err(unprocessable(format!("Ask for at most {MAX_DAYS} days at a time")));
    }
    Ok((from, to))
}

/// `GET /api/bills`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<BillsQuery>) -> Result<Json<Vec<Bill>>, AppError> {
    let (from, to) = window(&q, state.today())?;
    let (input, _) = plan_for(&state, &user_id).await?;
    Ok(Json(calendar(&input, from, to)))
}

/// `GET /api/bills/overview`: the Bills page's figures (`rules::money::bills::overview`).
pub async fn overview(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<BillsOverview>, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    Ok(Json(bills_overview(&input, &plan.budget)))
}

/// `GET /api/bills/soon`.
pub async fn soon(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<Soon>>, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    Ok(Json(soon_bills(&input, &plan.fixed, plan.period.start, plan.period.until)))
}

/// Repeating payments that could be fixed payments.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct Suggestions {
    /// Biggest first.
    pub spotted: Vec<Recurring>,
    /// How many were said to be "not a subscription" (what restore brings back).
    pub dismissed: i64,
}

/// `GET /api/bills/suggestions`.
pub async fn suggestions(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Suggestions>, AppError> {
    let mut conn = state.db.acquire().await?;
    let spotted = recurring::spotted(&mut conn, &user_id, state.today()).await?;
    Ok(Json(Suggestions { spotted, dismissed: recurring::dismissed_count(&mut conn, &user_id).await? }))
}

#[derive(Deserialize)]
pub struct MerchantPayload {
    pub merchant: String,
}

/// `POST /api/bills/suggestions/add`.
pub async fn add_suggestion(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<MerchantPayload>) -> Result<Json<IdOut>, Response> {
    let found = {
        let mut conn = state.db.acquire().await.map_err(|e| AppError::from(e).into_response())?;
        recurring::spotted(&mut conn, &user_id, state.today()).await.map_err(|e| AppError::from(e).into_response())?.into_iter().find(|r| r.merchant == p.merchant)
    };
    let r = found.ok_or_else(|| not_found("Nothing repeating by that name is spotted").into_response())?;
    let n = r.as_payment().ok_or_else(|| unprocessable(r.by_hand.clone().unwrap_or_default()).into_response())?;
    let body = CommitmentPayload {
        label: n.label,
        amount_paise: Some(n.amount_paise),
        day_of_month: n.day_of_month,
        category: Some(n.category),
        bucket: Some(n.bucket.into()),
        frequency: Some(n.frequency.into()),
        due_month: n.due_month,
        // Paid by the card it was charged to: its swipes pay it down, never counted twice (S6-R1).
        card_id: n.card_id,
        ..CommitmentPayload::default()
    };
    let id = nanoid::nanoid!();
    save_commitment(&state, &user_id, &body, &id, true, anyway).await.map_err(with_field)?;
    Ok(Json(IdOut { id, status: true }))
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

/// `POST /api/bills/suggestions/dismiss`.
pub async fn dismiss(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<MerchantPayload>) -> Result<Json<Done>, AppError> {
    let mut conn = state.db.acquire().await?;
    if !recurring::dismiss(&mut conn, &user_id, &p.merchant, state.now()).await? {
        return Err(bad_request("merchant is required"));
    }
    Ok(Json(Done { status: true }))
}

#[derive(Serialize)]
pub struct Restored {
    pub status: bool,
    pub restored: u64,
}

/// `POST /api/bills/suggestions/restore`.
pub async fn restore(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Restored>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(Restored { status: true, restored: recurring::restore(&mut conn, &user_id).await? }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn q(from: Option<&str>, to: Option<&str>, days: Option<i64>) -> BillsQuery {
        BillsQuery { from: from.map(Into::into), to: to.map(Into::into), days }
    }

    #[test]
    fn the_window_defaults_to_thirty_days_from_today() {
        let today = date!(2026 - 10 - 05);
        let ok = |b: BillsQuery| window(&b, today).unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(ok(q(None, None, None)), (today, date!(2026 - 11 - 04)));
        assert_eq!(ok(q(None, None, Some(7))), (today, date!(2026 - 10 - 12)));
        assert_eq!(ok(q(Some("2026-12-01"), None, None)), (date!(2026 - 12 - 01), date!(2026 - 12 - 31)));
        assert_eq!(ok(q(None, Some("2026-10-06"), None)), (today, date!(2026 - 10 - 06)));
        assert_eq!(ok(q(Some("2026-10-01"), Some("2027-11-05"), None)), (date!(2026 - 10 - 01), date!(2027 - 11 - 05)));
        for bad in [q(None, Some("2026-10-05"), None), q(Some("2026-10-01"), Some("2027-11-06"), None), q(None, None, Some(401)), q(Some("2026-10-01"), None, Some(3)), q(Some("1 Oct"), None, None)] {
            assert_eq!(window(&bad, today).err().map(|e| e.0.as_u16()), Some(422));
        }
    }
}

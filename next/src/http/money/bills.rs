//! `GET /api/bills?from&to` (or the old caller's `?days=`): every fixed payment, card bill and
//! planned date due in `[from, to)`, soonest first, from the engine's own calendar
//! (`rules::money::bills::calendar`) over the settled input (`plan_for`). With neither, the next 30
//! days from today; `from` alone runs 30 days; `to` alone starts today. A window is at most
//! [`MAX_DAYS`] long. Bad values answer 422 (S2-R27).
//!
//! The old body (`{bills, total_paise, sinking_funds}`) and the repeating-payment suggestions are
//! not ported: the new shape is the list (R2), each bill with what is already covered.

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use serde::Deserialize;
use time::{Date, Duration};

use crate::{
    db::money::plan_for,
    http::{
        auth::User,
        error::{unprocessable, AppError},
    },
    rules::{
        dates::parse_ymd,
        money::bills::{calendar, Bill},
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

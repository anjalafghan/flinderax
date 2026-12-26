//! `GET /api/today` (Stage 5): what Today says besides the plan itself: the alerts, the week's ticks
//! and the life line, in fixed copy built by `rules::today`. One `plan_for`, then the two counts the
//! plan does not hold (unread bank texts, dates to confirm), each exactly what its own route lists
//! for the caller, so a partner's sealed surprise is counted as that partner's list counts it.
//! Only cash-backed rewards are offered here.

use axum::{extract::State, routing::get, Extension, Json, Router};

use crate::{
    db::{ingest as store, money::plan_for},
    http::{
        auth::{protected, User},
        error::AppError,
    },
    jar::pending::pending,
    rules::{
        money::Plan,
        today::{alerts, life_line, week_brief, AlertCounts, GapIn, LifeIn, TodayOut},
    },
    state::AppState,
};

/// The accounts short of their earmarks. The reserve says what the savings pot says (and is left
/// out when that is nothing); any other account says its own gap.
fn gaps(plan: &Plan) -> Vec<GapIn> {
    let savings = &plan.pots.savings;
    plan.accounts
        .iter()
        .filter_map(|a| {
            let reserve = savings.account_id.as_deref() == Some(a.account_id.as_str());
            // The reserve can be short with no earmark gap (goal money it dipped), so it needs none.
            let short_paise = if reserve { savings.short_paise } else { a.gap.as_ref()?.paise };
            (short_paise > 0).then(|| GapIn {
                account_id: a.account_id.clone(),
                name: a.name.clone(),
                short_paise,
                reserve,
                back_on_track_by: savings.back_on_track_by.filter(|_| reserve).map(|d| format!("{:04}-{:02}", d.year(), u8::from(d.month()))),
                no_refill_goal: reserve.then(|| savings.no_refill_goal.clone()).flatten(),
            })
        })
        .collect()
}

pub async fn today(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<TodayOut>, AppError> {
    let (_, plan) = plan_for(&state, &user_id).await?;
    let texts = store::unrecognized(&state.db, &user_id, state.now()).await?.len();
    // A surprise sealed for this person is not theirs to confirm yet: it is left out of the count.
    let did_it_happen = pending(&state.db, &user_id, state.today(), state.utc_offset_minutes).await?.iter().filter(|d| !d.sealed).count();
    let duplicates = crate::http::money::duplicates::found(&mut *state.db.acquire().await?, &state, &user_id).await?.len();
    let reserve_name = plan.accounts.iter().find(|a| Some(a.account_id.as_str()) == plan.pots.savings.account_id.as_deref()).map_or_else(|| "Savings".to_string(), |a| a.name.clone());
    let counts = AlertCounts {
        gaps: gaps(&plan),
        questions: plan.questions.iter().filter(|q| q.answered_paise < q.amount_paise).count() as i64,
        reserve_name,
        texts: texts as i64,
        did_it_happen: did_it_happen as i64,
        duplicates: duplicates as i64,
    };
    let week = week_brief(&plan.week);
    let ready = (plan.treat_jar.on || plan.treat_jar.balance_paise > 0).then(|| crate::rules::money::treats::available(&plan));
    let life_line = life_line(&LifeIn { met: week.met, ticked: week.ticked, run: week.run, jar_unlocked_paise: ready, catch_ups_due: None });
    Ok(Json(TodayOut { alerts: alerts(&counts), week, treat_jar_paise: ready, people_nudge: None, life_line }))
}

/// The Today route, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(state, Router::new().route("/api/today", get(today)).with_state(state.clone()))
}

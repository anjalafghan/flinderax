use crate::{
    db::money::{open_plan, planning as db},
    http::{
        auth::User,
        error::{AppError, bad_request},
    },
    rules::money::planning::{Flows, Profile, Review, Wealth, deposit, review, snapshot},
    state::AppState,
};
use axum::{Extension, Json, extract::State, http::StatusCode};

#[derive(serde::Serialize, ts_rs::TS)]
pub struct PlanningOut {
    revision: i64,
    profile: Profile,
    review: Review,
    history: Vec<Wealth>,
    deposits: Vec<(String, String)>,
}

pub async fn view(State(s): State<AppState>, Extension((user, _)): User) -> Result<Json<PlanningOut>, AppError> {
    let mut p = open_plan(&s, &user).await?;
    let (revision, profile) = db::load(&mut p.tx, &user).await?;
    let history = db::history(&mut p.tx, &user).await?;
    p.tx.commit().await?;
    let deposits = p
        .input
        .accounts
        .iter()
        .filter(|a| deposit(a))
        .map(|a| (a.id.clone(), a.name.clone()))
        .collect();
    Ok(Json(PlanningOut {
        revision,
        profile,
        review: review(&p.input, &p.plan),
        history,
        deposits,
    }))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save {
    revision: i64,
    profile: Profile,
    flows: Option<Flows>,
    month: Option<String>,
}

pub async fn save(State(s): State<AppState>, Extension((user, _)): User, Json(b): Json<Save>) -> Result<Json<i64>, AppError> {
    let (mut tx, mut p) = super::begin_write_settled(&s, &user).await?;
    if db::load(&mut tx, &user).await?.0 != b.revision {
        return Err(AppError(StatusCode::CONFLICT, "This plan changed. Reload it before saving.".into()));
    }
    b.profile.check(&p.input).map_err(bad_request)?;
    p.input.planning = b.profile;
    let history = db::history(&mut tx, &user).await?;
    let w = snapshot(&p.input, b.flows, &history);
    if b.month.as_ref().is_some_and(|m| *m != w.month) || (w.flows.is_some() && b.month.is_none()) {
        return Err(AppError(
            StatusCode::CONFLICT,
            "A new month has started. Reload before saving.".into(),
        ));
    }
    db::save(&mut tx, &user, &p.input.planning, &w).await?;
    super::finish_write(&s, &user, tx).await?;
    Ok(Json(b.revision + 1))
}

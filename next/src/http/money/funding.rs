//! Monthly contribution decisions reassign allowance only. The ledger owns cash.
use super::{begin_write_settled, finish_write};
use crate::{
    db::money::plan_for,
    http::{
        auth::User,
        error::{AppError, bad_request},
    },
    jar::couple::couple_of,
    rules::{
        dates::month_key_of,
        money::{
            Plan,
            input::{Contribution, PlanInput},
        },
    },
    state::AppState,
};
use axum::{Extension, Json, extract::State, http::StatusCode};

#[derive(serde::Serialize, serde::Deserialize, ts_rs::TS, PartialEq, Debug)]
pub struct Funding {
    pub month: String,
    pub amount_paise: i64,
    pub state: String,
    pub available_paise: i64,
    pub can_front: bool,
}

fn current(i: &PlanInput, p: &Plan) -> Option<Funding> {
    let amount = i.partner.amount;
    let available = p.spending.dates?.left_paise;
    if amount <= 0 {
        return None;
    }
    let state = match i.partner.contribution {
        Contribution::Waiting => "waiting",
        Contribution::Fronted => "fronted",
        Contribution::Received => "received",
    };
    Some(Funding {
        month: month_key_of(i.today),
        amount_paise: amount,
        state: state.into(),
        available_paise: available,
        can_front: state == "waiting" && p.safe_to_spend.paise >= amount && p.spending.personal_left_paise >= amount,
    })
}

pub async fn view(State(state): State<AppState>, Extension((user, _)): User) -> Result<Json<Option<Funding>>, AppError> {
    let (input, plan) = plan_for(&state, &user).await?;
    Ok(Json(current(&input, &plan)))
}

#[derive(serde::Deserialize, ts_rs::TS)]
pub struct Decision {
    pub expected: Funding,
    pub decision: String,
}

pub async fn decide(State(state): State<AppState>, Extension((user, _)): User, Json(body): Json<Decision>) -> Result<Json<Plan>, AppError> {
    let (mut tx, s) = begin_write_settled(&state, &user).await?;
    let now = current(&s.input, &s.plan).ok_or_else(|| bad_request("No contribution due"))?;
    if body.expected != now {
        return Err(AppError(StatusCode::CONFLICT, "Funding changed. Refresh and review it again.".into()));
    }
    match body.decision.as_str() {
        "fronted" if now.can_front => (),
        "received" | "waiting" => (),
        _ => return Err(bad_request("Check your available personal money before fronting this amount")),
    }
    let (couple, _) = couple_of(&mut *tx, &user).await?.ok_or_else(|| bad_request("No shared budget"))?;
    sqlx::query(
        "INSERT INTO dates_funding(user_id,couple_id,month,amount_paise,decision) VALUES (?,?,?,?,?)
        ON CONFLICT(user_id,couple_id,month) DO UPDATE SET decision=excluded.decision,amount_paise=excluded.amount_paise",
    )
    .bind(&user)
    .bind(couple)
    .bind(now.month)
    .bind(now.amount_paise)
    .bind(body.decision)
    .execute(&mut *tx)
    .await?;
    Ok(Json(finish_write(&state, &user, tx).await?))
}

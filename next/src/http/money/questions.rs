//! The reserve's questions: "₹2,450 left Kotak on 8 Dec. What was it?"
//!
//! * `GET /api/money/questions`: every withdrawal still to answer, and those answered in the last
//!   [`QUESTION_DAYS`], each with its answer so far and the choices (want envelopes, need goals,
//!   bills, the spending account it may have gone to; a split is allowed).
//! * `POST /api/money/questions/answer {txn_id, parts}`: answers it (replacing any earlier answer)
//!   and returns the new plan. The draws are worked out from the plan without its old answer, in
//!   one write transaction.
//! * `POST /api/money/questions/clear {txn_id}`: forgets the answer; the goal money comes back.
//!
//! A transaction that is not one of the caller's questions answers 404; parts that can't be taken
//! answer 422 with `field: "parts"`. Both POSTs honour `Idempotency-Key` (the auth layer's).

use axum::{
    Extension, Json,
    extract::State,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use time::Duration;

use crate::{
    db::money::{answers, load_input, load_input_with, open_plan, settled, Mode},
    http::{
        auth::User,
        error::{internal, invalid_field, not_found, AppError},
    },
    rules::money::{
        calendar::short_date,
        earmarks::QuestionOut,
        how::format_inr,
        input::{GoalBucket, PlanInput, Role},
        plan,
        questions::{allocate, held_set_asides, AnswerKind, AnswerPart, AnswerRefusal, QUESTION_DAYS},
        Plan,
    },
    state::AppState,
    time::to_rfc3339,
};

/// Something a part of an answer can name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

/// What an answer may say.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Choices {
    pub kinds: Vec<AnswerKind>,
    /// Want envelopes (a `want` names one).
    pub want_goals: Vec<Choice>,
    /// Need goals (a `need` may name one).
    pub need_goals: Vec<Choice>,
    /// Bills and fixed payments (a `need` may name one; a spread one counts the withdrawal).
    pub bills: Vec<Choice>,
    /// Where "Moved to …" money went.
    pub spending_account: Option<String>,
    /// One withdrawal may be answered in parts.
    pub split: bool,
}

/// One question as the inbox shows it.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct QuestionView {
    #[serde(flatten)]
    pub question: QuestionOut,
    pub account_name: String,
    /// "₹2,450 left Kotak on 8 Dec. What was it?"
    pub text: String,
    /// The answer so far (empty when unanswered).
    pub parts: Vec<AnswerPart>,
    pub choices: Choices,
}

#[derive(Debug, Deserialize)]
pub struct AnswerBody {
    pub txn_id: String,
    pub parts: Vec<AnswerPart>,
}

#[derive(Debug, Deserialize)]
pub struct ClearBody {
    pub txn_id: String,
}

fn choices(input: &PlanInput, plan: &Plan) -> Choices {
    let goals = |b: GoalBucket| plan.budget.goals.iter().filter(|g| g.bucket == b).map(|g| Choice { id: g.id.clone(), name: g.name.clone() }).collect();
    let mut bills: Vec<Choice> = input.commitments.iter().filter(|c| c.active && !c.id.is_empty()).map(|c| Choice { id: c.id.clone(), name: c.label.clone() }).collect();
    bills.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    let spending = input.accounts.iter().find(|a| a.role == Role::Spending && !a.locked).map(|a| a.name.clone());
    Choices { kinds: AnswerKind::ALL.to_vec(), want_goals: goals(GoalBucket::Wants), need_goals: goals(GoalBucket::Needs), bills, spending_account: spending, split: true }
}

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<QuestionView>>, AppError> {
    let mut p = open_plan(&state, &user_id).await?;
    let stored = answers::load_answers(&mut p.tx, &user_id).await?;
    p.tx.commit().await?;
    let (input, plan) = (p.input, p.plan);
    let choices = choices(&input, &plan);
    let since = input.today - Duration::days(QUESTION_DAYS - 1);
    let out = plan
        .questions
        .iter()
        .filter(|q| q.answered_paise < q.amount_paise || q.on >= since)
        .map(|q| {
            let account_name = input.accounts.iter().find(|a| a.id == q.account_id).map_or_else(String::new, |a| a.name.clone());
            QuestionView {
                text: format!("{} left {account_name} on {}. What was it?", format_inr(q.amount_paise), short_date(q.on)),
                parts: stored.iter().find(|a| a.answer.txn_id == q.txn_id).map(|a| a.answer.parts.clone()).unwrap_or_default(),
                account_name,
                question: q.clone(),
                choices: choices.clone(),
            }
        })
        .collect();
    Ok(Json(out))
}

fn refused(r: AnswerRefusal) -> Response {
    invalid_field("parts", r.message())
}

pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<AnswerBody>) -> Result<Response, AppError> {
    let (today, now, offset) = (state.today(), state.now(), state.utc_offset_minutes);
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let s = settled(&mut tx, &user_id, today, now, offset, Mode::Write).await?.ok_or_else(|| internal("settling wrote nothing it was asked to"))?;
    if !s.input.questions.iter().any(|q| q.txn_id == body.txn_id) {
        return Err(not_found("No such question"));
    }
    // The plan without this withdrawal's old answer: what the new one is worked out from.
    let input = load_input_with(&mut tx, &user_id, today, offset, Some(&body.txn_id)).await?;
    let before = plan(&input);
    let q = before.questions.iter().find(|q| q.txn_id == body.txn_id).ok_or_else(|| not_found("No such question"))?;
    let Some(reserve) = before.accounts.iter().find(|a| a.account_id == q.account_id) else { return Err(not_found("No such question")) };
    let bill_known = |id: &str| input.commitments.iter().any(|c| c.id == id && c.active);
    if body.parts.iter().any(|p| p.kind == AnswerKind::Need && p.goal_id.is_none() && p.commitment_id.as_deref().is_some_and(|c| !bill_known(c))) {
        return Ok(refused(AnswerRefusal::NotANeed));
    }
    let draws = match allocate(q, &body.parts, reserve, &before.budget.goals, &held_set_asides(&input, &before, &q.account_id)) {
        Ok(d) => d,
        Err(r) => return Ok(refused(r)),
    };
    answers::write_answer(&mut tx, &user_id, &body.txn_id, q.on, &body.parts, &draws, &to_rfc3339(now)).await?;
    let after = plan(&load_input(&mut tx, &user_id, today, offset).await?);
    tx.commit().await?;
    Ok(Json(after).into_response())
}

pub async fn clear(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<ClearBody>) -> Result<Json<Plan>, AppError> {
    let (today, now, offset) = (state.today(), state.now(), state.utc_offset_minutes);
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let s = settled(&mut tx, &user_id, today, now, offset, Mode::Write).await?.ok_or_else(|| internal("settling wrote nothing it was asked to"))?;
    if !s.input.questions.iter().any(|q| q.txn_id == body.txn_id) {
        return Err(not_found("No such question"));
    }
    if answers::clear_answer(&mut tx, &user_id, &body.txn_id).await? == 0 {
        tx.commit().await?;
        return Ok(Json(s.plan));
    }
    let after = plan(&load_input(&mut tx, &user_id, today, offset).await?);
    tx.commit().await?;
    Ok(Json(after))
}

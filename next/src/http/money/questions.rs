//! The reserve's questions: "₹2,450 left Kotak on 8 Dec. What was it?"
//!
//! * `GET /api/money/questions`: every withdrawal still to answer, and those answered in the last
//!   45 days (`QUESTION_DAYS`), each with its answer so far and the choices (want envelopes, need goals,
//!   bills, the spending account it may have gone to; a split is allowed).
//!   A reserve's gap that no question in the window explains is one more question,
//!   `before:<account>` ("₹X of Kotak money went before 27 Oct without an answer"), one part only.
//! * `POST /api/money/questions/answer {txn_id, parts}`: answers it (replacing any earlier answer;
//!   for money from before, adding to what was said) and returns the new plan. Only the parts are
//!   stored: the plan works out the draws every time (S2-R13).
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

use crate::{
    db::money::{answers, load_input, open_plan, settled, Mode, Settled},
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
        questions::{AnswerKind, AnswerPart},
        replay::{before_account, undated_shortfall, validate, window_start},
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
    let p = open_plan(&state, &user_id).await?;
    p.tx.commit().await?;
    let (input, plan) = (p.input, p.plan);
    let choices = choices(&input, &plan);
    let since = window_start(input.today);
    let out = plan
        .questions
        .iter()
        // Money from before is listed with its answers, so they can be seen and cleared (S2-R17).
        .filter(|q| q.answered_paise < q.amount_paise || q.on >= since || before_account(&q.txn_id).is_some())
        .map(|q| {
            let account_name = input.accounts.iter().find(|a| a.id == q.account_id).map_or_else(String::new, |a| a.name.clone());
            let before = before_account(&q.txn_id).is_some();
            let open = q.amount_paise.saturating_sub(q.answered_paise);
            QuestionView {
                text: if before && open > 0 {
                    format!("{} of {account_name} money went before {} without an answer", format_inr(open), short_date(since))
                } else if before {
                    format!("{} of {account_name} money that went before {} is answered", format_inr(q.answered_paise), short_date(since))
                } else {
                    format!("{} left {account_name} on {}. What was it?", format_inr(q.amount_paise), short_date(q.on))
                },
                parts: input.answers.iter().find(|a| a.txn_id == q.txn_id).map(|a| a.parts.clone()).unwrap_or_default(),
                account_name,
                question: q.clone(),
                choices: Choices { split: !before, ..choices.clone() },
            }
        })
        .collect();
    Ok(Json(out))
}

/// The write transaction an answer or a clear runs in, settled first.
async fn begin(state: &AppState, user_id: &str) -> Result<(sqlx::Transaction<'static, sqlx::Sqlite>, Settled), AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let s = settled(&mut tx, user_id, state.today(), state.now(), state.utc_offset_minutes, Mode::Write)
        .await?
        .ok_or_else(|| internal("settling wrote nothing it was asked to"))?;
    Ok((tx, s))
}

/// The plan after a change, committed.
async fn replanned(state: &AppState, mut tx: sqlx::Transaction<'static, sqlx::Sqlite>, user_id: &str) -> Result<Plan, AppError> {
    let after = plan(&load_input(&mut tx, user_id, state.today(), state.utc_offset_minutes).await?);
    tx.commit().await?;
    Ok(after)
}

pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<AnswerBody>) -> Result<Response, AppError> {
    let (mut tx, s) = begin(&state, &user_id).await?;
    let Some(q) = s.plan.questions.iter().find(|q| q.txn_id == body.txn_id) else { return Err(not_found("No such question")) };
    // Money from before is answered for what is still open of it, and only while some is.
    let open = QuestionOut { amount_paise: q.amount_paise.saturating_sub(q.answered_paise), answered_paise: 0, ..q.clone() };
    let before = before_account(&q.txn_id);
    if before.is_some() && open.amount_paise == 0 {
        return Err(not_found("No such question"));
    }
    // The draws are the plan's to work out (S2-R13): here only whether the parts can answer it.
    if let Err(r) = validate(&s.input, &s.plan, if before.is_some() { &open } else { q }, &body.parts) {
        return Ok(invalid_field("parts", r.message()));
    }
    let now = to_rfc3339(state.now());
    match before {
        Some(account_id) => {
            let undated = undated_shortfall(&s.input, account_id);
            answers::add_before_answer(&mut tx, &user_id, account_id, window_start(s.input.today), undated, &body.parts, &now).await?
        }
        None => answers::write_answer(&mut tx, &user_id, &body.txn_id, &body.parts, &now).await?,
    }
    Ok(Json(replanned(&state, tx, &user_id).await?).into_response())
}

pub async fn clear(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<ClearBody>) -> Result<Json<Plan>, AppError> {
    let (mut tx, s) = begin(&state, &user_id).await?;
    let cleared = match before_account(&body.txn_id) {
        // Money from before can be cleared once it is all answered, while no question is left.
        Some(account_id) if s.input.accounts.iter().any(|a| a.id == account_id && a.role == Role::Reserve) => {
            answers::clear_before_answers(&mut tx, &user_id, account_id).await?
        }
        None if s.input.questions.iter().any(|q| q.txn_id == body.txn_id) => answers::clear_answer(&mut tx, &user_id, &body.txn_id).await?,
        _ => return Err(not_found("No such question")),
    };
    if cleared == 0 {
        tx.commit().await?;
        return Ok(Json(s.plan));
    }
    Ok(Json(replanned(&state, tx, &user_id).await?))
}

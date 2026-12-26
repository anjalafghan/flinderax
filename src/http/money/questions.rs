//! The reserve's questions: "₹2,380 left Kotak on 8 Dec. What was it?"
//!
//! * `GET /api/money/questions`: every withdrawal still to answer, and those answered in the last
//!   45 days (`QUESTION_DAYS`), each with its answer so far and the picker: the pots it may be
//!   answered from (want envelopes, need goals, bills, the spending account it may have gone to; a
//!   split), ready to show. The raw choices it is made from stay here.
//!   A reserve's gap that no question in the window explains is one more question,
//!   `before:<account>` ("₹X of Kotak money went before 27 Oct without an answer"), one part only.
//! * `POST /api/money/questions/answer {txn_id, parts, dates?}`: answers it (replacing any earlier
//!   answer; for money from before, adding to what was said) and returns the new plan. Only the
//!   parts are stored: the plan works out the draws every time (S2-R13). `dates: true` ("Dates",
//!   O-4) takes `want_from_savings` parts only and files the row under Dates unless it is locked;
//!   any other answer puts back the category that filing replaced (Minor 1). `myself` ("Just
//!   spending", S5-R1) is offered for a withdrawal, never for money from before.
//! * `POST /api/money/questions/split/tally {txn_id, amounts}`: the split's running total as typed
//!   (placed, left to place, the first part it can't read); writes nothing.
//! * `POST /api/money/questions/clear {txn_id}`: forgets the answer; the goal money comes back, and
//!   a Dates filing is undone (the row unlocked and still Dates).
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
    db::money::{answers, open_plan},
    http::{
        auth::User,
        error::{invalid_field, not_found, AppError},
        money::{begin_write_settled, finish_write},
    },
    rules::money::{
        calendar::short_date,
        earmarks::QuestionOut,
        how::format_inr,
        input::{GoalBucket, PlanInput, Role},
        picker::{self, PickerPot, PotChoice, SaidPart, SplitPart},
        questions::{self, AnswerKind, AnswerPart, SplitTally},
        replay::{before_account, undated_shortfall, validate, window_start},
        Plan,
    },
    state::AppState,
    time::to_rfc3339,
};

use crate::rules::money::picker::{Choice, Choices};

/// One question as the inbox shows it.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct QuestionView {
    #[serde(flatten)]
    pub question: QuestionOut,
    pub account_name: String,
    /// What is still to answer of it: the amount less what is answered (never below zero).
    pub due_paise: i64,
    /// "₹2,380 left Kotak on 8 Dec. What was it?"
    pub text: String,
    /// The answer so far (empty when unanswered).
    pub parts: Vec<AnswerPart>,
    /// An answer is stored but no longer fits (after an undo, S3-R19 Minor A): the question is open
    /// again, with the earlier parts to start from.
    pub reopened: bool,
    /// The bank row's category ("dates" once it was filed as Dates, O-4); empty for money from before.
    pub category: String,
    /// "What was it?" ready to show (`rules::money::picker`): each pot with its words, how it is
    /// finished, what it names and the exact answer it writes (for what is still due).
    pub picker: Vec<PotChoice>,
    /// The pot to start on: Split for a reopened answer, else the payee's guess (S5-R9).
    pub guess: PickerPot,
    /// The answer so far as split rows, to pre-fill the split.
    pub start: Vec<SplitPart>,
    /// The answer so far in words, part by part ("From savings", "Bought Want A").
    pub said: Vec<SaidPart>,
}

/// One part as sent: its amount as typed in rupees (`amount`, read by `validate::paise_from_text`)
/// or in integer paise (`amount_paise`, as the picker's writes carry it), one of them.
#[derive(Debug, Deserialize, ts_rs::TS)]
pub struct AnswerPartIn {
    pub kind: AnswerKind,
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub amount_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub goal_id: Option<String>,
    #[serde(default)]
    #[ts(optional = nullable)]
    pub commitment_id: Option<String>,
}

impl AnswerPartIn {
    fn read(self) -> Result<AnswerPart, String> {
        let amount_paise = crate::validate::required_amount(self.amount.as_deref(), self.amount_paise, "each part's amount")?;
        Ok(AnswerPart { kind: self.kind, amount_paise, goal_id: self.goal_id, commitment_id: self.commitment_id })
    }
}

#[derive(Debug, Deserialize)]
pub struct AnswerBody {
    pub txn_id: String,
    pub parts: Vec<AnswerPartIn>,
    /// "Dates" (O-4): spent from savings, and the row is filed under Dates (unless its category is
    /// locked) so "Was this one date?" can tie it to the date. Only with `want_from_savings` parts.
    #[serde(default)]
    pub dates: bool,
}

/// [`AnswerBody`] with its amounts read.
struct Answer {
    txn_id: String,
    parts: Vec<AnswerPart>,
    dates: bool,
}

#[derive(Debug, Deserialize)]
pub struct TallyBody {
    pub txn_id: String,
    #[serde(default)]
    pub amounts: Vec<String>,
}

/// `POST /api/money/questions/split/tally {txn_id, amounts}`: the split's running total as typed
/// (`rules::money::questions::split_tally`), against what is still open of the question. Writes
/// nothing; a POST only so the amounts stay out of the URL.
pub async fn split_tally(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<TallyBody>) -> Result<Json<SplitTally>, AppError> {
    let p = open_plan(&state, &user_id).await?;
    p.tx.commit().await?;
    let Some(q) = p.plan.questions.iter().find(|q| q.txn_id == b.txn_id) else { return Err(not_found("No such question")) };
    Ok(Json(questions::split_tally(q.amount_paise.saturating_sub(q.answered_paise), &b.amounts)))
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
    let ids: Vec<&str> = plan.questions.iter().map(|q| q.txn_id.as_str()).collect();
    let categories = row_categories(&state, &user_id, &ids).await?;
    let out = plan
        .questions
        .iter()
        // Money from before is listed with its answers, so they can be seen and cleared (S2-R17).
        .filter(|q| q.answered_paise < q.amount_paise || q.on >= since || before_account(&q.txn_id).is_some())
        .map(|q| {
            let account_name = input.accounts.iter().find(|a| a.id == q.account_id).map_or_else(String::new, |a| a.name.clone());
            let before = before_account(&q.txn_id).is_some();
            let open = q.amount_paise.saturating_sub(q.answered_paise);
            let parts = input.answers.iter().find(|a| a.txn_id == q.txn_id).map(|a| a.parts.clone()).unwrap_or_default();
            // "Just spending" is never money from before (S5-R1, PF M-5); nor is a split.
            let choices = Choices {
                split: !before,
                kinds: choices.kinds.iter().copied().filter(|k| !(before && *k == AnswerKind::Myself)).collect(),
                ..choices.clone()
            };
            let category = categories.iter().find(|(id, _)| *id == q.txn_id).map_or_else(String::new, |(_, c)| c.clone());
            let picker = picker::question_picker(&q.txn_id, open, &choices, before);
            QuestionView {
                guess: picker::question_guess(&picker, !parts.is_empty(), q.merchant.as_deref()),
                start: picker::split_start(&parts),
                said: picker::said(&category, &parts, &choices),
                picker,
                text: if before && open > 0 {
                    format!("{} of {account_name} money went before {} without an answer", format_inr(open), short_date(since))
                } else if before {
                    format!("{} of {account_name} money that went before {} is answered", format_inr(q.answered_paise), short_date(since))
                } else {
                    format!("{} left {account_name} on {}. What was it?", format_inr(q.amount_paise), short_date(q.on))
                },
                parts: parts.clone(),
                reopened: !before && q.answered_paise == 0 && !parts.is_empty(),
                category,
                account_name,
                due_paise: open,
                question: q.clone(),
            }
        })
        .collect();
    Ok(Json(out))
}

/// The categories of the caller's rows among `ids`, in one query (Minor 3).
async fn row_categories(state: &AppState, user_id: &str, ids: &[&str]) -> Result<Vec<(String, String)>, AppError> {
    let ids: Vec<&str> = ids.iter().copied().filter(|id| before_account(id).is_none()).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let list = serde_json::json!(ids).to_string();
    Ok(sqlx::query_as("SELECT txn_id, category FROM transactions WHERE user_id = ? AND txn_id IN (SELECT value FROM json_each(?))")
        .bind(user_id)
        .bind(list)
        .fetch_all(&state.db)
        .await?)
}

/// S2-R48: an answer (and a clear) is a write like any other: it begins settled and ends through
/// `finish_write` (settle again, with the S2-R22 ratchet, then commit), so the plan it returns is
/// the one the next GET shows.
pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<AnswerBody>) -> Result<Response, AppError> {
    // A refusal says which part (review m3): "Part 2: That amount didn't look right."
    let parts = match body.parts.into_iter().enumerate().map(|(i, p)| p.read().map_err(|e| format!("Part {}: {e}", i + 1))).collect::<Result<Vec<_>, _>>() {
        Ok(parts) => parts,
        Err(e) => return Ok(invalid_field("parts", e)),
    };
    let body = Answer { txn_id: body.txn_id, parts, dates: body.dates };
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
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
    if body.dates && (before.is_some() || body.parts.iter().any(|p| p.kind != AnswerKind::WantFromSavings)) {
        return Ok(invalid_field("dates", "Dates is one whole answer: spent from savings"));
    }
    let now = to_rfc3339(state.now());
    match before {
        Some(account_id) => {
            let undated = undated_shortfall(&s.input, account_id);
            answers::add_before_answer(&mut tx, &user_id, account_id, window_start(s.input.today), undated, &body.parts, &now).await?
        }
        None => {
            // Minor 1: a Dates filing is undone by any other answer, and kept by a Dates one.
            let kept = answers::filed_from(&mut tx, &user_id, &body.txn_id).await?;
            let filed_from = if body.dates {
                answers::file_as_dates(&mut tx, &user_id, &body.txn_id, kept).await?
            } else {
                answers::undo_dates_filing(&mut tx, &user_id, &body.txn_id).await?;
                None
            };
            answers::write_answer(&mut tx, &user_id, &body.txn_id, &body.parts, filed_from.as_deref(), &now).await?
        }
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?).into_response())
}

pub async fn clear(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<ClearBody>) -> Result<Json<Plan>, AppError> {
    let (mut tx, s) = begin_write_settled(&state, &user_id).await?;
    let cleared = match before_account(&body.txn_id) {
        // Money from before can be cleared once it is all answered, while no question is left.
        Some(account_id) if s.input.accounts.iter().any(|a| a.id == account_id && a.role == Role::Reserve) => {
            answers::clear_before_answers(&mut tx, &user_id, account_id).await?
        }
        None if s.input.questions.iter().any(|q| q.txn_id == body.txn_id) => {
            // Minor 1: the row goes back to what it was before a Dates answer filed it.
            answers::undo_dates_filing(&mut tx, &user_id, &body.txn_id).await?;
            answers::clear_answer(&mut tx, &user_id, &body.txn_id).await?
        }
        _ => return Err(not_found("No such question")),
    };
    if cleared == 0 {
        tx.commit().await?;
        return Ok(Json(s.plan));
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?))
}

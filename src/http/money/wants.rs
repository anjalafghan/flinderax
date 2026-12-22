//! The Wants section and "Can I afford it?" (Stage 3).
//!
//! * `GET /api/wants` → `WantsOut`: the plan's own Wants section.
//! * `POST /api/wants/{order,monthly,pause,resume,take-back,take-back/cancel,take-back/moved,bought}`:
//!   the body is the matching `WantAction`'s fields (`order` is `reorder`, `take-back/cancel` is
//!   `cancel_take_back`, `take-back/moved` is `moved_back`). A typed amount may come as text instead
//!   (`amount`, `monthly`, `price`, through `validate::paise_from_text`). Each is one write
//!   (F-I10): `begin_write_settled` → `wants::decide` on the settled input and plan → `execute` →
//!   `finish_write`, and answers [`WantsDone`]: the new section and what was done, in a sentence.
//! * `POST /api/wants/take-back/preview {goal_id, amount_paise}` → `TakeBackPreview`; writes nothing.
//! * `POST /api/plan/afford {amount_paise, pay?, when?: "now" | "YYYY-MM", envelope_id?}` →
//!   `AffordAnswer` (the old path the old MCP calls, its old body still parses, S3-18); writes nothing.
//! * `POST /api/wants/afford/apply {ask, steps, name?}`: works the answer out again; steps that
//!   differ answer 409. FitsIf runs its steps (pause, take back to spending) one by one, planning
//!   again in the same transaction between them; FitsLater sets the envelope named (monthly X,
//!   target the price, S3-R24) or makes a new one called `name` that asks X a month.
//!
//! A need, a goal put away, another person's envelope or an unknown id answers 404 (never 403).
//! Every POST honours `Idempotency-Key` (the auth layer's).

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqliteConnection;

use super::{begin_write_settled, duplicates::{guard, Anyway, Refused}, finish_write};
use crate::{
    rules::money::duplicates::{Record, RecordKind},
    db::money::{
        goals::{self as goals_db, GoalWrite},
        plan_for, settled,
        wants::{execute, Exec},
        Mode, Settled,
    },
    http::{
        auth::User,
        error::{internal, invalid_field, not_found, AppError},
    },
    rules::{
        dates::parse_year_month,
        money::{
            afford::{afford as answer, check, AffordAnswer, AffordAsk, AffordRefusal, AffordStep, Pay, StepKind, Verdict, When},
            envelopes::WantsOut,
            input::{GoalBucket, PlanInput},
            wants::{decide, preview as take_back_preview, TakeBackPreview, WantAction, WantRefusal},
            Plan,
        },
    },
    state::AppState,
    validate,
};

/// What a Wants POST answers: the section after it, and what it did.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct WantsDone {
    #[serde(flatten)]
    #[ts(flatten)]
    pub wants: WantsOut,
    /// "Move ₹2,000 from Kotak to HDFC, then say you moved it".
    pub say: String,
}

/// The afford question as the routes take it (the old MCP's `{amount_paise, pay}` still parses).
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct AffordBody {
    #[serde(default)]
    pub amount_paise: Option<i64>,
    /// The price as typed ("30,000"), when `amount_paise` is not given.
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub pay: Pay,
    /// An EMI's processing fee as typed ("199.50"), standing in for `pay.fee_paise`.
    #[serde(default)]
    pub fee: Option<String>,
    /// "now" (the default) or the money month "YYYY-MM".
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub envelope_id: Option<String>,
}

/// `POST /api/wants/afford/apply`.
#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
pub struct AffordApply {
    pub ask: AffordBody,
    /// The steps as shown: they must be what the answer is now.
    pub steps: Vec<AffordStep>,
    /// FitsLater with no envelope named: the new envelope's name.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewBody {
    pub goal_id: String,
    #[serde(default)]
    pub amount_paise: Option<i64>,
    #[serde(default)]
    pub amount: Option<String>,
}

/// A refused action, as its status (and, for a 422, the field).
fn refused(r: &WantRefusal) -> Response {
    match (r.status(), r.field()) {
        (422, Some(field)) => invalid_field(field, r.message()),
        (404, _) => not_found(r.message()).into_response(),
        (409, _) => AppError(StatusCode::CONFLICT, r.message().to_string()).into_response(),
        _ => AppError(StatusCode::UNPROCESSABLE_ENTITY, r.message().to_string()).into_response(),
    }
}

/// `paise_from_text` for a typed amount: `{name}` as text stands in for `{name}_paise`.
fn money_text(body: &mut Value, names: &[&str]) -> Result<(), Response> {
    for name in names {
        let paise = format!("{name}_paise");
        if body.get(&paise).is_none_or(Value::is_null)
            && let Some(text) = body.get(*name).and_then(Value::as_str)
        {
            let v = validate::paise_from_text(text).map_err(|e| invalid_field(&paise, e))?;
            body[&paise] = v.into();
        }
        if let Some(o) = body.as_object_mut() {
            o.remove(*name);
        }
    }
    Ok(())
}

fn exec_of<'a>(state: &AppState, user_id: &'a str) -> Exec<'a> {
    Exec { user_id, today: state.today(), now: state.now(), offset_minutes: state.utc_offset_minutes }
}

/// Decides `action` on the settled state and carries it out in `conn`. `Err` is the answer to give.
async fn act(conn: &mut SqliteConnection, state: &AppState, user_id: &str, s: &Settled, action: &WantAction) -> Result<String, Response> {
    let d = decide(&s.input, &s.plan, action, &mut || nanoid::nanoid!()).map_err(|r| refused(&r))?;
    execute(conn, &exec_of(state, user_id), &d.writes).await.map_err(IntoResponse::into_response)?;
    Ok(d.say)
}

/// One envelope action as one write (F-I10).
pub(crate) async fn run(state: &AppState, user_id: &str, action: &WantAction) -> Result<Response, AppError> {
    let (mut tx, s) = begin_write_settled(state, user_id).await?;
    let say = match act(&mut tx, state, user_id, &s, action).await {
        Ok(say) => say,
        Err(r) => return Ok(r),
    };
    let plan = finish_write(state, user_id, tx).await?;
    Ok(Json(WantsDone { wants: plan.wants, say }).into_response())
}

/// The route's body as the `WantAction` tagged `tag`.
async fn post(state: AppState, user_id: String, tag: &str, mut body: Value) -> Result<Response, AppError> {
    if let Err(r) = money_text(&mut body, &["amount", "monthly", "price"]) {
        return Ok(r);
    }
    let Some(o) = body.as_object_mut() else { return Err(AppError(StatusCode::UNPROCESSABLE_ENTITY, "The body must be an object".into())) };
    o.insert("action".into(), tag.into());
    let action: WantAction = serde_json::from_value(body).map_err(|e| AppError(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    run(&state, &user_id, &action).await
}

/// `GET /api/wants`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<WantsOut>, AppError> {
    Ok(Json(plan_for(&state, &user_id).await?.1.wants))
}

macro_rules! action_route {
    ($name:ident, $tag:literal) => {
        pub async fn $name(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<Value>) -> Result<Response, AppError> {
            post(state, user_id, $tag, body).await
        }
    };
}

action_route!(order, "reorder");
action_route!(monthly, "monthly");
action_route!(pause, "pause");
action_route!(resume, "resume");
action_route!(take_back, "take_back");
action_route!(cancel, "cancel_take_back");
action_route!(moved, "moved_back");
action_route!(bought, "bought");

/// `POST /api/wants/take-back/preview`.
pub async fn preview(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<PreviewBody>) -> Result<Response, AppError> {
    let amount = match (p.amount_paise, p.amount.as_deref()) {
        (Some(a), _) => a,
        (None, Some(text)) => match validate::paise_from_text(text) {
            Ok(a) => a,
            Err(e) => return Ok(invalid_field("amount_paise", e)),
        },
        (None, None) => return Ok(invalid_field("amount_paise", "Say how much")),
    };
    let (input, plan) = plan_for(&state, &user_id).await?;
    Ok(match take_back_preview(&input, &plan, &p.goal_id, amount) {
        Ok(v) => Json::<TakeBackPreview>(v).into_response(),
        Err(r) => refused(&r),
    })
}

/// The ask from a body, or the 422 / 404 it answers: the price above ₹0, the EMI's ranges, `when`
/// a money month, and a named envelope one of the person's (a need is 404, as unknown: never
/// revealed).
fn ask_of(b: &AffordBody, input: &PlanInput) -> Result<AffordAsk, Response> {
    let price = match (b.amount_paise, b.amount.as_deref()) {
        (Some(a), _) => a,
        (None, Some(text)) => validate::paise_from_text(text).map_err(|e| invalid_field("amount_paise", e))?,
        (None, None) => return Err(invalid_field("amount_paise", "Say how much it costs")),
    };
    let when = match b.when.as_deref().map(str::trim) {
        None | Some("" | "now") => When::Now,
        Some(m) => When::Month(parse_year_month(m).ok_or_else(|| invalid_field("when", "when is \"now\" or a month like 2027-03"))?),
    };
    let pay = match (b.pay, b.fee.as_deref().map(str::trim)) {
        (Pay::Emi { months, rate_bps, .. }, Some(text)) if !text.is_empty() => {
            Pay::Emi { months, rate_bps, fee_paise: validate::paise_from_text(text).map_err(|e| invalid_field("fee_paise", e))? }
        }
        (pay, _) => pay,
    };
    let ask = AffordAsk { price_paise: price, when, envelope_id: b.envelope_id.clone(), pay };
    check(&ask).map_err(|r| invalid_field(if r == AffordRefusal::Price { "amount_paise" } else { r.field() }, r.message()))?;
    if let Some(id) = ask.envelope_id.as_deref()
        && !input.goals.iter().any(|g| g.id == id && g.bucket == GoalBucket::Wants)
    {
        return Err(not_found("Envelope not found").into_response());
    }
    Ok(ask)
}

/// `POST /api/plan/afford`.
pub async fn afford(State(state): State<AppState>, Extension((user_id, _)): User, Json(b): Json<AffordBody>) -> Result<Response, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    Ok(match ask_of(&b, &input) {
        Ok(ask) => Json::<AffordAnswer>(answer(&input, &plan, &ask)).into_response(),
        Err(r) => r,
    })
}

/// The settled state again, inside the write (between afford steps).
async fn replan(conn: &mut SqliteConnection, state: &AppState, user_id: &str) -> Result<Settled, AppError> {
    settled(conn, user_id, state.today(), state.now(), state.utc_offset_minutes, Mode::Write).await?.ok_or_else(|| internal("settling refused to write"))
}

fn saved_in(plan: &Plan, id: &str) -> i64 {
    plan.budget.goals.iter().find(|g| g.id == id).map_or(0, |g| g.saved_paise)
}

/// `POST /api/wants/afford/apply`.
pub async fn afford_apply(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(b): Json<AffordApply>) -> Result<Response, Refused> {
    let (mut tx, mut s) = begin_write_settled(&state, &user_id).await?;
    let ask = match ask_of(&b.ask, &s.input) {
        Ok(a) => a,
        Err(r) => return Ok(r),
    };
    let now = answer(&s.input, &s.plan, &ask);
    if now.steps != b.steps {
        return Err(AppError(StatusCode::CONFLICT, "The answer has changed: look again".into()).into());
    }
    let say = match now.verdict {
        Verdict::FitsIf => {
            let mut said = Vec::new();
            for step in &now.steps {
                let action = match step.kind {
                    StepKind::Pause => WantAction::Pause { goal_id: step.goal_id.clone() },
                    StepKind::TakeBack => WantAction::TakeBack {
                        goal_id: step.goal_id.clone(),
                        amount_paise: step.paise,
                        to_spending: true,
                        expect_saved_paise: saved_in(&s.plan, &step.goal_id),
                    },
                };
                match act(&mut tx, &state, &user_id, &s, &action).await {
                    Ok(say) => said.push(say),
                    Err(r) => return Ok(r),
                }
                s = replan(&mut tx, &state, &user_id).await?;
            }
            said.join(". ")
        }
        Verdict::FitsLater => {
            let Some(e) = now.new_envelope.clone() else { return Err(internal("FitsLater without an envelope").into()) };
            match e.goal_id.as_deref() {
                Some(id) => {
                    let writes = [
                        crate::rules::money::wants::WantWrite::SetTarget { goal_id: id.to_string(), target: e.target_paise },
                        crate::rules::money::wants::WantWrite::SetMonthly { goal_id: id.to_string(), monthly: Some(e.monthly_paise) },
                    ];
                    execute(&mut tx, &exec_of(&state, &user_id), &writes).await?;
                    format!("{} saves {} a month", e.name.clone().unwrap_or_default(), crate::rules::money::how::format_inr(e.monthly_paise))
                }
                None => {
                    let Some(name) = b.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).or(e.name.as_deref()) else {
                        return Ok(invalid_field("name", "Give the envelope a name"));
                    };
                    if name.chars().count() > 100 {
                        return Ok(invalid_field("name", "The name is too long"));
                    }
                    let priority = s.input.goals.iter().filter(|g| g.bucket == GoalBucket::Wants).map(|g| g.priority).max().unwrap_or(0) + 1;
                    let by = e.by.to_string();
                    let goal_id = nanoid::nanoid!();
                    let g = GoalWrite {
                        name,
                        kind: "custom",
                        target_paise: e.target_paise,
                        target_date: Some(&by),
                        priority,
                        account_id: None,
                        bucket: "wants",
                        repeat_months: None,
                        hold: "move",
                    };
                    guard(&mut tx, &state, &user_id, &Record::new(RecordKind::Goal, &goal_id, name, e.target_paise), anyway, "name").await?;
                    goals_db::insert_goal(&mut tx, &user_id, &goal_id, &g, state.now()).await?;
                    goals_db::set_monthly(&mut tx, &goal_id, Some(e.monthly_paise)).await?;
                    format!("{name} saves {} a month", crate::rules::money::how::format_inr(e.monthly_paise))
                }
            }
        }
        _ => return Err(AppError(StatusCode::BAD_REQUEST, "Nothing to apply".into()).into()),
    };
    let plan = finish_write(&state, &user_id, tx).await?;
    Ok(Json(WantsDone { wants: plan.wants, say }).into_response())
}

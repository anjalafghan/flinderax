//! Goals (the old `handlers/goals.rs`, same paths and bodies).
//!
//! * `GET /api/goals` → `{goals, reserve}`: the engine's goal plan (`plan_for`, so the figures are
//!   the summary's), each with what its edit form needs and whether it can be skipped, and the
//!   reserve's earmarks.
//! * `POST /api/goals/{create,update}` (a goal), `archive` / `unarchive` / `bought` `{goal_id}`,
//!   `skip {goal_id, skip}`, `contribute {goal_id, amount_paise, note?}`; `GET /api/goals/archived`.
//!
//! Every write runs in one `BEGIN IMMEDIATE` transaction that ends with a settle (goal sync), and
//! honours `Idempotency-Key` (the auth layer's). Goal money is only recorded: no balance moves.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use time::Date;

use super::{begin_write, finish_write};
use crate::{
    db::money::{
        goals::{self as db, ArchivedGoal, GoalWrite},
        moves::account_is_theirs,
        open_plan, plan_for,
    },
    http::{
        auth::User,
        error::{bad_request, invalid_field, not_found, unprocessable, AppError},
    },
    rules::{
        dates::{parse_year_month, parse_ymd_prefix},
        money::{
            calendar::{add_months, clamped},
            earmarks::AccountEarmarks,
            funding::{AccountFunding, GoalFunding},
            funding_ahead::GapRecovery,
            goals::{GoalPlan, GoalStatus},
            input::{GoalBucket, Role},
            wants::{PaidFrom, WantAction},
            Plan,
        },
    },
    state::AppState,
    validate,
};

/// A goal's plan plus what its edit form needs.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct GoalOut {
    #[serde(flatten)]
    #[ts(flatten)]
    pub plan: GoalPlan,
    /// emergency | custom
    pub kind: String,
    pub target_date: Option<String>,
    pub priority: i64,
    /// Comes round again every this many months once bought (a perfume every 4); none = once.
    pub repeat_months: Option<i64>,
    /// move: its money goes to the reserve with the payday move; keep: it stays in the spending
    /// account, set aside there.
    pub hold: String,
    /// It can be skipped (or put back) this pay period: its money has not gone to the reserve yet.
    pub can_skip: bool,
    /// A need that is part of the safety net: the treat line waits for it (Stage 4).
    pub safety_net: bool,
    /// Allocated, funded and awaiting, and when it is projected fully funded (ruling
    /// 2026-12-21-funded-money).
    pub funding: Option<GoalFunding>,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct GoalsOut {
    pub goals: Vec<GoalOut>,
    /// The reserve's earmarks (what it holds for the goals kept there); none without a reserve.
    pub reserve: Option<AccountEarmarks>,
    /// Each account holding goal money: its balance, what it promises, and what of that is backed.
    pub accounts: Vec<AccountFunding>,
    /// How each account's gap can close (none when every promise is backed).
    pub recovery: Vec<GapRecovery>,
    pub summary: GoalsSummary,
}

/// The goals page's summary tiles (the old app's Goals panel).
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct GoalsSummary {
    /// Emergency cover: backed emergency assets in months of essential expenses, in
    /// tenths (42 = 4.2 months). None without a monthly cost.
    pub months_covered_tenths: Option<i64>,
    /// What the active goals count as saved (allocated), and their targets.
    pub saved_paise: i64,
    /// Of `saved_paise`, what is backed by cash once cards and bills are paid first.
    pub funded_paise: i64,
    pub target_paise: i64,
    pub active: i64,
    /// Goal ids in the order they fill: needs by priority, then wants.
    pub fill_order: Vec<String>,
}

/// The summary tiles from the plan's own figures.
fn summary_of(input: &crate::rules::money::input::PlanInput, plan: &Plan) -> GoalsSummary {
    let b = &plan.budget;
    GoalsSummary {
        months_covered_tenths: crate::rules::money::planning::runway(input,plan).months,
        saved_paise: b.goals.iter().map(|g| g.saved_paise).fold(0, i64::saturating_add),
        funded_paise: plan.funding.goals.iter().map(|g| g.funded_paise).fold(0, i64::saturating_add),
        target_paise: b.goals.iter().map(|g| g.target_paise).fold(0, i64::saturating_add),
        active: b.goals.len() as i64,
        // The plan lists them needs first by priority, then wants: the order they fill.
        fill_order: b.goals.iter().map(|g| g.id.clone()).collect(),
    }
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct GoalId {
    pub goal_id: String,
    pub status: bool,
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

const DONE: Json<Done> = Json(Done { status: true });

/// The reserve's name, for words.
fn reserve_name(plan: &Plan) -> String {
    plan.accounts.iter().find(|a| a.role == Role::Reserve).map_or_else(|| "savings".into(), |a| a.name.clone())
}

/// `GET /api/goals`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<GoalsOut>, AppError> {
    let mut p = open_plan(&state, &user_id).await?;
    let meta = db::goal_meta(&mut p.tx, &user_id, &p.plan.period.start.to_string(), None).await?;
    p.tx.commit().await?;
    let goals = p
        .plan
        .budget
        .goals
        .iter()
        .filter_map(|g| {
            let m = meta.iter().find(|m| m.goal_id == g.id)?;
            Some(GoalOut {
                // An envelope pauses any time (after the move its money comes back out, S3-9); a
                // need can be skipped until its money has gone to the reserve, or when kept.
                can_skip: g.status != GoalStatus::Done && (g.bucket == GoalBucket::Wants || m.hold == "keep" || m.moved <= 0),
                plan: g.clone(),
                kind: m.kind.clone(),
                target_date: m.target_date.clone(),
                priority: m.priority,
                repeat_months: m.repeat_months,
                hold: m.hold.clone(),
                safety_net: m.safety_net,
                funding: p.plan.funding.goal(&g.id).cloned(),
            })
        })
        .collect();
    let reserve = p.plan.accounts.iter().find(|a| a.role == Role::Reserve).cloned();
    let summary = summary_of(&p.input, &p.plan);
    let holds_goals = |a: &AccountFunding| p.plan.funding.goals.iter().any(|g| g.account_id.as_deref() == Some(a.account_id.as_str()));
    let accounts = p.plan.funding.accounts.iter().filter(|a| holds_goals(a)).cloned().collect();
    let recovery = p.plan.funding.recovery.clone();
    Ok(Json(GoalsOut { goals, reserve, accounts, recovery, summary }))
}

#[derive(Deserialize, ts_rs::TS)]
pub struct GoalPayload {
    /// Required for update.
    #[ts(optional)]
    pub goal_id: Option<String>,
    pub name: String,
    /// emergency | custom (default)
    #[ts(optional)]
    pub kind: Option<String>,
    /// The target as typed in rupees (read by `validate::paise_from_text`), or the old integer
    /// paise in `target_paise`: one of them.
    #[serde(default)]
    #[ts(optional)]
    pub target: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub target_paise: Option<i64>,
    #[ts(optional)]
    pub target_date: Option<String>,
    #[ts(optional)]
    pub priority: Option<i64>,
    #[ts(optional)]
    pub account_id: Option<String>,
    /// needs (default; from savings by priority) | wants (a monthly amount from spending)
    #[ts(optional)]
    pub bucket: Option<String>,
    /// Comes round again every this many months once bought (1-24); none = once.
    #[serde(default)]
    #[ts(optional)]
    pub repeat_months: Option<i64>,
    /// move (default): to the reserve with the payday move | keep: stays in the spending account.
    #[serde(default)]
    #[ts(optional)]
    pub hold: Option<String>,
    /// A want's set monthly amount, 0 up to its target (F-I8); none follows its date. Needs have none.
    #[serde(default)]
    #[ts(optional)]
    pub monthly_paise: Option<i64>,
    /// A need that is part of the safety net (F-I15); a want can't be. None leaves it as it is.
    #[serde(default)]
    #[ts(optional)]
    pub safety_net: Option<bool>,
}

/// The target typed (or sent in paise), more than ₹0; a 422 naming `target`.
fn target_of(p: &GoalPayload) -> Result<i64, Response> {
    validate::required_amount(p.target.as_deref(), p.target_paise, "the target")
        .and_then(validate::positive_amount)
        .map_err(|e| invalid_field("target", format!("The target: {e}")))
}

/// The old checks, each a 422.
fn check(p: &GoalPayload, target_paise: i64) -> Result<GoalBucket, AppError> {
    if p.name.trim().is_empty() {
        return Err(unprocessable("Give the goal a name"));
    }
    if p.kind.as_deref().is_some_and(|k| !matches!(k, "emergency" | "custom")) {
        return Err(unprocessable("kind must be emergency or custom"));
    }
    let dated = p.target_date.as_deref().filter(|d| !d.is_empty());
    if let Some(d) = dated {
        parse_ymd_prefix(d).ok_or_else(|| unprocessable("target_date must look like 2027-04-01"))?;
    }
    if p.repeat_months.is_some_and(|m| !(1..=24).contains(&m)) {
        return Err(unprocessable("A goal can come round every 1 to 24 months"));
    }
    if p.repeat_months.is_some() && dated.is_none() {
        return Err(unprocessable("Say when it is next due: a goal that comes round again needs a date"));
    }
    if p.hold.as_deref().is_some_and(|h| !matches!(h, "move" | "keep")) {
        return Err(unprocessable("hold must be move or keep"));
    }
    if p.priority.is_some_and(|n| !(0..=1000).contains(&n)) {
        return Err(unprocessable("priority must be between 0 and 1000"));
    }
    let bucket = p.bucket.as_deref().map_or(Ok(GoalBucket::Needs), |b| GoalBucket::parse(b).ok_or_else(|| unprocessable("bucket must be needs or wants")))?;
    if let Some(m) = p.monthly_paise {
        if bucket != GoalBucket::Wants {
            return Err(unprocessable("Only a want takes a set monthly amount"));
        }
        if !(0..=target_paise).contains(&m) {
            return Err(unprocessable("A month's amount is from ₹0 up to what it is for"));
        }
    }
    if bucket == GoalBucket::Wants && p.safety_net == Some(true) {
        return Err(unprocessable("Only a need can be part of the safety net"));
    }
    match bucket {
        GoalBucket::Wants if p.kind.as_deref() == Some("emergency") => Err(unprocessable("An emergency fund is a need")),
        GoalBucket::Wants if dated.is_none() => Err(unprocessable("Say when you want it: a want is saved for month by month until then")),
        b => Ok(b),
    }
}

/// Checks `p` and the account it names, then writes it in a write transaction.
async fn save(state: &AppState, user_id: &str, p: &GoalPayload, goal_id: &str, create: bool) -> Result<(), Response> {
    let target_paise = target_of(p)?;
    save_checked(state, user_id, p, target_paise, goal_id, create).await.map_err(IntoResponse::into_response)
}

async fn save_checked(state: &AppState, user_id: &str, p: &GoalPayload, target_paise: i64, goal_id: &str, create: bool) -> Result<(), AppError> {
    let bucket = match check(p, target_paise)? {
        GoalBucket::Needs => "needs",
        GoalBucket::Wants => "wants",
    };
    let (mut tx, _) = begin_write(state, user_id).await?;
    if !create && !db::is_theirs(&mut tx, user_id, goal_id).await? {
        return Err(not_found("Goal not found"));
    }
    if !account_is_theirs(&mut tx, user_id, p.account_id.as_deref()).await? {
        return Err(bad_request("That account isn't one of yours"));
    }
    let g = GoalWrite {
        name: p.name.trim(),
        kind: p.kind.as_deref().unwrap_or("custom"),
        target_paise,
        target_date: p.target_date.as_deref().filter(|d| !d.is_empty()),
        priority: p.priority.unwrap_or(1),
        account_id: p.account_id.as_deref(),
        bucket,
        repeat_months: p.repeat_months,
        hold: p.hold.as_deref().unwrap_or("move"),
    };
    if create {
        db::insert_goal(&mut tx, user_id, goal_id, &g, state.now()).await?;
    } else if !db::update_goal(&mut tx, user_id, goal_id, &g).await? {
        return Err(not_found("Goal not found"));
    }
    if p.monthly_paise.is_some() {
        db::set_monthly(&mut tx, goal_id, p.monthly_paise).await?;
    }
    // A want is never in the safety net (moving a need to the wants takes it out).
    if let Some(on) = p.safety_net.or((bucket == "wants").then_some(false)) {
        db::set_safety_net(&mut tx, goal_id, on).await?;
    }
    finish_write(state, user_id, tx).await?;
    Ok(())
}

pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<GoalPayload>) -> Result<Json<GoalId>, Response> {
    let goal_id = nanoid::nanoid!();
    save(&state, &user_id, &p, &goal_id, true).await?;
    Ok(Json(GoalId { goal_id, status: true }))
}

pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<GoalPayload>) -> Result<Json<GoalId>, Response> {
    let goal_id = p.goal_id.clone().ok_or_else(|| unprocessable("goal_id is required").into_response())?;
    save(&state, &user_id, &p, &goal_id, false).await?;
    Ok(Json(GoalId { goal_id, status: true }))
}

#[derive(Deserialize)]
pub struct GoalRef {
    pub goal_id: String,
}

async fn set_archived(state: &AppState, user_id: &str, goal_id: &str, archived: bool) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(state, user_id).await?;
    if !db::set_archived(&mut tx, user_id, goal_id, archived, state.now()).await? {
        return Err(not_found("Goal not found"));
    }
    finish_write(state, user_id, tx).await?;
    Ok(DONE)
}

/// Puts a goal away (its history stays); again with the same id is a no-op.
pub async fn archive(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<GoalRef>) -> Result<Json<Done>, AppError> {
    set_archived(&state, &user_id, &p.goal_id, true).await
}

/// Brings a goal put away back, with its history.
pub async fn unarchive(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<GoalRef>) -> Result<Json<Done>, AppError> {
    set_archived(&state, &user_id, &p.goal_id, false).await
}

/// `GET /api/goals/archived`: the goals put away, so any of them can come back. What each holds is
/// the plan's figure (S2-R30): its contributions less what answered withdrawals drew from it.
pub async fn archived(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<ArchivedGoal>>, AppError> {
    let mut p = open_plan(&state, &user_id).await?;
    let mut list = db::archived(&mut p.tx, &user_id).await?;
    p.tx.commit().await?;
    let draws = p.plan.questions.iter().flat_map(|q| q.draws.iter().chain(q.before_answers.iter().flat_map(|b| b.draws.iter())));
    for d in draws {
        if let Some(g) = d.goal_id.as_deref().and_then(|id| list.iter_mut().find(|g| g.goal_id == id)) {
            g.saved_paise = g.saved_paise.saturating_sub(d.amount_paise).max(0);
        }
    }
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct ContributePayload {
    pub goal_id: String,
    /// As typed in rupees (`amount`, a leading minus takes money back out of the goal), or the old
    /// integer paise in `amount_paise`: one of them.
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub amount_paise: Option<i64>,
    pub note: Option<String>,
}

/// Logs money put towards (or taken from) a goal. Moving the money in the bank is up to the person;
/// this only records it.
pub async fn contribute(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<ContributePayload>) -> Result<Response, AppError> {
    let typed = match (p.amount.as_deref(), p.amount_paise) {
        (Some(_), Some(_)) => Err("Give the amount once: as typed, or in paise.".to_string()),
        (Some(t), None) => validate::signed_paise_from_text(t),
        (None, Some(paise)) => Ok(paise),
        (None, None) => Err("Type the amount in rupees.".to_string()),
    };
    let amount_paise = match typed.and_then(validate::bounded_amount) {
        Ok(0) => return Ok(invalid_field("amount", "The amount can't be zero")),
        Ok(a) => a,
        Err(e) => return Ok(invalid_field("amount", format!("The amount: {e}"))),
    };
    let note = p.note.unwrap_or_default();
    if note.chars().count() > 200 {
        return Err(unprocessable("The note is too long"));
    }
    // "Bought" marks the money a bought goal spent (S2-R31): only `POST /api/goals/bought` writes it.
    let plain: String = note.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    if plain == db::BOUGHT.to_lowercase() {
        return Err(unprocessable("Use \"Bought\" on the goal itself to say it was bought"));
    }
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !db::is_theirs(&mut tx, &user_id, &p.goal_id).await? {
        return Err(not_found("Goal not found"));
    }
    db::contribute(&mut tx, &p.goal_id, amount_paise, state.today(), &note, state.now()).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE.into_response())
}

/// A goal's date moved by `months` (the day kept, clamped to the month's length).
fn shift(date: Date, months: i32) -> String {
    let (y, m) = add_months(date.year(), date.month(), months);
    clamped(y, m, date.day()).to_string()
}

#[derive(Deserialize)]
pub struct SkipPayload {
    pub goal_id: String,
    /// true skips this pay period; false puts it back.
    pub skip: bool,
    /// `2027-06`: a later month's pay period instead of this one (the period whose money is that
    /// month's). Left out, or this month: this pay period, as before.
    #[serde(default)]
    pub month: Option<String>,
}

/// The start (the skip key) of the pay period whose money is month index `month`, if any period is.
fn period_start_of(input: &crate::rules::money::input::PlanInput, month: i32) -> Option<Date> {
    use crate::rules::money::{budget::money_month_for, calendar::{first_of_month, pay_period}};
    let first = first_of_month(month);
    [first.replace_day(15).ok()?, first, first_of_month(month + 1).previous_day()?]
        .into_iter()
        .map(|d| pay_period(d, &input.incomes).start)
        .find(|start| money_month_for(input, *start) == month)
}

/// A later pay period skipped ahead of time, or put back (F-I3 b, ahead of time): only the
/// skip row and the dated target move; no money has gone anywhere for that period yet.
async fn skip_ahead(state: &AppState, user_id: &str, goal_id: &str, key: &str, skip: bool) -> Result<Response, AppError> {
    let (mut tx, _) = begin_write(state, user_id).await?;
    let Some(goal) = db::goal_meta(&mut tx, user_id, key, Some(goal_id)).await?.pop() else { return Err(not_found("Goal not found")) };
    if goal.skipped == skip {
        return Ok(DONE.into_response());
    }
    db::set_skipped(&mut tx, goal_id, key, skip, state.now()).await?;
    if let Some(d) = goal.target_date.as_deref().and_then(parse_ymd_prefix) {
        db::set_target_date(&mut tx, goal_id, &shift(d, if skip { 1 } else { -1 })).await?;
    }
    finish_write(state, user_id, tx).await?;
    Ok(DONE.into_response())
}

/// `POST /api/goals/skip`: skip a goal for this pay period, or undo that. Skipping puts nothing in
/// this period, moves its date a month later, and leaves its share to spend. Once this period's
/// money for it has gone to the reserve it is saved, so it can no longer be skipped (409); a goal
/// kept in the spending account can be, any time.
///
/// An envelope (a want) is the envelope's own rule (S3-9, `wants::decide`): skipping is its pause
/// (after the move, one take back to move back), putting it back is its resume.
pub async fn skip(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SkipPayload>) -> Result<Response, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    if let Some(m) = p.month.as_deref() {
        let Some(month) = parse_year_month(m) else { return Ok(invalid_field("month", "month must look like 2027-06")) };
        let Some(start) = period_start_of(&input, month) else { return Ok(invalid_field("month", "No pay period is that month's")) };
        if start < plan.period.start {
            return Ok(invalid_field("month", "That month has passed"));
        }
        if start > plan.period.start {
            return skip_ahead(&state, &user_id, &p.goal_id, &start.to_string(), p.skip).await;
        }
    }
    if let Some(g) = input.goals.iter().find(|g| g.id == p.goal_id && g.bucket == GoalBucket::Wants) {
        if g.skipped == p.skip {
            return Ok(DONE.into_response());
        }
        let action = if p.skip { WantAction::Pause { goal_id: p.goal_id.clone() } } else { WantAction::Resume { goal_id: p.goal_id.clone() } };
        return done_or(super::wants::run(&state, &user_id, &action).await?);
    }
    // Settled first, so this period's goal money is in step with the move.
    let (mut tx, plan) = begin_write(&state, &user_id).await?;
    let key = plan.period.start.to_string();
    let Some(goal) = db::goal_meta(&mut tx, &user_id, &key, Some(&p.goal_id)).await?.pop() else { return Err(not_found("Goal not found")) };
    if goal.skipped == p.skip {
        return Ok(DONE.into_response());
    }
    if goal.hold != "keep" && goal.moved > 0 {
        return Err(AppError(
            StatusCode::CONFLICT,
            format!("This month's money for it is already in {}: it is saved, so there is nothing to skip", reserve_name(&plan)),
        ));
    }
    db::set_skipped(&mut tx, &p.goal_id, &key, p.skip, state.now()).await?;
    if let Some(d) = goal.target_date.as_deref().and_then(parse_ymd_prefix) {
        db::set_target_date(&mut tx, &p.goal_id, &shift(d, if p.skip { 1 } else { -1 })).await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE.into_response())
}

/// The old `{status: true}` for an envelope action that went through; its refusal as it is.
fn done_or(r: Response) -> Result<Response, AppError> {
    Ok(if r.status().is_success() { DONE.into_response() } else { r })
}

/// `POST /api/goals/bought`: it was bought. A goal that comes round again (a perfume every 4
/// months) spends what it saved (a negative "Bought" contribution) and starts over with its next
/// date; any other goal is put away.
///
/// An envelope is the envelope's own "Bought" (S3-9), paid from the spending account: what it holds
/// is taken back to move back there, and it starts over or is put away.
pub async fn bought(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<GoalRef>) -> Result<Response, AppError> {
    let (input, plan) = plan_for(&state, &user_id).await?;
    if input.goals.iter().any(|g| g.id == p.goal_id && g.bucket == GoalBucket::Wants) {
        let saved = plan.budget.goals.iter().find(|g| g.id == p.goal_id).map_or(0, |g| g.saved_paise);
        let action = WantAction::Bought { goal_id: p.goal_id.clone(), price_paise: saved.max(1), paid_from: PaidFrom::Spending };
        return done_or(super::wants::run(&state, &user_id, &action).await?);
    }
    // Settled first, so what it saved includes this period's share.
    let (mut tx, plan) = begin_write(&state, &user_id).await?;
    let key = plan.period.start.to_string();
    let Some(goal) = db::goal_meta(&mut tx, &user_id, &key, Some(&p.goal_id)).await?.pop() else { return Err(not_found("Goal not found")) };
    let Some(months) = goal.repeat_months else {
        db::set_archived(&mut tx, &user_id, &p.goal_id, true, state.now()).await?;
        finish_write(&state, &user_id, tx).await?;
        return Ok(DONE.into_response());
    };
    let today = state.today();
    // What it holds: its contributions less what answered withdrawals drew from it.
    let saved = plan.budget.goals.iter().find(|g| g.id == p.goal_id).map_or(0, |g| g.saved_paise);
    if saved > 0 {
        db::contribute(&mut tx, &p.goal_id, -saved, today, db::BOUGHT, state.now()).await?;
    }
    // The next one is due `months` after this one; a date already behind us counts from today.
    let base = goal.target_date.as_deref().and_then(parse_ymd_prefix).filter(|d| *d >= today).unwrap_or(today);
    db::set_target_date(&mut tx, &p.goal_id, &shift(base, i32::try_from(months).unwrap_or(1))).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE.into_response())
}

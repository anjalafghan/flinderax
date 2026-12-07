//! Goals and sinking funds. `GET /api/goals` plans this month: the savings left after the SIP
//! (from the same budget Safe to Spend uses) shared out by priority, with fixes for any goal
//! that's behind, plus how many months of needs your savings cover.

use axum::{extract::State, Extension, Json};
use nanoid::nanoid;
use serde::{Deserialize, Serialize};
use time::{Date};

use crate::{
    validate,
    handlers::{
        account::ensure_account_owned,
        autopost,
        common::{bad_request, not_found, today_local, AppError},
        dashboard::load_input,
    },
    models::AppState,
    planner::{
        self,
        goals::{months_covered_tenths, GoalBucket, GoalIn, GoalPlan},
        Role,
    },
};

use crate::handlers::common::User;

/// The emergency fund suggested when you don't have one: this many months of needs.
const EMERGENCY_MONTHS: i64 = 6;

use crate::planner::dates::parse_ymd_prefix as parse_date;

/// A goal's plan plus what the edit form needs.
#[derive(Serialize)]
pub struct GoalOut {
    #[serde(flatten)]
    pub plan: GoalPlan,
    pub kind: String,
    pub target_date: Option<String>,
    pub priority: i64,
    pub account_id: Option<String>,
    /// Comes round again every this many months once bought (a perfume every 4); none = once.
    pub repeat_months: Option<i64>,
    /// move: its money goes to the reserve with the payday move; keep: it stays in the spending
    /// account, set aside there.
    pub hold: String,
    /// It can be skipped (or un-skipped) this month: not yet moved to the reserve.
    pub can_skip: bool,
}

#[derive(Serialize)]
pub struct GoalsOut {
    pub goals: Vec<GoalOut>,
    /// Savings after the SIP this month: what the needs goals share.
    pub available_paise: i64,
    /// Savings no needs goal takes this month.
    pub unallocated_paise: i64,
    /// Out of the spending allowance this month, for the wants goals.
    pub wants_paise: i64,
    /// Reserve + locked savings, in months of needs (tenths: 42 = 4.2 months).
    pub months_covered_tenths: Option<i64>,
    /// Shown when there's no emergency goal yet: 6 months of needs.
    pub emergency_suggested_paise: Option<i64>,
    /// What the reserve (Kotak) actually holds for the goals kept there; none without a reserve.
    pub reserve: Option<planner::goals::ReserveHolds>,
}

/// One goal as stored: id, name, kind, bucket, target, date, priority, account, saved, saved before
/// this pay period, repeat months, hold, skipped this period, moved this period.
type GoalRow = (String, String, String, String, i64, Option<String>, i64, Option<String>, i64, i64, Option<i64>, String, bool, i64);

async fn goal_rows(db: &sqlx::SqlitePool, user_id: &str, period_start: Date) -> Result<Vec<GoalRow>, AppError> {
    // Saved before: everything but this pay period's move (money logged by hand, whenever, and
    // earlier periods' moves), so this month's share never moves when this month's move does,
    // while money put in by hand this month lowers what the month still asks.
    Ok(sqlx::query_as(
        "SELECT g.goal_id, g.name, g.kind, g.bucket, g.target_paise, g.target_date, g.priority, g.account_id,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0),
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND (c.period_key IS NULL OR c.period_key < ?2)), 0),
                g.repeat_months, g.hold,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2),
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key = ?2), 0)
           FROM goals g WHERE g.user_id = ?1 AND g.archived = 0 ORDER BY g.priority, g.name",
    )
    .bind(user_id)
    .bind(period_start.to_string())
    .fetch_all(db)
    .await?)
}

/// Goals not put away, for the planner.
pub async fn load_goals(db: &sqlx::SqlitePool, user_id: &str, period_start: Date) -> Result<Vec<GoalIn>, AppError> {
    Ok(goal_rows(db, user_id, period_start)
        .await?
        .into_iter()
        .map(|(id, name, kind, bucket, target, date, priority, _, saved, before, _, hold, skipped, _)| GoalIn {
            id,
            name,
            target,
            saved,
            saved_before: before,
            by: date.as_deref().and_then(parse_date),
            priority,
            bucket: GoalBucket::parse(&bucket).unwrap_or(GoalBucket::Needs),
            to_buy: kind != "emergency",
            skipped,
            keep: hold == "keep",
        })
        .collect())
}

/// Keeps this pay period's goal money in step with the money moved to the reserve so far. The move
/// fills the bills' shares first, then the goals in plan order (needs by priority, then wants), each
/// up to this month's share; savings get the rest. One row per goal per period, rewritten when the
/// move changes (an undone move takes its share back). Earlier periods are never touched.
/// Returns whether anything changed, so the caller can work the plan out again.
pub async fn sync_moves(db: &sqlx::SqlitePool, user_id: &str, input: &planner::PlanInput, summary: &planner::Summary) -> Result<bool, AppError> {
    let b = &summary.budget;
    let key = summary.period_start.to_string();
    // A goal bought and put away this period keeps what the move gave it; that money is spent, so
    // it is not handed to the next goal as well.
    let to_archived: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(c.amount_paise), 0) FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 1 AND c.period_key = ?",
    )
    .bind(user_id)
    .bind(&key)
    .fetch_one(db)
    .await?;
    let mut left = (input.allocation.moved - b.reserve_needs_paise - b.wants_set_aside_paise - to_archived).max(0);
    let mut want: Vec<(String, i64)> = Vec::new();
    for g in &b.goals {
        // A goal kept in the spending account is set aside there on payday: no move needed.
        let give = if g.keep { g.this_month_paise } else { g.this_month_paise.min(left) };
        if !g.keep {
            left -= give;
        }
        if give > 0 {
            want.push((g.id.clone(), give));
        }
    }
    let mut have: Vec<(String, i64)> = sqlx::query_as(
        "SELECT c.goal_id, c.amount_paise FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 0 AND c.period_key = ?",
    )
    .bind(user_id)
    .bind(&key)
    .fetch_all(db)
    .await?;
    have.sort();
    want.sort();
    if have == want {
        return Ok(false);
    }
    let mut tx = db.begin().await?;
    sqlx::query(
        "DELETE FROM goal_contributions WHERE period_key = ?
           AND goal_id IN (SELECT goal_id FROM goals WHERE user_id = ? AND archived = 0)",
    )
    .bind(&key)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    for (goal_id, amount) in &want {
        let kept = b.goals.iter().any(|g| g.id == *goal_id && g.keep);
        sqlx::query("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, period_key) VALUES (?, ?, ?, ?, ?)")
            .bind(goal_id)
            .bind(amount)
            .bind(input.today.to_string())
            .bind(if kept { "Kept in the spending account" } else { "Moved to the reserve" })
            .bind(&key)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// The plan, with this period's goal money first brought in step with the move.
pub async fn synced_summary(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<(planner::PlanInput, planner::Summary), AppError> {
    let input = load_input(db, user_id, today).await?;
    let summary = planner::compute(&input);
    if sync_moves(db, user_id, &input, &summary).await? {
        let input = load_input(db, user_id, today).await?;
        let summary = planner::compute(&input);
        return Ok((input, summary));
    }
    Ok((input, summary))
}

pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<GoalsOut>, AppError> {
    let db = &state.db;
    let today = today_local();
    autopost::apply(db, &user_id, today).await?;
    let (input, summary) = synced_summary(db, &user_id, today).await?;
    let b = &summary.budget;
    let needs = b.needs_paise;

    let rows = goal_rows(db, &user_id, summary.period_start).await?;
    let has_emergency = rows.iter().any(|r| r.2 == "emergency");
    let reserve_ids: Vec<&str> = input.accounts.iter().filter(|a| a.role == Role::Reserve).map(|a| a.id.as_str()).collect();
    let in_reserve: i64 = rows
        .iter()
        .filter(|r| r.11 != "keep" && r.7.as_deref().is_none_or(|id| reserve_ids.contains(&id)))
        .map(|r| r.8)
        .sum();
    let reserve = summary.pots.reserve.account_name.clone().map(|name| {
        planner::goals::reserve_holds(name, summary.pots.reserve.free_savings_paise, in_reserve)
    });
    let meta: std::collections::HashMap<&str, &GoalRow> = rows.iter().map(|r| (r.0.as_str(), r)).collect();
    // Emergency cover is money you can reach this week: the reserve, not FDs locked for years
    // (often for something else), measured against what a month really costs, fixed needs plus
    // the spending allowance.
    let cushion: i64 = input.accounts.iter().filter(|a| !a.locked && a.role == Role::Reserve).map(|a| a.balance).sum();
    let month_costs = needs.saturating_add(b.spending_paise);
    let goals = b
        .goals
        .iter()
        .cloned()
        .map(|plan| {
            let (kind, target_date, priority, account_id, repeat_months, hold, moved) = meta
                .get(plan.id.as_str())
                .map(|r| (r.2.clone(), r.5.clone(), r.6, r.7.clone(), r.10, r.11.clone(), r.13))
                .unwrap_or_default();
            let can_skip = plan.status != planner::goals::GoalStatus::Done && (hold == "keep" || moved <= 0);
            GoalOut { plan, kind, target_date, priority, account_id, repeat_months, hold, can_skip }
        })
        .collect();
    Ok(Json(GoalsOut {
        goals,
        available_paise: b.rest_savings_paise,
        unallocated_paise: b.plain_savings_paise,
        wants_paise: b.wants_goals_paise,
        months_covered_tenths: months_covered_tenths(cushion, month_costs),
        emergency_suggested_paise: (!has_emergency && needs > 0).then(|| needs * EMERGENCY_MONTHS),
        reserve,
    }))
}

#[derive(Deserialize)]
pub struct GoalPayload {
    /// Required for update.
    pub goal_id: Option<String>,
    pub name: String,
    /// emergency | custom (default)
    pub kind: Option<String>,
    pub target_paise: i64,
    pub target_date: Option<String>,
    pub priority: Option<i64>,
    pub account_id: Option<String>,
    /// needs (default; from savings by priority) | wants (a monthly amount from spending)
    pub bucket: Option<String>,
    /// Comes round again every this many months once bought (1-24); none = once.
    #[serde(default)]
    pub repeat_months: Option<i64>,
    /// move (default): to the reserve with the payday move | keep: stays in the spending account.
    #[serde(default)]
    pub hold: Option<String>,
}

#[derive(Serialize)]
pub struct GoalId {
    pub goal_id: String,
    pub status: bool,
}

fn bucket_str(b: GoalBucket) -> &'static str {
    match b {
        GoalBucket::Needs => "needs",
        GoalBucket::Wants => "wants",
    }
}

fn validate(p: &GoalPayload) -> Result<(), AppError> {
    if p.name.trim().is_empty() {
        return Err(bad_request("Give the goal a name"));
    }
    validate::positive_amount(p.target_paise).map_err(|e| bad_request(format!("The target: {e}")))?;
    if p.kind.as_deref().is_some_and(|k| !matches!(k, "emergency" | "custom")) {
        return Err(bad_request("kind must be emergency or custom"));
    }
    if let Some(d) = p.target_date.as_deref().filter(|d| !d.is_empty()) {
        parse_date(d).ok_or_else(|| bad_request("target_date must look like 2027-04-01"))?;
    }
    if p.repeat_months.is_some_and(|m| !(1..=24).contains(&m)) {
        return Err(bad_request("A goal can come round every 1 to 24 months"));
    }
    if p.repeat_months.is_some() && p.target_date.as_deref().is_none_or(str::is_empty) {
        return Err(bad_request("Say when it is next due: a goal that comes round again needs a date"));
    }
    if p.hold.as_deref().is_some_and(|h| !matches!(h, "move" | "keep")) {
        return Err(bad_request("hold must be move or keep"));
    }
    match bucket_of(p)? {
        GoalBucket::Wants if p.kind.as_deref() == Some("emergency") => Err(bad_request("An emergency fund is a need")),
        GoalBucket::Wants if p.target_date.as_deref().is_none_or(str::is_empty) => Err(bad_request("Say when you want it: a want is saved for month by month until then")),
        _ => Ok(()),
    }
}

fn bucket_of(p: &GoalPayload) -> Result<GoalBucket, AppError> {
    p.bucket.as_deref().map_or(Ok(GoalBucket::Needs), |b| GoalBucket::parse(b).ok_or_else(|| bad_request("bucket must be needs or wants")))
}

pub async fn create(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<GoalPayload>,
) -> Result<Json<GoalId>, AppError> {
    validate(&p)?;
    let bucket = bucket_str(bucket_of(&p)?);
    ensure_account_owned(&state.db, &p.account_id, &user_id).await?;
    let goal_id = nanoid!();
    let kind = p.kind.unwrap_or_else(|| "custom".into());
    let date = p.target_date.filter(|d| !d.is_empty());
    let priority = p.priority.unwrap_or(1);
    let name = p.name.trim().to_string();
    let hold = p.hold.unwrap_or_else(|| "move".into());
    sqlx::query!(
        "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, account_id, bucket, repeat_months, hold)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        goal_id,
        user_id,
        name,
        kind,
        p.target_paise,
        date,
        priority,
        p.account_id,
        bucket,
        p.repeat_months,
        hold
    )
    .execute(&state.db)
    .await?;
    Ok(Json(GoalId { goal_id, status: true }))
}

pub async fn update(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<GoalPayload>,
) -> Result<Json<GoalId>, AppError> {
    validate(&p)?;
    let bucket = bucket_str(bucket_of(&p)?);
    ensure_account_owned(&state.db, &p.account_id, &user_id).await?;
    let goal_id = p.goal_id.clone().ok_or_else(|| bad_request("goal_id is required"))?;
    let kind = p.kind.unwrap_or_else(|| "custom".into());
    let date = p.target_date.filter(|d| !d.is_empty());
    let priority = p.priority.unwrap_or(1);
    let name = p.name.trim().to_string();
    let hold = p.hold.unwrap_or_else(|| "move".into());
    let res = sqlx::query!(
        "UPDATE goals SET name = ?, kind = ?, target_paise = ?, target_date = ?, priority = ?, account_id = ?, bucket = ?, repeat_months = ?, hold = ?
         WHERE goal_id = ? AND user_id = ?",
        name,
        kind,
        p.target_paise,
        date,
        priority,
        p.account_id,
        bucket,
        p.repeat_months,
        hold,
        goal_id,
        user_id
    )
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Goal not found"));
    }
    Ok(Json(GoalId { goal_id, status: true }))
}

#[derive(Deserialize)]
pub struct GoalRef {
    pub goal_id: String,
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

/// Archives a goal (its history stays); `archive` again with the same id is a no-op.
pub async fn archive(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<GoalRef>,
) -> Result<Json<Done>, AppError> {
    let res = sqlx::query!("UPDATE goals SET archived = 1 WHERE goal_id = ? AND user_id = ?", p.goal_id, user_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Goal not found"));
    }
    Ok(Json(Done { status: true }))
}

#[derive(Deserialize)]
pub struct ContributePayload {
    pub goal_id: String,
    /// Negative takes money back out of the goal.
    pub amount_paise: i64,
    pub note: Option<String>,
}

/// Logs money put towards (or taken from) a goal. Moving the money in the bank is up to you;
/// this only records it.
pub async fn contribute(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<ContributePayload>,
) -> Result<Json<Done>, AppError> {
    if p.amount_paise == 0 {
        return Err(bad_request("The amount can't be zero"));
    }
    validate::bounded_amount(p.amount_paise).map_err(|e| bad_request(format!("The amount: {e}")))?;
    let owned = sqlx::query_scalar!("SELECT goal_id FROM goals WHERE goal_id = ? AND user_id = ?", p.goal_id, user_id)
        .fetch_optional(&state.db)
        .await?;
    if owned.is_none() {
        return Err(not_found("Goal not found"));
    }
    let today = today_local().to_string();
    let note = p.note.unwrap_or_default();
    sqlx::query!(
        "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note) VALUES (?, ?, ?, ?)",
        p.goal_id,
        p.amount_paise,
        today,
        note
    )
    .execute(&state.db)
    .await?;
    Ok(Json(Done { status: true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(target: i64) -> GoalPayload {
        GoalPayload {
            goal_id: None,
            name: "Trip".into(),
            kind: None,
            target_paise: target,
            target_date: Some("2027-04-01".into()),
            priority: None,
            account_id: None,
            bucket: None,
            repeat_months: None,
            hold: None,
        }
    }

    #[test]
    fn a_normal_target_passes() {
        assert!(validate(&payload(6_000_000)).is_ok());
    }

    #[test]
    fn an_absurd_target_is_rejected() {
        assert!(validate(&payload(i64::MAX)).is_err());
        assert!(validate(&payload(0)).is_err());
        assert!(validate(&payload(-5)).is_err());
    }
}

/// Brings an archived goal back, with its history.
pub async fn unarchive(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<GoalRef>,
) -> Result<Json<Done>, AppError> {
    let res = sqlx::query("UPDATE goals SET archived = 0 WHERE goal_id = ? AND user_id = ?")
        .bind(&p.goal_id)
        .bind(&user_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Goal not found"));
    }
    Ok(Json(Done { status: true }))
}

#[derive(Serialize)]
pub struct ArchivedGoal {
    pub goal_id: String,
    pub name: String,
    pub target_paise: i64,
    pub saved_paise: i64,
}

/// `GET /api/goals/archived`: the goals you put away, so any of them can come back.
pub async fn archived(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<ArchivedGoal>>, AppError> {
    let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
        "SELECT g.goal_id, g.name, g.target_paise,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0)
           FROM goals g WHERE g.user_id = ? AND g.archived = 1 ORDER BY g.name",
    )
    .bind(&user_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(rows.into_iter().map(|(goal_id, name, target_paise, saved_paise)| ArchivedGoal { goal_id, name, target_paise, saved_paise }).collect()))
}

/// A goal's date moved by `months` (the day kept, clamped to the month's length).
fn shift(date: &str, months: i32) -> Option<String> {
    let d = parse_date(date)?;
    let (y, m) = planner::cycle::add_months(d.year(), d.month(), months);
    Some(planner::cycle::clamped(y, m, d.day()).to_string())
}

#[derive(Deserialize)]
pub struct SkipPayload {
    pub goal_id: String,
    /// true skips this month; false puts it back.
    pub skip: bool,
}

/// `POST /api/goals/skip`: skip a goal for this pay period, or undo that. Skipping puts nothing in
/// this month, moves its date a month later, and leaves its share to spend. Once this month's money
/// for it has gone to the reserve it is saved, so it can no longer be skipped (a goal kept in the
/// spending account can be, any time).
pub async fn skip(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<SkipPayload>,
) -> Result<Json<Done>, AppError> {
    let db = &state.db;
    let today = today_local();
    let (_, summary) = synced_summary(db, &user_id, today).await?;
    let key = summary.period_start.to_string();
    let goal: Option<(Option<String>, String, bool, i64)> = sqlx::query_as(
        "SELECT g.target_date, g.hold,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?3),
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key = ?3), 0)
           FROM goals g WHERE g.goal_id = ?1 AND g.user_id = ?2 AND g.archived = 0",
    )
    .bind(&p.goal_id)
    .bind(&user_id)
    .bind(&key)
    .fetch_optional(db)
    .await?;
    let Some((date, hold, skipped, moved)) = goal else { return Err(not_found("Goal not found")) };
    if skipped == p.skip {
        return Ok(Json(Done { status: true }));
    }
    if hold != "keep" && moved > 0 {
        let reserve = summary.pots.reserve.account_name.unwrap_or_else(|| "savings".into());
        return Err(AppError(
            axum::http::StatusCode::CONFLICT,
            format!("This month's money for it is already in {reserve}: it is saved, so there is nothing to skip"),
        ));
    }
    let date = date.as_deref().and_then(|d| shift(d, if p.skip { 1 } else { -1 }));
    let mut tx = db.begin().await?;
    if p.skip {
        sqlx::query("INSERT INTO goal_skips (goal_id, period_key) VALUES (?, ?)").bind(&p.goal_id).bind(&key).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM goal_contributions WHERE goal_id = ? AND period_key = ?").bind(&p.goal_id).bind(&key).execute(&mut *tx).await?;
    } else {
        sqlx::query("DELETE FROM goal_skips WHERE goal_id = ? AND period_key = ?").bind(&p.goal_id).bind(&key).execute(&mut *tx).await?;
    }
    if let Some(d) = date {
        sqlx::query("UPDATE goals SET target_date = ? WHERE goal_id = ?").bind(d).bind(&p.goal_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(Done { status: true }))
}

/// `POST /api/goals/bought`: you bought it. A goal that comes round again (a perfume every 4
/// months) spends what it saved and starts over with its next date; any other goal is put away.
pub async fn bought(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<GoalRef>,
) -> Result<Json<Done>, AppError> {
    let db = &state.db;
    // This month's share is brought in step with the move first, so what it saved is current.
    synced_summary(db, &user_id, today_local()).await?;
    let goal: Option<(Option<String>, Option<i64>, i64)> = sqlx::query_as(
        "SELECT g.target_date, g.repeat_months, COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0)
           FROM goals g WHERE g.goal_id = ? AND g.user_id = ? AND g.archived = 0",
    )
    .bind(&p.goal_id)
    .bind(&user_id)
    .fetch_optional(db)
    .await?;
    let Some((date, repeat, saved)) = goal else { return Err(not_found("Goal not found")) };
    let Some(months) = repeat else {
        sqlx::query("UPDATE goals SET archived = 1 WHERE goal_id = ?").bind(&p.goal_id).execute(db).await?;
        return Ok(Json(Done { status: true }));
    };
    let today = today_local();
    // The next one is due `months` after this one; a date already behind us counts from today.
    let base = date.as_deref().and_then(parse_date).filter(|d| *d >= today).unwrap_or(today).to_string();
    let next = shift(&base, months as i32);
    let mut tx = db.begin().await?;
    if saved > 0 {
        sqlx::query("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note) VALUES (?, ?, ?, 'Bought')")
            .bind(&p.goal_id)
            .bind(-saved)
            .bind(today.to_string())
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE goals SET target_date = ? WHERE goal_id = ?").bind(next).bind(&p.goal_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(Done { status: true }))
}

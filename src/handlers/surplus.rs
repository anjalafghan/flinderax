//! `GET /api/plan/surplus`: what to do with money the plan does not need (`planner::surplus`), and
//! the plan for spare money already in the reserve (`planner::spare`), which
//! `POST /api/plan/spare/apply` records. Nothing moves between accounts.

use axum::{extract::State, http::StatusCode, Extension, Json};
use nanoid::nanoid;
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use crate::{
    handlers::{
        common::{bad_request, today_local, AppError},
        dashboard::load_input,
    },
    models::AppState,
    planner::{
        self, bills,
        cycle::add_months,
        goals::GoalStatus,
        spare::{self, SpareBill, SpareGoal, SpareIn, SparePlan},
        surplus::{self, BillAhead, GoalAhead, Surplus, SurplusIn, WishIn},
        Role,
    },
};

use crate::handlers::common::User;

/// How far ahead a planned date counts as "something planned together".
const PLANNED_AHEAD_DAYS: i64 = 60;

/// Spent against the allowance in each of the last `n` finished calendar months, newest first.
async fn months_spent(db: &sqlx::SqlitePool, user_id: &str, today: Date, n: i32) -> Result<Vec<i64>, AppError> {
    let first_of = |back: i32| {
        let (y, m) = add_months(today.year(), today.month(), -back);
        Date::from_calendar_date(y, m, 1).unwrap_or(today)
    };
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT substr(occurred_on, 1, 7), category, COALESCE(SUM(amount_paise), 0) FROM transactions
          WHERE user_id = ? AND direction = 'debit' AND occurred_on >= ? AND occurred_on < ?
            -- As Safe to Spend counts it: card spends and the spending account, never the reserve or a deposit.
            AND (account_id IS NULL OR account_id NOT IN (SELECT account_id FROM accounts WHERE role = 'reserve' OR locked = 1))
          GROUP BY 1, 2",
    )
    .bind(user_id)
    .bind(first_of(n).to_string())
    .bind(first_of(0).to_string())
    .fetch_all(db)
    .await?;
    Ok((1..=n)
        .map(|back| {
            let key = first_of(back).to_string()[..7].to_string();
            rows.iter().filter(|(m, c, _)| *m == key && planner::spend::against_allowance(c)).map(|(_, _, a)| *a).sum()
        })
        .collect())
}

/// `spare` is the reserve's plan: a bill it already covers is not suggested again out of the
/// spending account.
pub async fn compute(db: &sqlx::SqlitePool, user_id: &str, today: Date, spare: &SparePlan) -> Result<Surplus, AppError> {
    let input = load_input(db, user_id, today).await?;
    let summary = planner::compute(&input);
    let allowance = summary.budget.spending_paise;

    let goals: Vec<(String, i64, Option<String>, i64)> = sqlx::query_as(
        "SELECT g.name, g.target_paise, g.target_date,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0)
           FROM goals g WHERE g.user_id = ? AND g.archived = 0 AND g.kind <> 'emergency'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    // The rewards wishlist (not claimed, with a cost) and what the reward wallet holds.
    let wishlist: Vec<(String, i64)> = sqlx::query_as(
        "SELECT name, cost_paise FROM rewards
          WHERE user_id = ? AND archived = 0 AND cost_paise > 0
            AND reward_id NOT IN (SELECT reward_id FROM reward_claims)",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let (paid_in, spent_from_wallet) = crate::handlers::reward_fund::totals(db, user_id).await?;

    // Months with no transactions at all say nothing about spending: they end the streak.
    let spent = months_spent(db, user_id, today, surplus::STREAK_MONTHS as i32 + 1).await?;
    let months_under = spent.iter().map(|s| if *s > 0 { (allowance - s).max(0) } else { 0 }).collect();

    Ok(surplus::suggest(&SurplusIn {
        today: Some(today),
        idle: summary.idle_paise,
        reserve_account: summary.pots.reserve.account_name.clone().unwrap_or_else(|| "the reserve".into()),
        reserve_short: summary.pots.reserve.short_paise,
        owed: summary.recovery.as_ref().map_or(0, |r| r.owed_paise),
        bills: bills::sinking_funds(&input)
            .into_iter()
            .map(|f| {
                let planned: i64 = spare.steps.iter().filter(|s| s.kind == "bill" && s.id == f.commitment_id).map(|s| s.amount_paise).sum();
                BillAhead { label: f.label, due: f.due, amount: f.amount_paise, saved: f.saved_paise + planned }
            })
            .collect(),
        goals: goals
            .into_iter()
            .map(|(name, target, by, saved)| GoalAhead { name, target, saved, by: by.as_deref().and_then(planner::dates::parse_ymd_prefix) })
            .collect(),
        trip_planned: input.planned_dates.iter().any(|d| d.date <= today + Duration::days(PLANNED_AHEAD_DAYS)),
        months_under,
        wishlist: wishlist.into_iter().map(|(name, cost)| WishIn { name, cost }).collect(),
        wallet: planner::reward_fund::wallet(paid_in, spent_from_wallet),
    }))
}

/// The surplus, and the plan for spare money already in the reserve.
#[derive(Serialize)]
pub struct SurplusOut {
    #[serde(flatten)]
    pub surplus: Surplus,
    pub reserve: SparePlan,
}

/// What the reserve holds beyond its card money, set-asides, floor and goals, and the job
/// `planner::spare` gives it.
pub async fn spare_plan(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<SparePlan, AppError> {
    let (input, summary) = crate::handlers::goals::synced_summary(db, user_id, today).await?;
    let reserve = &summary.pots.reserve;
    let Some(account_name) = reserve.account_name.clone() else { return Ok(SparePlan::default()) };
    let reserve_ids: Vec<&str> = input.accounts.iter().filter(|a| !a.locked && a.role == Role::Reserve).map(|a| a.id.as_str()).collect();
    let in_reserve = |account: &Option<String>| account.as_deref().is_none_or(|id| reserve_ids.contains(&id));

    // Goals kept in the reserve (or in no account in particular; not those kept in the spending
    // account), highest priority first.
    let goals: Vec<(String, String, i64, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT g.goal_id, g.name, g.target_paise, g.target_date, g.account_id,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0)
           FROM goals g WHERE g.user_id = ? AND g.archived = 0 AND g.hold = 'move' ORDER BY g.priority, g.name",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let goals: Vec<_> = goals.into_iter().filter(|g| in_reserve(&g.4)).collect();
    let goals_saved: i64 = goals.iter().map(|g| g.5.max(0)).sum();
    let behind = |id: &str| summary.budget.goals.iter().any(|p| p.id == id && p.status == GoalStatus::Behind);
    // The discipline fund is set aside from savings and held in the reserve: not spare.
    let discipline_fund = crate::handlers::discipline::fund_held(db, user_id, today).await?;

    Ok(spare::plan(&SpareIn {
        today: Some(today),
        spare: reserve.free_savings_paise - goals_saved - reserve.floor_paise - discipline_fund,
        reserve_account: account_name,
        bills: bills::sinking_funds(&input)
            .into_iter()
            .filter(|f| f.account_id.is_some() && in_reserve(&f.account_id))
            .map(|f| SpareBill { commitment_id: f.commitment_id, label: f.label, due: f.due, amount: f.amount_paise, saved: f.saved_paise })
            .collect(),
        goals: goals
            .iter()
            .map(|(id, name, target, by, _, saved)| SpareGoal {
                id: id.clone(),
                name: name.clone(),
                target: *target,
                saved: *saved,
                by: by.as_deref().and_then(planner::dates::parse_ymd_prefix),
                behind: behind(id),
            })
            .collect(),
    }))
}

pub async fn get(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<SurplusOut>, AppError> {
    let today = today_local();
    let reserve = spare_plan(&state.db, &user_id, today).await?;
    Ok(Json(SurplusOut { surplus: compute(&state.db, &user_id, today, &reserve).await?, reserve }))
}

#[derive(Deserialize)]
pub struct ApplySpare {
    /// The spare the person was shown: if the reserve has changed since, nothing is applied.
    pub spare_paise: i64,
}

/// `POST /api/plan/spare/apply`: records the spare-money plan. A bill's money becomes a set-aside
/// for its next due date, a goal's a contribution. The money is already in the reserve, so no
/// balance moves.
pub async fn apply(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<ApplySpare>) -> Result<Json<SurplusOut>, AppError> {
    let today = today_local();
    let plan = spare_plan(&state.db, &user_id, today).await?;
    if plan.spare_paise != p.spare_paise {
        return Err(AppError(StatusCode::CONFLICT, format!("{} has changed since: look at the plan again", plan.account_name)));
    }
    if plan.steps.is_empty() {
        return Err(bad_request("There is no spare money to put to work"));
    }
    let note = format!("Spare money in {}", plan.account_name);
    let mut tx = state.db.begin().await?;
    for s in &plan.steps {
        match (s.kind, &s.due_on) {
            ("bill", Some(due)) => {
                sqlx::query("INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise) VALUES (?, ?, ?, ?, ?)")
                    .bind(nanoid!())
                    .bind(&user_id)
                    .bind(&s.id)
                    .bind(due)
                    .bind(s.amount_paise)
                    .execute(&mut *tx)
                    .await?;
            }
            _ => {
                sqlx::query("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note) VALUES (?, ?, ?, ?)")
                    .bind(&s.id)
                    .bind(s.amount_paise)
                    .bind(today.to_string())
                    .bind(&note)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await?;
    let reserve = spare_plan(&state.db, &user_id, today).await?;
    Ok(Json(SurplusOut { surplus: compute(&state.db, &user_id, today, &reserve).await?, reserve }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;
    use time::macros::date;

    async fn db() -> sqlx::SqlitePool {
        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        for q in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO user_settings (user_id, spending_paise) VALUES ('u', 2000000)",
        ] {
            sqlx::query(q).execute(&db).await.unwrap();
        }
        db
    }

    async fn spend(db: &sqlx::SqlitePool, id: &str, on: &str, paise: i64, category: &str) {
        spend_from(db, id, on, paise, category, None).await
    }

    async fn spend_from(db: &sqlx::SqlitePool, id: &str, on: &str, paise: i64, category: &str, account: Option<&str>) {
        sqlx::query(
            "INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, raw_text, source, dedupe_key, account_id)
             VALUES (?, 'u', ?, 'debit', ?, 'x', ?, 'x', 'manual', ?, ?)",
        )
        .bind(id)
        .bind(on)
        .bind(paise)
        .bind(category)
        .bind(id)
        .bind(account)
        .execute(db)
        .await
        .unwrap();
    }

    /// Three months each ₹10,000 under a ₹20,000 allowance: rent is in the plan, so it does not count,
    /// and nor does a yearly bill paid from the reserve's set-aside.
    #[tokio::test]
    async fn three_months_under_the_allowance_suggest_saving_more() {
        let db = db().await;
        sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, role) VALUES ('kotak', 'u', 'Kotak', 'bank', 'reserve')")
            .execute(&db)
            .await
            .unwrap();
        spend_from(&db, "claude", "2026-10-12", 2_400_000, "subscriptions", Some("kotak")).await;
        for (i, m) in ["2026-09", "2026-10", "2026-11"].iter().enumerate() {
            spend(&db, &format!("f{i}"), &format!("{m}-05"), 1_000_000, "food").await;
            spend(&db, &format!("r{i}"), &format!("{m}-01"), 3_000_000, "rent").await;
        }
        let s = compute(&db, "u", date!(2026 - 12 - 06), &SparePlan::default()).await.unwrap_or_else(|e| panic!("{} {}", e.0, e.1));
        assert_eq!(s.streak_months, 3);
        let more = s.suggestions.iter().find(|x| x.kind == "save_more").expect("a save-more suggestion");
        assert_eq!(more.amount_paise, 500_000, "half of ₹10,000");
    }
}

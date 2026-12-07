//! Life plan API. `GET /api/plan/life` returns the saved profile (or defaults) with its plan.
//! `POST /api/plan/life/profile` validates a profile, saves it, and returns the plan.

use axum::{extract::State, http::StatusCode, Extension, Json};
use serde::Serialize;
use sqlx::SqlitePool;
use time::Date;

use crate::{
    handlers::brief,
    handlers::{
        autopost,
        common::{bad_request, today_local, AppError},
        dashboard::load_input,
    },
    models::AppState,
    planner::{
        self,
        life::{parse_date, plan as build_plan, LifePlan, LifeProfile},
    },
    validate,
};

use crate::handlers::common::User;

#[derive(Serialize)]
pub struct LifeOut {
    pub saved: bool,
    pub profile: LifeProfile,
    pub plan: LifePlan,
}

pub async fn get(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<LifeOut>, AppError> {
    let today = today_local();
    let (profile, saved) = load_profile(&state.db, &user_id).await?;
    Ok(Json(respond(&state.db, &user_id, today, profile, saved).await?))
}

/// The saved profile, or the defaults, and whether one was saved.
pub(crate) async fn load_profile(db: &SqlitePool, user_id: &str) -> Result<(LifeProfile, bool), AppError> {
    let saved: Option<String> = sqlx::query_scalar::<_, String>("SELECT profile_json FROM life_profiles WHERE user_id = ?")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    let mut profile: LifeProfile = match &saved {
        Some(json) => serde_json::from_str(json).unwrap_or_default(),
        None => LifeProfile::default(),
    };
    fill_from_money(db, user_id, &mut profile).await?;
    Ok((profile, saved.is_some()))
}

/// Fills the profile's blanks from Money, so the two never disagree about what is already known:
/// take-home from the income you entered there, emergency savings from the emergency fund goal,
/// and the wedding from the couple's wedding goal. Only blanks are filled; a figure typed on the
/// Life page wins.
async fn fill_from_money(db: &SqlitePool, user_id: &str, p: &mut LifeProfile) -> Result<(), AppError> {
    if p.my_take_home_paise <= 0 {
        p.my_take_home_paise = sqlx::query_scalar::<_, i64>("SELECT COALESCE(SUM(amount_paise), 0) FROM income_sources WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(db)
            .await?;
    }
    if p.emergency_saved_paise <= 0
        && let Some((_, _, saved)) = brief::emergency_goal(db, user_id).await?
    {
        p.emergency_saved_paise = saved;
    }
    let Some((couple, _)) = crate::handlers::couple::couple_of(db, user_id).await? else { return Ok(()) };
    if let Some((target, date, saved)) = brief::wedding_goal(db, &couple).await? {
        if p.wedding_date.is_none() {
            p.wedding_date = date;
        }
        if p.wedding_budget_paise.is_none() {
            p.wedding_budget_paise = Some(target);
        }
        if p.wedding_saved_paise <= 0 {
            p.wedding_saved_paise = saved;
        }
    }
    Ok(())
}

/// A wedding given a date and a budget on the Life page becomes the couple's wedding goal when
/// there is none yet, so the brief, the road and the wedding budget all see it.
async fn ensure_wedding_goal(db: &SqlitePool, user_id: &str, p: &LifeProfile) -> Result<(), AppError> {
    let (Some(date), Some(budget)) = (p.wedding_date.as_deref(), p.wedding_budget_paise.filter(|b| *b > 0)) else { return Ok(()) };
    let Some((couple, _)) = crate::handlers::couple::couple_of(db, user_id).await? else { return Ok(()) };
    if brief::wedding_goal(db, &couple).await?.is_some() {
        return Ok(());
    }
    sqlx::query("INSERT INTO couple_goals (goal_id, couple_id, name, target_paise, target_date, created_by) VALUES (?, ?, 'Wedding', ?, ?, ?)")
        .bind(nanoid::nanoid!())
        .bind(couple)
        .bind(budget)
        .bind(date)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn save(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(mut profile): Json<LifeProfile>,
) -> Result<Json<LifeOut>, AppError> {
    let db = &state.db;
    let today = today_local();
    profile.wedding_date = profile.wedding_date.take().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    validate_profile(&profile, today)?;
    let json = serde_json::to_string(&profile)
        .map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    sqlx::query(
        "INSERT INTO life_profiles (user_id, profile_json, updated_at) VALUES (?, ?, CURRENT_TIMESTAMP)
         ON CONFLICT(user_id) DO UPDATE SET profile_json = excluded.profile_json, updated_at = excluded.updated_at",
    )
    .bind(&user_id)
    .bind(&json)
    .execute(db)
    .await?;
    ensure_wedding_goal(db, &user_id, &profile).await?;
    Ok(Json(respond(db, &user_id, today, profile, true).await?))
}

/// The plan for a profile. Expenses come from the profile, else from the budget Safe to Spend uses.
async fn respond(db: &SqlitePool, user_id: &str, today: Date, profile: LifeProfile, saved: bool) -> Result<LifeOut, AppError> {
    let expenses = resolve_expenses(db, user_id, today, &profile).await?;
    let plan = build_plan(&profile, expenses, today);
    Ok(LifeOut { saved, profile, plan })
}

/// Monthly expenses: the profile's figure if given, else the statements' average spend (3+ full
/// months), else needs + spending from the plan's budget,
/// else half of the couple's combined take-home.
pub(crate) async fn resolve_expenses(db: &SqlitePool, user_id: &str, today: Date, profile: &LifeProfile) -> Result<i64, AppError> {
    if let Some(expenses) = profile.monthly_expenses_paise {
        return Ok(expenses);
    }
    // Three or more full months of statements say what the household really spends.
    let analytics = crate::handlers::analytics::compute(db, user_id, today).await?;
    let entered = profile.take_home();
    if let Some(spend) = crate::handlers::forecast::statement_spend(&analytics, today, entered) {
        return Ok(spend);
    }
    autopost::apply(db, user_id, today).await?;
    let input = load_input(db, user_id, today).await?;
    let budget = planner::compute(&input).budget;
    let planned = budget.needs_paise.saturating_add(budget.spending_paise);
    if planned > 0 {
        return Ok(planned);
    }
    Ok(entered / 2)
}

/// The smallest believable cost of a child's education today.
const MIN_EDUCATION_PAISE: i64 = 1_000_000;

fn money(label: &str, v: i64, check: fn(i64) -> Result<i64, String>) -> Result<(), AppError> {
    check(v).map(|_| ()).map_err(|e| bad_request(format!("{label}: {e}")))
}

fn validate_profile(p: &LifeProfile, today: Date) -> Result<(), AppError> {
    fn age(label: &str, v: i64) -> Result<(), AppError> {
        if (18..=80).contains(&v) {
            Ok(())
        } else {
            Err(bad_request(format!("{label} must be between 18 and 80.")))
        }
    }
    age("Your age", p.my_age)?;
    if let Some(a) = p.partner_age {
        age("Partner's age", a)?;
    }
    if !(40..=75).contains(&p.retirement_age) {
        return Err(bad_request("Retirement age must be between 40 and 75."));
    }
    if p.retirement_age <= p.my_age {
        return Err(bad_request("Retirement age must be more than your age."));
    }
    for (label, bps) in [("Your yearly raise", p.raise_bps), ("Partner's yearly raise", p.partner_raise_bps)] {
        if !(0..=3000).contains(&bps) {
            return Err(bad_request(format!("{label} must be between 0% and 30%.")));
        }
    }
    if p.equity_return_bps.is_some_and(|b| !(0..=2500).contains(&b)) {
        return Err(bad_request("Expected return must be between 0% and 25%."));
    }
    if p.inflation_bps.is_some_and(|b| !(0..=2000).contains(&b)) {
        return Err(bad_request("Inflation must be between 0% and 20%."));
    }
    if !(p.retirement_age..=110).contains(&p.live_to_age) {
        return Err(bad_request("Plan-to age must be between your retirement age and 110."));
    }
    money("Your take-home", p.my_take_home_paise, validate::non_negative_amount)?;
    money("Partner's take-home", p.partner_take_home_paise, validate::non_negative_amount)?;
    if let Some(e) = p.monthly_expenses_paise {
        money("Monthly expenses", e, validate::non_negative_amount)?;
    }
    if let Some(b) = p.wedding_budget_paise {
        money("Wedding budget", b, validate::positive_amount)?;
    }
    money("Wedding saved", p.wedding_saved_paise, validate::non_negative_amount)?;
    money("Child education cost", p.child_education_today_paise, validate::non_negative_amount)?;
    // Education costs lakhs: a figure under ₹10,000 is a slip of the keyboard (₹1 was saved once).
    if (1..MIN_EDUCATION_PAISE).contains(&p.child_education_today_paise) {
        return Err(bad_request("Child education cost looks too small: enter today's cost in rupees, like 25,00,000."));
    }
    money("Child savings", p.child_saved_paise, validate::non_negative_amount)?;
    money("Retirement savings", p.retirement_saved_paise, validate::non_negative_amount)?;
    money("Emergency savings", p.emergency_saved_paise, validate::non_negative_amount)?;
    money("Term life cover", p.term_cover_paise, validate::non_negative_amount)?;
    money("Health cover", p.health_cover_paise, validate::non_negative_amount)?;
    money("Loans", p.loans_paise, validate::non_negative_amount)?;
    if let Some(s) = &p.wedding_date {
        let when = parse_date(s).ok_or_else(|| bad_request("Wedding date must be YYYY-MM-DD."))?;
        if when < today {
            return Err(bad_request("Wedding date can't be in the past."));
        }
    }
    if let Some(y) = p.child_birth_year {
        let (lo, hi) = (today.year() as i64 - 17, today.year() as i64 + 15);
        if !(lo..=hi).contains(&y) {
            return Err(bad_request(format!("Child's birth year must be between {lo} and {hi}.")));
        }
    }
    Ok(())
}

/// `POST /api/plan/life/reset`: forgets the saved life profile, so the plan goes back to the
/// defaults and to the expenses Safe to Spend uses.
pub async fn reset(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<LifeOut>, AppError> {
    sqlx::query("DELETE FROM life_profiles WHERE user_id = ?").bind(&user_id).execute(&state.db).await?;
    let (profile, saved) = load_profile(&state.db, &user_id).await?;
    Ok(Json(respond(&state.db, &user_id, today_local(), profile, saved).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn state() -> AppState {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')")
            .execute(&db)
            .await
            .unwrap();
        crate::test_support::state(db)
    }

    fn user() -> User {
        Extension(("u".to_string(), "user".to_string()))
    }

    fn ok<T>(r: Result<Json<T>, AppError>) -> T {
        match r {
            Ok(j) => j.0,
            Err(e) => panic!("unexpected error {}: {}", e.0, e.1),
        }
    }

    #[tokio::test]
    async fn a_saved_profile_reads_back() {
        let st = state().await;
        let before = ok(get(State(st.clone()), user()).await);
        assert!(!before.saved);
        assert_eq!(before.profile, LifeProfile::default());

        let profile = LifeProfile {
            my_age: 31,
            partner_age: Some(29),
            my_take_home_paise: 15_000_000,
            partner_take_home_paise: 10_000_000,
            monthly_expenses_paise: Some(6_000_000),
            wedding_date: Some("2029-02-14".into()),
            child_birth_year: Some(2030),
            retirement_age: 58,
            ..Default::default()
        };
        let saved = ok(save(State(st.clone()), user(), Json(profile.clone())).await);
        assert!(saved.saved);
        assert_eq!(saved.plan.monthly.surplus_paise, 19_000_000);

        let read = ok(get(State(st.clone()), user()).await);
        assert!(read.saved);
        assert_eq!(read.profile, profile);
        let keys: Vec<&str> = read.plan.goals.iter().map(|g| g.key).collect();
        assert_eq!(keys, vec!["emergency", "wedding", "child_birth", "child_education", "retirement"]);
    }

    #[tokio::test]
    async fn a_child_education_cost_can_be_cleared_to_zero() {
        let st = state().await;
        let with = LifeProfile { child_birth_year: Some(2030), child_education_today_paise: 5_000_000, ..Default::default() };
        let out = ok(save(State(st.clone()), user(), Json(with.clone())).await);
        assert!(out.plan.goals.iter().any(|g| g.key == "child_education"));
        let cleared = LifeProfile { child_education_today_paise: 0, ..with };
        let out = ok(save(State(st.clone()), user(), Json(cleared)).await);
        assert!(!out.plan.goals.iter().any(|g| g.key == "child_education"));
        assert_eq!(ok(get(State(st), user()).await).profile.child_education_today_paise, 0);
    }

    #[tokio::test]
    async fn your_own_return_and_inflation_are_saved_and_kept_sensible() {
        let st = state().await;
        let mine = LifeProfile { equity_return_bps: Some(1000), inflation_bps: Some(550), ..Default::default() };
        ok(save(State(st.clone()), user(), Json(mine.clone())).await);
        assert_eq!(ok(get(State(st.clone()), user()).await).profile, mine);
        for bad in [
            LifeProfile { equity_return_bps: Some(4000), ..Default::default() },
            LifeProfile { equity_return_bps: Some(-1), ..Default::default() },
            LifeProfile { inflation_bps: Some(2500), ..Default::default() },
        ] {
            assert!(save(State(st.clone()), user(), Json(bad)).await.is_err());
        }
        assert_eq!(ok(get(State(st), user()).await).profile, mine, "a refused save changes nothing");
    }

    #[tokio::test]
    async fn a_second_save_replaces_the_first() {
        let st = state().await;
        let first = LifeProfile { my_age: 30, ..Default::default() };
        let second = LifeProfile { my_age: 35, retirement_age: 62, ..Default::default() };
        ok(save(State(st.clone()), user(), Json(first)).await);
        ok(save(State(st.clone()), user(), Json(second)).await);
        let read = ok(get(State(st.clone()), user()).await);
        assert_eq!(read.profile.my_age, 35);
        assert_eq!(read.profile.retirement_age, 62);
    }

    #[tokio::test]
    async fn an_invalid_profile_is_refused_with_400() {
        let st = state().await;
        let bad = LifeProfile { my_age: 40, retirement_age: 40, ..Default::default() };
        match save(State(st.clone()), user(), Json(bad)).await {
            Err(AppError(code, _)) => assert_eq!(code, StatusCode::BAD_REQUEST),
            Ok(_) => panic!("retirement age equal to age should be refused"),
        }
        let past = LifeProfile { wedding_date: Some("2001-01-01".into()), ..Default::default() };
        assert!(matches!(save(State(st.clone()), user(), Json(past)).await, Err(AppError(StatusCode::BAD_REQUEST, _))));
    }
}

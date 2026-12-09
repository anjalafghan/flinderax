//! `/api/rewards/discipline`: the things you do every week, the rewards you promise yourself for
//! keeping them, the star menu, and the discipline fund that pays for the rewards that cost money.
//! The rules are pure in `planner::discipline`; this file reads and writes the rows.
//!
//! - A discipline is ticked by hand (`kind = 'days'`), or read from the bank feed (`'abstain'`: a
//!   day is clean once it is over with no debit it watches for).
//! - The fund is set aside from savings: each month from the one it was set up in puts
//!   `monthly_paise` in, and a claimed reward takes its cost out. A month is written down (and its
//!   amount frozen) in `discipline_fund_months` only when the amount changes or a reward is claimed;
//!   until then it counts at the current amount, so reading never writes. It stays in the reserve,
//!   so `surplus::spare_plan` leaves what it holds alone.
//! - Stars: one for each week kept by doing it, spent on privileges you write yourself.
//! - A partner reward is owed by your partner: they see it, by name only, once you claim it, and
//!   either of you marks it done. Nothing else here is ever shown to them.

use std::collections::HashMap;

use axum::{extract::State, http::StatusCode, Extension, Json};
use nanoid::nanoid;
use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use crate::{
    handlers::{
        common::{bad_request, not_found, today_local, week_start_setting, AppError, User},
        couple::partner_of,
    },
    models::AppState,
    planner::{
        dates::{month_key_of, parse_ymd, quarter_start},
        discipline::{
            abstain_days, best_run, check_refusal, full_weeks, is_recent_week, kept_since, months_due, reward_state, run, skip_refusal,
            skips_left, stars, week_start_of, weeks, Debit, DisciplineIn, RewardState, Watch, Week, MAX_ACTIVE, MAX_WEEKS_TARGET,
        },
        reward_fund::wallet,
    },
    validate,
};

const MAX_NAME_CHARS: usize = 60;
const MAX_NOTE_CHARS: usize = 140;
/// Most rewards one person can have waiting (not removed or claimed), so the list can't grow
/// without bound.
const MAX_REWARDS: i64 = 100;
const MAX_PERKS: i64 = 40;
const MAX_PERK_STARS: i64 = 50;
/// Merchant words an abstain discipline may watch for.
const MAX_WATCH_CHARS: usize = 200;

// ---------------------------------------------------------------------------------------------
// Reading

#[derive(sqlx::FromRow)]
struct DisciplineRow {
    discipline_id: String,
    name: String,
    per_week: i64,
    kind: String,
    watch_words: String,
    watch_category: Option<String>,
    started_on: String,
    stopped_on: Option<String>,
}

struct Loaded {
    row: DisciplineRow,
    input: DisciplineIn,
    weeks: Vec<Week>,
    today_note: String,
    /// Abstain only: whether today is clean so far.
    today_clean: Option<bool>,
    /// Stopped: its weeks end with the last one before the week it was stopped in.
    stopped: bool,
}

/// Which disciplines `load` reads.
#[derive(Clone, Copy)]
enum Which<'a> {
    /// The ones still going.
    Going,
    /// The ones still going, and the stopped ones (for full weeks).
    WithStopped,
    /// One still going.
    One(&'a str),
}

/// The disciplines `which` asks for, oldest first, with their days (ticked, or clean in the bank
/// feed), skips and weeks.
async fn load(db: &sqlx::SqlitePool, user_id: &str, today: Date, ws: i64, which: Which<'_>) -> Result<Vec<Loaded>, AppError> {
    let (only, stopped) = match which {
        Which::Going => (None, false),
        Which::WithStopped => (None, true),
        Which::One(id) => (Some(id), false),
    };
    // ?2: just this one; ?3: stopped ones too (those with a stop day).
    const WHICH: &str = "(?2 IS NULL OR d.discipline_id = ?2) AND (d.archived = 0 OR (?3 AND d.stopped_on IS NOT NULL))";
    let rows: Vec<DisciplineRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.discipline_id, d.name, d.per_week, d.kind, d.watch_words, d.watch_category, d.started_on, d.stopped_on
           FROM disciplines d WHERE d.user_id = ?1 AND {WHICH} ORDER BY d.created_at, d.rowid"
    )))
    .bind(user_id)
    .bind(only)
    .bind(stopped)
    .fetch_all(db)
    .await?;
    let checks: Vec<(String, String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.discipline_id, c.day, c.note FROM discipline_checks c JOIN disciplines d ON d.discipline_id = c.discipline_id
          WHERE d.user_id = ?1 AND {WHICH}"
    )))
    .bind(user_id)
    .bind(only)
    .bind(stopped)
    .fetch_all(db)
    .await?;
    let skips: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT s.discipline_id, s.week_start FROM discipline_skips s JOIN disciplines d ON d.discipline_id = s.discipline_id
          WHERE d.user_id = ?1 AND {WHICH}"
    )))
    .bind(user_id)
    .bind(only)
    .bind(stopped)
    .fetch_all(db)
    .await?;
    // Debits since the earliest abstain discipline started, for the ones read from the bank feed.
    let first_abstain = rows.iter().filter(|r| r.kind == "abstain").map(|r| r.started_on.as_str()).min();
    let debits: Vec<(String, Option<String>, String)> = match first_abstain {
        Some(from) => {
            sqlx::query_as(
                "SELECT occurred_on, merchant, category FROM transactions
                  WHERE user_id = ? AND direction = 'debit' AND occurred_on >= ? AND occurred_on <= ?",
            )
            .bind(user_id)
            .bind(from)
            .bind(today.to_string())
            .fetch_all(db)
            .await?
        }
        None => Vec::new(),
    };
    let debits: Vec<Debit> =
        debits.into_iter().filter_map(|(day, merchant, category)| Some(Debit { day: parse_ymd(&day)?, merchant, category })).collect();

    let mut ticked: HashMap<String, Vec<(Date, String)>> = HashMap::new();
    for (id, day, note) in checks {
        if let Some(d) = parse_ymd(&day) {
            ticked.entry(id).or_default().push((d, note));
        }
    }
    let mut skipped: HashMap<String, Vec<Date>> = HashMap::new();
    for (id, week) in skips {
        if let Some(d) = parse_ymd(&week) {
            skipped.entry(id).or_default().push(d);
        }
    }
    Ok(rows
        .into_iter()
        .map(|row| {
            let started_on = parse_ymd(&row.started_on).unwrap_or(today);
            // A stopped one is read as of the day before the week it was stopped in.
            let stopped = row.stopped_on.as_deref().and_then(parse_ymd);
            let today = stopped.map_or(today, |s| today.min(week_start_of(s, ws) - Duration::days(1)));
            let (checks, today_note, today_clean) = if row.kind == "abstain" {
                let watch = Watch::parse(&row.watch_words, row.watch_category.as_deref());
                let (clean, today_clean) = abstain_days(&watch, started_on, today, &debits);
                (clean, String::new(), Some(today_clean))
            } else {
                let days = ticked.remove(&row.discipline_id).unwrap_or_default();
                let note = days.iter().find(|(d, _)| *d == today).map(|(_, n)| n.clone()).unwrap_or_default();
                (days.into_iter().map(|(d, _)| d).collect(), note, None)
            };
            let input = DisciplineIn {
                per_week: row.per_week,
                started_on,
                checks,
                skips: skipped.remove(&row.discipline_id).unwrap_or_default(),
            };
            let weeks = weeks(&input, today, ws);
            Loaded { stopped: stopped.is_some(), row, input, weeks, today_note, today_clean }
        })
        .collect())
}

/// The months written down so far, and the fund row when one is set.
async fn fund_rows(db: &sqlx::SqlitePool, user_id: &str) -> Result<Option<(i64, String, Vec<String>)>, AppError> {
    let fund: Option<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT monthly_paise, since, (SELECT group_concat(month) FROM discipline_fund_months WHERE user_id = ?1)
           FROM discipline_fund WHERE user_id = ?1",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    Ok(fund.map(|(monthly, since, paid)| (monthly, since, paid.unwrap_or_default().split(',').filter(|m| !m.is_empty()).map(String::from).collect())))
}

/// Writes down every month due up to this one at the current amount, freezing it. Done before the
/// amount changes and before a claim, whose check sums the written months.
async fn settle_fund(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<(), AppError> {
    let Some((monthly, since, paid)) = fund_rows(db, user_id).await? else { return Ok(()) };
    for month in months_due(&since, today, &paid) {
        sqlx::query("INSERT OR IGNORE INTO discipline_fund_months (user_id, month, paid_in_paise) VALUES (?, ?, ?)")
            .bind(user_id)
            .bind(&month)
            .bind(monthly)
            .execute(db)
            .await?;
    }
    Ok(())
}

/// The fund as of `today`; months not yet written down count at the current amount. Never writes.
async fn fund(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<FundOut, AppError> {
    let (written, spent): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE((SELECT SUM(paid_in_paise) FROM discipline_fund_months WHERE user_id = ?1), 0),
                COALESCE((SELECT SUM(claimed_cost_paise) FROM discipline_rewards WHERE user_id = ?1 AND claimed_on IS NOT NULL), 0)",
    )
    .bind(user_id)
    .fetch_one(db)
    .await?;
    let (monthly, due) = match fund_rows(db, user_id).await? {
        Some((monthly, since, paid)) => (Some(monthly), monthly * months_due(&since, today, &paid).len() as i64),
        None => (None, 0),
    };
    let paid_in = written + due;
    Ok(FundOut { monthly_paise: monthly, paid_in_paise: paid_in, spent_paise: spent, balance_paise: wallet(paid_in, spent) })
}

/// What the discipline fund holds as of `today`: money in the reserve that is already spoken for.
pub async fn fund_held(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<i64, AppError> {
    Ok(fund(db, user_id, today).await?.balance_paise)
}

/// Stars (earned, spent): the disciplines still going, plus what stopped ones banked.
async fn star_totals(db: &sqlx::SqlitePool, user_id: &str, all: &[Loaded]) -> Result<(i64, i64), AppError> {
    let (banked, spent): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE((SELECT SUM(stars_banked) FROM disciplines WHERE user_id = ?1 AND archived = 1), 0),
                COALESCE((SELECT SUM(stars) FROM discipline_perk_spends WHERE user_id = ?1), 0)",
    )
    .bind(user_id)
    .fetch_one(db)
    .await?;
    Ok((banked + all.iter().map(|l| stars(&l.weeks)).sum::<i64>(), spent))
}

#[derive(sqlx::FromRow)]
struct RewardRow {
    reward_id: String,
    name: String,
    kind: String,
    discipline_id: Option<String>,
    weeks_target: i64,
    cost_paise: i64,
    set_on: String,
    claimed_on: Option<String>,
    done_on: Option<String>,
}

const REWARD_COLS: &str = "r.reward_id, r.name, r.kind, r.discipline_id, r.weeks_target, r.cost_paise, r.set_on, r.claimed_on, r.done_on";

/// The full weeks across `all` (load them `WithStopped`).
fn full(all: &[Loaded], today: Date, ws: i64) -> Vec<Week> {
    full_weeks(&all.iter().map(|l| l.weeks.as_slice()).collect::<Vec<_>>(), today, ws)
}

/// Kept weeks toward a reward since the week it was set; `None` when its discipline is gone.
/// `full` is the full weeks, for a reward with no discipline.
fn progress(r: &RewardRow, all: &[Loaded], full: &[Week], today: Date, ws: i64) -> Option<i64> {
    let from = week_start_of(parse_ymd(&r.set_on).unwrap_or(today), ws);
    match &r.discipline_id {
        Some(id) => all.iter().find(|l| &l.row.discipline_id == id).map(|l| kept_since(&l.weeks, from)),
        None => Some(kept_since(full, from)),
    }
}

// ---------------------------------------------------------------------------------------------
// The overview

#[derive(Serialize)]
pub struct DayOut {
    pub day: String,
    pub done: bool,
    /// Can be ticked or unticked now (this week or last, not ahead of today; never for abstain).
    pub can_change: bool,
}

#[derive(Serialize)]
pub struct WeekOut {
    pub start: String,
    pub days: Vec<DayOut>,
    pub done: i64,
    /// Days it asks for: `per_week`, fewer in the week it started.
    pub need: i64,
    pub kept: bool,
    pub skipped: bool,
    pub can_skip: bool,
}

#[derive(Serialize)]
pub struct DisciplineOut {
    pub discipline_id: String,
    pub name: String,
    pub per_week: i64,
    /// days | abstain
    pub kind: String,
    pub watch_words: String,
    pub watch_category: Option<String>,
    pub this_week: WeekOut,
    /// Last week, once it started before last week ended.
    pub last_week: Option<WeekOut>,
    /// Kept weeks in a row.
    pub run: i64,
    pub best_run: i64,
    pub stars: i64,
    /// Let-offs still free this month (0 or 1).
    pub skips_left: i64,
    pub done_today: bool,
    pub today_note: String,
    /// Abstain only: no debit it watches for today, so far.
    pub today_clean: Option<bool>,
}

#[derive(Serialize)]
pub struct RewardOut {
    pub reward_id: String,
    pub name: String,
    /// treat | wildcard | partner
    pub kind: String,
    /// None: counts full weeks (every discipline kept).
    pub discipline_id: Option<String>,
    pub weeks_target: i64,
    pub progress: i64,
    pub cost_paise: i64,
    pub state: RewardState,
    pub claimed_on: Option<String>,
    /// A partner reward your partner has given you.
    pub done_on: Option<String>,
}

#[derive(Serialize)]
pub struct FundOut {
    /// None until a monthly amount is set.
    pub monthly_paise: Option<i64>,
    pub paid_in_paise: i64,
    pub spent_paise: i64,
    pub balance_paise: i64,
}

#[derive(Serialize)]
pub struct PerkOut {
    pub perk_id: String,
    pub name: String,
    pub note: String,
    pub stars: i64,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct SpendOut {
    pub spend_id: String,
    pub name: String,
    pub stars: i64,
    pub spent_on: String,
}

#[derive(Serialize)]
pub struct StarsOut {
    pub earned: i64,
    pub spent: i64,
    pub balance: i64,
    pub perks: Vec<PerkOut>,
    /// The latest spends, newest first.
    pub recent: Vec<SpendOut>,
}

/// A partner reward your partner claimed: you owe it.
#[derive(Serialize, sqlx::FromRow)]
pub struct OwedOut {
    pub reward_id: String,
    pub name: String,
    pub claimed_on: String,
}

#[derive(Serialize)]
pub struct Overview {
    pub today: String,
    pub max_active: i64,
    pub disciplines: Vec<DisciplineOut>,
    /// Weeks in a row in which every discipline was kept.
    pub full_run: i64,
    /// Kept weeks this quarter, across disciplines.
    pub quarter_kept: i64,
    pub rewards: Vec<RewardOut>,
    pub fund: FundOut,
    pub stars: StarsOut,
    pub partner_name: Option<String>,
    pub owed_by_me: Vec<OwedOut>,
}

fn week_out(l: &Loaded, start: Date, today: Date, ws: i64) -> Option<WeekOut> {
    let w = l.weeks.iter().find(|w| w.start == start)?;
    let manual = l.row.kind == "days";
    let days = (0..7)
        .map(|i| {
            let day = start + Duration::days(i);
            DayOut {
                day: day.to_string(),
                done: l.input.checks.contains(&day),
                can_change: manual && check_refusal(l.input.started_on, day, today, ws).is_none(),
            }
        })
        .collect();
    Some(WeekOut {
        start: start.to_string(),
        days,
        done: w.done,
        need: w.need,
        kept: w.kept,
        skipped: w.skipped,
        can_skip: skip_refusal(&l.input, start, today, ws).is_none(),
    })
}

async fn compute(state: &AppState, user_id: &str, today: Date) -> Result<Overview, AppError> {
    let db = &state.db;
    let ws = week_start_setting(db, user_id).await?;
    let loaded = load(db, user_id, today, ws, Which::WithStopped).await?;
    let full = full(&loaded, today, ws);
    let q = quarter_start(today);
    let quarter_kept = loaded.iter().flat_map(|l| l.weeks.iter()).filter(|w| w.kept && w.start >= q).count() as i64;
    let all: Vec<Loaded> = loaded.into_iter().filter(|l| !l.stopped).collect();
    let this = week_start_of(today, ws);
    let disciplines = all
        .iter()
        .filter_map(|l| {
            Some(DisciplineOut {
                discipline_id: l.row.discipline_id.clone(),
                name: l.row.name.clone(),
                per_week: l.row.per_week,
                kind: l.row.kind.clone(),
                watch_words: l.row.watch_words.clone(),
                watch_category: l.row.watch_category.clone(),
                this_week: week_out(l, this, today, ws)?,
                last_week: week_out(l, this - Duration::days(7), today, ws),
                run: run(&l.weeks),
                best_run: best_run(&l.weeks),
                stars: stars(&l.weeks),
                skips_left: skips_left(&l.input, today, ws),
                done_today: l.input.checks.contains(&today),
                today_note: l.today_note.clone(),
                today_clean: l.today_clean,
            })
        })
        .collect();
    let rows: Vec<RewardRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {REWARD_COLS} FROM discipline_rewards r
          WHERE r.user_id = ? AND r.archived = 0
            AND (r.discipline_id IS NULL OR r.discipline_id IN (SELECT discipline_id FROM disciplines WHERE archived = 0))
          ORDER BY r.claimed_on IS NOT NULL, r.created_at, r.rowid"
    )))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let rewards = rows
        .into_iter()
        .map(|r| {
            let p = progress(&r, &all, &full, today, ws).unwrap_or(0);
            RewardOut {
                state: reward_state(p, r.weeks_target, r.claimed_on.is_some()),
                progress: p.min(r.weeks_target),
                reward_id: r.reward_id,
                name: r.name,
                kind: r.kind,
                discipline_id: r.discipline_id,
                weeks_target: r.weeks_target,
                cost_paise: r.cost_paise,
                claimed_on: r.claimed_on,
                done_on: r.done_on,
            }
        })
        .collect();
    let fund = fund(db, user_id, today).await?;
    let (earned, spent) = star_totals(db, user_id, &all).await?;
    let perks: Vec<(String, String, String, i64)> =
        sqlx::query_as("SELECT perk_id, name, note, stars FROM discipline_perks WHERE user_id = ? AND archived = 0 ORDER BY stars, created_at, rowid")
            .bind(user_id)
            .fetch_all(db)
            .await?;
    let recent: Vec<SpendOut> = sqlx::query_as(
        "SELECT s.spend_id, p.name, s.stars, s.spent_on FROM discipline_perk_spends s JOIN discipline_perks p ON p.perk_id = s.perk_id
          WHERE s.user_id = ? ORDER BY s.spent_on DESC, s.created_at DESC, s.rowid DESC LIMIT 3",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let partner = partner_of(db, user_id).await?;
    let owed_by_me: Vec<OwedOut> = match &partner {
        Some((pid, _)) => {
            sqlx::query_as(
                "SELECT reward_id, name, claimed_on FROM discipline_rewards
                  WHERE user_id = ? AND kind = 'partner' AND archived = 0 AND claimed_on IS NOT NULL AND done_on IS NULL
                  ORDER BY claimed_on, rowid",
            )
            .bind(pid)
            .fetch_all(db)
            .await?
        }
        None => Vec::new(),
    };
    Ok(Overview {
        today: today.to_string(),
        max_active: MAX_ACTIVE,
        full_run: run(&full),
        quarter_kept,
        disciplines,
        rewards,
        fund,
        stars: StarsOut {
            earned,
            spent,
            balance: wallet(earned, spent),
            perks: perks.into_iter().map(|(perk_id, name, note, stars)| PerkOut { perk_id, name, note, stars }).collect(),
            recent,
        },
        partner_name: partner.map(|(_, n)| n),
        owed_by_me,
    })
}

pub async fn overview(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Overview>, AppError> {
    Ok(Json(compute(&state, &user_id, today_local()).await?))
}

// ---------------------------------------------------------------------------------------------
// Disciplines

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

#[derive(Serialize)]
pub struct Created {
    pub id: String,
    pub status: bool,
}

fn clean_text(text: &str, what: &str, max: usize) -> Result<String, AppError> {
    let text = text.trim().to_string();
    if text.is_empty() || text.chars().count() > max {
        return Err(bad_request(format!("Give the {what} a name of up to {max} characters")));
    }
    Ok(text)
}

fn clean_name(name: &str, what: &str) -> Result<String, AppError> {
    clean_text(name, what, MAX_NAME_CHARS)
}

fn clean_note(note: Option<&str>) -> Result<String, AppError> {
    let note = note.unwrap_or("").trim().to_string();
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(bad_request(format!("Keep the note to {MAX_NOTE_CHARS} characters")));
    }
    Ok(note)
}

fn check_per_week(n: i64) -> Result<i64, AppError> {
    if (1..=7).contains(&n) {
        Ok(n)
    } else {
        Err(bad_request("Days a week must be between 1 and 7"))
    }
}

#[derive(Deserialize)]
pub struct CreatePayload {
    pub name: String,
    pub per_week: i64,
    /// days (default) | abstain
    pub kind: Option<String>,
    /// Abstain: merchant words, comma-separated ("swiggy, zomato").
    pub watch_words: Option<String>,
    /// Abstain: a category whose debits break it ("shopping").
    pub watch_category: Option<String>,
}

pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CreatePayload>) -> Result<Json<Created>, AppError> {
    let name = clean_name(&p.name, "discipline")?;
    let per_week = check_per_week(p.per_week)?;
    let kind = p.kind.as_deref().unwrap_or("days");
    let (words, category) = match kind {
        "days" => (String::new(), None),
        "abstain" => {
            let words = p.watch_words.as_deref().unwrap_or("").trim().to_string();
            if words.chars().count() > MAX_WATCH_CHARS {
                return Err(bad_request(format!("Keep the words to {MAX_WATCH_CHARS} characters")));
            }
            let category = p.watch_category.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(str::to_lowercase);
            if Watch::parse(&words, category.as_deref()).is_empty() {
                return Err(bad_request("Say what to watch your bank texts for: a shop's name or a category"));
            }
            (words, category)
        }
        _ => return Err(bad_request("kind must be days or abstain")),
    };
    let id = nanoid!();
    // One statement counts and inserts, so two quick taps can't pass the limit.
    let res = sqlx::query(
        "INSERT INTO disciplines (discipline_id, user_id, name, per_week, kind, watch_words, watch_category, started_on)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 WHERE (SELECT COUNT(*) FROM disciplines WHERE user_id = ?2 AND archived = 0) < ?9",
    )
    .bind(&id)
    .bind(&user_id)
    .bind(&name)
    .bind(per_week)
    .bind(kind)
    .bind(&words)
    .bind(&category)
    .bind(today_local().to_string())
    .bind(MAX_ACTIVE)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(bad_request(format!("{MAX_ACTIVE} at once is plenty. Remove one before adding another")));
    }
    Ok(Json(Created { id, status: true }))
}

#[derive(Deserialize)]
pub struct DisciplineRef {
    pub discipline_id: String,
}

/// One discipline still going, with its rows, or 404.
async fn one(state: &AppState, user_id: &str, id: &str, today: Date, ws: i64) -> Result<Loaded, AppError> {
    load(&state.db, user_id, today, ws, Which::One(id)).await?.pop().ok_or_else(|| not_found("Discipline not found"))
}

/// Stops a discipline. It is kept (archived) so a claimed reward hung on it keeps its history, and
/// the stars its weeks earned are banked.
pub async fn remove(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<DisciplineRef>) -> Result<Json<Done>, AppError> {
    let today = today_local();
    let ws = week_start_setting(&state.db, &user_id).await?;
    let l = one(&state, &user_id, &p.discipline_id, today, ws).await?;
    let banked = stars(&l.weeks);
    sqlx::query("UPDATE disciplines SET archived = 1, stars_banked = ?, stopped_on = ? WHERE discipline_id = ? AND user_id = ? AND archived = 0")
        .bind(banked)
        .bind(today.to_string())
        .bind(&p.discipline_id)
        .bind(&user_id)
        .execute(&state.db)
        .await?;
    Ok(Json(Done { status: true }))
}

#[derive(Deserialize)]
pub struct CheckPayload {
    pub discipline_id: String,
    /// 'YYYY-MM-DD'
    pub day: String,
    pub done: bool,
    /// A line about it, kept with the day. Missing keeps the day's note; "" clears it.
    pub note: Option<String>,
}

/// Ticks (or unticks) a day: this week or last, never ahead of today. Abstain disciplines are read
/// from the bank feed and can't be ticked.
pub async fn check(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CheckPayload>) -> Result<Json<Done>, AppError> {
    let today = today_local();
    let ws = week_start_setting(&state.db, &user_id).await?;
    let day = parse_ymd(&p.day).ok_or_else(|| bad_request("The day must look like 2026-12-09"))?;
    let note = clean_note(p.note.as_deref())?;
    let l = one(&state, &user_id, &p.discipline_id, today, ws).await?;
    if l.row.kind == "abstain" {
        return Err(bad_request("This one is read from your bank texts: nothing to tick"));
    }
    if let Some(why) = check_refusal(l.input.started_on, day, today, ws) {
        return Err(bad_request(why));
    }
    if p.done {
        sqlx::query(
            "INSERT INTO discipline_checks (discipline_id, user_id, day, note) VALUES (?, ?, ?, ?)
             ON CONFLICT(discipline_id, day) DO UPDATE SET note = CASE WHEN ? THEN excluded.note ELSE note END",
        )
        .bind(&p.discipline_id)
        .bind(&user_id)
        .bind(day.to_string())
        .bind(&note)
        .bind(p.note.is_some())
        .execute(&state.db)
        .await?;
    } else {
        sqlx::query("DELETE FROM discipline_checks WHERE discipline_id = ? AND user_id = ? AND day = ?")
            .bind(&p.discipline_id)
            .bind(&user_id)
            .bind(day.to_string())
            .execute(&state.db)
            .await?;
    }
    Ok(Json(Done { status: true }))
}

#[derive(Deserialize)]
pub struct SkipPayload {
    pub discipline_id: String,
    /// The week's first day, 'YYYY-MM-DD'.
    pub week_start: String,
    /// false takes a skip back.
    pub skip: bool,
}

/// Lets a week off (one a month), or takes that back.
pub async fn skip(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SkipPayload>) -> Result<Json<Done>, AppError> {
    let today = today_local();
    let ws = week_start_setting(&state.db, &user_id).await?;
    let week = parse_ymd(&p.week_start).ok_or_else(|| bad_request("The week must look like 2026-12-07"))?;
    let l = one(&state, &user_id, &p.discipline_id, today, ws).await?;
    if p.skip {
        if let Some(why) = skip_refusal(&l.input, week, today, ws) {
            return Err(bad_request(why));
        }
        sqlx::query("INSERT OR IGNORE INTO discipline_skips (discipline_id, user_id, week_start) VALUES (?, ?, ?)")
            .bind(&p.discipline_id)
            .bind(&user_id)
            .bind(week.to_string())
            .execute(&state.db)
            .await?;
    } else {
        if !is_recent_week(week, today, ws) {
            return Err(bad_request("Only this week or last week can be changed."));
        }
        sqlx::query("DELETE FROM discipline_skips WHERE discipline_id = ? AND user_id = ? AND week_start = ?")
            .bind(&p.discipline_id)
            .bind(&user_id)
            .bind(week.to_string())
            .execute(&state.db)
            .await?;
    }
    Ok(Json(Done { status: true }))
}

// ---------------------------------------------------------------------------------------------
// Rewards

#[derive(Deserialize)]
pub struct RewardPayload {
    pub name: String,
    /// treat (default) | wildcard | partner
    pub kind: Option<String>,
    /// None: unlocks on full weeks (every discipline kept).
    pub discipline_id: Option<String>,
    pub weeks_target: i64,
    /// A treat's cost from the discipline fund; 0 or missing for a free one.
    pub cost_paise: Option<i64>,
}

pub async fn create_reward(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<RewardPayload>) -> Result<Json<Created>, AppError> {
    let name = clean_name(&p.name, "reward")?;
    if !(1..=MAX_WEEKS_TARGET).contains(&p.weeks_target) {
        return Err(bad_request(format!("The weeks must be between 1 and {MAX_WEEKS_TARGET}")));
    }
    let kind = p.kind.as_deref().unwrap_or("treat");
    let cost = match kind {
        "treat" => validate::non_negative_amount(p.cost_paise.unwrap_or(0)).map_err(|e| bad_request(format!("The cost: {e}")))?,
        "wildcard" => 0,
        "partner" => {
            if partner_of(&state.db, &user_id).await?.is_none() {
                return Err(bad_request("A reward your partner gives needs the two of you linked in Dates first"));
            }
            0
        }
        _ => return Err(bad_request("kind must be treat, wildcard or partner")),
    };
    if let Some(id) = &p.discipline_id {
        let mine: Option<String> = sqlx::query_scalar("SELECT discipline_id FROM disciplines WHERE discipline_id = ? AND user_id = ? AND archived = 0")
            .bind(id)
            .bind(&user_id)
            .fetch_optional(&state.db)
            .await?;
        if mine.is_none() {
            return Err(not_found("Discipline not found"));
        }
    }
    let id = nanoid!();
    let res = sqlx::query(
        "INSERT INTO discipline_rewards (reward_id, user_id, discipline_id, kind, name, weeks_target, cost_paise, set_on)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
          WHERE (SELECT COUNT(*) FROM discipline_rewards WHERE user_id = ?2 AND archived = 0 AND claimed_on IS NULL) < ?9",
    )
    .bind(&id)
    .bind(&user_id)
    .bind(&p.discipline_id)
    .bind(kind)
    .bind(&name)
    .bind(p.weeks_target)
    .bind(cost)
    .bind(today_local().to_string())
    .bind(MAX_REWARDS)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(bad_request(format!("{MAX_REWARDS} rewards waiting is a lot. Remove some you no longer want first")));
    }
    Ok(Json(Created { id, status: true }))
}

#[derive(Deserialize)]
pub struct RewardRef {
    pub reward_id: String,
}

/// Takes a reward off the list. A claimed one's cost stays spent.
pub async fn remove_reward(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<RewardRef>) -> Result<Json<Done>, AppError> {
    let res = sqlx::query("UPDATE discipline_rewards SET archived = 1 WHERE reward_id = ? AND user_id = ? AND archived = 0")
        .bind(&p.reward_id)
        .bind(&user_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Reward not found"));
    }
    Ok(Json(Done { status: true }))
}

/// Claims an earned reward, once; a treat's cost comes out of the discipline fund.
pub async fn claim_reward(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<RewardRef>) -> Result<Json<Done>, AppError> {
    let (db, user_id, reward_id, today) = (&state.db, user_id.as_str(), p.reward_id.as_str(), today_local());
    let r: Option<RewardRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {REWARD_COLS} FROM discipline_rewards r WHERE r.reward_id = ? AND r.user_id = ? AND r.archived = 0"
    )))
    .bind(reward_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    let Some(r) = r else { return Err(not_found("Reward not found")) };
    if r.claimed_on.is_some() {
        return Err(AppError(StatusCode::CONFLICT, "You already claimed that one".into()));
    }
    let ws = week_start_setting(db, user_id).await?;
    let (all, full) = match r.discipline_id.as_deref() {
        Some(id) => (load(db, user_id, today, ws, Which::One(id)).await?, Vec::new()),
        None => {
            let loaded = load(db, user_id, today, ws, Which::WithStopped).await?;
            (Vec::new(), full(&loaded, today, ws))
        }
    };
    let Some(p) = progress(&r, &all, &full, today, ws) else { return Err(not_found("Reward not found")) };
    if reward_state(p, r.weeks_target, false) != RewardState::Earned {
        return Err(bad_request(format!("Not earned yet: {p} of {} weeks", r.weeks_target)));
    }
    settle_fund(db, user_id, today).await?;
    // One statement checks the fund and claims, so two taps at once can't both spend it.
    let res = sqlx::query(
        "UPDATE discipline_rewards SET claimed_on = ?1, claimed_cost_paise = cost_paise
          WHERE reward_id = ?2 AND user_id = ?3 AND archived = 0 AND claimed_on IS NULL
            AND cost_paise <= COALESCE((SELECT SUM(paid_in_paise) FROM discipline_fund_months WHERE user_id = ?3), 0)
                            - COALESCE((SELECT SUM(claimed_cost_paise) FROM discipline_rewards WHERE user_id = ?3 AND claimed_on IS NOT NULL), 0)",
    )
    .bind(today.to_string())
    .bind(reward_id)
    .bind(user_id)
    .execute(db)
    .await?;
    if res.rows_affected() == 0 {
        let claimed: Option<Option<String>> = sqlx::query_scalar("SELECT claimed_on FROM discipline_rewards WHERE reward_id = ?")
            .bind(reward_id)
            .fetch_optional(db)
            .await?;
        if claimed.flatten().is_some() {
            return Err(AppError(StatusCode::CONFLICT, "You already claimed that one".into()));
        }
        let left = fund(db, user_id, today).await?.balance_paise;
        return Err(bad_request(format!(
            "The discipline fund holds ₹{}, and this costs ₹{}. It fills from savings each month",
            validate::plain_rupees(left),
            validate::plain_rupees(r.cost_paise)
        )));
    }
    Ok(Json(Done { status: true }))
}

/// Takes a claim back (you didn't get it after all): its cost goes back into the fund. A partner
/// reward already given can't be taken back.
pub async fn unclaim_reward(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<RewardRef>) -> Result<Json<Done>, AppError> {
    let res = sqlx::query(
        "UPDATE discipline_rewards SET claimed_on = NULL, claimed_cost_paise = NULL
          WHERE reward_id = ? AND user_id = ? AND claimed_on IS NOT NULL AND done_on IS NULL",
    )
    .bind(&p.reward_id)
    .bind(&user_id)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("That reward isn't claimed"));
    }
    Ok(Json(Done { status: true }))
}

/// Marks a claimed partner reward as given. Either of you can: the one who earned it, or the
/// partner who owes it.
pub async fn reward_done(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<RewardRef>) -> Result<Json<Done>, AppError> {
    let partner = partner_of(&state.db, &user_id).await?.map(|(id, _)| id).unwrap_or_default();
    let res = sqlx::query(
        "UPDATE discipline_rewards SET done_on = ?
          WHERE reward_id = ? AND kind = 'partner' AND claimed_on IS NOT NULL AND done_on IS NULL AND archived = 0
            AND (user_id = ? OR user_id = ?)",
    )
    .bind(today_local().to_string())
    .bind(&p.reward_id)
    .bind(&user_id)
    .bind(&partner)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Nothing owed on that one"));
    }
    Ok(Json(Done { status: true }))
}

// ---------------------------------------------------------------------------------------------
// The star menu

#[derive(Deserialize)]
pub struct PerkPayload {
    pub name: String,
    pub note: Option<String>,
    pub stars: i64,
}

pub async fn create_perk(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<PerkPayload>) -> Result<Json<Created>, AppError> {
    let name = clean_name(&p.name, "privilege")?;
    let note = clean_note(p.note.as_deref())?;
    if !(1..=MAX_PERK_STARS).contains(&p.stars) {
        return Err(bad_request(format!("Stars must be between 1 and {MAX_PERK_STARS}")));
    }
    let id = nanoid!();
    let res = sqlx::query(
        "INSERT INTO discipline_perks (perk_id, user_id, name, note, stars)
         SELECT ?1, ?2, ?3, ?4, ?5 WHERE (SELECT COUNT(*) FROM discipline_perks WHERE user_id = ?2 AND archived = 0) < ?6",
    )
    .bind(&id)
    .bind(&user_id)
    .bind(&name)
    .bind(&note)
    .bind(p.stars)
    .bind(MAX_PERKS)
    .execute(&state.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(bad_request("That's a long menu. Remove something first"));
    }
    Ok(Json(Created { id, status: true }))
}

#[derive(Deserialize)]
pub struct PerkRef {
    pub perk_id: String,
}

pub async fn remove_perk(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<PerkRef>) -> Result<Json<Done>, AppError> {
    let res = sqlx::query("UPDATE discipline_perks SET archived = 1 WHERE perk_id = ? AND user_id = ? AND archived = 0")
        .bind(&p.perk_id)
        .bind(&user_id)
        .execute(&state.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(not_found("Not on your menu"));
    }
    Ok(Json(Done { status: true }))
}

/// Spends stars on a privilege, if you have enough.
pub async fn spend_perk(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<PerkRef>) -> Result<Json<Done>, AppError> {
    let db = &state.db;
    let today = today_local();
    let ws = week_start_setting(db, &user_id).await?;
    let all = load(db, &user_id, today, ws, Which::Going).await?;
    let (earned, spent) = star_totals(db, &user_id, &all).await?;
    // One statement checks the balance and spends, so two taps at once can't overspend.
    let res = sqlx::query(
        "INSERT INTO discipline_perk_spends (spend_id, perk_id, user_id, stars, spent_on)
         SELECT ?1, p.perk_id, ?2, p.stars, ?3 FROM discipline_perks p
          WHERE p.perk_id = ?4 AND p.user_id = ?2 AND p.archived = 0
            AND p.stars + COALESCE((SELECT SUM(stars) FROM discipline_perk_spends WHERE user_id = ?2), 0) <= ?5",
    )
    .bind(nanoid!())
    .bind(&user_id)
    .bind(today.to_string())
    .bind(&p.perk_id)
    .bind(earned)
    .execute(db)
    .await?;
    if res.rows_affected() == 0 {
        let cost: Option<i64> = sqlx::query_scalar("SELECT stars FROM discipline_perks WHERE perk_id = ? AND user_id = ? AND archived = 0")
            .bind(&p.perk_id)
            .bind(&user_id)
            .fetch_optional(db)
            .await?;
        let Some(cost) = cost else { return Err(not_found("Not on your menu")) };
        let have = wallet(earned, spent);
        return Err(bad_request(format!("That takes {cost} stars and you have {have}. Each kept week earns one")));
    }
    Ok(Json(Done { status: true }))
}

// ---------------------------------------------------------------------------------------------
// The fund

#[derive(Deserialize)]
pub struct FundPayload {
    /// Set aside from savings each month; 0 stops it filling (what it holds stays).
    pub monthly_paise: i64,
}

/// Sets what the fund takes from savings each month. It starts this month; a change applies to
/// this month and every one after, never to months already gone.
pub async fn set_fund(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<FundPayload>) -> Result<Json<Done>, AppError> {
    let monthly = validate::non_negative_amount(p.monthly_paise).map_err(|e| bad_request(format!("The monthly amount: {e}")))?;
    let today = today_local();
    let month = month_key_of(today);
    // Months gone keep the amount they had.
    settle_fund(&state.db, &user_id, today).await?;
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO discipline_fund (user_id, monthly_paise, since) VALUES (?, ?, ?)
         ON CONFLICT(user_id) DO UPDATE SET monthly_paise = excluded.monthly_paise, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(&user_id)
    .bind(monthly)
    .bind(&month)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO discipline_fund_months (user_id, month, paid_in_paise) VALUES (?, ?, ?)
         ON CONFLICT(user_id, month) DO UPDATE SET paid_in_paise = excluded.paid_in_paise",
    )
    .bind(&user_id)
    .bind(&month)
    .bind(monthly)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Done { status: true }))
}

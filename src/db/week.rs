//! The weekly check's SQL: what `PlanInput.week` reads ([`load`]), the frozen weeks settling writes
//! ([`freeze`]), and the week routes' writes. Every query filters by the caller's `user_id`. Days
//! are bound from `today`; nothing here reads the clock.

use std::collections::HashSet;

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime};

use super::money::{answers::load_ledger, cards::card_snaps, Mode};
use super::money::load_input_with;
use crate::rules::money::card_spend::transaction_amount;
use crate::rules::week::out;
use crate::{
    http::error::AppError,
    rules::{
        dates::{parse_ymd_prefix, week_start_of},
        money::{
            input::{BankRow, IncomeIn, PlanInput, Role},
            questions::{cred_pairs, CRED_DAYS},
            Plan,
        },
        week::{cards, Habit, SpendRowIn, TickIn, WeekIn, WeekResultIn},
    },
};

/// The weekly check's own settings. With no settings row: Monday, 3, 5, no cap, no jar.
pub struct WeekSettings {
    /// 0 = Sunday.
    pub week_start: i64,
    pub gym_days: i64,
    pub healthy_days: i64,
    pub eating_out_cap: Option<i64>,
    pub treat_since: Option<Date>,
}

type SettingsRow = (i64, i64, i64, Option<i64>, Option<String>);

/// [`WeekSettings`] for `user_id`.
pub async fn settings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<WeekSettings> {
    let row: Option<SettingsRow> =
        sqlx::query_as("SELECT week_start, gym_days, healthy_days, eating_out_cap_paise, treat_since FROM user_settings WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(conn)
            .await?;
    let (week_start, gym_days, healthy_days, eating_out_cap, since) = row.unwrap_or((1, 3, 5, None, None));
    Ok(WeekSettings { week_start, gym_days, healthy_days, eating_out_cap, treat_since: since.as_deref().and_then(parse_ymd_prefix) })
}

/// Every frozen week, oldest first.
async fn results(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<WeekResultIn>> {
    let rows: Vec<(String, i64, i64, i64, i64, bool, i64)> =
        sqlx::query_as("SELECT week_start, gym_days, healthy_days, spent_paise, share_paise, good, COALESCE(reward_units, 5 * good) FROM week_results WHERE user_id = ? ORDER BY week_start")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(start, gym, healthy, spent, share, good, reward_units)| Some(WeekResultIn { reward_units, week_start: parse_ymd_prefix(&start)?, gym, healthy, spent, share, good }))
        .collect())
}

/// Whether `user_id` has a frozen week (F-I12: the day weeks start on is then fixed).
pub async fn has_results(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM week_results WHERE user_id = ?)").bind(user_id).fetch_one(conn).await
}

/// The day of the first tick, if any.
async fn first_tick(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Option<Date>> {
    let day: Option<String> = sqlx::query_scalar("SELECT MIN(day) FROM week_ticks WHERE user_id = ?").bind(user_id).fetch_one(conn).await?;
    Ok(day.as_deref().and_then(parse_ymd_prefix))
}

/// ?1's partner, while both of them share their ticks with each other in the couple they are in.
const SHARER: &str = "
    SELECT theirs.user_id FROM couples c
      JOIN habit_shares mine ON mine.couple_id = c.couple_id AND mine.user_id = ?1
      JOIN habit_shares theirs ON theirs.couple_id = c.couple_id AND theirs.user_id <> ?1
     WHERE (c.user_0 = ?1 AND c.user_1 = theirs.user_id) OR (c.user_1 = ?1 AND c.user_0 = theirs.user_id)";

/// Who has said yes to showing the days both did a habit; `None` without a partner.
pub async fn sharing(db: &sqlx::SqlitePool, user_id: &str) -> sqlx::Result<Option<crate::http::week::Sharing>> {
    let said: Option<(bool, bool)> = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM habit_shares s WHERE s.couple_id = c.couple_id AND s.user_id = ?1),
                EXISTS (SELECT 1 FROM habit_shares s WHERE s.couple_id = c.couple_id AND s.user_id = CASE WHEN c.user_0 = ?1 THEN c.user_1 ELSE c.user_0 END)
           FROM couples c WHERE (c.user_0 = ?1 OR c.user_1 = ?1) AND c.user_0 IS NOT NULL AND c.user_1 IS NOT NULL",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    Ok(said.map(|(mine, theirs)| crate::http::week::Sharing { mine, theirs }))
}

/// Your own yes or no, for the couple you are in; without a partner nothing is kept.
pub async fn set_sharing(db: &sqlx::SqlitePool, user_id: &str, on: bool, now: time::OffsetDateTime) -> sqlx::Result<()> {
    let sql = if on {
        "INSERT OR REPLACE INTO habit_shares (user_id, couple_id, created_at)
         SELECT ?1, couple_id, ?2 FROM couples WHERE (user_0 = ?1 OR user_1 = ?1) AND user_0 IS NOT NULL AND user_1 IS NOT NULL"
    } else {
        "DELETE FROM habit_shares WHERE user_id = ?1 AND ?2 IS NOT NULL"
    };
    sqlx::query(sql).bind(user_id).bind(crate::time::to_rfc3339(now)).execute(db).await.map(|_| ())
}

/// The days of `year` with a gym or eating answer or a date, up to `today`, and the first year with
/// any. Dates are your couple's kept ones, never a surprise still sealed from you.
pub async fn habit_year(db: &sqlx::SqlitePool, user_id: &str, year: i32, today: Date, offset_minutes: i64) -> sqlx::Result<(i32, Vec<crate::http::week::HabitDay>)> {
    const DAYS: &str = "
        WITH d(day, gym, healthy, dates) AS (
          SELECT day, CASE WHEN habit = 'gym' THEN done END, CASE WHEN habit = 'healthy' THEN done END, 0 FROM week_ticks WHERE user_id = ?1
          UNION ALL
          SELECT date(COALESCE(h.planned_at, h.picked_at) + ?2 * 60, 'unixepoch'), NULL, NULL, 1
            FROM joy_history h JOIN couples c ON c.couple_id = h.couple_id
           WHERE h.outcome = 'did_it' AND (c.user_0 = ?1 OR c.user_1 = ?1)
             AND (h.surprise = 0 OR h.revealed = 1 OR h.drawn_by = CASE WHEN c.user_0 = ?1 THEN 0 ELSE 1 END))";
    let first: Option<i32> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("{DAYS} SELECT CAST(substr(MIN(day), 1, 4) AS INTEGER) FROM d WHERE day <= ?3")))
        .bind(user_id)
        .bind(offset_minutes)
        .bind(today.to_string())
        .fetch_one(db)
        .await?;
    let days = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{DAYS} SELECT day, MAX(gym) AS gym, MAX(healthy) AS healthy, MAX(dates) AS dates,
                COALESCE(MAX(gym), 0) AND EXISTS (SELECT 1 FROM week_ticks t WHERE t.day = d.day AND t.habit = 'gym' AND t.done = 1 AND t.user_id = ({SHARER})) AS both_gym,
                COALESCE(MAX(healthy), 0) AND EXISTS (SELECT 1 FROM week_ticks t WHERE t.day = d.day AND t.habit = 'healthy' AND t.done = 1 AND t.user_id = ({SHARER})) AS both_healthy
           FROM d WHERE day <= ?3 AND substr(day, 1, 4) = ?4 GROUP BY day ORDER BY day"
    )))
    .bind(user_id)
    .bind(offset_minutes)
    .bind(today.to_string())
    .bind(year.to_string())
    .fetch_all(db)
    .await?;
    Ok((first.unwrap_or(year), days))
}

/// The ticks in `[from, today]`.
async fn ticks(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date) -> sqlx::Result<Vec<TickIn>> {
    let rows: Vec<(String, String, bool)> = sqlx::query_as("SELECT day, habit, done FROM week_ticks WHERE user_id = ? AND day >= ? AND day <= ? ORDER BY day, habit")
        .bind(user_id)
        .bind(from.to_string())
        .bind(today.to_string())
        .fetch_all(conn)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, habit, done)| {
            let habit = match habit.as_str() {
                "gym" => Habit::Gym,
                "healthy" => Habit::Healthy,
                _ => return None,
            };
            Some(TickIn { day: parse_ymd_prefix(&day)?, habit, done })
        })
        .collect())
}

/// Transactions in `[from, today]` linked to a kept date (Dates money, never the week's).
async fn dates_linked(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date) -> sqlx::Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT h.txn_id FROM joy_history_txns h JOIN transactions t ON t.txn_id = h.txn_id
          WHERE t.user_id = ? AND t.occurred_on >= ? AND t.occurred_on <= ?",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(today.to_string())
    .fetch_all(conn)
    .await?;
    Ok(ids.into_iter().collect())
}

type CardRowIn = (String, String, String, i64, String, Option<String>, String);

/// Card rows in `[from, today]` (a card's own alerts, on no bank account): for the food nudge and
/// the eating-out cap only; the week's card spending is the card's own figure (S4-R10).
async fn card_rows(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date, linked: &HashSet<String>) -> sqlx::Result<Vec<SpendRowIn>> {
    let rows: Vec<CardRowIn> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.category, t.merchant, t.card_id
           FROM transactions t JOIN cards c ON c.card_id = t.card_id
          WHERE t.user_id = ?1 AND c.user_id = ?1 AND t.account_id IS NULL AND t.occurred_on >= ?2 AND t.occurred_on <= ?3
          ORDER BY t.occurred_on, t.created_at, t.txn_id",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(today.to_string())
    .fetch_all(&mut *conn)
    .await?;
    let reports = crate::db::money::cards::placed_credits(conn, user_id).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, on, direction, amount, category, merchant, card_id)| {
            let category = crate::db::money::cards::filed_as(&reports, &txn_id, category);
            Some(SpendRowIn {
                dates_linked: linked.contains(&txn_id),
                row: BankRow { txn_id, on: parse_ymd_prefix(&on)?, amount, debit: direction == "debit", account_id: card_id, role: Role::Other, spends: false, category, personal_extra: false, pass_through: false, moved: false },
                merchant: merchant.unwrap_or_default(),
                from_card: true,
                spread_covered: 0,
                matched: false,
            })
        })
        .collect())
}

/// Everything the weekly check reads for `user_id` on `today` (`period_start`: the pay period's
/// first day; `incomes`: the plan's, which the earlier pay periods are worked out from;
/// `spending_account`: whether there is one, so the money is tracked, S4-R14).
///
/// F-C5: the rows and ticks start at the earliest of the period's start, last week's start and the
/// oldest week not yet frozen (the week after the newest frozen one; with none frozen, the week of
/// the first tick or of `treat_since`), so a week is never frozen from rows that were not read.
pub async fn load(conn: &mut SqliteConnection, user_id: &str, today: Date, period_start: Date, offset_minutes: i64, incomes: &[IncomeIn], spending_account: bool) -> Result<WeekIn, AppError> {
    let WeekSettings { week_start: week_start_day, gym_days: gym_target, healthy_days: healthy_target, eating_out_cap, treat_since } = settings(conn, user_id).await?;
    let results = results(conn, user_id).await?;
    let unfrozen_from = match results.last() {
        Some(r) => Some(r.week_start + Duration::days(7)),
        None => [first_tick(conn, user_id).await?, treat_since].into_iter().flatten().min().map(|d| week_start_of(d, week_start_day)),
    };
    let last_start = week_start_of(today, week_start_day) - Duration::days(7);
    let from = [Some(period_start), Some(last_start), unfrozen_from].into_iter().flatten().min().unwrap_or(last_start).min(today);
    let ticks = ticks(conn, user_id, from.min(last_start), today).await?;

    // S4-R11: each pay period the window touches is read from its own start, so spread payments and
    // matches are worked out exactly as the month did.
    let periods = cards::periods(today, incomes, from);
    let read_from = periods.first().map_or(from, |p| p.0).min(from);
    let ledger = load_ledger(conn, user_id, read_from - Duration::days(1 + CRED_DAYS), today).await?;
    let pass: HashSet<String> = cred_pairs(&ledger).into_iter().flat_map(|(c, d)| [c, d]).collect();
    let linked = dates_linked(conn, user_id, read_from, today).await?;
    let moved = crate::db::money::answers::move_txns(conn, user_id).await?;
    let mut rows: Vec<SpendRowIn> = ledger
        .iter()
        .filter(|r| r.on >= from && r.spends)
        .map(|r| SpendRowIn {
            row: r.bank_row(pass.contains(&r.txn_id), moved.contains(&r.txn_id)),
            merchant: r.merchant.clone().unwrap_or_default(),
            from_card: false,
            dates_linked: linked.contains(&r.txn_id),
            spread_covered: 0,
            matched: false,
        })
        .collect();
    // Card rows from the first period's start, so its charges before `from` are not read as residual.
    rows.extend(card_rows(conn, user_id, read_from, today, &linked).await?);
    let earlier: Vec<BankRow> = ledger.iter().filter(|r| r.on >= read_from && r.on < period_start).map(|r| r.bank_row(pass.contains(&r.txn_id), moved.contains(&r.txn_id))).collect();

    // S4-R12: each card's charges, counted the month's way; a payment to the card never counts.
    let mut by_card: std::collections::HashMap<_, _> = card_snaps(conn, user_id, today, offset_minutes)
        .await?.into_iter().map(|(id, snaps)| (id, cards::CardWeekIn { snaps, charges: vec![] })).collect();
    for r in rows.iter().filter(|r| r.from_card).map(|s| &s.row) {
        if let Some(amount) = transaction_amount(r.debit, &r.category, r.amount) {
            by_card.entry(r.account_id.clone()).or_default().charges.push((r.on, amount));
        }
    }
    let cards_in: Vec<_> = by_card.into_values().collect();
    let card_days = cards::card_days(&cards_in, &periods, week_start_day);
    // S4-R13: every ended week not yet frozen takes its share as planned on its own last day.
    // With no income and no spending account no week is judged on money (S4-R14): no share needed.
    let mut shares = Vec::new();
    let mut start = unfrozen_from.unwrap_or(last_start).min(last_start);
    while (spending_account || !incomes.is_empty()) && start <= last_start {
        let at = start + Duration::days(6);
        let then = load_input_with(conn, user_id, at, offset_minutes, false).await?;
        shares.push((start, out::week_share(&then, &crate::rules::money::plan_unforecast(&then).budget, start)));
        start += Duration::days(7);
    }
    Ok(WeekIn {
        shares,
        week_start_day,
        gym_target,
        healthy_target,
        ticks,
        results,
        rows,
        ledger: earlier,
        card_days,
        unfrozen_from,
        eating_out_cap,
    })
}

/// Whether settling freezes decided weeks into `week_results` (Stage 4's week recording). It shipped
/// off at the money-first cutover (preflight F-I3) and is on since Stage 4 finished (18 Dec 2026):
/// the oldest-unfrozen-week loading back-fills the weeks missed meanwhile, once each.
pub const WEEK_FREEZE_LIVE: bool = true;

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    static WEEK_FREEZE_FOR_TESTS: bool;
}

/// Runs `f` with the week freeze on, whatever [`WEEK_FREEZE_LIVE`] says: for the tests of the
/// freeze itself. Requests sent from inside `f` (the test harness calls the router in the same
/// task) see it on; everything else sees [`WEEK_FREEZE_LIVE`].
#[cfg(any(test, feature = "test-support"))]
pub async fn with_week_freeze<F: std::future::Future>(f: F) -> F::Output {
    WEEK_FREEZE_FOR_TESTS.scope(true, f).await
}

fn week_freeze_live() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if WEEK_FREEZE_FOR_TESTS.try_with(|on| *on).unwrap_or(false) {
        return true;
    }
    WEEK_FREEZE_LIVE
}

/// Freezes every week the plan says can no longer change (`plan.week.to_freeze`): one
/// `week_results` row each, with today's targets and share, written once (`ON CONFLICT DO NOTHING`)
/// and never rewritten. Whether it wrote any; `None` in [`Mode::Look`] when it would. Writes nothing
/// while week recording is off ([`WEEK_FREEZE_LIVE`]).
pub async fn freeze(conn: &mut SqliteConnection, user_id: &str, input: &PlanInput, plan: &Plan, now: OffsetDateTime, mode: Mode) -> Result<Option<bool>, AppError> {
    let due = &plan.week.to_freeze;
    if due.is_empty() || !week_freeze_live() {
        return Ok(Some(false));
    }
    if mode == Mode::Look {
        return Ok(None);
    }
    let at = crate::time::to_rfc3339(now);
    let mut wrote = false;
    for r in due {
        wrote |= sqlx::query(
            "INSERT INTO week_results (user_id, week_start, gym_days, healthy_days, gym_target, healthy_target, spent_paise, share_paise, good, created_at, reward_units)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(r.week_start.to_string())
        .bind(r.gym.clamp(0, 7))
        .bind(r.healthy.clamp(0, 7))
        .bind(input.week.gym_target.clamp(1, 7))
        .bind(input.week.healthy_target.clamp(1, 7))
        .bind(r.spent)
        .bind(r.share)
        .bind(r.good)
        .bind(&at)
        .bind(r.reward_units)
        .execute(&mut *conn)
        .await?
        .rows_affected()
            > 0;
    }
    Ok(Some(wrote))
}

/// Ticks `habit` on `day` (done or not), from `source` (`tap` or `food`). A day already answered
/// takes the new answer; its first `created_at` stays.
pub async fn set_tick(conn: &mut SqliteConnection, user_id: &str, day: Date, habit: Habit, done: bool, source: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    let habit = match habit {
        Habit::Gym => "gym",
        Habit::Healthy => "healthy",
    };
    sqlx::query(
        "INSERT INTO week_ticks (user_id, day, habit, done, source, created_at) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id, habit, day) DO UPDATE SET done = excluded.done, source = excluded.source",
    )
    .bind(user_id)
    .bind(day.to_string())
    .bind(habit)
    .bind(done)
    .bind(source)
    .bind(crate::time::to_rfc3339(now))
    .execute(conn)
    .await?;
    Ok(())
}

/// The gym and healthy-days targets (each 1-7, checked by the caller).
/// Sets the eating-out limit (`None`: no limit).
pub async fn set_eating_out_cap(conn: &mut SqliteConnection, user_id: &str, cap_paise: Option<i64>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO user_settings (user_id, eating_out_cap_paise) VALUES (?, ?)
         ON CONFLICT (user_id) DO UPDATE SET eating_out_cap_paise = excluded.eating_out_cap_paise",
    )
    .bind(user_id)
    .bind(cap_paise)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn set_targets(conn: &mut SqliteConnection, user_id: &str, gym_days: i64, healthy_days: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO user_settings (user_id, gym_days, healthy_days) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET gym_days = excluded.gym_days, healthy_days = excluded.healthy_days",
    )
    .bind(user_id)
    .bind(gym_days)
    .bind(healthy_days)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
#[path = "week_tests.rs"]
mod tests;

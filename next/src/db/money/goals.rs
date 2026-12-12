//! Goals as the engine reads them, and this pay period's goal money (one `goal_contributions` row
//! per goal and period, keyed by `period_key`).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    money::input::{GoalBucket, GoalIn},
};

/// id, name, kind, bucket, target, date, priority, account, saved, saved before this period, taken
/// back this period, hold, skipped this period, bought this period, monthly amount, repeat months.
type GoalRow = (String, String, String, String, i64, Option<String>, i64, Option<String>, i64, i64, i64, String, bool, bool, Option<i64>, Option<i64>);

/// The note of the negative contribution `POST /api/goals/bought` writes: what the goal held, spent.
pub const BOUGHT: &str = "Bought";

/// Goals not put away, by priority then name. Saved before: everything but this pay period's move
/// (money logged by hand, whenever, and earlier periods' moves), so this month's share never moves
/// when this month's move does; nor when money is taken back out of an envelope this period (F-C1:
/// a take back's contribution dated on or after the period start is `taken_back`, and counts as
/// before from the next period on). Draws come with the reserve's answers (Task 5). Bought this
/// period: a repeating goal's "Bought" contribution, or a `bought` take back (one bought straight from
/// the reserve spends its money through the answer's draw and has no contribution, F-I2).
pub async fn load_goals(conn: &mut SqliteConnection, user_id: &str, period_start: Date) -> sqlx::Result<Vec<GoalIn>> {
    load_goals_where(conn, user_id, period_start, false).await
}

/// [`load_goals`], or (with `archived`) the goals put away, in the same order.
pub async fn load_goals_where(conn: &mut SqliteConnection, user_id: &str, period_start: Date, archived: bool) -> sqlx::Result<Vec<GoalIn>> {
    let rows: Vec<GoalRow> = sqlx::query_as(
        "SELECT g.goal_id, g.name, g.kind, g.bucket, g.target_paise, g.target_date, g.priority, g.account_id,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0),
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND (c.period_key IS NULL OR c.period_key < ?2)
                           AND NOT (c.on_day >= ?2 AND EXISTS (SELECT 1 FROM take_backs t WHERE t.contribution_id = c.id))), 0),
                COALESCE((SELECT -SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND c.on_day >= ?2 AND EXISTS (SELECT 1 FROM take_backs t WHERE t.contribution_id = c.id)), 0),
                g.hold,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2),
                g.repeat_months IS NOT NULL AND (EXISTS (SELECT 1 FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key IS NULL
                          AND c.note = ?3 AND c.amount_paise < 0 AND c.on_day >= ?2)
                     OR EXISTS (SELECT 1 FROM take_backs t WHERE t.goal_id = g.goal_id AND t.reason = 'bought' AND t.on_day >= ?2)),
                g.monthly_paise, g.repeat_months
           FROM goals g WHERE g.user_id = ?1 AND g.archived = ?4 ORDER BY g.priority, g.name, g.goal_id",
    )
    .bind(user_id)
    .bind(period_start.to_string())
    .bind(BOUGHT)
    .bind(archived)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, kind, bucket, target, date, priority, account_id, saved, before, taken_back, hold, skipped, bought, monthly, repeat_months)| GoalIn {
            id,
            name,
            target,
            saved,
            saved_before: before,
            taken_back,
            by: date.as_deref().and_then(parse_ymd_prefix),
            priority,
            bucket: GoalBucket::parse(&bucket).unwrap_or(GoalBucket::Needs),
            to_buy: kind != "emergency",
            skipped,
            bought,
            keep: hold == "keep",
            account_id,
            draws: Vec::new(),
            monthly,
            repeat_months,
        })
        .collect())
}

/// What goals put away this period kept of the move: that money is spent, so it is not handed to
/// the next goal as well.
pub async fn moved_to_archived(conn: &mut SqliteConnection, user_id: &str, period_key: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(c.amount_paise), 0) FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 1 AND c.period_key = ?",
    )
    .bind(user_id)
    .bind(period_key)
    .fetch_one(conn)
    .await
}

/// This period's goal money as stored: (goal id, amount), sorted.
pub async fn period_money(conn: &mut SqliteConnection, user_id: &str, period_key: &str) -> sqlx::Result<Vec<(String, i64)>> {
    let mut have: Vec<(String, i64)> = sqlx::query_as(
        "SELECT c.goal_id, c.amount_paise FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 0 AND c.period_key = ?",
    )
    .bind(user_id)
    .bind(period_key)
    .fetch_all(conn)
    .await?;
    have.sort();
    Ok(have)
}

/// Sets this period's goal money to `want` (goal id, amount, kept in the spending account): rows
/// for goals no longer in it go, and each wanted row is written on its natural key
/// `(goal_id, period_key)`, changed only when its amount differs. Earlier periods are never touched.
pub async fn write_period_money(conn: &mut SqliteConnection, user_id: &str, period_key: &str, today: Date, want: &[(String, i64, bool)], now: OffsetDateTime) -> sqlx::Result<()> {
    let wanted: Vec<&str> = want.iter().map(|(id, _, _)| id.as_str()).collect();
    let stale: Vec<String> = sqlx::query_scalar(
        "SELECT c.goal_id FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 0 AND c.period_key = ?",
    )
    .bind(user_id)
    .bind(period_key)
    .fetch_all(&mut *conn)
    .await?;
    for goal_id in stale.iter().filter(|id| !wanted.contains(&id.as_str())) {
        sqlx::query("DELETE FROM goal_contributions WHERE goal_id = ? AND period_key = ?").bind(goal_id).bind(period_key).execute(&mut *conn).await?;
    }
    let created_at = crate::time::to_rfc3339(now);
    for (goal_id, amount, kept) in want {
        sqlx::query(
            "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at, period_key) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (goal_id, period_key) WHERE period_key IS NOT NULL
             DO UPDATE SET amount_paise = excluded.amount_paise, on_day = excluded.on_day, note = excluded.note
             WHERE goal_contributions.amount_paise <> excluded.amount_paise",
        )
        .bind(goal_id)
        .bind(amount)
        .bind(today.to_string())
        .bind(if *kept { "Kept in the spending account" } else { "Moved to the reserve" })
        .bind(&created_at)
        .bind(period_key)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// What a goal's edit form needs beside its plan, and how much of this period's move it holds.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct GoalMeta {
    pub goal_id: String,
    pub kind: String,
    pub target_date: Option<String>,
    pub priority: i64,
    pub repeat_months: Option<i64>,
    pub hold: String,
    /// This pay period's goal money (`period_key`): moved to the reserve, or kept.
    pub moved: i64,
    pub skipped: bool,
}

/// [`GoalMeta`] of every goal not put away (or just `goal_id`'s, when given and it is theirs).
pub async fn goal_meta(conn: &mut SqliteConnection, user_id: &str, period_key: &str, goal_id: Option<&str>) -> sqlx::Result<Vec<GoalMeta>> {
    sqlx::query_as(
        "SELECT g.goal_id, g.kind, g.target_date, g.priority, g.repeat_months, g.hold,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key = ?2), 0) AS moved,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2) AS skipped
           FROM goals g WHERE g.user_id = ?1 AND g.archived = 0 AND (?3 IS NULL OR g.goal_id = ?3)",
    )
    .bind(user_id)
    .bind(period_key)
    .bind(goal_id)
    .fetch_all(conn)
    .await
}

/// A goal as its form saves it.
pub struct GoalWrite<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub target_paise: i64,
    pub target_date: Option<&'a str>,
    pub priority: i64,
    pub account_id: Option<&'a str>,
    pub bucket: &'a str,
    pub repeat_months: Option<i64>,
    pub hold: &'a str,
}

pub async fn insert_goal(conn: &mut SqliteConnection, user_id: &str, goal_id: &str, g: &GoalWrite<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, account_id, bucket, repeat_months, hold, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(goal_id)
    .bind(user_id)
    .bind(g.name)
    .bind(g.kind)
    .bind(g.target_paise)
    .bind(g.target_date)
    .bind(g.priority)
    .bind(g.account_id)
    .bind(g.bucket)
    .bind(g.repeat_months)
    .bind(g.hold)
    .bind(crate::time::to_rfc3339(now))
    .execute(conn)
    .await?;
    Ok(())
}

/// An envelope's set monthly amount (`None` follows its date).
pub async fn set_monthly(conn: &mut SqliteConnection, goal_id: &str, monthly: Option<i64>) -> sqlx::Result<()> {
    sqlx::query("UPDATE goals SET monthly_paise = ? WHERE goal_id = ?").bind(monthly).bind(goal_id).execute(conn).await?;
    Ok(())
}

/// Whether the goal was theirs (and so changed).
pub async fn update_goal(conn: &mut SqliteConnection, user_id: &str, goal_id: &str, g: &GoalWrite<'_>) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "UPDATE goals SET name = ?, kind = ?, target_paise = ?, target_date = ?, priority = ?, account_id = ?, bucket = ?, repeat_months = ?, hold = ?
          WHERE goal_id = ? AND user_id = ?",
    )
    .bind(g.name)
    .bind(g.kind)
    .bind(g.target_paise)
    .bind(g.target_date)
    .bind(g.priority)
    .bind(g.account_id)
    .bind(g.bucket)
    .bind(g.repeat_months)
    .bind(g.hold)
    .bind(goal_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Puts a goal away (or brings it back). Whether it was theirs.
pub async fn set_archived(conn: &mut SqliteConnection, user_id: &str, goal_id: &str, archived: bool, now: OffsetDateTime) -> sqlx::Result<bool> {
    // S3-R34: when it was put away (kept as it was when it already was; cleared when it comes back).
    let r = sqlx::query(
        "UPDATE goals SET archived_at = CASE WHEN ?1 = 0 THEN NULL WHEN archived = 1 THEN archived_at ELSE ?2 END, archived = ?1 WHERE goal_id = ?3 AND user_id = ?4",
    )
    .bind(archived)
    .bind(crate::time::to_rfc3339(now))
    .bind(goal_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Whether `goal_id` is one of theirs (put away or not).
pub async fn is_theirs(conn: &mut SqliteConnection, user_id: &str, goal_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM goals WHERE goal_id = ? AND user_id = ?)").bind(goal_id).bind(user_id).fetch_one(conn).await
}

/// Money logged toward a goal (negative: taken back out), outside any period's move.
pub async fn contribute(conn: &mut SqliteConnection, goal_id: &str, amount: i64, on: Date, note: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(goal_id)
        .bind(amount)
        .bind(on.to_string())
        .bind(note)
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Skips a goal for the period `period_key` (its money for the period goes), or puts it back.
pub async fn set_skipped(conn: &mut SqliteConnection, goal_id: &str, period_key: &str, skip: bool, now: OffsetDateTime) -> sqlx::Result<()> {
    if skip {
        sqlx::query("INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
            .bind(goal_id)
            .bind(period_key)
            .bind(crate::time::to_rfc3339(now))
            .execute(&mut *conn)
            .await?;
        sqlx::query("DELETE FROM goal_contributions WHERE goal_id = ? AND period_key = ?").bind(goal_id).bind(period_key).execute(&mut *conn).await?;
    } else {
        sqlx::query("DELETE FROM goal_skips WHERE goal_id = ? AND period_key = ?").bind(goal_id).bind(period_key).execute(&mut *conn).await?;
    }
    Ok(())
}

pub async fn set_target_date(conn: &mut SqliteConnection, goal_id: &str, date: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE goals SET target_date = ? WHERE goal_id = ?").bind(date).bind(goal_id).execute(conn).await?;
    Ok(())
}

/// A goal put away: what it was for and what it holds.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct ArchivedGoal {
    pub goal_id: String,
    pub name: String,
    pub target_paise: i64,
    pub saved_paise: i64,
}

pub async fn archived(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<ArchivedGoal>> {
    sqlx::query_as(
        "SELECT g.goal_id, g.name, g.target_paise,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0) AS saved_paise
           FROM goals g WHERE g.user_id = ? AND g.archived = 1 ORDER BY g.name, g.goal_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await
}

/// Money from spare in the reserve, put toward one due date of a bill.
pub async fn set_aside(conn: &mut SqliteConnection, user_id: &str, commitment_id: &str, due_on: &str, amount: i64, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(nanoid::nanoid!())
        .bind(user_id)
        .bind(commitment_id)
        .bind(due_on)
        .bind(amount)
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

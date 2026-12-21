//! Goals as the engine reads them, and this pay period's goal money (one `goal_contributions` row
//! per goal, period and move, keyed by `(period_key, move_ref)`, S3-R37).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    money::input::{GoalBucket, GoalIn},
};

/// A goal as [`load_goals_where`] reads it.
#[derive(sqlx::FromRow)]
struct GoalRow {
    id: String,
    name: String,
    kind: String,
    bucket: String,
    target: i64,
    date: Option<String>,
    priority: i64,
    account_id: Option<String>,
    saved: i64,
    /// Saved before this period.
    before: i64,
    /// Taken back this period.
    taken_back: i64,
    /// Swept in this period.
    swept: i64,
    hold: String,
    /// Skipped this period.
    skipped: bool,
    /// Bought this period.
    bought: bool,
    monthly: Option<i64>,
    repeat_months: Option<i64>,
    safety_net: bool,
}

/// The note of the negative contribution `POST /api/goals/bought` writes: what the goal held, spent.
pub const BOUGHT: &str = "Bought";

/// Goals not put away, by priority then name. Saved before: everything but this pay period's move
/// (money logged by hand, whenever, and earlier periods' moves), so this month's share never moves
/// when this month's move does; nor when money is taken back out of an envelope this period (F-C1:
/// a take back's contribution dated on or after the period start is `taken_back`, and counts as
/// before from the next period on); nor when the treat jar is swept into a goal this period (F-C2(a):
/// a sweep's contribution, `treat_jar.kind = 'sweep'`, carries no period key; it is `swept`, and counts
/// as before from the next period on). Draws come with the reserve's answers (Task 5). Bought this
/// period: a repeating goal's "Bought" contribution, or a `bought` take back (one bought straight from
/// the reserve spends its money through the answer's draw and has no contribution, F-I2).
pub async fn load_goals(conn: &mut SqliteConnection, user_id: &str, period_start: Date) -> sqlx::Result<Vec<GoalIn>> {
    load_goals_where(conn, user_id, period_start, false, None).await
}

/// [`load_goals`] as it stood on day `as_of`: a lump contribution (no `period_key`), take back,
/// sweep or "Bought" dated after it is left out. The week's loader reads an ended week's plan this way, so money put into a goal
/// after the week cannot move the share it is judged on (S4-R30).
pub async fn load_goals_as_of(conn: &mut SqliteConnection, user_id: &str, period_start: Date, as_of: Date) -> sqlx::Result<Vec<GoalIn>> {
    load_goals_where(conn, user_id, period_start, false, Some(as_of)).await
}

/// [`load_goals`], or (with `archived`) the goals put away, in the same order; with `as_of`, lump
/// contributions dated after it are left out.
pub async fn load_goals_where(conn: &mut SqliteConnection, user_id: &str, period_start: Date, archived: bool, as_of: Option<Date>) -> sqlx::Result<Vec<GoalIn>> {
    let rows: Vec<GoalRow> = sqlx::query_as(
        "SELECT g.goal_id AS id, g.name, g.kind, g.bucket, g.target_paise AS target, g.target_date AS date, g.priority, g.account_id,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND (?5 IS NULL OR c.period_key IS NOT NULL OR c.on_day <= ?5)), 0) AS saved,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND (c.period_key IS NULL OR c.period_key < ?2)
                           AND (?5 IS NULL OR c.period_key IS NOT NULL OR c.on_day <= ?5)
                           AND NOT (c.on_day >= ?2 AND EXISTS (SELECT 1 FROM take_backs t WHERE t.contribution_id = c.id))
                           AND NOT (c.on_day >= ?2 AND EXISTS (SELECT 1 FROM treat_jar j WHERE j.contribution_id = c.id AND j.kind = 'sweep'))), 0) AS before,
                COALESCE((SELECT -SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND c.on_day >= ?2 AND (?5 IS NULL OR c.on_day <= ?5)
                           AND EXISTS (SELECT 1 FROM take_backs t WHERE t.contribution_id = c.id)), 0) AS taken_back,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND c.on_day >= ?2 AND (?5 IS NULL OR c.on_day <= ?5)
                           AND EXISTS (SELECT 1 FROM treat_jar j WHERE j.contribution_id = c.id AND j.kind = 'sweep')), 0) AS swept,
                g.hold,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2) AS skipped,
                g.repeat_months IS NOT NULL AND (EXISTS (SELECT 1 FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key IS NULL
                          AND c.note = ?3 AND c.amount_paise < 0 AND c.on_day >= ?2 AND (?5 IS NULL OR c.on_day <= ?5))
                     OR EXISTS (SELECT 1 FROM take_backs t WHERE t.goal_id = g.goal_id AND t.reason = 'bought' AND t.on_day >= ?2
                          AND (?5 IS NULL OR t.on_day <= ?5))) AS bought,
                g.monthly_paise AS monthly, g.repeat_months, g.safety_net
           FROM goals g WHERE g.user_id = ?1 AND g.archived = ?4 ORDER BY g.priority, g.name, g.goal_id",
    )
    .bind(user_id)
    .bind(period_start.to_string())
    .bind(BOUGHT)
    .bind(archived)
    .bind(as_of.map(|d| d.to_string()))
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| GoalIn {
            by: r.date.as_deref().and_then(parse_ymd_prefix),
            bucket: GoalBucket::parse(&r.bucket).unwrap_or(GoalBucket::Needs),
            to_buy: r.kind != "emergency",
            keep: r.hold == "keep",
            id: r.id,
            name: r.name,
            target: r.target,
            saved: r.saved,
            saved_before: r.before,
            taken_back: r.taken_back,
            swept: r.swept,
            priority: r.priority,
            skipped: r.skipped,
            bought: r.bought,
            account_id: r.account_id,
            draws: Vec::new(),
            monthly: r.monthly,
            repeat_months: r.repeat_months,
            safety_net: r.safety_net && r.bucket == "needs",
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

/// One stored row of this period's goal money: (goal id, move ref, amount, local day).
pub type MoveRow = (String, String, i64, String);

/// This period's goal money as stored, one row per goal and move (S3-R37), sorted. Rows a sweep of
/// the treat jar wrote are not the move's and are left out.
pub async fn period_rows(conn: &mut SqliteConnection, user_id: &str, period_key: &str) -> sqlx::Result<Vec<MoveRow>> {
    let mut have: Vec<MoveRow> = sqlx::query_as(
        "SELECT c.goal_id, c.move_ref, c.amount_paise, c.on_day FROM goal_contributions c JOIN goals g ON g.goal_id = c.goal_id
          WHERE g.user_id = ? AND g.archived = 0 AND c.period_key = ?
            AND NOT EXISTS (SELECT 1 FROM treat_jar j WHERE j.contribution_id = c.id)",
    )
    .bind(user_id)
    .bind(period_key)
    .fetch_all(conn)
    .await?;
    have.sort();
    Ok(have)
}

/// The note a row of this period's goal money carries.
fn note_of(move_ref: &str) -> &'static str {
    if move_ref == "keep" { "Kept in the spending account" } else { "Moved to the reserve" }
}

/// Sets this period's goal money to `want` (goal id, move ref, amount, the move's local day): rows
/// whose (goal, move ref) is not wanted go (this period's whole-period `''` rows included), and each
/// wanted row is written on its natural key `(goal_id, period_key, move_ref)`, changed only when its
/// amount differs; an unchanged row keeps its day. Earlier periods are never touched, nor are goals
/// put away or a sweep's rows.
pub async fn write_move_rows(conn: &mut SqliteConnection, user_id: &str, period_key: &str, want: &[(String, String, i64, Date)], now: OffsetDateTime) -> sqlx::Result<()> {
    for (goal_id, move_ref, _, _) in period_rows(conn, user_id, period_key).await? {
        if !want.iter().any(|w| w.0 == goal_id && w.1 == move_ref) {
            sqlx::query("DELETE FROM goal_contributions WHERE goal_id = ? AND period_key = ? AND move_ref = ?")
                .bind(&goal_id)
                .bind(period_key)
                .bind(&move_ref)
                .execute(&mut *conn)
                .await?;
        }
    }
    let created_at = crate::time::to_rfc3339(now);
    for (goal_id, move_ref, amount, on) in want {
        sqlx::query(
            "INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note, created_at, period_key, move_ref) VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (goal_id, period_key, move_ref) WHERE period_key IS NOT NULL
             DO UPDATE SET amount_paise = excluded.amount_paise, on_day = excluded.on_day, note = excluded.note
             WHERE goal_contributions.amount_paise <> excluded.amount_paise",
        )
        .bind(goal_id)
        .bind(amount)
        .bind(on.to_string())
        .bind(note_of(move_ref))
        .bind(&created_at)
        .bind(period_key)
        .bind(move_ref)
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
    /// Part of the safety net (Stage 4: the treat line waits for it).
    pub safety_net: bool,
}

/// [`GoalMeta`] of every goal not put away (or just `goal_id`'s, when given and it is theirs).
pub async fn goal_meta(conn: &mut SqliteConnection, user_id: &str, period_key: &str, goal_id: Option<&str>) -> sqlx::Result<Vec<GoalMeta>> {
    sqlx::query_as(
        "SELECT g.goal_id, g.kind, g.target_date, g.priority, g.repeat_months, g.hold,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.period_key = ?2), 0) AS moved,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2) AS skipped, g.safety_net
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

/// Whether a need is part of the safety net (F-I15).
pub async fn set_safety_net(conn: &mut SqliteConnection, goal_id: &str, on: bool) -> sqlx::Result<()> {
    sqlx::query("UPDATE goals SET safety_net = ? WHERE goal_id = ?").bind(on).bind(goal_id).execute(conn).await?;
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

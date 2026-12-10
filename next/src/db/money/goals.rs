//! Goals as the engine reads them, and this pay period's goal money (one `goal_contributions` row
//! per goal and period, keyed by `period_key`).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    money::input::{GoalBucket, GoalIn},
};

/// id, name, kind, bucket, target, date, priority, account, saved, saved before this period, hold,
/// skipped this period.
type GoalRow = (String, String, String, String, i64, Option<String>, i64, Option<String>, i64, i64, String, bool);

/// Goals not put away, by priority then name. Saved before: everything but this pay period's move
/// (money logged by hand, whenever, and earlier periods' moves), so this month's share never moves
/// when this month's move does. Draws come with the reserve's answers (Task 5).
pub async fn load_goals(conn: &mut SqliteConnection, user_id: &str, period_start: Date) -> sqlx::Result<Vec<GoalIn>> {
    let rows: Vec<GoalRow> = sqlx::query_as(
        "SELECT g.goal_id, g.name, g.kind, g.bucket, g.target_paise, g.target_date, g.priority, g.account_id,
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id), 0),
                COALESCE((SELECT SUM(amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id
                           AND (c.period_key IS NULL OR c.period_key < ?2)), 0),
                g.hold,
                EXISTS (SELECT 1 FROM goal_skips k WHERE k.goal_id = g.goal_id AND k.period_key = ?2)
           FROM goals g WHERE g.user_id = ?1 AND g.archived = 0 ORDER BY g.priority, g.name, g.goal_id",
    )
    .bind(user_id)
    .bind(period_start.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, kind, bucket, target, date, priority, account_id, saved, before, hold, skipped)| GoalIn {
            id,
            name,
            target,
            saved,
            saved_before: before,
            by: date.as_deref().and_then(parse_ymd_prefix),
            priority,
            bucket: GoalBucket::parse(&bucket).unwrap_or(GoalBucket::Needs),
            to_buy: kind != "emergency",
            skipped,
            keep: hold == "keep",
            account_id,
            draws: Vec::new(),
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

//! The month review's own reads: what each goal took in a pay period and the first day money was
//! recorded. Reads only; the plan itself comes from `db::money::load_input`.

use sqlx::SqliteConnection;
use time::Date;

use crate::rules::{dates::parse_ymd_prefix, review::GoalStep};

/// The goals that took or gave money on a day of `start..=end`, in priority order: what moved, and
/// what each holds as at `end` (later contributions are not counted, they belong to later periods).
pub async fn goal_steps(conn: &mut SqliteConnection, user_id: &str, start: Date, end: Date) -> sqlx::Result<Vec<GoalStep>> {
    let rows: Vec<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT g.name, g.target_paise,
                COALESCE((SELECT SUM(c.amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.on_day >= ?2 AND c.on_day <= ?3), 0),
                COALESCE((SELECT SUM(c.amount_paise) FROM goal_contributions c WHERE c.goal_id = g.goal_id AND c.on_day <= ?3), 0)
           FROM goals g WHERE g.user_id = ?1 ORDER BY g.priority, g.name, g.goal_id",
    )
    .bind(user_id)
    .bind(start.to_string())
    .bind(end.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().filter(|r| r.2 != 0).map(|(name, target_paise, added_paise, saved_paise)| GoalStep { name, added_paise, saved_paise, target_paise }).collect())
}

/// The earliest day a transaction is recorded on, if there is one.
pub async fn first_recorded_day(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Option<Date>> {
    let day: Option<String> = sqlx::query_scalar("SELECT MIN(occurred_on) FROM transactions WHERE user_id = ?").bind(user_id).fetch_one(conn).await?;
    Ok(day.as_deref().and_then(parse_ymd_prefix))
}

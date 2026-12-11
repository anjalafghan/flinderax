//! Envelopes (want goals) as the engine reads them beyond `goals`: what was taken back out of them
//! (`take_backs`). A take back is moved once its "I moved it" move (`moves.kind = 'take_back'`,
//! `take_backs.move_id`) stands; undoing that move un-moves it (F-C4).

use sqlx::SqliteConnection;
use time::Date;

use crate::rules::{
    dates::parse_ymd_prefix,
    money::input::{TakeBackIn, TakeBackReason},
};

use super::cards::local_day_of;

/// id, goal, reason, amount, day, back to spending, when its move was made (a `moved` move only).
type TakeBackRow = (String, Option<String>, String, i64, String, bool, Option<String>);

/// The take backs the plan needs for `user_id`'s pay period starting `period_start`: every one
/// still to move back to spending (whenever it was taken back), and every one moved on or after
/// `period_start` (the local day of its move, under `offset_minutes`). One left in savings is never
/// moved, so it is not read. Oldest first.
pub async fn load_take_backs(conn: &mut SqliteConnection, user_id: &str, period_start: Date, offset_minutes: i64) -> sqlx::Result<Vec<TakeBackIn>> {
    let rows: Vec<TakeBackRow> = sqlx::query_as(
        "SELECT t.take_back_id, t.goal_id, t.reason, t.amount_paise, t.on_day, t.to_spending, m.created_at
           FROM take_backs t LEFT JOIN moves m ON m.move_id = t.move_id AND m.mode = 'moved'
          WHERE t.user_id = ? ORDER BY t.on_day, t.created_at, t.rowid",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, goal_id, reason, amount, on_day, to_spending, moved_at)| {
            let moved_on = moved_at.as_deref().and_then(|at| local_day_of(at, offset_minutes));
            let wanted = match moved_on {
                Some(day) => day >= period_start,
                None => to_spending,
            };
            wanted.then_some(())?;
            Some(TakeBackIn { id, goal_id, reason: TakeBackReason::parse(&reason)?, amount, on: parse_ymd_prefix(&on_day)?, to_spending, moved_on })
        })
        .collect())
}

#[cfg(test)]
#[path = "wants_tests.rs"]
mod tests;

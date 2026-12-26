//! Personal practice and free rewards. A calendar month owns its cue and history.
use crate::http::error::{unprocessable, AppError};
use crate::rules::dates::{month_key_of, parse_ymd};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use time::Date;

#[derive(Debug, Serialize, ts_rs::TS, sqlx::FromRow)]
pub struct PracticeMonth {
    pub month: String,
    pub focus: String,
    pub cue: String,
    pub reward: String,
    pub paused: bool,
    pub enjoyed: i64,
    pub days: i64,
    pub ready: i64,
}

#[derive(Debug, Serialize, ts_rs::TS, sqlx::FromRow)]
pub struct PracticeDay {
    pub day: String,
    pub small: bool,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct Practice {
    pub today: String,
    pub months: Vec<PracticeMonth>,
    pub days: Vec<PracticeDay>,
}

#[derive(Deserialize, ts_rs::TS)]
#[serde(tag="action",rename_all="snake_case")]
pub enum PracticeAction {
    Plan { month: String, focus: String, cue: String, reward: String },
    Pause { month: String, paused: bool },
    Check { day: String, focus: String, small: Option<bool> },
    Enjoy { month: String, expected: i64, undo: bool },
}

pub async fn load(conn: &mut SqliteConnection, user: &str, today: Date) -> sqlx::Result<Practice> {
    let month = month_key_of(today);
    let months = sqlx::query_as("SELECT p.month, p.focus, p.cue, p.reward, p.paused, p.enjoyed,
        count(d.day) AS days, max(0, count(d.day) / 4 - p.enjoyed) AS ready
        FROM practice_months p LEFT JOIN practice_days d USING (user_id, month)
        WHERE p.user_id=? AND p.month<=? GROUP BY p.month ORDER BY p.month DESC")
        .bind(user).bind(&month).fetch_all(&mut *conn).await?;
    let days = sqlx::query_as("SELECT day, small FROM practice_days WHERE user_id=? AND month=? ORDER BY day")
        .bind(user).bind(month).fetch_all(conn).await?;
    Ok(Practice { today: today.to_string(), months, days })
}

/// Serialized by the handler. No check-in can post a payment or change a weekly result.
pub async fn write(conn: &mut SqliteConnection, user: &str, today: Date, at: &str, action: PracticeAction) -> Result<(), AppError> {
    let current = month_key_of(today);
    let stale = || AppError(axum::http::StatusCode::CONFLICT, "This practice has changed. Check the latest entry.".into());
    let affected = match action {
        PracticeAction::Plan { month, focus, cue, reward } => {
            let (cue, reward) = (cue.trim(), reward.trim());
            if month != current || !matches!(focus.as_str(), "sleep"|"walk"|"focus"|"connect"|"cook"|"phone")
                || [cue, reward].iter().any(|v| !(1..=100).contains(&v.chars().count())) {
                return Err(unprocessable("Choose a practice for this month and a cue and free reward up to 100 characters each."));
            }
            // A past day must never get relabelled as a different habit.
            sqlx::query("INSERT INTO practice_months (user_id,month,focus,cue,reward,created_at) VALUES (?,?,?,?,?,?)
                ON CONFLICT(user_id,month) DO UPDATE SET focus=excluded.focus,cue=excluded.cue,reward=excluded.reward
                WHERE focus=excluded.focus OR NOT EXISTS(SELECT 1 FROM practice_days d WHERE d.user_id=excluded.user_id AND d.month=excluded.month)")
                .bind(user).bind(month).bind(focus).bind(cue).bind(reward).bind(at).execute(conn).await?
        }
        PracticeAction::Pause { month, paused } => {
            if month != current { return Err(stale()); }
            sqlx::query("UPDATE practice_months SET paused=? WHERE user_id=? AND month=?")
                .bind(paused).bind(user).bind(month).execute(conn).await?
        }
        PracticeAction::Check { day, focus, small } => {
            let Some(date) = parse_ymd(&day).filter(|d| d.to_string()==day && *d<=today && month_key_of(*d)==current) else {
                return Err(unprocessable("Pick today or an earlier day this month."));
            };
            if let Some(small) = small {
                sqlx::query("INSERT INTO practice_days (user_id,month,day,small,created_at)
                    SELECT user_id,month,?,?,? FROM practice_months WHERE user_id=? AND month=? AND focus=? AND paused=0
                    ON CONFLICT(user_id,day) DO UPDATE SET small=excluded.small")
                    .bind(date.to_string()).bind(small).bind(at).bind(user).bind(&current).bind(focus).execute(conn).await?
            } else {
                sqlx::query("DELETE FROM practice_days WHERE user_id=? AND day=? AND EXISTS
                    (SELECT 1 FROM practice_months WHERE user_id=? AND month=? AND focus=? AND paused=0)")
                    .bind(user).bind(day).bind(user).bind(current).bind(focus).execute(conn).await?
            }
        }
        PracticeAction::Enjoy { month, expected, undo } => {
            sqlx::query("UPDATE practice_months SET enjoyed= enjoyed + ? WHERE user_id=? AND month=? AND month<=? AND enjoyed=?
                AND CASE WHEN ? THEN enjoyed>0 ELSE enjoyed < (SELECT count(*)/4 FROM practice_days WHERE user_id=? AND month=?) END")
                .bind(if undo {-1} else {1}).bind(user).bind(&month).bind(current).bind(expected).bind(undo).bind(user).bind(&month).execute(conn).await?
        }
    };
    if affected.rows_affected() != 1 { return Err(stale()); }
    Ok(())
}

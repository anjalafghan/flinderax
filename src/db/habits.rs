//! Private habit board. A linked activity is projected from visible history, never
//! copied into a manual check. No writes feed Treats, the ledger or partner grids.
use crate::http::error::{AppError, unprocessable};
use crate::jar::db::habit_outings;
use crate::rules::dates::{parse_ymd, week_start_of};
use crate::rules::habit_plan::{HabitBoard, HabitChoice, HabitHistory, HabitHours, HabitSchedule, PersonalHabit};
use serde::Deserialize;
use sqlx::SqliteConnection;
use time::{Date, Duration};

#[derive(Deserialize, ts_rs::TS)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum HabitAction {
    Create {
        name: String,
        target: i64,
        from_dates: bool,
        #[ts(optional)]
        schedule: Option<HabitSchedule>,
    },
    Edit {
        habit_id: String,
        name: String,
        target: i64,
        #[ts(optional)]
        schedule: Option<HabitSchedule>,
    },
    Pause {
        habit_id: String,
        paused: bool,
    },
    Check {
        habit_id: String,
        day: String,
        done: bool,
    },
    Link {
        habit_id: String,
        history_id: i64,
        day: String,
        linked: bool,
    },
    Choose {
        habit_id: String,
        day: String,
        kind: String,
        destination: Option<String>,
    },
    Hours {
        hours: HabitHours,
    },
    Energy {
        day: String,
        low: bool,
    },
}

pub async fn start(conn: &mut SqliteConnection, user: &str, today: Date) -> sqlx::Result<Date> {
    Ok(week_start_of(
        today,
        super::week::settings(conn, user).await?.week_start,
    ))
}

pub async fn load(
    conn: &mut SqliteConnection,
    user: &str,
    first: Date,
    today: Date,
    offset: i64,
) -> sqlx::Result<HabitBoard> {
    let mut habits: Vec<PersonalHabit> =
        sqlx::query_as("SELECT * FROM personal_habits WHERE user_id=? ORDER BY paused,rowid")
            .bind(user)
            .fetch_all(&mut *conn)
            .await?;
    let week: Vec<_> = (0..7)
        .map(|n| (first + Duration::days(n)).to_string())
        .collect();
    let previous = first - Duration::days(7);
    let today = today.to_string();
    let hours = sqlx::query_as("SELECT * FROM habit_hours WHERE user_id=?")
        .bind(user)
        .fetch_optional(&mut *conn)
        .await?;
    let low_energy = sqlx::query_scalar("SELECT low FROM habit_energy WHERE user_id=? AND day=?")
        .bind(user)
        .bind(&today)
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or(false);
    if habits.is_empty() {
        return Ok(HabitBoard {
            today,
            week,
            habits,
            outings: vec![],
            hours,
            low_energy,
        });
    }
    let mut outings = if habits
        .iter()
        .any(|h| h.from_dates || h.schedule.preferred != 0)
    {
        habit_outings(conn, user, offset, previous, first + Duration::days(6)).await?
    } else {
        vec![]
    };
    for o in &mut outings {
        // Confirmed, then moved to a later day: ahead of us again, so a plan and not a memory.
        o.confirmed &= o.day <= today;
    }
    let links: Vec<(i64, String)> =
        sqlx::query_as("SELECT history_id,habit_id FROM habit_outings WHERE user_id=?")
            .bind(user)
            .fetch_all(&mut *conn)
            .await?;
    for o in outings.iter_mut().filter(|o| o.confirmed) {
        o.linked = links
            .iter()
            .filter(|(id, _)| *id == o.id)
            .map(|(_, h)| h.clone())
            .collect();
    }
    // One read per source, regardless of the number of habits on Today.
    let versions: Vec<(String, String, i64, bool)> = sqlx::query_as(
        "SELECT v.habit_id,v.name,v.target,v.paused FROM habit_versions v
         WHERE v.user_id=? AND v.since=(SELECT max(since) FROM habit_versions
            WHERE user_id=v.user_id AND habit_id=v.habit_id AND since<?)",
    )
    .bind(user)
    .bind(&week[0])
    .fetch_all(&mut *conn)
    .await?;
    let checks: Vec<(String,String)> = sqlx::query_as(
        "SELECT habit_id,day FROM personal_habit_days WHERE user_id=? AND day BETWEEN ? AND ? ORDER BY day")
        .bind(user).bind(previous.to_string()).bind(&today).fetch_all(&mut *conn).await?;
    let choices: Vec<(String,String,String,Option<String>)> = sqlx::query_as(
        "SELECT habit_id,day,kind,destination FROM habit_choices WHERE user_id=? AND day BETWEEN ? AND ? ORDER BY day")
        .bind(user).bind(previous.to_string()).bind(&today).fetch_all(&mut *conn).await?;
    for h in &mut habits {
        let id = &h.habit_id;
        h.previous = versions
            .iter()
            .find(|v| &v.0 == id)
            .map(|(_, name, target, paused)| HabitHistory {
                name: name.clone(),
                target: *target,
                paused: *paused,
                days: vec![],
            });
        h.manual = checks
            .iter()
            .filter(|c| &c.0 == id)
            .map(|c| c.1.clone())
            .collect();
        h.choices = choices
            .iter()
            .filter(|c| &c.0 == id)
            .map(|(_, day, kind, destination)| HabitChoice {
                day: day.clone(),
                kind: kind.clone(),
                destination: destination.clone(),
            })
            .collect();
        let mut days = h.manual.clone();
        days.extend(
            outings
                .iter()
                .filter(|o| o.confirmed && (h.from_dates || o.linked.contains(id)))
                .map(|o| o.day.clone()),
        );
        days.sort();
        days.dedup();
        if let Some(p) = &mut h.previous {
            p.days = days.iter().filter(|d| **d < week[0]).cloned().collect();
        }
        h.days = days.into_iter().filter(|d| *d >= week[0]).collect();
        h.manual.retain(|d| *d >= week[0]);
        h.choices.retain(|c| {
            !h.days.contains(&c.day)
                && !h.previous.as_ref().is_some_and(|p| p.days.contains(&c.day))
        });
    }
    let mut board = HabitBoard {
        today,
        week,
        habits,
        outings,
        hours,
        low_energy,
    };
    crate::rules::habit_plan::suggest(&mut board);
    // Only return plans for today and opted-in memories. The other slots were
    // needed for collision checks, not for display.
    let memories = board.habits.iter().any(|h| h.from_dates && !h.paused);
    board.outings.retain(|o| {
        if o.confirmed {
            memories
        } else {
            o.day == board.today
        }
    });
    Ok(board)
}

fn validate(name: &str, target: i64) -> Result<&str, AppError> {
    let name = name.trim();
    if !(1..=60).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(unprocessable("Use a habit name of 1 to 60 characters."));
    }
    if !(1..=7).contains(&target) {
        return Err(unprocessable("Choose 1 to 7 days per week."));
    }
    Ok(name)
}

fn taken(e: sqlx::Error) -> AppError {
    match e {
        sqlx::Error::Database(e) if e.is_unique_violation() => unprocessable("That name or Dates link is already in use."),
        e => e.into(),
    }
}

fn affected(res: sqlx::Result<sqlx::sqlite::SqliteQueryResult>) -> Result<(), AppError> {
    match res.map_err(taken)?.rows_affected() {
        0 => Err(unprocessable("Habit unavailable.")),
        _ => Ok(()),
    }
}

pub async fn write(
    conn: &mut SqliteConnection,
    user: &str,
    first: Date,
    today: Date,
    offset: i64,
    action: HabitAction,
) -> Result<(), AppError> {
    let day_now = today.to_string();
    let active_day = |day: &str| {
        parse_ymd(day).is_some_and(|d| (first..=today).contains(&d) && day == d.to_string())
    };
    let stale = || unprocessable("The plan changed. Check the refreshed week and try again.");
    let (id, schedule) = match action {
        HabitAction::Create {
            name,
            target,
            from_dates,
            schedule,
        } => {
            let name = validate(&name, target)?;
            let id: String = sqlx::query_scalar(
                "INSERT INTO personal_habits(user_id,name,target,from_dates) VALUES(?,?,?,?) RETURNING habit_id",
            )
            .bind(user)
            .bind(name)
            .bind(target)
            .bind(from_dates)
            .fetch_one(&mut *conn)
            .await
            .map_err(taken)?;
            (id, schedule)
        }
        HabitAction::Edit {
            habit_id,
            name,
            target,
            schedule,
        } => {
            let name = validate(&name, target)?;
            affected(
                sqlx::query(
                    "UPDATE personal_habits SET name=?,target=? WHERE user_id=? AND habit_id=?",
                )
                .bind(name)
                .bind(target)
                .bind(user)
                .bind(&habit_id)
                .execute(&mut *conn)
                .await,
            )?;
            (habit_id, schedule)
        }
        HabitAction::Pause { habit_id, paused } => {
            affected(
                sqlx::query("UPDATE personal_habits SET paused=? WHERE user_id=? AND habit_id=?")
                    .bind(paused)
                    .bind(user)
                    .bind(&habit_id)
                    .execute(&mut *conn)
                    .await,
            )?;
            (habit_id, None)
        }
        HabitAction::Hours { hours: h } => {
            if !(0..=127).contains(&h.weekdays)
                || h.office & !h.weekdays != 0
                || !(0..=300).contains(&h.commute)
                || !(0..1440).contains(&h.start_min)
                || !(1..=1440).contains(&h.end_min)
                || h.start_min >= h.end_min
                || (h.office != 0 && (h.start_min < h.commute || h.end_min + h.commute > 1440))
            {
                return Err(unprocessable(
                    "Choose a daytime work window and a commute that fits in the same day.",
                ));
            }
            sqlx::query("INSERT OR REPLACE INTO habit_hours VALUES(?,?,?,?,?,?)")
                .bind(user)
                .bind(h.weekdays)
                .bind(h.office)
                .bind(h.start_min)
                .bind(h.end_min)
                .bind(h.commute)
                .execute(conn)
                .await?;
            return Ok(());
        }
        HabitAction::Energy { day, low } => {
            if day != day_now {
                return Err(stale());
            }
            sqlx::query("INSERT OR REPLACE INTO habit_energy VALUES(?,?,?)")
                .bind(user)
                .bind(day)
                .bind(low)
                .execute(conn)
                .await?;
            return Ok(());
        }
        a => {
            let (id, day) = match &a {
                HabitAction::Check { habit_id, day, .. }
                | HabitAction::Link { habit_id, day, .. }
                | HabitAction::Choose { habit_id, day, .. } => (habit_id, day),
                _ => unreachable!(),
            };
            if !active_day(day) {
                return Err(unprocessable("Choose today or an earlier day this week."));
            }
            let board = load(conn, user, first, today, offset).await?;
            let h = board
                .habits
                .iter()
                .find(|h| &h.habit_id == id && !h.paused && !h.from_dates)
                .ok_or_else(stale)?;
            let clear = "DELETE FROM habit_choices WHERE user_id=? AND habit_id=? AND day=?";
            match &a {
                HabitAction::Check { done, .. } => {
                    if *done && h.days.contains(day) && !h.manual.contains(day) {
                        return Err(stale());
                    }
                    let sql = if *done {
                        "INSERT INTO personal_habit_days(user_id,habit_id,day) VALUES(?,?,?) ON CONFLICT DO NOTHING"
                    } else {
                        "DELETE FROM personal_habit_days WHERE user_id=? AND habit_id=? AND day=?"
                    };
                    sqlx::query(sql)
                        .bind(user)
                        .bind(id)
                        .bind(day)
                        .execute(&mut *conn)
                        .await?;
                    if *done {
                        sqlx::query(clear)
                            .bind(user)
                            .bind(id)
                            .bind(day)
                            .execute(conn)
                            .await?;
                    }
                }
                HabitAction::Link {
                    history_id, linked, ..
                } => {
                    if !board.habits.iter().any(|g| g.from_dates && !g.paused)
                        || !board
                            .outings
                            .iter()
                            .any(|o| o.confirmed && o.id == *history_id && &o.day == day)
                    {
                        return Err(stale());
                    }
                    let sql = if *linked {
                        "INSERT INTO habit_outings VALUES(?,?,?) ON CONFLICT DO NOTHING"
                    } else {
                        "DELETE FROM habit_outings WHERE user_id=? AND habit_id=? AND history_id=?"
                    };
                    sqlx::query(sql)
                        .bind(user)
                        .bind(id)
                        .bind(history_id)
                        .execute(conn)
                        .await?;
                }
                HabitAction::Choose {
                    kind, destination, ..
                } => {
                    if *day != day_now || h.days.contains(day) {
                        return Err(stale());
                    }
                    // The same move again (a repeated tap, a lost answer) is already made.
                    if kind == "move" && h.choices.iter().any(|c| c.day == *day && c.kind == "move" && c.destination == *destination) {
                        return Ok(());
                    }
                    match kind.as_str() {
                        "clear" => {
                            sqlx::query(clear)
                                .bind(user)
                                .bind(id)
                                .bind(day)
                                .execute(conn)
                                .await?;
                            return Ok(());
                        }
                        "move"
                            if destination
                                .as_ref()
                                .is_some_and(|d| h.alternatives.contains(d)) => {}
                        "rest" if destination.is_none() => {}
                        "small" if destination.is_none() && !h.schedule.minimum.is_empty() => {}
                        _ => return Err(stale()),
                    }
                    sqlx::query("INSERT OR REPLACE INTO habit_choices VALUES(?,?,?,?,?)")
                        .bind(user)
                        .bind(id)
                        .bind(day)
                        .bind(kind)
                        .bind(destination)
                        .execute(conn)
                        .await?;
                }
                _ => unreachable!(),
            }
            return Ok(());
        }
    };
    if let Some(s) = schedule {
        if !(0..=127).contains(&s.preferred)
            || !(0..1440).contains(&s.at_min)
            || !(1..=240).contains(&s.minutes)
            || s.at_min + s.minutes > 1440
            || s.minimum.chars().count() > 80
            || s.minimum.chars().any(char::is_control)
        {
            return Err(unprocessable(
                "Choose a time and length that fit in the day and a short version up to 80 characters.",
            ));
        }
        affected(sqlx::query("UPDATE personal_habits SET preferred=?,at_min=?,minutes=?,minimum=? WHERE user_id=? AND habit_id=? AND from_dates=0")
            .bind(s.preferred).bind(s.at_min).bind(s.minutes).bind(s.minimum.trim()).bind(user).bind(&id).execute(&mut *conn).await)?;
    }
    sqlx::query("INSERT OR REPLACE INTO habit_versions(user_id,habit_id,since,name,target,paused) SELECT user_id,habit_id,?,name,target,paused FROM personal_habits WHERE user_id=? AND habit_id=?")
        .bind(day_now).bind(user).bind(id).execute(conn).await?;
    Ok(())
}

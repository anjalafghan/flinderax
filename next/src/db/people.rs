//! People's SQL. Every query filters by the caller's `user_id`; a person, date, fact, follow-up or
//! catch-up of anyone else is simply not found (the routes answer 404).

use sqlx::SqliteConnection;
use time::{format_description::well_known::Rfc3339, Date, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    people::{date_row, CatchUpRow, DateIn, DateKind, FactRow, FollowupIn, FollowupRow, PersonIn, PersonOut},
};

fn day(s: &str) -> Option<Date> {
    parse_ymd_prefix(s)
}

type PersonRowDb = (String, String, Option<i64>, Option<String>, bool, String, String, String);
/// (id, day, kind, cost in paise, note).
type CatchUpRowDb = (String, String, Option<String>, Option<i64>, String);
type FollowupRowDb = (String, String, String, Option<String>, Option<String>);

/// Everyone the caller has added (archived included), oldest first.
pub async fn people(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<Vec<PersonIn>> {
    let rows: Vec<PersonRowDb> =
        sqlx::query_as("SELECT person_id, name, every_days, last_contact_on, archived, created_at, circle, note FROM people WHERE user_id = ? ORDER BY created_at, person_id")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, name, every_days, last, archived, created, circle, note)| {
            let created_on = OffsetDateTime::parse(&created, &Rfc3339).ok().map(|t| crate::time::local_date(t, offset_minutes))?;
            Some(PersonIn { id, name, every_days, last_contact_on: last.as_deref().and_then(day), created_on, archived, circle, note })
        })
        .collect())
}

type DateRowDb = (String, String, String, String, i64, i64, Option<i64>, i64);

fn date_in(r: DateRowDb) -> Option<DateIn> {
    let (date_id, person_id, kind, label, month, d, year, remind_days) = r;
    Some(DateIn { date_id, person_id, kind: DateKind::parse(&kind)?, label, month: u8::try_from(month).ok()?, day: u8::try_from(d).ok()?, year: year.map(|y| y as i32), remind_days })
}

const DATE_COLS: &str = "date_id, person_id, kind, label, month, day, year, remind_days";

pub async fn dates(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<DateIn>> {
    let rows: Vec<DateRowDb> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {DATE_COLS} FROM person_dates WHERE user_id = ? ORDER BY date_id"))).bind(user_id).fetch_all(conn).await?;
    Ok(rows.into_iter().filter_map(date_in).collect())
}

pub async fn followups(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<FollowupIn>> {
    let rows: Vec<FollowupRowDb> =
        sqlx::query_as("SELECT followup_id, person_id, text, due_on, done_on FROM followups WHERE user_id = ? ORDER BY created_at, followup_id").bind(user_id).fetch_all(conn).await?;
    Ok(rows.into_iter().map(|(followup_id, person_id, text, due, done)| FollowupIn { followup_id, person_id, text, due_on: due.as_deref().and_then(day), done: done.is_some() }).collect())
}

/// Whether `person_id` is the caller's.
pub async fn owns_person(conn: &mut SqliteConnection, user_id: &str, person_id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM people WHERE user_id = ? AND person_id = ?)").bind(user_id).bind(person_id).fetch_one(conn).await
}

/// One person's page, or `None` when the caller has no such person.
pub async fn person_out(conn: &mut SqliteConnection, user_id: &str, person_id: &str, today: Date, offset_minutes: i64) -> sqlx::Result<Option<PersonOut>> {
    let all = people(&mut *conn, user_id, offset_minutes).await?;
    let Some(p) = all.iter().find(|p| p.id == person_id) else { return Ok(None) };
    let dates: Vec<DateRowDb> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {DATE_COLS} FROM person_dates WHERE user_id = ? AND person_id = ? ORDER BY month, day, date_id")))
        .bind(user_id)
        .bind(person_id)
        .fetch_all(&mut *conn)
        .await?;
    let facts: Vec<(String, String)> = sqlx::query_as("SELECT fact_id, text FROM person_facts WHERE user_id = ? AND person_id = ? ORDER BY created_at, fact_id").bind(user_id).bind(person_id).fetch_all(&mut *conn).await?;
    let followups: Vec<(String, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT followup_id, text, due_on, done_on FROM followups WHERE user_id = ? AND person_id = ? ORDER BY done_on IS NOT NULL, due_on IS NULL, due_on, created_at").bind(user_id).bind(person_id).fetch_all(&mut *conn).await?;
    let catch_ups: Vec<CatchUpRowDb> =
        sqlx::query_as("SELECT catch_up_id, on_day, kind, cost_paise, note FROM catch_ups WHERE user_id = ? AND person_id = ? ORDER BY on_day DESC, created_at DESC, catch_up_id LIMIT 10").bind(user_id).bind(person_id).fetch_all(&mut *conn).await?;
    Ok(Some(PersonOut {
        person: crate::rules::people::person_row(p, today),
        dates: dates.into_iter().filter_map(date_in).map(|d| date_row(&d, &p.name, today)).collect(),
        facts: facts.into_iter().map(|(fact_id, text)| FactRow { fact_id, text }).collect(),
        followups: followups.into_iter().map(|(followup_id, text, due_on, done_on)| FollowupRow { followup_id, text, due_on, done_on }).collect(),
        catch_ups: catch_ups.into_iter().map(|(catch_up_id, on_day, kind, cost_paise, note)| CatchUpRow { catch_up_id, on_day, kind, cost_paise, note }).collect(),
    }))
}

/// A person's own fields as written: on an update, a `None` circle or note keeps the current one.
pub struct PersonWrite<'a> {
    pub name: &'a str,
    pub every_days: Option<i64>,
    pub circle: Option<&'a str>,
    pub note: Option<&'a str>,
}

pub async fn create_person(conn: &mut SqliteConnection, user_id: &str, id: &str, p: &PersonWrite<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO people (person_id, user_id, name, every_days, circle, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(user_id)
        .bind(p.name)
        .bind(p.every_days)
        .bind(p.circle.unwrap_or("other"))
        .bind(p.note.unwrap_or(""))
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Each returns whether a row of the caller's was changed.
pub async fn update_person(conn: &mut SqliteConnection, user_id: &str, id: &str, p: &PersonWrite<'_>) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE people SET name = ?, every_days = ?, circle = COALESCE(?, circle), note = COALESCE(?, note) WHERE user_id = ? AND person_id = ?")
        .bind(p.name)
        .bind(p.every_days)
        .bind(p.circle)
        .bind(p.note)
        .bind(user_id)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn set_archived(conn: &mut SqliteConnection, user_id: &str, id: &str, archived: bool) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE people SET archived = ? WHERE user_id = ? AND person_id = ?").bind(archived).bind(user_id).bind(id).execute(conn).await?;
    Ok(r.rows_affected() == 1)
}

/// `last_contact_on` becomes the latest catch-up day (none left: NULL).
async fn refresh_last_contact(conn: &mut SqliteConnection, user_id: &str, person_id: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE people SET last_contact_on = (SELECT MAX(on_day) FROM catch_ups WHERE person_id = people.person_id) WHERE user_id = ? AND person_id = ?")
        .bind(user_id)
        .bind(person_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// How a catch-up went: all optional; the one tap leaves them out.
#[derive(Default)]
pub struct CatchUpWrite<'a> {
    pub kind: Option<&'a str>,
    pub cost_paise: Option<i64>,
    pub note: &'a str,
}

pub async fn add_catch_up(conn: &mut SqliteConnection, user_id: &str, person_id: &str, id: &str, on: Date, how: &CatchUpWrite<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO catch_ups (catch_up_id, user_id, person_id, on_day, kind, cost_paise, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(user_id)
        .bind(person_id)
        .bind(on.to_string())
        .bind(how.kind)
        .bind(how.cost_paise)
        .bind(how.note)
        .bind(crate::time::to_rfc3339(now))
        .execute(&mut *conn)
        .await?;
    refresh_last_contact(conn, user_id, person_id).await?;
    Ok(())
}

/// Removes a catch-up of the caller's and returns its person, or `None`.
pub async fn remove_catch_up(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<String>> {
    let person: Option<String> = sqlx::query_scalar("DELETE FROM catch_ups WHERE user_id = ? AND catch_up_id = ? RETURNING person_id").bind(user_id).bind(id).fetch_optional(&mut *conn).await?;
    if let Some(p) = &person {
        refresh_last_contact(conn, user_id, p).await?;
    }
    Ok(person)
}

pub struct DateWrite<'a> {
    pub kind: &'a str,
    pub label: &'a str,
    pub month: i64,
    pub day: i64,
    pub year: Option<i64>,
    pub remind_days: i64,
}

pub async fn add_date(conn: &mut SqliteConnection, user_id: &str, person_id: &str, id: &str, d: &DateWrite<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO person_dates (date_id, user_id, person_id, kind, label, month, day, year, remind_days, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(user_id)
        .bind(person_id)
        .bind(d.kind)
        .bind(d.label)
        .bind(d.month)
        .bind(d.day)
        .bind(d.year)
        .bind(d.remind_days)
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Updates a date of the caller's and returns its person.
pub async fn update_date(conn: &mut SqliteConnection, user_id: &str, id: &str, d: &DateWrite<'_>) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("UPDATE person_dates SET kind = ?, label = ?, month = ?, day = ?, year = ?, remind_days = ? WHERE user_id = ? AND date_id = ? RETURNING person_id")
        .bind(d.kind)
        .bind(d.label)
        .bind(d.month)
        .bind(d.day)
        .bind(d.year)
        .bind(d.remind_days)
        .bind(user_id)
        .bind(id)
        .fetch_optional(conn)
        .await
}

pub async fn delete_date(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("DELETE FROM person_dates WHERE user_id = ? AND date_id = ? RETURNING person_id").bind(user_id).bind(id).fetch_optional(conn).await
}

pub async fn add_fact(conn: &mut SqliteConnection, user_id: &str, person_id: &str, id: &str, text: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO person_facts (fact_id, user_id, person_id, text, created_at) VALUES (?, ?, ?, ?, ?)").bind(id).bind(user_id).bind(person_id).bind(text).bind(crate::time::to_rfc3339(now)).execute(conn).await?;
    Ok(())
}

pub async fn delete_fact(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("DELETE FROM person_facts WHERE user_id = ? AND fact_id = ? RETURNING person_id").bind(user_id).bind(id).fetch_optional(conn).await
}

pub async fn add_followup(conn: &mut SqliteConnection, user_id: &str, person_id: &str, id: &str, text: &str, due_on: Option<Date>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO followups (followup_id, user_id, person_id, text, due_on, created_at) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(id)
        .bind(user_id)
        .bind(person_id)
        .bind(text)
        .bind(due_on.map(|d| d.to_string()))
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Marks a follow-up of the caller's done on `on` (or open again with `None`) and returns its person.
pub async fn set_followup_done(conn: &mut SqliteConnection, user_id: &str, id: &str, on: Option<Date>) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("UPDATE followups SET done_on = ? WHERE user_id = ? AND followup_id = ? RETURNING person_id").bind(on.map(|d| d.to_string())).bind(user_id).bind(id).fetch_optional(conn).await
}

pub async fn delete_followup(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("DELETE FROM followups WHERE user_id = ? AND followup_id = ? RETURNING person_id").bind(user_id).bind(id).fetch_optional(conn).await
}

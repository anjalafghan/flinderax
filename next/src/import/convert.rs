//! Stage 4's conversions, run once the kept tables are copied: the old diet habits and gym
//! disciplines become the weekly check's ticks and targets, unclaimed treat rewards and perks become
//! treats, a person's note becomes a fact, the safety-net goals are marked, and each person with an
//! income gets a treat jar from the first pay period after the import day.
//!
//! The old rows themselves are archived whole (`tables::CONVERTED`); the old reward fund is archived
//! only (no jar fill is invented from it). Every row written here takes the import's clock as its
//! `created_at`, so the same copy always imports to the same rows. The report carries counts only.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use sqlx::SqliteConnection;
use time::{Date, Duration};

use super::ImportReport;
use crate::rules::money::{calendar, input::IncomeIn};

/// The diet presets that mean "ate healthy"; the one with the lowest `sort` gives the target.
const HEALTHY_PRESETS: &[&str] = &["home_dinner", "no_sugary", "fruit_veg", "early_dinner"];
const WORKOUT_PRESET: &str = "workout";
/// `treats.name` and `person_facts.text` limits in the new schema.
const NAME_MAX: usize = 80;
const FACT_MAX: usize = 400;
const UNLOCK_WEEKS_MAX: i64 = 52;

/// Every Stage 4 repair, in order. `today` is the import day; `now` the import's clock (`…Z`).
pub async fn run(conn: &mut SqliteConnection, old: &mut SqliteConnection, today: Date, now: &str, report: &mut ImportReport) -> anyhow::Result<()> {
    week_ticks(conn, old, today, now, report).await?;
    treats_from_discipline_rewards(conn, old, now, report).await?;
    person_notes_as_facts(conn, old, now, report).await?;
    last_contacts_as_catch_ups(conn, report).await?;
    safety_net_goals(conn, report).await?;
    treat_jars_from(conn, today, report).await?;
    discipline_fund_left_as_savings(old, today, report).await?;
    Ok(())
}

fn day(s: &str) -> anyhow::Result<Date> {
    Date::parse(s, time::macros::format_description!("[year]-[month]-[day]")).with_context(|| format!("{s:?} is not a day (YYYY-MM-DD)"))
}

/// `s` cut to `max` characters (whole characters, never bytes), and whether it was cut.
fn cut(s: &str, max: usize) -> (String, bool) {
    let s = s.trim();
    if s.chars().count() <= max { (s.to_string(), false) } else { (s.chars().take(max).collect(), true) }
}

/// Sets one of the weekly check's targets, adding the person's settings row when there is none.
async fn set_target(conn: &mut SqliteConnection, user_id: &str, column: Target, n: i64) -> anyhow::Result<()> {
    let sql = match column {
        Target::Gym => "INSERT INTO user_settings (user_id, gym_days) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET gym_days = excluded.gym_days",
        Target::Healthy => "INSERT INTO user_settings (user_id, healthy_days) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET healthy_days = excluded.healthy_days",
    };
    sqlx::query(sql).bind(user_id).bind(n.clamp(1, 7)).execute(&mut *conn).await?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Target {
    Gym,
    Healthy,
}

impl Target {
    fn habit(self) -> &'static str {
        match self {
            Target::Gym => "gym",
            Target::Healthy => "healthy",
        }
    }
}

/// One `done = 1` import tick, unless the day is already ticked. True when it was written.
async fn tick(conn: &mut SqliteConnection, user_id: &str, d: Date, habit: Target, now: &str) -> anyhow::Result<bool> {
    let done = sqlx::query("INSERT OR IGNORE INTO week_ticks (user_id, day, habit, done, source, created_at) VALUES (?, ?, ?, 1, 'import', ?)")
        .bind(user_id)
        .bind(d.to_string())
        .bind(habit.habit())
        .bind(now)
        .execute(&mut *conn)
        .await?;
    Ok(done.rows_affected() == 1)
}

/// `week_ticks_from_diet` and `week_ticks_from_disciplines`. The old diet kept a count of days a
/// week, not which days: a count of n ticks the week's first n days. A gym discipline kept its
/// exact days. Nothing is ticked after the import day, and each habit and day is one row.
async fn week_ticks(conn: &mut SqliteConnection, old: &mut SqliteConnection, today: Date, now: &str, report: &mut ImportReport) -> anyhow::Result<()> {
    // The active habits by person, lowest sort first: the first workout habit is the gym one and
    // gives the gym target; the first healthy preset gives the healthy target, and every healthy
    // habit's days are healthy ticks (S4-R4: a day is healthy when any of them was met).
    let habits: Vec<(String, String, Option<String>, i64)> =
        sqlx::query_as("SELECT habit_id, user_id, preset_key, target_days FROM diet_habits WHERE active = 1 ORDER BY user_id, sort, rowid").fetch_all(&mut *old).await?;
    let mut chosen: BTreeMap<(String, &'static str), (String, i64, Target)> = BTreeMap::new();
    let mut ticked: Vec<(String, String, Target)> = Vec::new();
    for (habit_id, user_id, preset, target) in habits {
        let which = match preset.as_deref() {
            Some(WORKOUT_PRESET) => Target::Gym,
            Some(p) if HEALTHY_PRESETS.contains(&p) => Target::Healthy,
            _ => continue,
        };
        let first = !chosen.contains_key(&(user_id.clone(), which.habit()));
        if first || matches!(which, Target::Healthy) {
            ticked.push((user_id.clone(), habit_id.clone(), which));
        }
        chosen.entry((user_id, which.habit())).or_insert((habit_id, target, which));
    }
    let (mut targets_users, mut from_diet, mut after) = (BTreeSet::new(), 0u64, 0u64);
    let mut has_workout = BTreeSet::new();
    for ((user_id, _), (_, target, which)) in &chosen {
        set_target(conn, user_id, *which, *target).await?;
        targets_users.insert(user_id.clone());
        if matches!(which, Target::Gym) {
            has_workout.insert(user_id.clone());
        }
    }
    for (user_id, habit_id, which) in &ticked {
        let weeks: Vec<(String, i64)> =
            sqlx::query_as("SELECT week_start, days_hit FROM diet_week_habits WHERE habit_id = ? AND user_id = ? ORDER BY week_start").bind(habit_id).bind(user_id).fetch_all(&mut *old).await?;
        for (start, hit) in weeks {
            let start = day(&start).with_context(|| format!("diet_week_habits week_start of habit {habit_id}"))?;
            for i in 0..hit.clamp(0, 7) {
                let d = start + Duration::days(i);
                if d > today {
                    after += 1;
                } else if tick(conn, user_id, d, *which, now).await? {
                    from_diet += 1;
                }
            }
        }
    }

    // Gym disciplines: unarchived first, so that one gives the target when there is no workout habit.
    let disciplines: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT discipline_id, user_id, per_week FROM disciplines
          WHERE kind = 'days' AND (lower(name) LIKE '%gym%' OR lower(name) LIKE '%workout%') ORDER BY archived, rowid",
    )
    .fetch_all(&mut *old)
    .await?;
    let (mut targets_disc, mut from_disc, mut already) = (BTreeSet::new(), 0u64, 0u64);
    for (discipline_id, user_id, per_week) in disciplines {
        if !has_workout.contains(&user_id) && targets_disc.insert(user_id.clone()) {
            set_target(conn, &user_id, Target::Gym, per_week).await?;
        }
        let days: Vec<String> = sqlx::query_scalar("SELECT day FROM discipline_checks WHERE discipline_id = ? ORDER BY day").bind(&discipline_id).fetch_all(&mut *old).await?;
        for d in days {
            let d = day(&d).with_context(|| format!("discipline_checks day of {discipline_id}"))?;
            if d > today {
                after += 1;
            } else if tick(conn, &user_id, d, Target::Gym, now).await? {
                from_disc += 1;
            } else {
                already += 1;
            }
        }
    }
    report.repairs.push(("week_targets_from_diet".into(), targets_users.len() as u64));
    report.repairs.push(("week_ticks_from_diet".into(), from_diet));
    report.repairs.push(("week_targets_from_disciplines".into(), targets_disc.len() as u64));
    report.repairs.push(("week_ticks_from_disciplines".into(), from_disc));
    report.repairs.push(("week_ticks_already_ticked".into(), already));
    report.repairs.push(("week_ticks_after_import_day_dropped".into(), after));
    Ok(())
}

/// `treats_from_discipline_rewards` and `treats_from_perks`. An unclaimed, unarchived treat reward
/// is a treat: a money one when it cost money, else free; either unlocks after its weeks (capped at
/// 52). An unarchived perk is a free treat unlocked by its stars. Wildcard, partner, claimed and
/// archived rewards (and archived perks) stay in the archive only. A treat keeps its old id.
async fn treats_from_discipline_rewards(conn: &mut SqliteConnection, old: &mut SqliteConnection, now: &str, report: &mut ImportReport) -> anyhow::Result<()> {
    let insert = "INSERT INTO treats (treat_id, user_id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, archived, created_at) VALUES (?, ?, ?, ?, ?, ?, NULL, 0, ?)";
    let (mut rewards, mut perks, mut only_archived, mut capped, mut cut_names) = (0u64, 0u64, 0u64, 0u64, 0u64);
    type Reward = (String, String, String, String, i64, i64, Option<String>, i64);
    let rows: Vec<Reward> =
        sqlx::query_as("SELECT reward_id, user_id, kind, name, weeks_target, cost_paise, claimed_on, archived FROM discipline_rewards ORDER BY rowid").fetch_all(&mut *old).await?;
    for (id, user_id, kind, name, weeks, cost, claimed, archived) in rows {
        let (name, was_cut) = cut(&name, NAME_MAX);
        if kind != "treat" || claimed.is_some() || archived != 0 || name.is_empty() {
            only_archived += 1;
            continue;
        }
        capped += u64::from(weeks > UNLOCK_WEEKS_MAX);
        cut_names += u64::from(was_cut);
        let (kind, cost) = if cost > 0 { ("money", Some(cost)) } else { ("free", None) };
        let q = sqlx::query(insert).bind(&id).bind(&user_id).bind(&name).bind(kind).bind(cost).bind(weeks.clamp(1, UNLOCK_WEEKS_MAX)).bind(now);
        q.execute(&mut *conn).await.with_context(|| format!("treat from reward {id}"))?;
        rewards += 1;
    }
    let rows: Vec<(String, String, String, i64, i64)> = sqlx::query_as("SELECT perk_id, user_id, name, stars, archived FROM discipline_perks ORDER BY rowid").fetch_all(&mut *old).await?;
    for (id, user_id, name, stars, archived) in rows {
        let (name, was_cut) = cut(&name, NAME_MAX);
        if archived != 0 || name.is_empty() {
            only_archived += 1;
            continue;
        }
        capped += u64::from(stars > UNLOCK_WEEKS_MAX);
        cut_names += u64::from(was_cut);
        let q = sqlx::query(insert).bind(&id).bind(&user_id).bind(&name).bind("free").bind(None::<i64>).bind(stars.clamp(1, UNLOCK_WEEKS_MAX)).bind(now);
        q.execute(&mut *conn).await.with_context(|| format!("treat from perk {id}"))?;
        perks += 1;
    }
    report.repairs.push(("treats_from_rewards".into(), rewards));
    report.repairs.push(("treats_from_perks".into(), perks));
    report.repairs.push(("rewards_archived_only".into(), only_archived));
    report.repairs.push(("treat_unlock_weeks_capped".into(), capped));
    report.repairs.push(("treat_names_cut".into(), cut_names));
    Ok(())
}

/// A person's non-empty note (a dropped column, archived) becomes one fact, id `note-<person>`.
async fn person_notes_as_facts(conn: &mut SqliteConnection, old: &mut SqliteConnection, now: &str, report: &mut ImportReport) -> anyhow::Result<()> {
    let notes: Vec<(String, String, String)> =
        sqlx::query_as("SELECT person_id, user_id, note FROM people WHERE trim(note) <> '' ORDER BY rowid").fetch_all(&mut *old).await?;
    let mut n = 0u64;
    for (person_id, user_id, note) in notes {
        let (text, _) = cut(&note, FACT_MAX);
        sqlx::query("INSERT INTO person_facts (fact_id, user_id, person_id, text, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(format!("note-{person_id}"))
            .bind(&user_id)
            .bind(&person_id)
            .bind(text)
            .bind(now)
            .execute(&mut *conn)
            .await
            .with_context(|| format!("the note of person {person_id}"))?;
        n += 1;
    }
    report.repairs.push(("person_notes_as_facts".into(), n));
    Ok(())
}

/// A person's last_contact_on that no catch-up (an old touch) is on or after gets a catch-up of its
/// own, so `last_contact_on` is always the latest catch-up day and an undo can't lose it (the same
/// rows migration 20270101000018 gave the people already imported).
async fn last_contacts_as_catch_ups(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let n = sqlx::query(
        "INSERT INTO catch_ups (catch_up_id, user_id, person_id, on_day, note, created_at)
         SELECT 'last-contact-' || p.person_id, p.user_id, p.person_id, p.last_contact_on, '', p.created_at
           FROM people p
          WHERE p.last_contact_on IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM catch_ups c WHERE c.person_id = p.person_id AND c.on_day >= p.last_contact_on)",
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    report.repairs.push(("last_contacts_as_catch_ups".into(), n));
    Ok(())
}

/// The emergency need goals, and unarchived need goals named for a backup, are the safety net.
async fn safety_net_goals(conn: &mut SqliteConnection, report: &mut ImportReport) -> anyhow::Result<()> {
    let n = sqlx::query(
        "UPDATE goals SET safety_net = 1
          WHERE bucket = 'needs' AND (kind = 'emergency' OR (archived = 0 AND lower(name) LIKE '%backup%'))",
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    report.repairs.push(("safety_net_goals".into(), n));
    Ok(())
}

/// Each person with an income gets `treat_since` = the start of the first pay period that begins
/// after the import day (the next payday), so nothing on or before the import day changes.
async fn treat_jars_from(conn: &mut SqliteConnection, today: Date, report: &mut ImportReport) -> anyhow::Result<()> {
    let rows: Vec<(String, i64)> = sqlx::query_as("SELECT user_id, day_of_month FROM income_sources ORDER BY user_id, rowid").fetch_all(&mut *conn).await?;
    let mut incomes: BTreeMap<String, Vec<IncomeIn>> = BTreeMap::new();
    for (user_id, d) in rows {
        let day = u8::try_from(d.clamp(1, 31)).unwrap_or(1);
        incomes.entry(user_id).or_default().push(IncomeIn { cutover: None, label: String::new(), amount: 0, day, account_id: None });
    }
    for (user_id, incomes) in &incomes {
        let since = calendar::pay_period(today, incomes).payday1;
        sqlx::query("INSERT INTO user_settings (user_id, treat_since) VALUES (?, ?) ON CONFLICT (user_id) DO UPDATE SET treat_since = excluded.treat_since")
            .bind(user_id)
            .bind(since.to_string())
            .execute(&mut *conn)
            .await?;
    }
    report.repairs.push(("treat_jars_started".into(), incomes.len() as u64));
    Ok(())
}

/// `YYYY-MM` (or a day in it) as a month count.
fn month_of(s: &str) -> Option<i32> {
    let y: i32 = s.get(0..4)?.parse().ok()?;
    let m: i32 = s.get(5..7)?.parse().ok()?;
    (1..=12).contains(&m).then_some(y * 12 + m - 1)
}

/// What the old discipline fund still held, as the old app worked it out (months written down, plus
/// the months due since it was set up at its current amount, less the costs claimed, never below
/// 0). It is plain savings in the reserve now: only the total is reported, and no jar fill is made.
async fn discipline_fund_left_as_savings(old: &mut SqliteConnection, today: Date, report: &mut ImportReport) -> anyhow::Result<()> {
    let funds: Vec<(String, i64, String)> = sqlx::query_as("SELECT user_id, monthly_paise, since FROM discipline_fund").fetch_all(&mut *old).await?;
    let written: Vec<(String, String, i64)> = sqlx::query_as("SELECT user_id, month, paid_in_paise FROM discipline_fund_months").fetch_all(&mut *old).await?;
    let claimed: Vec<(String, i64)> =
        sqlx::query_as("SELECT user_id, SUM(claimed_cost_paise) FROM discipline_rewards WHERE claimed_on IS NOT NULL GROUP BY user_id").fetch_all(&mut *old).await?;
    let mut paid: BTreeMap<String, i64> = BTreeMap::new();
    for (user_id, _, p) in &written {
        *paid.entry(user_id.clone()).or_default() += p;
    }
    let this_month = today.year() * 12 + i32::from(u8::from(today.month())) - 1;
    for (user_id, monthly, since) in &funds {
        let done: BTreeSet<i32> = written.iter().filter(|w| &w.0 == user_id).filter_map(|w| month_of(&w.1)).collect();
        let due = month_of(since).map_or(0, |from| (from..=this_month).filter(|m| !done.contains(m)).count() as i64);
        *paid.entry(user_id.clone()).or_default() += monthly * due;
    }
    for (user_id, c) in &claimed {
        *paid.entry(user_id.clone()).or_default() -= c;
    }
    let left: i64 = paid.values().map(|v| (*v).max(0)).sum();
    report.repairs.push(("discipline_fund_left_as_savings_paise".into(), left as u64));
    Ok(())
}

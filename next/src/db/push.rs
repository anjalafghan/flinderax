//! The push digests' SQL (Stage 4): this person's counts for a slot ([`counts`], from the plan,
//! People and Health as they stand, read only), and the subscriptions.

use sqlx::SqlitePool;
use time::{Date, Duration};

use crate::{
    http::error::AppError,
    rules::{
        digest::{with_people, DigestCounts, KindCounts, Slot},
        dates::week_start_of,
        money::plan,
        week::Verdict,
    },
};

/// One browser's subscription.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Subscription {
    pub id: i64,
    pub user_id: String,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

/// Every subscription, grouped by person.
pub async fn subscriptions(db: &SqlitePool) -> sqlx::Result<Vec<Subscription>> {
    sqlx::query_as("SELECT id, user_id, endpoint, p256dh, auth FROM push_subscriptions ORDER BY user_id, id").fetch_all(db).await
}

pub async fn remove(db: &SqlitePool, id: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(id).execute(db).await?;
    Ok(())
}

/// Claims `slot` on `day` for `user_id`: true when this call is the first, false when the digest
/// already went out (a retried or doubled run).
pub async fn claim(db: &SqlitePool, user_id: &str, slot: Slot, day: Date, now: time::OffsetDateTime) -> sqlx::Result<bool> {
    let r = sqlx::query("INSERT OR IGNORE INTO push_sent (user_id, slot, day, sent_at) VALUES (?, ?, ?, ?)")
        .bind(user_id)
        .bind(slot.as_str())
        .bind(day.to_string())
        .bind(crate::time::to_rfc3339(now))
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

/// Gives a claim back when no device took the digest, so a later run can try again.
pub async fn release(db: &SqlitePool, user_id: &str, slot: Slot, day: Date) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM push_sent WHERE user_id = ? AND slot = ? AND day = ?").bind(user_id).bind(slot.as_str()).bind(day.to_string()).execute(db).await?;
    Ok(())
}

/// Forgets records older than 14 days.
pub async fn prune(db: &SqlitePool, today: Date) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM push_sent WHERE day < ?").bind((today - Duration::days(14)).to_string()).execute(db).await?;
    Ok(())
}

/// Bank texts joy couldn't read, kept 30 days: received since local midnight 30 days ago.
async fn texts_to_sort(db: &SqlitePool, user_id: &str, today: Date, offset_minutes: i64) -> sqlx::Result<usize> {
    let since = crate::time::local_instant(today - Duration::days(30), "00:00", offset_minutes).map_or_else(|| (today - Duration::days(30)).to_string(), crate::time::to_rfc3339);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM unrecognized_alerts WHERE user_id = ? AND received_at >= ?")
        .bind(user_id)
        .bind(since)
        .fetch_one(db)
        .await?;
    Ok(usize::try_from(n).unwrap_or(0))
}

/// What is on `day`, by kind, from the plan's coming-up list.
fn on_day(p: &crate::rules::money::Plan, day: Date) -> KindCounts {
    let on = p.upcoming.iter().filter(|u| u.date == day);
    let (dates, bills): (Vec<_>, Vec<_>) = on.partition(|u| u.kind == "planned_date");
    KindCounts { bills: bills.len(), dates: dates.len(), ..KindCounts::default() }
}

/// `user_id`'s counts for `slot` on `today`, People and Health included (counts only).
pub async fn counts(db: &SqlitePool, user_id: &str, slot: Slot, today: Date, offset_minutes: i64) -> Result<DigestCounts, AppError> {
    let mut conn = db.acquire().await?;
    let input = crate::db::money::load_input(&mut conn, user_id, today, offset_minutes).await?;
    let people = crate::db::people::people(&mut conn, user_id, offset_minutes).await?;
    let dates = crate::db::people::dates(&mut conn, user_id).await?;
    let followups = crate::db::people::followups(&mut conn, user_id).await?;
    let marks = crate::db::health::marks(&mut conn, user_id).await?;
    drop(conn);
    let p = plan(&input);
    let c = DigestCounts {
        today: on_day(&p, today),
        tomorrow: on_day(&p, today + Duration::days(1)),
        money_moves: p.actions.iter().filter(|a| a.severity == "urgent").count(),
        money_questions: p.questions.iter().filter(|q| q.answered_paise < q.amount_paise).count(),
        food_questions: p.week.food.len(),
        ..DigestCounts::default()
    };
    let mut c = with_people(c, &people, &dates, &followups, &marks, today);
    if slot == Slot::Morning {
        c.dates_to_confirm = crate::jar::pending::pending(db, user_id, today, offset_minutes).await.map_or(0, |v| v.len());
        c.texts_to_sort = texts_to_sort(db, user_id, today, offset_minutes).await?;
    }
    // M18: the evening of a week's first day carries how last week ended, as the app's `ended` does.
    let last = &p.week.last;
    if slot == Slot::Evening && today == week_start_of(today, input.week.week_start_day) && p.week.ended.is_some() {
        let v = Verdict {
            met: last.met,
            good: last.good,
            gym_met: last.gym_days >= p.week.gym_target,
            healthy_met: last.healthy_days >= p.week.healthy_target,
            within_means: last.within_means,
        };
        c.week_end = Some((v, p.week.run));
    }
    Ok(c)
}

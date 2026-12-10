//! Settling before a plan is read: salary and fixed payments due since each balance was last known
//! are posted (`rules::money::autopost`), and this pay period's goal money is brought in step with
//! the savings move (the old `goals::sync_moves`). Both are idempotent: run twice, or by two
//! requests at once inside their write transactions, they write once.

use std::collections::HashMap;

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime};

use crate::{
    db::ledger,
    http::error::AppError,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            autopost::{due_postings, Posting, Seen, INCOME_WINDOW_DAYS, MATCH_WINDOW_DAYS, MAX_LOOKBACK_DAYS},
            plan,
        },
    },
};

use super::{cards::local_day_of, commitments, goals, load_input};

/// Settles `user_id` as of `today` (`now` dates the rows written; `offset_minutes` gives local
/// days). Returns whether anything was written.
pub async fn settle(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    let posted = auto_post(conn, user_id, today, now, offset_minutes).await?;
    let synced = sync_goals(conn, user_id, today, now, offset_minutes).await?;
    Ok(posted || synced)
}

/// Account id -> the local day its real figure is from. Accounts with none are never posted to.
async fn baselines(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<HashMap<String, Date>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT account_id, balance_as_of FROM accounts WHERE user_id = ? AND balance_as_of IS NOT NULL").bind(user_id).fetch_all(conn).await?;
    Ok(rows.into_iter().filter_map(|(id, at)| Some((id, local_day_of(&at, offset_minutes)?))).collect())
}

/// Recent money on the user's accounts, signed: a posting that matches one is not made again.
async fn seen(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<Vec<Seen>> {
    let since = (today - Duration::days(MAX_LOOKBACK_DAYS + INCOME_WINDOW_DAYS.max(MATCH_WINDOW_DAYS))).to_string();
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT t.account_id, t.occurred_on, t.direction, t.amount_paise FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.user_id = ?1 AND t.occurred_on >= ?2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(account_id, on, direction, amount)| {
            let sign = if direction == "credit" { 1 } else { -1 };
            Some(Seen { account_id, on: parse_ymd_prefix(&on)?, amount: sign * amount })
        })
        .collect())
}

/// Records one posting and moves its account, unless it was already taken. One posting per
/// source, account and month: a day moved after this month's was taken does not take it again.
/// The row is written on its natural key `(source_id, occurs_on, account_id)`, so a second writer
/// changes nothing. Returns whether it was written.
async fn post(conn: &mut SqliteConnection, user_id: &str, p: &Posting, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    let on = p.on.to_string();
    let already: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM auto_postings WHERE source_id = ? AND account_id = ? AND substr(occurs_on, 1, 7) = ? AND occurs_on <> ?",
    )
    .bind(&p.source_id)
    .bind(&p.account_id)
    .bind(&on[..7])
    .bind(&on)
    .fetch_one(&mut *conn)
    .await?;
    if already > 0 {
        return Ok(false);
    }
    let inserted = sqlx::query(
        "INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(p.kind.as_str())
    .bind(&p.source_id)
    .bind(&p.account_id)
    .bind(&on)
    .bind(&p.label)
    .bind(p.amount)
    .bind(crate::time::to_rfc3339(now))
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if inserted == 1 {
        // The money moved on its day: the end of that local day, never later than now.
        let at = ledger::entry_instant(p.on, now, offset_minutes);
        ledger::add_move(conn, &p.account_id, p.amount, &at, None, now).await?;
    }
    Ok(inserted == 1)
}

/// Posts everything due as of `today`, unless the person turned auto-posting off.
async fn auto_post(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    if !commitments::load_settings(conn, user_id).await?.auto_post {
        return Ok(false);
    }
    let base = baselines(conn, user_id, offset_minutes).await?;
    if base.is_empty() {
        return Ok(false);
    }
    let incomes: Vec<_> = commitments::load_incomes(conn, user_id).await?.into_iter().filter(|(_, i)| i.account_id.is_some()).collect();
    let fixed: Vec<_> = commitments::load_commitments(conn, user_id)
        .await?
        .into_iter()
        .filter(|c| c.active && (c.account_id.is_some() || c.to_account_id.is_some()))
        .map(|c| (c.id.clone(), c))
        .collect();
    let seen = seen(conn, user_id, today).await?;
    let mut wrote = false;
    for p in due_postings(&incomes, &fixed, &base, &seen, today) {
        wrote |= post(conn, user_id, &p, now, offset_minutes).await?;
    }
    Ok(wrote)
}

/// Keeps this pay period's goal money in step with the money moved to the reserve so far. The move
/// fills the bills' shares first, then the goals in plan order, each up to this month's share;
/// savings get the rest. A goal kept in the spending account is set aside there on payday, so it
/// takes its share without a move. Earlier periods are never touched.
async fn sync_goals(conn: &mut SqliteConnection, user_id: &str, today: Date, now: OffsetDateTime, offset_minutes: i64) -> Result<bool, AppError> {
    let input = load_input(conn, user_id, today, offset_minutes).await?;
    let p = plan(&input);
    let b = &p.budget;
    let key = p.period.start.to_string();
    let to_archived = goals::moved_to_archived(conn, user_id, &key).await?;
    let mut left = input
        .allocation
        .moved
        .saturating_sub(b.reserve_needs_paise)
        .saturating_sub(b.wants_set_aside_paise)
        .saturating_sub(to_archived)
        .max(0);
    let mut want: Vec<(String, i64, bool)> = Vec::new();
    for g in &b.goals {
        let give = if g.keep { g.this_month_paise } else { g.this_month_paise.min(left) };
        if !g.keep {
            left = left.saturating_sub(give);
        }
        if give > 0 {
            want.push((g.id.clone(), give, g.keep));
        }
    }
    want.sort();
    let have = goals::period_money(conn, user_id, &key).await?;
    let wanted: Vec<(String, i64)> = want.iter().map(|(id, a, _)| (id.clone(), *a)).collect();
    if have == wanted {
        return Ok(false);
    }
    goals::write_period_money(conn, user_id, &key, today, &want, now).await?;
    Ok(true)
}

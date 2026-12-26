//! The SQL of "N spotted" under Bills: the debits the detector reads, the labels it leaves out, and
//! the "not a subscription" list (`dismissed_recurring`). The rules are `rules::money::recurring`.

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime};

use crate::{
    rules::{
        alerts::normalize,
        dates::parse_ymd,
        money::recurring::{detect, Recurring, Seen},
    },
    time::to_rfc3339,
};

/// How far back to look for repeating payments: a bit over a year, to catch yearly ones.
pub const LOOKBACK_DAYS: i64 = 400;

/// Repeating payments in the last [`LOOKBACK_DAYS`] that are neither a fixed payment yet nor said
/// to be "not a subscription". Rail rows (ATM, card payments, own moves) are never subscriptions;
/// the rules leave out savings, loans and transfers (`recurring::NOT_SUBSCRIPTIONS`).
pub async fn spotted(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<Vec<Recurring>> {
    let since = (today - Duration::days(LOOKBACK_DAYS)).to_string();
    let rows: Vec<(String, String, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT merchant, occurred_on, amount_paise, category, card_id FROM transactions
          WHERE user_id = ? AND direction = 'debit' AND merchant IS NOT NULL AND occurred_on >= ? AND occurred_on <= ?
            AND category NOT IN ('transfer', 'income') AND rail IS NULL",
    )
    .bind(user_id)
    .bind(&since)
    .bind(today.to_string())
    .fetch_all(&mut *conn)
    .await?;
    let debits: Vec<Seen> = rows
        .into_iter()
        .filter_map(|(merchant, on, amount, category, card_id)| Some(Seen { merchant: normalize(&merchant), on: parse_ymd(on.get(..10)?)?, amount, label: merchant, category, card_id }))
        .collect();
    let mut known: Vec<String> =
        sqlx::query_scalar::<_, String>("SELECT label FROM commitments WHERE user_id = ?").bind(user_id).fetch_all(&mut *conn).await?.iter().map(|l| normalize(l)).collect();
    known.extend(sqlx::query_scalar::<_, String>("SELECT merchant FROM dismissed_recurring WHERE user_id = ?").bind(user_id).fetch_all(&mut *conn).await?);
    Ok(detect(&debits, &known))
}

/// "Not a subscription": never offered again. `false` when the merchant is empty once normalised.
pub async fn dismiss(conn: &mut SqliteConnection, user_id: &str, merchant: &str, now: OffsetDateTime) -> sqlx::Result<bool> {
    let m = normalize(merchant);
    if m.is_empty() {
        return Ok(false);
    }
    sqlx::query("INSERT OR IGNORE INTO dismissed_recurring (user_id, merchant, dismissed_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(m)
        .bind(to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(true)
}

/// Forgets every "not a subscription": how many there were.
pub async fn restore(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("DELETE FROM dismissed_recurring WHERE user_id = ?").bind(user_id).execute(conn).await?.rows_affected())
}

/// How many merchants are dismissed (the "Bring back N" button).
pub async fn dismissed_count(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM dismissed_recurring WHERE user_id = ?").bind(user_id).fetch_one(conn).await
}

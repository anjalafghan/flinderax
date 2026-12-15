//! The bank's "Avl Bal" checking the engine (Task 7): each text that carries the bank's own figure,
//! dated after the account's real figure, keeps what joy expected just before it next to what the
//! bank said (`balance_checks`). The latest one of each account goes into the plan (PF3), which
//! shows it while the two differ and no newer real figure has superseded it (S2-R21).

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::{rules::money::input::BalanceCheckIn, time::to_rfc3339};

/// One check as it is kept.
pub struct NewCheck<'a> {
    pub account_id: &'a str,
    pub txn_id: Option<&'a str>,
    /// The instant the bank's figure speaks for (`…Z`).
    pub at: &'a str,
    pub expected_paise: i64,
    pub bank_paise: i64,
}

pub async fn record(conn: &mut SqliteConnection, c: &NewCheck<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO balance_checks (check_id, account_id, txn_id, at, expected_paise, bank_paise, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(nanoid::nanoid!())
        .bind(c.account_id)
        .bind(c.txn_id)
        .bind(c.at)
        .bind(c.expected_paise)
        .bind(c.bank_paise)
        .bind(to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// The latest check of each of the user's accounts (by the instant it speaks for, then when it was
/// made), whether or not it agreed, while it is still the account's real figure. A newer real
/// figure of any kind (a statement's closing balance, a typed one, or a text) supersedes it
/// (S2-R21): one that agrees clears it, and so does one that disagrees, which is the bank's word now.
pub async fn latest(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<BalanceCheckIn>> {
    let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
        "SELECT account_id, at, expected_paise, bank_paise FROM (
            SELECT c.account_id, c.at, c.expected_paise, c.bank_paise,
                   ROW_NUMBER() OVER (PARTITION BY c.account_id ORDER BY c.at DESC, c.created_at DESC, c.rowid DESC) AS n
              FROM balance_checks c JOIN accounts a ON a.account_id = c.account_id
             WHERE a.user_id = ? AND a.balance_as_of IS NOT NULL AND c.at >= a.balance_as_of)
          WHERE n = 1 ORDER BY account_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(account_id, at, expected, bank)| BalanceCheckIn { account_id, at, expected, bank }).collect())
}

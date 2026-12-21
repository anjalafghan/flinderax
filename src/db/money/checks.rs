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

/// The open check as `rejudge` reads it: instant, text, expected, bank, judged from.
type OpenCheck = (String, Option<String>, i64, i64, Option<String>);

/// Item 9: an older real figure that arrives late (a statement's closing balance, older than a typed
/// figure) judges the account's open check again. The check was made from what joy knew then: the
/// figure before it plus the moves since. When `figure_paise` at `figure_at` falls between that
/// figure and the check's instant, it is better knowledge (it has the rows joy had not heard of), so
/// joy expected it plus the moves after it up to the check. A new check is kept at the same instant
/// (the old one stays in the history, the new one marked `judged_from`); nothing is done when the
/// verdict is unchanged, or when a newer statement figure already judged it (n2). The caller passes
/// only a closing whose balances chain (exact). Returns whether one was kept.
pub async fn rejudge(conn: &mut SqliteConnection, account_id: &str, figure_paise: i64, figure_at: &str, now: OffsetDateTime) -> sqlx::Result<bool> {
    let open: Option<OpenCheck> = sqlx::query_as(
        "SELECT c.at, c.txn_id, c.expected_paise, c.bank_paise, c.judged_from FROM balance_checks c JOIN accounts a ON a.account_id = c.account_id
          WHERE c.account_id = ? AND a.balance_as_of IS NOT NULL AND c.at >= a.balance_as_of
          ORDER BY c.at DESC, c.created_at DESC, c.rowid DESC LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((at, txn_id, expected, bank, judged_from)) = open else { return Ok(false) };
    // The figure the check was measured from: the latest one before its instant, or the statement
    // figure it was last judged from, if that is newer (an older one never undoes it, n2).
    let figure: Option<String> = sqlx::query_scalar("SELECT MAX(at) FROM balance_figures WHERE account_id = ? AND at < ?").bind(account_id).bind(&at).fetch_one(&mut *conn).await?;
    let base = figure.into_iter().chain(judged_from).max();
    if !(base.as_deref().is_none_or(|b| figure_at > b) && figure_at < at.as_str()) {
        return Ok(false);
    }
    let moved: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(amount_paise), 0) FROM balance_moves WHERE account_id = ? AND at > ? AND at <= ?")
        .bind(account_id)
        .bind(figure_at)
        .bind(&at)
        .fetch_one(&mut *conn)
        .await?;
    let now_expected = figure_paise.saturating_add(moved);
    if now_expected == expected {
        return Ok(false);
    }
    record(conn, &NewCheck { account_id, txn_id: txn_id.as_deref(), at: &at, expected_paise: now_expected, bank_paise: bank }, now).await?;
    sqlx::query("UPDATE balance_checks SET judged_from = ? WHERE rowid = (SELECT MAX(rowid) FROM balance_checks WHERE account_id = ?)").bind(figure_at).bind(account_id).execute(&mut *conn).await?;
    Ok(true)
}

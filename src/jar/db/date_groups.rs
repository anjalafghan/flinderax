//! The SQL behind "Was this one date?" (money-first cutover, Task 3): the caller's own unlinked,
//! unskipped Dates payments, their card payments of a going-out kind, eligible kept dates,
//! and "not one date". The rules are `rules::date_groups`; the handlers `jar::api::groups`.
//! Days are local (`YYYY-MM-DD`); a kept date's day is computed with the offset passed in.

use serde::Serialize;
use sqlx::SqliteConnection;

use super::txn_link::DATE_KINDS;
use crate::rules::{dates::parse_ymd, date_groups::TwinKey};
use crate::rules::money::account::sql::{RESERVE, SPENDING};

/// One payment in a group.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct GroupTxn {
    pub txn_id: String,
    /// `YYYY-MM-DD`.
    pub day: String,
    pub merchant: Option<String>,
    /// The person's own UPI note, else the remark in the row's raw text (D1).
    pub note: Option<String>,
    /// The card's or the account's name.
    pub source_name: Option<String>,
    pub amount_paise: i64,
    /// The other row of the same payment recorded twice (a hand-typed card row and its bank text,
    /// `rules::date_groups::twins`), when both are in this group: tick one of the two, never both.
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub twin_of: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub raw: Option<String>,
    #[serde(skip)]
    #[ts(skip)]
    pub card_id: Option<String>,
    /// Typed by hand (`source = 'manual'`).
    #[serde(skip)]
    #[ts(skip)]
    pub manual: bool,
}

impl GroupTxn {
    /// What `rules::date_groups::twins` compares; `None` when the day does not parse.
    pub fn twin_key(&self) -> Option<TwinKey<'_>> {
        Some(TwinKey { card_id: self.card_id.as_deref(), amount_paise: self.amount_paise, day: parse_ymd(&self.day)?, manual: self.manual })
    }

    fn with_note(mut self) -> Self {
        if self.note.is_none() {
            self.note = self.raw.as_deref().and_then(|raw| crate::rules::narration::parse(raw).remark);
        }
        self.raw = None;
        self
    }
}

/// A kept or planned date the caller may see.
#[derive(Debug, Clone, Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct GroupDate {
    pub history_id: i64,
    pub title: String,
    /// `YYYY-MM-DD`, local.
    pub day: String,
    /// The cost typed for it while no payment is linked yet: a confirm replaces it (F-I14).
    pub typed_cost_paise: Option<i64>,
    /// When only one day of a two-day group is eligible, its payment day.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub only_for_day: Option<String>,
}

const TXN_COLS: &str = "t.txn_id, t.occurred_on AS day, t.merchant, t.note, COALESCE(c.card_name, a.name) AS source_name, t.amount_paise, t.raw_text AS raw,
    t.card_id, t.source = 'manual' AS manual
    FROM transactions t LEFT JOIN cards c ON c.card_id = t.card_id LEFT JOIN accounts a ON a.account_id = t.account_id";

/// S5-R2: dates are paid from a spending account or a card, never the reserve (a Kotak date is a
/// savings dip, so it is never counted in Dates too). A row typed with no account is kept.
fn not_reserve() -> String {
    format!(
        "(t.card_id IS NOT NULL OR t.account_id IS NULL
    OR NOT EXISTS (SELECT 1 FROM accounts r WHERE r.account_id = t.account_id AND r.role = {RESERVE}))"
    )
}

/// Payments no date has and the person has not said were not one date.
const OPEN: &str = "t.txn_id NOT IN (SELECT txn_id FROM joy_history_txns)
    AND t.txn_id NOT IN (SELECT txn_id FROM date_group_skips WHERE user_id = ?1)";

/// The caller's own unlinked, unskipped debits filed Dates (`dates`, `date_travel`) from `since` to
/// `until`, oldest first.
pub async fn dates_rows(conn: &mut SqliteConnection, user_id: &str, since: &str, until: &str) -> sqlx::Result<Vec<GroupTxn>> {
    let rows: Vec<GroupTxn> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TXN_COLS}
          WHERE t.user_id = ?1 AND t.direction = 'debit' AND t.occurred_on BETWEEN ?2 AND ?3
            AND t.category IN ('dates', 'date_travel') AND {NOT_RESERVE} AND {OPEN}
          ORDER BY t.occurred_on, t.occurred_time, t.txn_id", NOT_RESERVE = not_reserve()
    )))
    .bind(user_id)
    .bind(since)
    .bind(until)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(GroupTxn::with_note).collect())
}

/// The caller's own Dates debits (`dates`, `date_travel`) from `first` to `last` that no date has
/// yet, as (day, paise), for the Dates pot (final fix). Only what the money plan counts as spent:
/// card payments and the spending account's debits (a reserve one is a savings dip, S5-R2). Those
/// the person said were "not one date" still count: they stay filed as Dates.
pub async fn waiting_payments(conn: &mut SqliteConnection, user_id: &str, first: &str, last: &str) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(
        sqlx::AssertSqlSafe(format!("SELECT t.occurred_on, t.amount_paise FROM transactions t
          WHERE t.user_id = ?1 AND t.direction = 'debit' AND t.occurred_on BETWEEN ?2 AND ?3
            AND t.category IN ('dates', 'date_travel')
            AND (t.card_id IS NOT NULL OR EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = t.account_id AND a.role = {SPENDING}))
            AND t.txn_id NOT IN (SELECT txn_id FROM joy_history_txns)"))
    )
    .bind(user_id)
    .bind(first)
    .bind(last)
    .fetch_all(conn)
    .await
}

/// Date costs typed by hand from `first` to `last`, as (day, paise): kept dates with no payment
/// linked (their day under `offset_minutes`; never one sealed as a surprise for `who`), other date
/// spending and nights out not on a date. What [`waiting_payments`] are netted against.
pub async fn typed_costs(conn: &mut SqliteConnection, couple: &str, who: usize, first: &str, last: &str, offset_minutes: i64) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT day, amount FROM (
           SELECT date(COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch') AS day, h.actual_cost AS amount
             FROM joy_history h
            WHERE h.couple_id = ?1 AND h.outcome = 'did_it' AND h.actual_cost > 0
              AND NOT EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id)
              AND NOT (h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?2)
           UNION ALL
           SELECT spent_on, amount FROM joy_other_spending WHERE couple_id = ?1
           UNION ALL
           SELECT v.day, v.amount FROM joy_regular_visits v JOIN joy_regulars r ON r.id = v.regular_id
            WHERE r.couple_id = ?1 AND v.status = 'went' AND v.history_id IS NULL AND v.amount > 0
         ) WHERE day BETWEEN ?3 AND ?4",
    )
    .bind(couple)
    .bind(who as i64)
    .bind(first)
    .bind(last)
    .bind(offset_minutes)
    .fetch_all(conn)
    .await
}

/// The caller's own card debits from `since` to `until` that may have gone out with a date: a
/// going-out kind (`DATE_KINDS`, not already Dates: those are Dates rows, M7), not locked by
/// hand, unlinked, unskipped. Oldest first.
pub async fn card_rows(conn: &mut SqliteConnection, user_id: &str, since: &str, until: &str) -> sqlx::Result<Vec<GroupTxn>> {
    let kinds = DATE_KINDS.iter().filter(|k| !matches!(**k, "dates" | "date_travel")).map(|k| format!("'{k}'")).collect::<Vec<_>>().join(", ");
    let rows: Vec<GroupTxn> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TXN_COLS}
          WHERE t.user_id = ?1 AND t.direction = 'debit' AND t.card_id IS NOT NULL AND t.occurred_on BETWEEN ?2 AND ?3
            AND t.category IN ({kinds}) AND t.category_locked = 0 AND {OPEN}
          ORDER BY t.occurred_on, t.occurred_time, t.txn_id"
    )))
    .bind(user_id)
    .bind(since)
    .bind(until)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(GroupTxn::with_note).collect())
}

/// The couple's kept or planned dates (`outcome = 'did_it'`) whose local day (of
/// `COALESCE(planned_at, picked_at)` under `offset_minutes`) is from `first` to `last`, with each
/// one's slip id, oldest first. A date sealed as a surprise from `who` is left out here, by the
/// same rule as `decide::sealed_for`; the caller also drops every slip in `sealed_ids`, so a slip
/// sealed through any of its dates is never offered.
pub async fn dates_on(
    conn: &mut SqliteConnection,
    couple: &str,
    who: usize,
    first: &str,
    last: &str,
    offset_minutes: i64,
) -> sqlx::Result<Vec<(i64, GroupDate)>> {
    let rows: Vec<(i64, i64, String, String, Option<i64>)> = sqlx::query_as(
        "SELECT h.activity_id, h.id, a.title, date(COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch') AS day,
                CASE WHEN NOT EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id) THEN h.actual_cost END
           FROM joy_history h JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it'
            AND date(COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch') BETWEEN ?3 AND ?4
            AND NOT (h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?2)
          ORDER BY COALESCE(h.planned_at, h.picked_at), h.id",
    )
    .bind(couple)
    .bind(who as i64)
    .bind(first)
    .bind(last)
    .bind(offset_minutes)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(activity, history_id, title, day, typed_cost_paise)| (activity, GroupDate { history_id, title, day, typed_cost_paise, only_for_day: None }))
        .collect())
}

/// A kept date's local day and its typed cost while it has no payment linked (both as in
/// [`dates_on`]), for a confirm; `None` when it is not the couple's or not kept.
pub async fn kept_day(conn: &mut SqliteConnection, couple: &str, history_id: i64, offset_minutes: i64) -> sqlx::Result<Option<(String, Option<i64>)>> {
    sqlx::query_as(
        "SELECT date(COALESCE(h.planned_at, h.picked_at) + ?3 * 60, 'unixepoch'),
                CASE WHEN NOT EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id) THEN h.actual_cost END
           FROM joy_history h WHERE h.id = ?1 AND h.couple_id = ?2 AND h.outcome = 'did_it'",
    )
    .bind(history_id)
    .bind(couple)
    .bind(offset_minutes)
    .fetch_optional(conn)
    .await
}

/// The payments a confirm would leave on its date, for the twins check (M-1): the caller's own
/// debits among `txn_ids`, and every payment already linked to `history_id` (a kept date). Each as
/// `(txn_id, card_id, amount_paise, day, manual)`.
pub async fn twin_candidates(
    conn: &mut SqliteConnection,
    user_id: &str,
    txn_ids: &[String],
    history_id: Option<i64>,
) -> sqlx::Result<Vec<(String, Option<String>, i64, String, bool)>> {
    let ids = serde_json::to_string(txn_ids).unwrap_or_else(|_| "[]".into());
    sqlx::query_as(
        "SELECT t.txn_id, t.card_id, t.amount_paise, t.occurred_on, t.source = 'manual'
           FROM transactions t
          WHERE t.direction = 'debit'
            AND ((t.user_id = ?1 AND t.txn_id IN (SELECT value FROM json_each(?2)))
              OR t.txn_id IN (SELECT l.txn_id FROM joy_history_txns l WHERE l.history_id = ?3))
          ORDER BY t.occurred_on, t.txn_id",
    )
    .bind(user_id)
    .bind(ids)
    .bind(history_id)
    .fetch_all(conn)
    .await
}

/// One of the caller's own payments, as a confirm reads it: its day and the date it already pays
/// for, if any. `None` when it is not their own debit (anyone else's is not found), or is a
/// reserve debit (S5-R2: never a date's payment).
pub async fn own_debit(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<Option<(String, Option<i64>)>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT t.occurred_on, (SELECT l.history_id FROM joy_history_txns l WHERE l.txn_id = t.txn_id)
           FROM transactions t WHERE t.txn_id = ? AND t.user_id = ? AND t.direction = 'debit' AND {NOT_RESERVE}", NOT_RESERVE = not_reserve()
    )))
    .bind(txn_id)
    .bind(user_id)
    .fetch_optional(conn)
    .await
}

/// A date's real cost after a confirm (`actual_cost`, 0 when unknown).
pub async fn cost_of(conn: &mut SqliteConnection, history_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COALESCE(actual_cost, 0) FROM joy_history WHERE id = ?").bind(history_id).fetch_one(conn).await
}

/// "Not one date": the payment is not offered again. `created_at` is the caller's `…Z` instant.
/// Returns whether it was newly skipped.
pub async fn skip(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, created_at: &str) -> sqlx::Result<bool> {
    let done = sqlx::query("INSERT OR IGNORE INTO date_group_skips (user_id, txn_id, created_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(txn_id)
        .bind(created_at)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() == 1)
}

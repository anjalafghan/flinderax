//! What `tap_links::relink` reads: the taps, the bank rows and the moves around the days worked, and
//! the pairs of a credit and a debit.

use std::collections::{HashMap, HashSet};

use sqlx::SqliteConnection;
use time::{Date, Duration};

use crate::{http::error::AppError, rules::{classify::Rail, dates::parse_ymd_prefix, money::transfers::MATCH_DAYS}};

use super::{in_order, MoveFact, RowTuple, Seen, TapFact};
use crate::db::money::{cards::local_day_of, transfers::{local_modifier, Row}};
use crate::rules::money::account::{sql::{RESERVE, SPENDING}, Role};
use crate::rules::pairing::{nearest_pairs, Dated};

/// The user's taps from a spending account into a reserve, and take backs' moves back from a reserve
/// to a spending account (F-C4), tapped `lo..=hi` (local days).
pub(super) async fn load_taps(conn: &mut SqliteConnection, offset_minutes: i64, user_id: &str, lo: Date, hi: Date) -> Result<Vec<TapFact>, AppError> {
    type TapTuple = (String, i64, String, String, String, String, String, Option<String>, Option<String>, i64, Option<String>);
    let rows: Vec<TapTuple> = sqlx::query_as(
        sqlx::AssertSqlSafe(format!("SELECT m.move_id, m.amount_paise, m.from_account_id, m.to_account_id, m.created_at, m.kind, m.move_key, m.to_txn_id, m.from_txn_id, m.rowid,
                (SELECT t.on_day FROM take_backs t WHERE t.move_id = m.move_id AND m.kind = 'take_back')
           FROM moves m JOIN accounts f ON f.account_id = m.from_account_id JOIN accounts r ON r.account_id = m.to_account_id
          WHERE m.user_id = ?1 AND m.source = 'tap' AND m.mode = 'moved' AND m.tap_id IS NULL AND m.amount_paise > 0
            AND ((f.role = {SPENDING} AND r.role = {RESERVE}) OR (m.kind = 'take_back' AND f.role = {RESERVE} AND r.role = {SPENDING}))
            AND date(m.created_at, ?2) >= ?3 AND date(m.created_at, ?2) <= ?4
          ORDER BY m.created_at, m.rowid"))
    )
    .bind(user_id)
    .bind(local_modifier(offset_minutes))
    .bind(lo.to_string())
    .bind(hi.to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, amount, from, to, created_at, kind, key, to_txn, from_txn, rowid, since)| {
            let day = local_day_of(&created_at, offset_minutes)?;
            let back = kind == "take_back";
            // S3-R33: a take back's tap takes rows from the day the take back was made.
            let since = since.as_deref().and_then(parse_ymd_prefix).filter(|_| back);
            Some(TapFact { id, amount, from, to, day, order: in_order(&created_at, rowid), kind, key, to_txn, from_txn, back, since })
        })
        .collect())
}

/// The reserves' and the spending accounts' rows dated `lo..=hi` (credits and debits: a take back's
/// move runs the other way).
pub(super) async fn load_rows(conn: &mut SqliteConnection, user_id: &str, lo: Date, hi: Date) -> Result<Vec<Seen>, AppError> {
    let rows: Vec<RowTuple> = sqlx::query_as(
        sqlx::AssertSqlSafe(format!("SELECT t.txn_id, t.account_id, a.role, t.direction, t.amount_paise, t.occurred_on, t.category, t.category_locked, t.rail,
                t.occurred_time, t.created_at, t.dedupe_key LIKE 'stmt:%', t.transfer_confirmed_at IS NOT NULL,
                EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = t.txn_id),
                COALESCE((SELECT SUM(r.amount_paise) FROM reserve_answers r WHERE r.txn_id = t.txn_id AND r.kind <> 'moved_to_spending'), 0), t.rowid
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.locked = 0 AND t.occurred_on >= ? AND t.occurred_on < ? AND a.role IN ({RESERVE}, {SPENDING})
          ORDER BY t.occurred_on, t.created_at, t.rowid"))
    )
    .bind(user_id)
    .bind(lo.to_string())
    .bind((hi + Duration::days(1)).to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, account_id, role, direction, amount, on, category, locked, rail, time, created_at, statement, confirmed, landed, answered, rowid)| {
            let order = in_order(&created_at, rowid);
            let row = Row { txn_id, account_id, role: Role::parse(&role), direction, amount, on: parse_ymd_prefix(&on)?, category, locked, rail: Rail::parse(rail.as_deref()), time, created_at, statement };
            Some(Seen { row, order, confirmed, landed, answered_otherwise: answered })
        })
        .collect())
}

/// The moves linked to a bank row dated `lo..=hi`.
pub(super) async fn load_moves(conn: &mut SqliteConnection, user_id: &str, lo: Date, hi: Date) -> Result<Vec<MoveFact>, AppError> {
    type MoveTuple = (String, String, Option<String>, Option<String>, Option<String>, i64, Option<i64>, String);
    let rows: Vec<MoveTuple> = sqlx::query_as(
        "WITH rows AS (SELECT txn_id FROM transactions WHERE user_id = ?1 AND occurred_on >= ?2 AND occurred_on < ?3)
         SELECT move_id, source, tap_id, to_txn_id, from_txn_id, amount_paise, covered_paise, mode FROM moves
          WHERE user_id = ?1 AND (to_txn_id IN (SELECT txn_id FROM rows) OR from_txn_id IN (SELECT txn_id FROM rows)) ORDER BY rowid",
    )
    .bind(user_id)
    .bind(lo.to_string())
    .bind((hi + Duration::days(1)).to_string())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(move_id, source, tap_id, to_txn, from_txn, amount, covered, mode)| MoveFact { move_id, source, tap_id, to_txn, from_txn, amount, covered, mode })
        .collect())
}

/// Credit → the debit it pairs with: the pairs the moves already record (same amount, within
/// `MATCH_DAYS`), then each credit, in order, the closest debit of its amount within `MATCH_DAYS`
/// that no credit has.
pub(super) fn pair(credits: &[&Seen], debits: &[&Seen], moves: &[MoveFact]) -> HashMap<String, String> {
    let credit: HashMap<&str, &Row> = credits.iter().map(|s| (s.row.txn_id.as_str(), &s.row)).collect();
    let debit: HashMap<&str, &Row> = debits.iter().map(|s| (s.row.txn_id.as_str(), &s.row)).collect();
    let near = |c: &Row, d: &Row| c.amount == d.amount && (c.on - d.on).whole_days().abs() <= MATCH_DAYS;
    let mut out: HashMap<String, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for m in moves {
        if let (Some(c), Some(d)) = (m.to_txn.as_deref(), m.from_txn.as_deref())
            && let (Some(cr), Some(dr)) = (credit.get(c), debit.get(d))
            && near(cr, dr)
            && !out.contains_key(c)
            && !taken.contains(d)
        {
            out.insert(c.to_string(), d.to_string());
            taken.insert(d.to_string());
        }
    }
    // The rest, nearest first, then the debit stored first (txn ids are unique, so a row is one entry).
    let open: Vec<&Seen> = credits.iter().copied().filter(|c| !out.contains_key(&c.row.txn_id)).collect();
    let free: Vec<&Seen> = debits.iter().copied().filter(|d| !taken.contains(&d.row.txn_id)).collect();
    for (c, d) in nearest_pairs(&open, &free, MATCH_DAYS, |c, d| c.row.amount == d.row.amount, |_, d| d.order.clone()) {
        out.insert(open[c].row.txn_id.clone(), free[d].row.txn_id.clone());
    }
    out
}

impl Dated for Seen {
    fn day(&self) -> Date {
        self.row.on
    }
}

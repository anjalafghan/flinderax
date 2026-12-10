//! The transfers the person sees and corrects: a tap recorded after its bank rows ([`claim_seen`]),
//! the reserve's credits and what each was for (`GET /api/moves/transfers`), and the purpose the
//! person gives one (`POST /api/moves/purpose`). Ported from the old `handlers/transfers.rs`.

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::{
    http::error::AppError,
    rules::money::transfers::{could_be_own_money, cover_taps, Purpose, MATCH_DAYS},
    time::to_rfc3339,
};

use super::transfers::{cover_row, drop_bank_moves, free_credits, insert_bank_moves, link, load_row, mark_transfer, take, taken_rows, BankLink, Ctx, Row, Side};

// ---------- a tap after its bank rows ----------

/// A new "I moved" tap: `amount` from `from` to `to`.
#[derive(Clone, Copy)]
pub struct Tapped<'a> {
    pub move_id: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub amount: i64,
}

/// The bank rows a new "I moved" tap `move_id` (`amount` from `from` to `to`, tapped on `today`)
/// shows that came in before it, within `MATCH_DAYS`, that no tap has taken: the credit into `to`
/// of the same amount, else the credits that together reach it (one transfer paid as several,
/// [`super::transfers::take`]); and the debit from `from` paired with each, else a same-amount
/// debit that could be money sent to oneself, else the debits that together reach it. They are
/// linked to the tap and filed `transfer` (a credit's own bank moves give way to it). The rows
/// found, for the tap's own balance moves to give way to.
pub async fn claim_seen(conn: &mut SqliteConnection, user_id: &str, t: &Tapped<'_>, today: Date, now: OffsetDateTime) -> Result<Vec<Row>, AppError> {
    let Tapped { move_id, from, to, amount } = *t;
    let on = today.to_string();
    let tap = [move_id.to_string()];
    let credits: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t
          WHERE t.user_id = ?1 AND t.account_id = ?2 AND t.direction = 'credit' AND t.amount_paise = ?3
            AND abs(julianday(t.occurred_on) - julianday(?4)) <= ?5
            AND NOT (t.category_locked = 1 AND t.category <> 'transfer')
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
            AND NOT EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = t.txn_id)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?4)), t.rowid",
    )
    .bind(user_id)
    .bind(to)
    .bind(amount)
    .bind(&on)
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    let mut credit = None;
    for id in credits {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && could_be_own_money(&row.category, row.text.as_deref())
        {
            credit = Some(row);
            break;
        }
    }
    let mut found: Vec<Row> = Vec::new();
    let mut debits_seen = 0i64;
    if let Some(c) = credit {
        let paired = drop_bank_moves(conn, None, user_id, &c.txn_id).await?;
        link(conn, &tap, Side::To, &c.txn_id).await?;
        mark_transfer(conn, user_id, &c.txn_id).await?;
        found.push(c);
        if let Some(d) = paired
            && let Some(row) = load_row(conn, user_id, &d).await?
        {
            link(conn, &tap, Side::From, &d).await?;
            mark_transfer(conn, user_id, &d).await?;
            debits_seen += row.amount;
            found.push(row);
        }
    } else {
        // One transfer paid as several credits: the ones that reach the tap, oldest first.
        let free = free_credits(conn, user_id, to, &on).await?;
        let dated: Vec<(String, Date, i64)> = free.iter().map(|c| (c.txn_id.clone(), c.on, c.amount)).collect();
        if let Some(ids) = cover_taps(amount, &dated) {
            let chosen: Vec<Row> = ids.iter().filter_map(|id| free.iter().find(|c| &c.txn_id == id).cloned()).collect();
            let pairs = take(conn, None, user_id, move_id, &chosen, now).await?;
            if let Some((to_txn, _)) = pairs.first() {
                link(conn, &tap, Side::To, to_txn).await?;
            }
            if let Some(d) = pairs.iter().find_map(|(_, d)| d.clone()) {
                link(conn, &tap, Side::From, &d).await?;
            }
            for row in taken_rows(conn, user_id, &pairs).await? {
                if row.direction == "debit" {
                    debits_seen += row.amount;
                }
                found.push(row);
            }
        }
    }
    // Transfers smaller than the tap, seen in both banks first: parts of it (S2-R20).
    if found.is_empty() {
        for row in super::transfer_parts::seen_parts(conn, user_id, t, &on, now).await? {
            if row.direction == "debit" {
                debits_seen += row.amount;
            }
            found.push(row);
        }
    }
    if debits_seen == 0 {
        found.extend(claim_debits(conn, user_id, move_id, from, amount, &on, now).await?);
    }
    Ok(found)
}

/// The debit side of a tap no credit has shown: a same-amount debit that could be money sent to
/// oneself (SELF first), else such debits that together reach the tap.
async fn claim_debits(conn: &mut SqliteConnection, user_id: &str, move_id: &str, from: &str, amount: i64, on: &str, now: OffsetDateTime) -> Result<Vec<Row>, AppError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t
          WHERE t.user_id = ?1 AND t.account_id = ?2 AND t.direction = 'debit'
            AND abs(julianday(t.occurred_on) - julianday(?3)) <= ?4
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.from_txn_id = t.txn_id OR m.to_txn_id = t.txn_id)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?3)), t.rowid",
    )
    .bind(user_id)
    .bind(from)
    .bind(on)
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    let mut debits = Vec::new();
    for id in ids {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && row.could_be_transfer_out()
        {
            debits.push(row);
        }
    }
    let tap = [move_id.to_string()];
    // `sort_by_key` is stable: the closest stay first within each.
    debits.sort_by_key(|d| !d.says_self());
    if let Some(d) = debits.iter().find(|d| d.amount == amount) {
        link(conn, &tap, Side::From, &d.txn_id).await?;
        mark_transfer(conn, user_id, &d.txn_id).await?;
        return Ok(vec![d.clone()]);
    }
    let dated: Vec<(String, Date, i64)> = debits.iter().map(|d| (d.txn_id.clone(), d.on, d.amount)).collect();
    let Some(ids) = cover_taps(amount, &dated) else { return Ok(Vec::new()) };
    let chosen: Vec<Row> = ids.iter().filter_map(|id| debits.iter().find(|d| &d.txn_id == id).cloned()).collect();
    for (i, d) in chosen.iter().enumerate() {
        if i == 0 {
            link(conn, &tap, Side::From, &d.txn_id).await?;
        } else {
            cover_row(conn, move_id, None, Some(&d.txn_id), now).await?;
        }
        mark_transfer(conn, user_id, &d.txn_id).await?;
    }
    Ok(chosen)
}

// ---------- the list and the tag ----------

/// A credit into the reserve and what it was for (`GET /api/moves/transfers`).
#[derive(Debug, Clone, serde::Serialize, ts_rs::TS)]
pub struct Transfer {
    pub txn_id: String,
    pub occurred_on: String,
    pub account_name: String,
    pub amount_paise: i64,
    /// `savings` | `card` | `mixed` | `none` (not counted as a transfer)
    pub purpose: String,
    pub savings_paise: i64,
    pub card_paise: i64,
    /// An "I moved" tap is linked to it (rather than joy splitting it).
    pub tapped: bool,
    /// The person said what it was for (`POST /api/moves/purpose`); the card stops asking.
    pub confirmed: bool,
}

type TransferTuple = (String, String, String, i64, i64, i64, i64, i64, i64, bool);

/// Credits into the reserve dated `since` or later (or just `only`), newest first.
pub async fn load_transfers(conn: &mut SqliteConnection, user_id: &str, since: Date, only: Option<&str>) -> Result<Vec<Transfer>, AppError> {
    let rows: Vec<TransferTuple> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, a.name, t.amount_paise,
                COALESCE(SUM(CASE WHEN m.kind = 'allocation' THEN m.amount_paise END), 0),
                COALESCE(SUM(CASE WHEN m.kind = 'card_bill' THEN m.amount_paise END), 0),
                COALESCE(MAX(m.source = 'tap' OR m.tap_id IS NOT NULL), 0),
                COALESCE(MAX(tp.kind = 'allocation'), 0),
                COALESCE(MAX(tp.kind = 'card_bill'), 0),
                t.transfer_confirmed_at IS NOT NULL
           FROM transactions t
           JOIN accounts a ON a.account_id = t.account_id
           LEFT JOIN moves m ON m.to_txn_id = t.txn_id
           LEFT JOIN moves tp ON tp.move_id = m.tap_id
          WHERE t.user_id = ?1 AND a.role = 'reserve' AND t.direction = 'credit'
            AND t.occurred_on >= ?2
            AND (?3 IS NULL OR t.txn_id = ?3)
          GROUP BY t.txn_id
          ORDER BY t.occurred_on DESC, t.rowid DESC",
    )
    .bind(user_id)
    .bind(since.to_string())
    .bind(only)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        // A credit a tap took alongside others has a cover row (no amount): it is for what the tap was.
        .map(|(txn_id, occurred_on, account_name, amount, savings, card, tapped, cover_savings, cover_card, confirmed)| Transfer {
            purpose: match (savings > 0 || cover_savings == 1, card > 0 || cover_card == 1) {
                (true, true) => "mixed",
                (true, false) => "savings",
                (false, true) => "card",
                (false, false) => "none",
            }
            .into(),
            txn_id,
            occurred_on,
            account_name,
            amount_paise: amount,
            savings_paise: savings,
            card_paise: card,
            tapped: tapped == 1,
            confirmed,
        })
        .collect())
}

/// What a credit into the reserve was for, said by the person (`POST /api/moves/purpose`).
/// Replaces joy's split; a linked tap keeps its amount (it moved the balances) and takes the new
/// kind. `None` unlinks it and marks the credit as not a transfer, so it is not picked up again.
/// Refuses (`Ok(false)`) a row that is not a credit into the reserve.
pub async fn set_purpose(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, txn_id: &str, purpose: Option<Purpose>, now: OffsetDateTime) -> Result<bool, AppError> {
    let Some(row) = load_row(conn, user_id, txn_id).await?.filter(|r| r.role == "reserve" && r.direction == "credit") else {
        return Ok(false);
    };
    let old: Vec<(String, String, i64, String)> = sqlx::query_as("SELECT kind, move_key, amount_paise, source FROM moves WHERE to_txn_id = ? AND user_id = ?")
        .bind(&row.txn_id)
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
    let from_txn: Option<String> = sqlx::query_scalar("SELECT from_txn_id FROM moves WHERE to_txn_id = ? AND user_id = ? AND from_txn_id IS NOT NULL LIMIT 1")
        .bind(&row.txn_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    // The taps behind this credit: the ones linked to it, or, for a credit a tap took alongside
    // others (a cover row), every tap of that "I moved".
    let taps: Vec<(String, i64, String, String)> = sqlx::query_as(
        "SELECT move_id, amount_paise, kind, move_key FROM moves
          WHERE user_id = ?1 AND source = 'tap'
            AND (to_txn_id = ?2 OR to_txn_id IN (SELECT a.to_txn_id FROM moves c JOIN moves a ON a.move_id = c.tap_id WHERE c.to_txn_id = ?2))
          ORDER BY created_at, rowid",
    )
    .bind(user_id)
    .bind(&row.txn_id)
    .fetch_all(&mut *conn)
    .await?;
    for (kind, key, amount, source) in &old {
        if source == "bank" {
            ctx.give_back(kind, key, *amount);
        }
    }
    for (_, amount, kind, key) in &taps {
        ctx.give_back(kind, key, *amount);
    }
    // joy's own split goes; a cover row stays unless the credit is ruled out below.
    sqlx::query("DELETE FROM moves WHERE to_txn_id = ? AND user_id = ? AND source = 'bank' AND tap_id IS NULL")
        .bind(&row.txn_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;

    match purpose {
        None => rule_out(conn, user_id, &row.txn_id, &taps).await?,
        Some(purpose) if taps.is_empty() => {
            let pieces = ctx.pieces(row.amount, row.on, Some(purpose));
            let from_account: Option<String> = match &from_txn {
                Some(id) => sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = ? AND user_id = ?").bind(id).bind(user_id).fetch_optional(&mut *conn).await?.flatten(),
                None => ctx.spend_account.clone(),
            };
            let link = BankLink { from_account: from_account.as_deref(), to_account: &row.account_id, to_txn: &row.txn_id, from_txn: from_txn.as_deref() };
            insert_bank_moves(conn, user_id, &pieces, &link, now).await?;
            mark_transfer(conn, user_id, &row.txn_id).await?;
        }
        Some(purpose) => {
            for (move_id, amount, ..) in taps {
                if let Some(piece) = ctx.pieces(amount, row.on, Some(purpose)).into_iter().next() {
                    sqlx::query("UPDATE moves SET kind = ?, move_key = ? WHERE move_id = ?").bind(piece.kind).bind(&piece.key).bind(&move_id).execute(&mut *conn).await?;
                }
            }
        }
    }
    sqlx::query("UPDATE transactions SET transfer_confirmed_at = ? WHERE txn_id = ? AND user_id = ?")
        .bind(to_rfc3339(now))
        .bind(&row.txn_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(true)
}

/// "Not a transfer of mine": the credit leaves its taps (each tap is handed one of the other
/// credits it took, if any) and is filed as income, locked.
async fn rule_out(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, taps: &[(String, i64, String, String)]) -> Result<(), AppError> {
    let anchors: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT c.tap_id FROM moves c
          WHERE c.user_id = ?2 AND c.tap_id IS NOT NULL AND (c.to_txn_id = ?1 OR c.tap_id IN (SELECT move_id FROM moves WHERE to_txn_id = ?1 AND source = 'tap'))",
    )
    .bind(txn_id)
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM moves WHERE to_txn_id = ? AND user_id = ? AND tap_id IS NOT NULL").bind(txn_id).bind(user_id).execute(&mut *conn).await?;
    sqlx::query("UPDATE moves SET to_txn_id = NULL WHERE to_txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).execute(&mut *conn).await?;
    for anchor in &anchors {
        for (id, ..) in taps {
            sqlx::query(
                "UPDATE moves SET (to_txn_id, from_txn_id) =
                        (SELECT c.to_txn_id, c.from_txn_id FROM moves c WHERE c.tap_id = ?1 ORDER BY c.rowid LIMIT 1)
                  WHERE move_id = ?2 AND to_txn_id IS NULL AND EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = ?1)",
            )
            .bind(anchor)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        }
    }
    sqlx::query("UPDATE transactions SET category = 'income', category_locked = 1 WHERE txn_id = ? AND user_id = ? AND category = 'transfer'")
        .bind(txn_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

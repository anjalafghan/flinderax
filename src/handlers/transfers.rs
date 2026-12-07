//! Transfers from the spending account into the reserve, as the bank shows them.
//!
//! A credit into the reserve is money the person moved there when it lines up with a debit from the
//! spending account (same amount, within `MATCH_DAYS`) or with an "I moved" tap. A tap that lines up is
//! linked to the bank rows (it already moved the balances). One tap can also be paid as several
//! credits, or as more than was tapped: the credits around it that add up to at least the tap are all
//! its own (`cover_taps`), and none of them counts again. A credit nobody tapped for becomes a
//! `source = 'bank'` move, split by `planner::transfers`: savings first, then card money. The person
//! (or the assistant) can change that split with `POST /api/moves/purpose`.
//!
//! Called for each bank alert (`ingest_text`) and for the rows of an imported statement.

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use nanoid::nanoid;
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use time::Date;

use crate::{
    handlers::{
        common::{bad_request, today_local, AppError},
        dashboard::{bill_key, load_input},
    },
    models::AppState,
    planner::{
        self, format_inr, short_date,
        transfers::{could_be_own_money, Open, OpenBill, Piece, Purpose, MATCH_DAYS},
        Action, IncomeIn, Role,
    },
};

use crate::handlers::common::User;

/// What is still open to move, loaded once per alert or statement and used up as credits are split.
pub(crate) struct Ctx {
    open: Open,
    period_start: Date,
    incomes: Vec<IncomeIn>,
    spend_account: Option<String>,
}

impl Ctx {
    pub(crate) async fn load(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<Self, AppError> {
        let input = load_input(db, user_id, today).await?;
        let summary = planner::compute(&input);
        let alloc_left = (summary.budget.allocation_paise - input.allocation.moved - input.allocation.skipped).max(0);
        let mut bills: Vec<(Option<Date>, OpenBill)> = Vec::new();
        for c in &input.cards {
            for (amount, covered, due) in [(c.due_now, c.due_covered, c.due_date), (c.next_bill_est, c.next_covered, c.next_due_date)] {
                bills.push((due, OpenBill { key: bill_key(&c.card_id, due), open: (amount - covered).max(0) }));
            }
        }
        // Oldest due first; a card with no billing days has no date and goes last.
        bills.sort_by_key(|(due, _)| due.unwrap_or(Date::MAX));
        bills.dedup_by(|a, b| a.1.key == b.1.key);
        Ok(Ctx {
            open: Open { alloc_key: summary.period_start.to_string(), alloc_left, bills: bills.into_iter().map(|(_, b)| b).collect() },
            period_start: summary.period_start,
            spend_account: input.accounts.iter().find(|a| a.role == Role::Spending).map(|a| a.id.clone()),
            incomes: input.incomes,
        })
    }

    /// A credit from before this pay period is savings for its own period (its card bills are
    /// gone), unless the person says it was card money.
    fn pieces(&mut self, amount: i64, on: Date, purpose: Option<Purpose>) -> Vec<Piece> {
        if on < self.period_start && purpose != Some(Purpose::Card) {
            let key = planner::pay_period(on, &self.incomes).start.to_string();
            return vec![Piece { kind: "allocation", key, amount }];
        }
        self.open.split(amount, purpose)
    }

    /// Puts back what a move being replaced had taken, so the new split sees it as open again.
    fn give_back(&mut self, kind: &str, key: &str, amount: i64) {
        if kind == "allocation" && key == self.open.alloc_key {
            self.open.alloc_left += amount;
        } else if let Some(b) = self.open.bills.iter_mut().find(|b| b.key == key) {
            b.open += amount;
        }
    }
}

#[derive(Debug, Clone)]
struct Row {
    txn_id: String,
    account_id: String,
    role: String,
    direction: String,
    amount: i64,
    on: Date,
    category: String,
    locked: bool,
    text: Option<String>,
}

type RowTuple = (String, String, String, String, i64, String, String, bool, Option<String>);

async fn load_row(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> Result<Option<Row>, AppError> {
    let row: Option<RowTuple> = sqlx::query_as(
        "SELECT t.txn_id, t.account_id, a.role, t.direction, t.amount_paise, t.occurred_on, t.category, t.category_locked, t.raw_text
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND t.txn_id = ?",
    )
    .bind(user_id)
    .bind(txn_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|(txn_id, account_id, role, direction, amount, on, category, locked, text)| {
        Some(Row { txn_id, account_id, role, direction, amount, on: crate::planner::dates::parse_ymd_prefix(&on)?, category, locked, text })
    }))
}

/// Looks at one bank row. Returns true when an "I moved" tap already accounted for it, so the
/// caller must not move the account balance again.
pub(crate) async fn observe(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, txn_id: &str) -> Result<bool, AppError> {
    let Some(row) = load_row(conn, user_id, txn_id).await? else { return Ok(false) };
    match (row.role.as_str(), row.direction.as_str()) {
        ("reserve", "credit") => observe_credit(conn, ctx, user_id, &row, None).await,
        ("spending", "debit") => observe_debit(conn, ctx, user_id, &row).await,
        _ => Ok(false),
    }
}

/// Every row of `account_id` dated `first..=last` that no move accounts for yet (a statement import).
pub(crate) async fn observe_range(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, account_id: &str, first: &str, last: &str) -> Result<(), AppError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t
          WHERE t.user_id = ? AND t.account_id = ? AND t.occurred_on >= ? AND t.occurred_on <= ?
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id)
          ORDER BY t.occurred_on, t.rowid",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(first)
    .bind(last)
    .fetch_all(&mut *conn)
    .await?;
    for id in ids {
        observe(conn, ctx, user_id, &id).await?;
    }
    Ok(())
}

async fn observe_debit(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, debit: &Row) -> Result<bool, AppError> {
    if linked(conn, &debit.txn_id).await? {
        return Ok(false);
    }
    let taps = find_taps(conn, user_id, Side::From, &debit.account_id, debit.amount, debit.on).await?;
    if !taps.is_empty() {
        link(conn, &taps, Side::From, &debit.txn_id).await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        return Ok(true);
    }
    // The credit may already be one a tap took (a tap paid as several transfers, or as more than
    // was tapped): this debit is its other half, and the tap already moved the balance.
    let claimed: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.role = 'reserve' AND t.direction = 'credit' AND t.amount_paise = ?
            AND abs(julianday(t.occurred_on) - julianday(?)) <= ?
            AND EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND m.from_txn_id IS NOT NULL)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?)), t.rowid LIMIT 1",
    )
    .bind(user_id)
    .bind(debit.amount)
    .bind(debit.on.to_string())
    .bind(MATCH_DAYS)
    .bind(debit.on.to_string())
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(credit) = claimed {
        sqlx::query("UPDATE moves SET from_txn_id = ? WHERE to_txn_id = ? AND from_txn_id IS NULL AND (source = 'tap' OR tap_id IS NOT NULL)")
            .bind(&debit.txn_id)
            .bind(&credit)
            .execute(&mut *conn)
            .await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        return Ok(true);
    }
    // The credit into the reserve may have come in first.
    let credit: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.role = 'reserve' AND t.direction = 'credit' AND t.amount_paise = ?
            AND abs(julianday(t.occurred_on) - julianday(?)) <= ?
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?)), t.rowid LIMIT 1",
    )
    .bind(user_id)
    .bind(debit.amount)
    .bind(debit.on.to_string())
    .bind(MATCH_DAYS)
    .bind(debit.on.to_string())
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(credit) = credit
        && let Some(credit) = load_row(conn, user_id, &credit).await?
    {
        // A tap that takes the credit takes this debit with it, and it already moved the balance.
        return observe_credit(conn, ctx, user_id, &credit, Some(debit)).await;
    }
    Ok(false)
}

async fn observe_credit(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &Row, debit: Option<&Row>) -> Result<bool, AppError> {
    // A category the person set by hand to something else says it is not a transfer.
    let ruled_out = credit.locked && credit.category != "transfer";
    if ruled_out || linked(conn, &credit.txn_id).await? || !could_be_own_money(&credit.category, credit.text.as_deref()) {
        return Ok(false);
    }
    let taps = find_taps(conn, user_id, Side::To, &credit.account_id, credit.amount, credit.on).await?;
    if !taps.is_empty() {
        link(conn, &taps, Side::To, &credit.txn_id).await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        return Ok(true);
    }
    if cover_taps(conn, ctx, user_id, credit).await? {
        return Ok(true);
    }
    let debit = match debit {
        Some(d) => Some(d.clone()),
        None => find_debit(conn, user_id, credit).await?,
    };
    // Nothing shows the money came from the spending account: leave it (it can be tagged by hand).
    let Some(debit) = debit else { return Ok(false) };
    mark_transfer(conn, user_id, &credit.txn_id).await?;
    mark_transfer(conn, user_id, &debit.txn_id).await?;
    let pieces = ctx.pieces(credit.amount, credit.on, None);
    insert_bank_moves(conn, user_id, &pieces, Some(&debit.account_id), &credit.account_id, &credit.txn_id, Some(&debit.txn_id)).await?;
    Ok(false)
}

#[derive(Clone, Copy)]
enum Side {
    /// The debit from the spending account.
    From,
    /// The credit into the reserve.
    To,
}

/// Whether some move already accounts for this bank row.
async fn linked(conn: &mut SqliteConnection, txn_id: &str) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE to_txn_id = ?1 OR from_txn_id = ?1")
        .bind(txn_id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(n > 0)
}

/// The "I moved" taps this bank row shows: one tap of the same amount, or else the taps of one day
/// that add up to it (a card's bill and its spends since are two taps, but one transfer).
async fn find_taps(conn: &mut SqliteConnection, user_id: &str, side: Side, account_id: &str, amount: i64, on: Date) -> Result<Vec<String>, AppError> {
    const ONE_FROM: &str = "SELECT move_id FROM moves
        WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND from_account_id = ? AND from_txn_id IS NULL
          AND amount_paise = ? AND abs(julianday(date(created_at)) - julianday(?)) <= ?
        ORDER BY abs(julianday(date(created_at)) - julianday(?)), created_at LIMIT 1";
    const ONE_TO: &str = "SELECT move_id FROM moves
        WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND to_account_id = ? AND to_txn_id IS NULL
          AND amount_paise = ? AND abs(julianday(date(created_at)) - julianday(?)) <= ?
        ORDER BY abs(julianday(date(created_at)) - julianday(?)), created_at LIMIT 1";
    const DAY_FROM: &str = "SELECT group_concat(move_id) FROM moves
        WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND from_account_id = ? AND from_txn_id IS NULL
        GROUP BY date(created_at)
        HAVING SUM(amount_paise) = ? AND abs(julianday(date(created_at)) - julianday(?)) <= ?
        ORDER BY abs(julianday(date(created_at)) - julianday(?)) LIMIT 1";
    const DAY_TO: &str = "SELECT group_concat(move_id) FROM moves
        WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND to_account_id = ? AND to_txn_id IS NULL
        GROUP BY date(created_at)
        HAVING SUM(amount_paise) = ? AND abs(julianday(date(created_at)) - julianday(?)) <= ?
        ORDER BY abs(julianday(date(created_at)) - julianday(?)) LIMIT 1";
    let (one, day) = match side {
        Side::From => (ONE_FROM, DAY_FROM),
        Side::To => (ONE_TO, DAY_TO),
    };
    let on = on.to_string();
    let single: Option<String> = sqlx::query_scalar(one)
        .bind(user_id)
        .bind(account_id)
        .bind(amount)
        .bind(&on)
        .bind(MATCH_DAYS)
        .bind(&on)
        .fetch_optional(&mut *conn)
        .await?;
    if let Some(id) = single {
        return Ok(vec![id]);
    }
    let group: Option<String> = sqlx::query_scalar(day)
        .bind(user_id)
        .bind(account_id)
        .bind(amount)
        .bind(&on)
        .bind(MATCH_DAYS)
        .bind(&on)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(group.map(|g| g.split(',').map(str::to_string).collect()).unwrap_or_default())
}

async fn link(conn: &mut SqliteConnection, move_ids: &[String], side: Side, txn_id: &str) -> Result<(), AppError> {
    let sql = match side {
        Side::From => "UPDATE moves SET from_txn_id = ? WHERE move_id = ?",
        Side::To => "UPDATE moves SET to_txn_id = ? WHERE move_id = ?",
    };
    for id in move_ids {
        sqlx::query(sql).bind(txn_id).bind(id).execute(&mut *conn).await?;
    }
    Ok(())
}

/// A credit no tap matches exactly may still be one: the bank can pay one "I moved" as several
/// transfers, or as more than was tapped. The taps of one day are taken by every own-money credit
/// within `MATCH_DAYS` of them once those credits add up to at least what was tapped; after that a
/// later credit in the same window joins them. The taps stay the record of the money: the credits
/// they take drop their bank moves and never move a balance. Returns true when a tap took `credit`.
async fn cover_taps(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &Row) -> Result<bool, AppError> {
    let on = credit.on.to_string();
    // A tap that already took credits this way takes this one too.
    let anchor: Option<String> = sqlx::query_scalar(
        "SELECT t.move_id FROM moves t
          WHERE t.user_id = ? AND t.source = 'tap' AND t.to_account_id = ?
            AND EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = t.move_id)
            AND abs(julianday(date(t.created_at)) - julianday(?)) <= ?
          ORDER BY abs(julianday(date(t.created_at)) - julianday(?)), t.created_at LIMIT 1",
    )
    .bind(user_id)
    .bind(&credit.account_id)
    .bind(&on)
    .bind(MATCH_DAYS)
    .bind(&on)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(anchor) = anchor {
        take(conn, ctx, user_id, &anchor, std::slice::from_ref(credit)).await?;
        return Ok(true);
    }
    // Taps of one day not yet seen in the bank, closest first.
    let days: Vec<(String, i64)> = sqlx::query_as(
        "SELECT date(created_at), SUM(amount_paise) FROM moves
          WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND to_account_id = ? AND to_txn_id IS NULL
            AND abs(julianday(date(created_at)) - julianday(?)) <= ?
          GROUP BY date(created_at)
          ORDER BY abs(julianday(date(created_at)) - julianday(?))",
    )
    .bind(user_id)
    .bind(&credit.account_id)
    .bind(&on)
    .bind(MATCH_DAYS)
    .bind(&on)
    .fetch_all(&mut *conn)
    .await?;
    for (day, tapped) in days {
        let mut credits = free_credits(conn, user_id, &credit.account_id, &day).await?;
        if !credits.iter().any(|c| c.txn_id == credit.txn_id) {
            credits.push(credit.clone());
        }
        if credits.iter().map(|c| c.amount).sum::<i64>() < tapped {
            continue;
        }
        let taps: Vec<String> = sqlx::query_scalar(
            "SELECT move_id FROM moves
              WHERE user_id = ? AND source = 'tap' AND mode = 'moved' AND to_account_id = ? AND to_txn_id IS NULL AND date(created_at) = ?
              ORDER BY created_at, rowid",
        )
        .bind(user_id)
        .bind(&credit.account_id)
        .bind(&day)
        .fetch_all(&mut *conn)
        .await?;
        let Some(anchor) = taps.first() else { continue };
        // The taps' own bank rows are the transfer closest to what was tapped.
        credits.sort_by_key(|c| ((c.amount - tapped).abs(), c.on));
        let pairs = take(conn, ctx, user_id, anchor, &credits).await?;
        let (to_txn, from_txn) = &pairs[0];
        for id in &taps {
            sqlx::query("UPDATE moves SET to_txn_id = ?, from_txn_id = COALESCE(from_txn_id, ?) WHERE move_id = ?")
                .bind(to_txn)
                .bind(from_txn)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        return Ok(true);
    }
    Ok(false)
}

/// Credits into `account_id` within `MATCH_DAYS` of `day` that could be the person's own money and
/// that no tap has taken. Ones the person tagged themselves are theirs to keep.
async fn free_credits(conn: &mut SqliteConnection, user_id: &str, account_id: &str, day: &str) -> Result<Vec<Row>, AppError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t
          WHERE t.user_id = ? AND t.account_id = ? AND t.direction = 'credit'
            AND abs(julianday(t.occurred_on) - julianday(?)) <= ?
            AND t.transfer_confirmed_at IS NULL
            AND NOT (t.category_locked = 1 AND t.category <> 'transfer')
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
          ORDER BY t.occurred_on, t.rowid",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(day)
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && could_be_own_money(&row.category, row.text.as_deref())
        {
            out.push(row);
        }
    }
    Ok(out)
}

/// Hands `credits` to the tap `anchor`: each drops the bank moves joy had made from it (their
/// money is open again) and gets a cover row, with the spending-account debit it pairs with.
/// Returns each credit with that debit, in the order given.
async fn take(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, anchor: &str, credits: &[Row]) -> Result<Vec<(String, Option<String>)>, AppError> {
    let mut out = Vec::new();
    for credit in credits {
        let old: Vec<(String, String, i64, Option<String>)> =
            sqlx::query_as("SELECT kind, move_key, amount_paise, from_txn_id FROM moves WHERE to_txn_id = ? AND user_id = ? AND source = 'bank' AND tap_id IS NULL")
                .bind(&credit.txn_id)
                .bind(user_id)
                .fetch_all(&mut *conn)
                .await?;
        for (kind, key, amount, _) in &old {
            ctx.give_back(kind, key, *amount);
        }
        sqlx::query("DELETE FROM moves WHERE to_txn_id = ? AND user_id = ? AND source = 'bank' AND tap_id IS NULL")
            .bind(&credit.txn_id)
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
        let debit = match old.into_iter().find_map(|m| m.3) {
            Some(id) => Some(id),
            None => find_debit(conn, user_id, credit).await?.map(|d| d.txn_id),
        };
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, source, to_txn_id, from_txn_id, tap_id)
             SELECT ?, user_id, kind, move_key, 0, 'moved', from_account_id, to_account_id, 'bank', ?, ?, move_id FROM moves WHERE move_id = ?",
        )
        .bind(nanoid!())
        .bind(&credit.txn_id)
        .bind(&debit)
        .bind(anchor)
        .execute(&mut *conn)
        .await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        if let Some(d) = &debit {
            mark_transfer(conn, user_id, d).await?;
        }
        out.push((credit.txn_id.clone(), debit));
    }
    Ok(out)
}

/// The debit from a spending account that this credit is the other half of.
async fn find_debit(conn: &mut SqliteConnection, user_id: &str, credit: &Row) -> Result<Option<Row>, AppError> {
    let id: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.role = 'spending' AND t.direction = 'debit' AND t.amount_paise = ?
            AND abs(julianday(t.occurred_on) - julianday(?)) <= ?
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.from_txn_id = t.txn_id)
            AND NOT (t.category_locked = 1 AND t.category <> 'transfer')
          ORDER BY abs(julianday(t.occurred_on) - julianday(?)), t.rowid LIMIT 1",
    )
    .bind(user_id)
    .bind(credit.amount)
    .bind(credit.on.to_string())
    .bind(MATCH_DAYS)
    .bind(credit.on.to_string())
    .fetch_optional(&mut *conn)
    .await?;
    match id {
        Some(id) => load_row(conn, user_id, &id).await,
        None => Ok(None),
    }
}

/// Money between one's own accounts is not spending (a hand-set category is kept).
async fn mark_transfer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE transactions SET category = 'transfer' WHERE txn_id = ? AND user_id = ? AND category_locked = 0")
        .bind(txn_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn insert_bank_moves(
    conn: &mut SqliteConnection,
    user_id: &str,
    pieces: &[Piece],
    from_account: Option<&str>,
    to_account: &str,
    to_txn: &str,
    from_txn: Option<&str>,
) -> Result<(), AppError> {
    for p in pieces {
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, source, to_txn_id, from_txn_id)
             VALUES (?, ?, ?, ?, ?, 'moved', ?, ?, 'bank', ?, ?)",
        )
        .bind(nanoid!())
        .bind(user_id)
        .bind(p.kind)
        .bind(&p.key)
        .bind(p.amount)
        .bind(from_account)
        .bind(to_account)
        .bind(to_txn)
        .bind(from_txn)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

// ---------- the list and the tag ----------

#[derive(Serialize)]
pub struct Transfer {
    pub txn_id: String,
    pub occurred_on: String,
    pub account_name: String,
    pub amount_paise: i64,
    /// `savings` | `card` | `mixed` | `none` (not counted as a transfer)
    pub purpose: &'static str,
    pub savings_paise: i64,
    pub card_paise: i64,
    /// An "I moved" tap is linked to it (rather than joy splitting it).
    pub tapped: bool,
    /// The person said what it was for (`POST /api/moves/purpose`); the card stops asking.
    pub confirmed: bool,
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub days: Option<i64>,
}

type TransferTuple = (String, String, String, i64, i64, i64, i64, i64, i64, bool);

async fn load_transfers(db: &sqlx::SqlitePool, user_id: &str, days: i64, only: Option<&str>) -> Result<Vec<Transfer>, AppError> {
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
            AND t.occurred_on >= date('now', '-' || ?2 || ' days')
            AND (?3 IS NULL OR t.txn_id = ?3)
          GROUP BY t.txn_id
          ORDER BY t.occurred_on DESC, t.rowid DESC",
    )
    .bind(user_id)
    .bind(days)
    .bind(only)
    .fetch_all(db)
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
            },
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

/// `GET /api/moves/transfers?days=60`: credits into the reserve and what each was for.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<ListQuery>) -> Result<Json<Vec<Transfer>>, AppError> {
    Ok(Json(load_transfers(&state.db, &user_id, q.days.unwrap_or(60).clamp(1, 400), None).await?))
}

#[derive(Deserialize)]
pub struct SetPurpose {
    pub txn_id: String,
    /// `savings` | `card` | `none` (not a transfer of mine)
    pub purpose: String,
}

/// `POST /api/moves/purpose`: what a credit into the reserve was for. Replaces joy's split; a linked
/// tap keeps its amount (it moved the balances) and takes the new kind. `none` unlinks it and marks
/// the credit as not a transfer, so it is not picked up again.
pub async fn set_purpose(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SetPurpose>) -> Result<Json<Transfer>, AppError> {
    let purpose = match p.purpose.as_str() {
        "none" => None,
        other => Some(Purpose::parse(other).ok_or_else(|| bad_request("purpose must be savings, card or none"))?),
    };
    let mut ctx = Ctx::load(&state.db, &user_id, today_local()).await?;
    let mut tx = state.db.begin().await?;
    let row = load_row(&mut tx, &user_id, &p.txn_id)
        .await?
        .filter(|r| r.role == "reserve" && r.direction == "credit")
        .ok_or_else(|| bad_request("only a credit into the reserve account can be tagged"))?;

    let old: Vec<(String, String, String, i64, String)> =
        sqlx::query_as("SELECT move_id, kind, move_key, amount_paise, source FROM moves WHERE to_txn_id = ? AND user_id = ?")
            .bind(&row.txn_id)
            .bind(&user_id)
            .fetch_all(&mut *tx)
            .await?;
    let from_txn: Option<String> = sqlx::query_scalar("SELECT from_txn_id FROM moves WHERE to_txn_id = ? AND from_txn_id IS NOT NULL LIMIT 1")
        .bind(&row.txn_id)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
    // The taps behind this credit: the ones linked to it, or, for a credit a tap took alongside
    // others (a cover row), every tap of that "I moved".
    let taps: Vec<(String, i64, String, String)> = sqlx::query_as(
        "SELECT move_id, amount_paise, kind, move_key FROM moves
          WHERE user_id = ?1 AND source = 'tap'
            AND (to_txn_id = ?2 OR to_txn_id IN (SELECT a.to_txn_id FROM moves c JOIN moves a ON a.move_id = c.tap_id WHERE c.to_txn_id = ?2))
          ORDER BY created_at, rowid",
    )
    .bind(&user_id)
    .bind(&row.txn_id)
    .fetch_all(&mut *tx)
    .await?;
    for (_, kind, key, amount, source) in &old {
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
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;

    match purpose {
        None => {
            // The anchors of the taps this credit leaves, to hand them one of their other credits.
            let anchors: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT c.tap_id FROM moves c
                  WHERE c.tap_id IS NOT NULL AND (c.to_txn_id = ?1 OR c.tap_id IN (SELECT move_id FROM moves WHERE to_txn_id = ?1 AND source = 'tap'))",
            )
            .bind(&row.txn_id)
            .fetch_all(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM moves WHERE to_txn_id = ? AND user_id = ? AND tap_id IS NOT NULL")
                .bind(&row.txn_id)
                .bind(&user_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE moves SET to_txn_id = NULL WHERE to_txn_id = ? AND user_id = ?")
                .bind(&row.txn_id)
                .bind(&user_id)
                .execute(&mut *tx)
                .await?;
            for anchor in &anchors {
                for (id, ..) in &taps {
                    sqlx::query(
                        "UPDATE moves SET (to_txn_id, from_txn_id) =
                                (SELECT c.to_txn_id, c.from_txn_id FROM moves c WHERE c.tap_id = ?1 ORDER BY c.rowid LIMIT 1)
                          WHERE move_id = ?2 AND to_txn_id IS NULL AND EXISTS (SELECT 1 FROM moves c WHERE c.tap_id = ?1)",
                    )
                    .bind(anchor)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            sqlx::query("UPDATE transactions SET category = 'income', category_locked = 1 WHERE txn_id = ? AND user_id = ? AND category = 'transfer'")
                .bind(&row.txn_id)
                .bind(&user_id)
                .execute(&mut *tx)
                .await?;
        }
        Some(purpose) if taps.is_empty() => {
            let pieces = ctx.pieces(row.amount, row.on, Some(purpose));
            let from_account = match &from_txn {
                Some(id) => sqlx::query_scalar("SELECT account_id FROM transactions WHERE txn_id = ?").bind(id).fetch_optional(&mut *tx).await?,
                None => ctx.spend_account.clone(),
            };
            insert_bank_moves(&mut tx, &user_id, &pieces, from_account.as_deref(), &row.account_id, &row.txn_id, from_txn.as_deref()).await?;
            mark_transfer(&mut tx, &user_id, &row.txn_id).await?;
        }
        Some(purpose) => {
            for (move_id, amount, ..) in taps {
                let first = ctx.pieces(amount, row.on, Some(purpose)).into_iter().next();
                if let Some(piece) = first {
                    sqlx::query("UPDATE moves SET kind = ?, move_key = ? WHERE move_id = ?")
                        .bind(piece.kind)
                        .bind(&piece.key)
                        .bind(&move_id)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
    }
    sqlx::query("UPDATE transactions SET transfer_confirmed_at = unixepoch() WHERE txn_id = ? AND user_id = ?")
        .bind(&row.txn_id)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let mut list = load_transfers(&state.db, &user_id, 400, Some(&row.txn_id)).await?;
    list.pop().map(Json).ok_or_else(|| bad_request("transfer not found"))
}

// ---------- taps the bank does not show ----------

/// An "I moved" tap the reserve's own rows have passed without showing it: worth a look.
pub(crate) async fn unseen_taps(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<Action>, AppError> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT date(m.created_at), a.name, SUM(m.amount_paise)
           FROM moves m JOIN accounts a ON a.account_id = m.to_account_id
          WHERE m.user_id = ? AND m.source = 'tap' AND m.mode = 'moved' AND m.to_txn_id IS NULL
            AND a.role = 'reserve' AND m.created_at >= datetime('now', '-60 days')
            AND EXISTS (SELECT 1 FROM transactions t
                         WHERE t.account_id = m.to_account_id AND t.occurred_on > date(m.created_at, '+' || ? || ' days'))
          GROUP BY date(m.created_at), m.to_account_id
          ORDER BY date(m.created_at)",
    )
    .bind(user_id)
    .bind(MATCH_DAYS)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, name, amount)| {
            let d = crate::planner::dates::parse_ymd_prefix(&day)?;
            Some(Action {
                text: format!(
                    "You marked {} moved to {} on {}, but {} doesn't show it. Check the transfer, or undo the tap",
                    format_inr(amount), name, short_date(d), name
                ),
                severity: "warn",
                ledger: None,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::ingest::ingest_text;
    use time::Duration;

    const HDFC: i64 = 10_000_000;

    async fn state() -> AppState {
        let db = crate::test_support::db().await;
        for q in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, role, last_4_digits, balance_paise) VALUES
                ('hdfc', 'u', 'HDFC', 'bank', 'spending', '1111', 10000000),
                ('kotak', 'u', 'Kotak', 'bank', 'reserve', '2222', 0)",
            "INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id) VALUES ('pay', 'u', 'Salary', 20000000, 1, 'hdfc')",
        ] {
            sqlx::query(q).execute(&db).await.unwrap();
        }
        crate::test_support::state(db)
    }

    /// "05Dec26", as the bank texts write a day.
    fn day(d: Date) -> String {
        const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        format!("{:02}{}{:02}", d.day(), M[d.month() as usize - 1], d.year() % 100)
    }

    fn today() -> Date {
        today_local()
    }

    async fn debit(state: &AppState, rupees: i64, on: Date, to: &str, reference: u64) {
        let text = format!("Rs.{rupees} debited from A/c X1111 on {} trf to {to} Refno {reference}.", day(on));
        assert_eq!(ingest_text(&state.db, "u", &text, "sms", today()).await.unwrap_or_else(|e| panic!("{}", e.1)).status, "created", "{text}");
    }

    async fn credit(state: &AppState, rupees: i64, on: Date, reference: u64) {
        let text = format!("Dear User, your A/c X2222-credited by Rs.{rupees} on {} transfer from ANJAL Ref No {reference} -BANK", day(on));
        assert_eq!(ingest_text(&state.db, "u", &text, "sms", today()).await.unwrap_or_else(|e| panic!("{}", e.1)).status, "created", "{text}");
    }

    async fn balance(state: &AppState, id: &str) -> i64 {
        sqlx::query_scalar("SELECT balance_paise FROM accounts WHERE account_id = ?").bind(id).fetch_one(&state.db).await.unwrap()
    }

    async fn moves(state: &AppState) -> Vec<(String, i64, String)> {
        sqlx::query_as("SELECT kind, amount_paise, source FROM moves ORDER BY kind, amount_paise").fetch_all(&state.db).await.unwrap()
    }

    async fn categories(state: &AppState) -> Vec<String> {
        sqlx::query_scalar("SELECT category FROM transactions ORDER BY rowid").fetch_all(&state.db).await.unwrap()
    }

    async fn card_with_spends(state: &AppState) {
        // Billed on the 20th, due on the 8th; 3,000 spent since the last statement.
        sqlx::query(
            "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, statement_day, due_day, pay_from_account_id)
             VALUES ('visa', 'u', 'Visa', 'HDFC', 0, 0, 20, 8, 'kotak')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise) VALUES ('s', 'visa', 0, 300000, 300000, 0)")
            .execute(&state.db)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_bank_spend_without_avl_bal_moves_the_balance_and_counts_against_the_allowance() {
        let state = state().await;
        debit(&state, 500, today(), "SWIGGY", 430512345678).await;
        assert_eq!(balance(&state, "hdfc").await, HDFC - 50_000);
        let input = load_input(&state.db, "u", today()).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(input.bank_spent, 50_000);
    }

    #[tokio::test]
    async fn a_transfer_seen_in_both_banks_is_savings_first_then_card_money() {
        let state = state().await;
        card_with_spends(&state).await;
        let alloc_left = Ctx::load(&state.db, "u", today()).await.unwrap_or_else(|e| panic!("{}", e.1)).open.alloc_left;
        assert!(alloc_left > 0, "the fixture must plan a savings top-up");
        let amount = alloc_left / 100 + 1_000; // the top-up, plus 1,000 rupees of card money
        debit(&state, amount, today(), "SELF", 430512345601).await;
        credit(&state, amount, today(), 430512345602).await;

        assert_eq!(categories(&state).await, vec!["transfer", "transfer"]);
        assert_eq!(
            moves(&state).await,
            vec![("allocation".into(), alloc_left, "bank".into()), ("card_bill".into(), 100_000, "bank".into())]
        );
        // Both banks moved, once each; and moving money is not spending.
        assert_eq!(balance(&state, "hdfc").await, HDFC - amount * 100);
        assert_eq!(balance(&state, "kotak").await, amount * 100);
        assert_eq!(load_input(&state.db, "u", today()).await.unwrap_or_else(|e| panic!("{}", e.1)).bank_spent, 0);
        // The card's line in "Do this" now asks only for what is left.
        let s = planner::compute(&load_input(&state.db, "u", today()).await.unwrap_or_else(|e| panic!("{}", e.1)));
        let card = s.actions.iter().filter_map(|a| a.ledger.as_ref()).find(|l| l.kind == "card_bill").unwrap();
        assert_eq!(card.amount_paise, 200_000);
    }

    #[tokio::test]
    async fn the_credit_can_come_in_before_the_debit() {
        let state = state().await;
        card_with_spends(&state).await;
        credit(&state, 700, today(), 430512345603).await;
        assert!(moves(&state).await.is_empty(), "a credit alone is not proof the money was mine");
        debit(&state, 700, today(), "SELF", 430512345604).await;
        assert_eq!(moves(&state).await.iter().map(|m| m.1).sum::<i64>(), 70_000);
    }

    #[tokio::test]
    async fn a_tap_is_linked_and_the_balances_move_once() {
        let state = state().await;
        // "I moved 5,000": the tap already moved both balances.
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id)
             VALUES ('tap', 'u', 'allocation', 'k', 500000, 'moved', 'hdfc', 'kotak')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        sqlx::query("UPDATE accounts SET balance_paise = balance_paise + CASE account_id WHEN 'hdfc' THEN -500000 ELSE 500000 END")
            .execute(&state.db)
            .await
            .unwrap();
        credit(&state, 5000, today(), 430512345605).await;
        debit(&state, 5000, today(), "SELF", 430512345606).await;
        let linked: (Option<String>, Option<String>) =
            sqlx::query_as("SELECT to_txn_id, from_txn_id FROM moves WHERE move_id = 'tap'").fetch_one(&state.db).await.unwrap();
        assert!(linked.0.is_some() && linked.1.is_some());
        assert_eq!(moves(&state).await.len(), 1, "no bank move next to the tap");
        assert_eq!(balance(&state, "hdfc").await, HDFC - 500_000);
        assert_eq!(balance(&state, "kotak").await, 500_000);
        assert!(unseen_taps(&state.db, "u").await.unwrap_or_else(|e| panic!("{}", e.1)).is_empty());
    }

    #[tokio::test]
    async fn a_tap_split_into_bill_and_spends_matches_one_transfer() {
        let state = state().await;
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id) VALUES
                ('t1', 'u', 'card_bill', 'visa:a', 100000, 'moved', 'hdfc', 'kotak'),
                ('t2', 'u', 'card_bill', 'visa:b', 200000, 'moved', 'hdfc', 'kotak')",
        )
        .execute(&state.db)
        .await
        .unwrap();
        credit(&state, 3000, today(), 430512345607).await;
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE to_txn_id IS NOT NULL").fetch_one(&state.db).await.unwrap();
        assert_eq!(n, 2);
    }

    #[tokio::test]
    async fn the_purpose_can_be_changed_and_ruled_out() {
        let state = state().await;
        card_with_spends(&state).await;
        debit(&state, 800, today(), "SELF", 430512345608).await;
        credit(&state, 800, today(), 430512345609).await;
        let txn: String = sqlx::query_scalar("SELECT txn_id FROM transactions WHERE direction = 'credit'").fetch_one(&state.db).await.unwrap();
        let user = || Extension(("u".to_string(), "user".to_string()));
        let set = |purpose: &str| SetPurpose { txn_id: txn.clone(), purpose: purpose.into() };
        let listed = load_transfers(&state.db, "u", 60, None).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert!(!listed[0].confirmed, "joy's own guess is not confirmed");

        let t = set_purpose(State(state.clone()), user(), Json(set("card"))).await.unwrap_or_else(|e| panic!("{}", e.1)).0;
        assert_eq!((t.purpose, t.card_paise, t.confirmed), ("card", 80_000, true));
        let t = set_purpose(State(state.clone()), user(), Json(set("savings"))).await.unwrap_or_else(|e| panic!("{}", e.1)).0;
        assert_eq!((t.purpose, t.savings_paise), ("savings", 80_000));
        let t = set_purpose(State(state.clone()), user(), Json(set("none"))).await.unwrap_or_else(|e| panic!("{}", e.1)).0;
        assert_eq!(t.purpose, "none");
        // A statement that shows it again does not bring it back.
        let mut ctx = Ctx::load(&state.db, "u", today()).await.unwrap_or_else(|e| panic!("{}", e.1));
        let mut conn = state.db.acquire().await.unwrap();
        observe(&mut conn, &mut ctx, "u", &txn).await.unwrap_or_else(|e| panic!("{}", e.1));
        drop(conn);
        assert!(moves(&state).await.is_empty());
    }

    #[tokio::test]
    async fn a_tap_the_reserve_never_shows_is_flagged() {
        let state = state().await;
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at)
             VALUES ('tap', 'u', 'allocation', 'k', 1500000, 'moved', 'hdfc', 'kotak', datetime('now', '-10 days'))",
        )
        .execute(&state.db)
        .await
        .unwrap();
        assert!(unseen_taps(&state.db, "u").await.unwrap_or_else(|e| panic!("{}", e.1)).is_empty(), "nothing seen in Kotak since: no verdict yet");
        // Kotak has a later row (a statement or an alert), and still no 15,000.
        credit(&state, 42, today() - Duration::days(1), 430512345610).await;
        let flagged = unseen_taps(&state.db, "u").await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(flagged.len(), 1);
        assert!(flagged[0].text.contains("₹15,000") && flagged[0].text.contains("Kotak"), "{}", flagged[0].text);
    }

    #[tokio::test]
    async fn a_reserve_statement_finds_the_transfers_the_alerts_missed() {
        let state = state().await;
        card_with_spends(&state).await;
        // Only HDFC's text came in; Kotak's statement shows the money arriving.
        let on = today();
        debit(&state, 900, on, "SELF", 430512345611).await;
        let dmy = format!("{:02}/{:02}/{:02}", on.day(), on.month() as u8, on.year() % 100);
        let csv = format!(
            "\r\nDate,Narration,Value Dat,Debit Amount,Credit Amount,Chq/Ref Number,Closing Balance\r\n{dmy},IMPS-ANJAL-SELF-612345678999,{dmy},,900.00,612345678999,900.00\r\n"
        );
        let input = crate::handlers::ingest::StatementInput { csv, account_id: Some("kotak".into()), card_id: None, mapping: None, card_summary: None };
        crate::handlers::ingest::import_statement(&state.db, "u", input).await.unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(moves(&state).await.iter().map(|m| m.1).sum::<i64>(), 90_000);
        assert_eq!(categories(&state).await, vec!["transfer", "transfer"]);
    }
}

//! Transfers between the spending account and the reserve, as the bank shows them (the old
//! `handlers/transfers.rs` on the new schema; CLAUDE.md "Transfers into the reserve").
//!
//! A credit into the reserve is money the person moved there when it lines up with a debit from the
//! spending account (same amount, within `MATCH_DAYS`) or with an "I moved" tap. A tap that lines up
//! is linked to the bank rows (`moves.to_txn_id` / `from_txn_id`). The tap's own balance moves
//! (`<move_id>:from` / `:to`, made when it was tapped) stand only for what no bank row has shown
//! yet: once a row shows the money, the tap's move gives way to it ([`give_way`]) and the row
//! speaks for that money at its own instant (its amount-only move, its "Avl Bal", or, for a
//! statement row, a move dated on its day), so a real figure dated before the tap never counts it
//! twice (R17).
//! One tap can also be paid as several credits, or as more than was tapped: the credits around it
//! that add up to at least the tap are taken by it (zero-amount cover rows with `tap_id`), and what
//! they bring beyond the tap is split on its own as untapped money (S3-R3). A tap shown in full
//! takes no further row (S3-R1). A credit nobody tapped for becomes `source = 'bank'` moves, split by
//! `rules::money::transfers::Open::split`: savings first, then card bills.
//!
//! The other way (S2-R15): money out of the reserve into the spending account. A reserve debit or a
//! spending credit that lines up with an "I moved" tap from the reserve is linked to it the same way.
//! A spending credit that lines up with a reserve debit answered "Moved to HDFC" is that money
//! arriving: it is filed `transfer` (not income), paired one to one (`reserve_answers.landed_txn_id`),
//! and the answer stands. An ATM withdrawal is never half of a transfer.
//!
//! Called for each bank text (`ingest_text`), for the rows of an imported statement, and when a tap
//! is recorded ([`claim_seen`]: the bank rows that came first).

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::{
    http::error::AppError,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            calendar::pay_period,
            input::{IncomeIn, Role},
            plan,
            transfers::{could_be_own_money, Open, OpenBill, Piece, Purpose, MATCH_DAYS},
        },
    },
    time::to_rfc3339,
};

use super::{load_input, moves::bill_key};
use super::transfer_cover::cover_taps;
pub use super::transfer_cover::{give_way, seen_of};
pub(super) use super::transfer_cover::{cover_row, drop_bank_moves, free_credits, take, taken_rows};

/// What is still open to move, loaded once per text or statement and used up as credits are split.
pub struct Ctx {
    open: Open,
    period_start: Date,
    incomes: Vec<IncomeIn>,
    pub(super) spend_account: Option<String>,
    /// The SQLite modifier that turns a stored instant into its local day ("+330 minutes").
    local: String,
    offset_minutes: i64,
}

/// The SQLite modifier for the app's local day of an instant.
pub fn local_modifier(offset_minutes: i64) -> String {
    format!("{offset_minutes:+} minutes")
}

impl Ctx {
    /// Built from the plan: the period's savings top-up not yet moved, and each card bill's open
    /// amount, oldest due first.
    pub async fn load(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<Self, AppError> {
        let input = load_input(conn, user_id, today, offset_minutes).await?;
        let p = plan(&input);
        let alloc_left = p.budget.allocation_paise.saturating_sub(input.allocation.moved).saturating_sub(input.allocation.skipped).max(0);
        let mut bills: Vec<(Option<Date>, OpenBill)> = Vec::new();
        for c in &input.cards {
            for (amount, covered, due) in [(c.due_now, c.due_covered, c.due_date), (c.next_bill_est, c.next_covered, c.next_due_date)] {
                bills.push((due, OpenBill { key: bill_key(&c.card_id, due), open: amount.saturating_sub(covered).max(0) }));
            }
        }
        // Oldest due first; a card with no billing days has no date and goes last.
        bills.sort_by_key(|(due, _)| due.unwrap_or(Date::MAX));
        bills.dedup_by(|a, b| a.1.key == b.1.key);
        Ok(Ctx {
            open: Open { alloc_key: p.period.start.to_string(), alloc_left, bills: bills.into_iter().map(|(_, b)| b).collect() },
            period_start: p.period.start,
            spend_account: input.accounts.iter().find(|a| a.role == Role::Spending && !a.locked).map(|a| a.id.clone()),
            incomes: input.incomes,
            local: local_modifier(offset_minutes),
            offset_minutes,
        })
    }

    /// A context with what is open given (tests).
    #[cfg(test)]
    pub fn given(open: Open, period_start: Date, spend_account: Option<&str>, offset_minutes: i64) -> Self {
        Ctx { open, period_start, incomes: Vec::new(), spend_account: spend_account.map(str::to_string), local: local_modifier(offset_minutes), offset_minutes }
    }

    /// A credit from before this pay period is savings for its own period (its card bills are
    /// gone), unless the person says it was card money.
    pub(super) fn pieces(&mut self, amount: i64, on: Date, purpose: Option<Purpose>) -> Vec<Piece> {
        if on < self.period_start && purpose != Some(Purpose::Card) {
            let key = pay_period(on, &self.incomes).start.to_string();
            return vec![Piece { kind: "allocation", key, amount }];
        }
        self.open.split(amount, purpose)
    }

    /// The SQLite modifier for the local day of a stored instant.
    pub(super) fn local(&self) -> &str {
        &self.local
    }

    pub(super) fn offset_minutes(&self) -> i64 {
        self.offset_minutes
    }

    /// Puts back what a move being replaced had taken, so the new split sees it as open again.
    pub(super) fn give_back(&mut self, kind: &str, key: &str, amount: i64) {
        if kind == "allocation" && key == self.open.alloc_key {
            self.open.alloc_left = self.open.alloc_left.saturating_add(amount);
        } else if let Some(b) = self.open.bills.iter_mut().find(|b| b.key == key) {
            b.open = b.open.saturating_add(amount);
        }
    }
}

/// Whether a row on `account_id` can be half of a transfer between the spending account and the
/// reserve (either role, not locked).
pub async fn moves_money_between(conn: &mut SqliteConnection, account_id: &str) -> Result<bool, AppError> {
    let role: Option<(String, bool)> = sqlx::query_as("SELECT role, locked FROM accounts WHERE account_id = ?").bind(account_id).fetch_optional(&mut *conn).await?;
    Ok(matches!(role, Some((r, false)) if r == "spending" || r == "reserve"))
}

/// One bank row on an own account.
#[derive(Debug, Clone)]
pub struct Row {
    pub txn_id: String,
    pub account_id: String,
    pub role: String,
    pub direction: String,
    pub amount: i64,
    pub on: Date,
    pub category: String,
    pub locked: bool,
    pub text: Option<String>,
    /// The local time of day the bank printed (or the text arrived), `HH:MM`.
    pub time: Option<String>,
    /// When the row was stored (`…Z`).
    pub created_at: String,
    /// A row read from a statement (it moves no balance itself: the statement's closing does).
    pub statement: bool,
}

impl Row {
    /// The instant the row speaks for: its time that day, else the end of its day; never later than
    /// when it was stored.
    pub fn instant(&self, offset_minutes: i64) -> String {
        let end = crate::time::end_of_local_day(self.on, offset_minutes);
        let at = self.time.as_deref().and_then(|hm| crate::time::local_instant(self.on, hm, offset_minutes)).unwrap_or(end);
        let stored = OffsetDateTime::parse(&self.created_at, &time::format_description::well_known::Rfc3339).unwrap_or(at);
        to_rfc3339(at.min(stored))
    }

    /// A spending-account debit that could be money sent to one's own account: never cash, never a
    /// spend filed under something else; one sent to SELF first ([`Row::says_self`]).
    pub fn could_be_transfer_out(&self) -> bool {
        !self.atm() && !self.ruled_out() && could_be_own_money(&self.category, self.text.as_deref()) && (self.says_self() || matches!(self.category.as_str(), "transfer" | "uncategorized"))
    }

    /// The bank's text names the payee as SELF.
    pub fn says_self(&self) -> bool {
        self.text.as_deref().is_some_and(|t| t.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "SELF"))
    }

    /// Cash out of an ATM: never half of a transfer.
    pub fn atm(&self) -> bool {
        self.text.as_deref().is_some_and(crate::rules::alerts::is_atm_text)
    }

    /// A category the person set by hand to something else says it is not a transfer.
    pub fn ruled_out(&self) -> bool {
        self.locked && self.category != "transfer"
    }
}

type RowTuple = (String, String, String, String, i64, String, String, bool, Option<String>, Option<String>, String, bool);

/// The bank row `txn_id` of `user_id`, on one of their accounts.
pub async fn load_row(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> Result<Option<Row>, AppError> {
    let row: Option<RowTuple> = sqlx::query_as(
        "SELECT t.txn_id, t.account_id, a.role, t.direction, t.amount_paise, t.occurred_on, t.category, t.category_locked, t.raw_text,
                t.occurred_time, t.created_at, t.dedupe_key LIKE 'stmt:%'
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND t.txn_id = ?",
    )
    .bind(user_id)
    .bind(txn_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|(txn_id, account_id, role, direction, amount, on, category, locked, text, time, created_at, statement)| {
        Some(Row { txn_id, account_id, role, direction, amount, on: parse_ymd_prefix(&on)?, category, locked, text, time, created_at, statement })
    }))
}

/// Looks at one bank row. Returns true when an "I moved" tap took it (the tap's own move gave way:
/// the row moves its balance as any row does). `now` dates the moves it writes.
pub async fn observe(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, txn_id: &str, now: OffsetDateTime) -> Result<bool, AppError> {
    let Some(row) = load_row(conn, user_id, txn_id).await? else { return Ok(false) };
    match (row.role.as_str(), row.direction.as_str()) {
        ("reserve", "credit") => observe_credit(conn, ctx, user_id, &row, None, now).await,
        ("spending", "debit") if row.atm() => Ok(false),
        ("spending", "debit") => observe_debit(conn, ctx, user_id, &row, now).await,
        ("reserve", "debit") => observe_tapped(conn, ctx, user_id, &row, Side::From).await,
        ("spending", "credit") => {
            if observe_tapped(conn, ctx, user_id, &row, Side::To).await? {
                return Ok(true);
            }
            if !row.ruled_out() && could_be_own_money(&row.category, row.text.as_deref()) && land_moved_out(conn, user_id, &row).await? {
                mark_transfer(conn, user_id, &row.txn_id).await?;
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// Every row of `account_id` dated `first..=last` that no move accounts for yet (a statement import).
pub async fn observe_range(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, account_id: &str, first: &str, last: &str, now: OffsetDateTime) -> Result<(), AppError> {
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
        observe(conn, ctx, user_id, &id, now).await?;
    }
    Ok(())
}

/// A row only a tap can explain (a reserve debit, a spending credit): linked when one lines up.
async fn observe_tapped(conn: &mut SqliteConnection, ctx: &Ctx, user_id: &str, row: &Row, side: Side) -> Result<bool, AppError> {
    if row.ruled_out() || linked(conn, &row.txn_id).await? {
        return Ok(false);
    }
    let taps = find_taps(conn, ctx, user_id, side, &row.account_id, row.amount, row.on).await?;
    if taps.is_empty() {
        return Ok(false);
    }
    link(conn, &taps, side, &row.txn_id).await?;
    mark_transfer(conn, user_id, &row.txn_id).await?;
    give_way(conn, ctx.offset_minutes, &taps, std::slice::from_ref(row)).await?;
    Ok(true)
}

/// Pairs this spending credit with a reserve debit within `MATCH_DAYS` answered "Moved to HDFC"
/// for exactly its amount that no credit has landed for yet (closest first). Whether it found one.
async fn land_moved_out(conn: &mut SqliteConnection, user_id: &str, credit: &Row) -> Result<bool, AppError> {
    if linked(conn, &credit.txn_id).await? {
        return Ok(false);
    }
    let debit: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.role = 'reserve' AND t.direction = 'debit'
            AND abs(julianday(t.occurred_on) - julianday(?2)) <= ?3
            AND (SELECT SUM(r.amount_paise) FROM reserve_answers r WHERE r.txn_id = t.txn_id AND r.user_id = ?1 AND r.kind = 'moved_to_spending') = ?4
            AND NOT EXISTS (SELECT 1 FROM reserve_answers r WHERE r.txn_id = t.txn_id AND r.landed_txn_id IS NOT NULL)
            AND NOT EXISTS (SELECT 1 FROM reserve_answers r WHERE r.landed_txn_id = ?5)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?2)), t.occurred_on, t.txn_id LIMIT 1",
    )
    .bind(user_id)
    .bind(credit.on.to_string())
    .bind(MATCH_DAYS)
    .bind(credit.amount)
    .bind(&credit.txn_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(debit) = debit else { return Ok(false) };
    sqlx::query("UPDATE reserve_answers SET landed_txn_id = ? WHERE answer_id = (SELECT answer_id FROM reserve_answers WHERE txn_id = ? AND user_id = ? ORDER BY position LIMIT 1)")
        .bind(&credit.txn_id)
        .bind(&debit)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(true)
}

async fn observe_debit(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, debit: &Row, now: OffsetDateTime) -> Result<bool, AppError> {
    if linked(conn, &debit.txn_id).await? {
        return Ok(false);
    }
    let taps = find_taps(conn, ctx, user_id, Side::From, &debit.account_id, debit.amount, debit.on).await?;
    if !taps.is_empty() {
        link(conn, &taps, Side::From, &debit.txn_id).await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        give_way(conn, ctx.offset_minutes, &taps, std::slice::from_ref(debit)).await?;
        super::transfer_parts::release_parts(conn, ctx, user_id, &taps, now).await?;
        return Ok(true);
    }
    // The credit may already be one a tap took (a tap paid as several transfers, or as more than
    // was tapped): this debit is its other half, and the tap already moved the balance.
    let claimed: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.role = 'reserve' AND t.direction = 'credit' AND t.amount_paise = ?2
            AND abs(julianday(t.occurred_on) - julianday(?3)) <= ?4
            AND EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND (m.source = 'tap' OR m.tap_id IS NOT NULL))
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id AND m.from_txn_id IS NOT NULL)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?3)), t.rowid LIMIT 1",
    )
    .bind(user_id)
    .bind(debit.amount)
    .bind(debit.on.to_string())
    .bind(MATCH_DAYS)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(credit) = claimed {
        let taps: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT COALESCE(tap_id, move_id) FROM moves WHERE to_txn_id = ? AND from_txn_id IS NULL AND (source = 'tap' OR tap_id IS NOT NULL)",
        )
        .bind(&credit)
        .fetch_all(&mut *conn)
        .await?;
        sqlx::query("UPDATE moves SET from_txn_id = ? WHERE to_txn_id = ? AND from_txn_id IS NULL AND (source = 'tap' OR tap_id IS NOT NULL)")
            .bind(&debit.txn_id)
            .bind(&credit)
            .execute(&mut *conn)
            .await?;
        mark_transfer(conn, user_id, &debit.txn_id).await?;
        give_way(conn, ctx.offset_minutes, &taps, std::slice::from_ref(debit)).await?;
        return Ok(true);
    }
    // The credit into the reserve may have come in first.
    let credit: Option<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.role = 'reserve' AND t.direction = 'credit' AND t.amount_paise = ?2
            AND abs(julianday(t.occurred_on) - julianday(?3)) <= ?4
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id)
          ORDER BY abs(julianday(t.occurred_on) - julianday(?3)), t.rowid LIMIT 1",
    )
    .bind(user_id)
    .bind(debit.amount)
    .bind(debit.on.to_string())
    .bind(MATCH_DAYS)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(credit) = credit
        && let Some(credit) = load_row(conn, user_id, &credit).await?
    {
        // A tap that takes the credit takes this debit with it, and it already moved the balance.
        return observe_credit(conn, ctx, user_id, &credit, Some(debit), now).await;
    }
    Ok(false)
}

async fn observe_credit(conn: &mut SqliteConnection, ctx: &mut Ctx, user_id: &str, credit: &Row, debit: Option<&Row>, now: OffsetDateTime) -> Result<bool, AppError> {
    if credit.ruled_out() || linked(conn, &credit.txn_id).await? || !could_be_own_money(&credit.category, credit.text.as_deref()) {
        return Ok(false);
    }
    let taps = find_taps(conn, ctx, user_id, Side::To, &credit.account_id, credit.amount, credit.on).await?;
    if !taps.is_empty() {
        link(conn, &taps, Side::To, &credit.txn_id).await?;
        mark_transfer(conn, user_id, &credit.txn_id).await?;
        give_way(conn, ctx.offset_minutes, &taps, std::slice::from_ref(credit)).await?;
        super::transfer_parts::release_parts(conn, ctx, user_id, &taps, now).await?;
        return Ok(true);
    }
    if cover_taps(conn, ctx, user_id, credit, now).await? {
        return Ok(true);
    }
    let debit = match debit {
        Some(d) => Some(d.clone()),
        None => find_debit(conn, user_id, credit).await?,
    };
    // Nothing shows the money came from the spending account: leave it (it can be tagged by hand).
    let Some(debit) = debit else { return Ok(false) };
    // Less than a tap still waits to see: part of that tap (S2-R20).
    if super::transfer_parts::part_of_a_tap(conn, ctx, user_id, credit, &debit, now).await? {
        return Ok(true);
    }
    mark_transfer(conn, user_id, &credit.txn_id).await?;
    mark_transfer(conn, user_id, &debit.txn_id).await?;
    let pieces = ctx.pieces(credit.amount, credit.on, None);
    let link = BankLink { from_account: Some(&debit.account_id), to_account: &credit.account_id, to_txn: &credit.txn_id, from_txn: Some(&debit.txn_id) };
    insert_bank_moves(conn, user_id, &pieces, &link, now).await?;
    Ok(false)
}

#[derive(Clone, Copy, Debug)]
pub enum Side {
    /// The debit from the account the money left.
    From,
    /// The credit into the account it reached.
    To,
}

/// Whether some move already accounts for this bank row.
async fn linked(conn: &mut SqliteConnection, txn_id: &str) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moves WHERE to_txn_id = ?1 OR from_txn_id = ?1").bind(txn_id).fetch_one(&mut *conn).await?;
    Ok(n > 0)
}

/// The "I moved" taps this bank row shows: one tap of the same amount, or else the taps of one
/// local day that add up to it (a card's bill and its spends since are two taps, but one transfer).
/// A tap its parts (cover rows) have already shown in full takes no further row (S3-R1).
async fn find_taps(conn: &mut SqliteConnection, ctx: &Ctx, user_id: &str, side: Side, account_id: &str, amount: i64, on: Date) -> Result<Vec<String>, AppError> {
    const ONE_FROM: &str = "SELECT move_id FROM moves
        WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND from_account_id = ?2 AND from_txn_id IS NULL
          AND MAX(COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.to_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0),
                  COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.from_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0)) < amount_paise
          AND amount_paise = ?3 AND abs(julianday(date(created_at, ?6)) - julianday(?4)) <= ?5
        ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)), created_at LIMIT 1";
    const ONE_TO: &str = "SELECT move_id FROM moves
        WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND to_account_id = ?2 AND to_txn_id IS NULL
          AND MAX(COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.to_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0),
                  COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.from_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0)) < amount_paise
          AND amount_paise = ?3 AND abs(julianday(date(created_at, ?6)) - julianday(?4)) <= ?5
        ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)), created_at LIMIT 1";
    const DAY_FROM: &str = "SELECT group_concat(move_id) FROM moves
        WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND from_account_id = ?2 AND from_txn_id IS NULL
          AND MAX(COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.to_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0),
                  COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.from_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0)) < amount_paise
        GROUP BY date(created_at, ?6)
        HAVING SUM(amount_paise) = ?3 AND abs(julianday(date(created_at, ?6)) - julianday(?4)) <= ?5
        ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)) LIMIT 1";
    const DAY_TO: &str = "SELECT group_concat(move_id) FROM moves
        WHERE user_id = ?1 AND source = 'tap' AND mode = 'moved' AND to_account_id = ?2 AND to_txn_id IS NULL
          AND MAX(COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.to_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0),
                  COALESCE((SELECT SUM(x.amount_paise) FROM transactions x WHERE x.txn_id IN (SELECT c.from_txn_id FROM moves c WHERE c.tap_id = moves.move_id)), 0)) < amount_paise
        GROUP BY date(created_at, ?6)
        HAVING SUM(amount_paise) = ?3 AND abs(julianday(date(created_at, ?6)) - julianday(?4)) <= ?5
        ORDER BY abs(julianday(date(created_at, ?6)) - julianday(?4)) LIMIT 1";
    let (one, day) = match side {
        Side::From => (ONE_FROM, DAY_FROM),
        Side::To => (ONE_TO, DAY_TO),
    };
    let on = on.to_string();
    let single: Option<String> =
        sqlx::query_scalar(one).bind(user_id).bind(account_id).bind(amount).bind(&on).bind(MATCH_DAYS).bind(&ctx.local).fetch_optional(&mut *conn).await?;
    if let Some(id) = single {
        return Ok(vec![id]);
    }
    let group: Option<String> =
        sqlx::query_scalar(day).bind(user_id).bind(account_id).bind(amount).bind(&on).bind(MATCH_DAYS).bind(&ctx.local).fetch_optional(&mut *conn).await?;
    Ok(group.map(|g| g.split(',').map(str::to_string).collect()).unwrap_or_default())
}

pub(super) async fn link(conn: &mut SqliteConnection, move_ids: &[String], side: Side, txn_id: &str) -> Result<(), AppError> {
    let sql = match side {
        Side::From => "UPDATE moves SET from_txn_id = ? WHERE move_id = ?",
        Side::To => "UPDATE moves SET to_txn_id = ? WHERE move_id = ?",
    };
    for id in move_ids {
        sqlx::query(sql).bind(txn_id).bind(id).execute(&mut *conn).await?;
    }
    Ok(())
}

/// The debit from a spending account that this credit is the other half of.
pub(super) async fn find_debit(conn: &mut SqliteConnection, user_id: &str, credit: &Row) -> Result<Option<Row>, AppError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT t.txn_id FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.role = 'spending' AND t.direction = 'debit' AND t.amount_paise = ?2
            AND abs(julianday(t.occurred_on) - julianday(?3)) <= ?4
            AND NOT EXISTS (SELECT 1 FROM moves m WHERE m.from_txn_id = t.txn_id)
            AND NOT (t.category_locked = 1 AND t.category <> 'transfer')
          ORDER BY abs(julianday(t.occurred_on) - julianday(?3)), t.rowid",
    )
    .bind(user_id)
    .bind(credit.amount)
    .bind(credit.on.to_string())
    .bind(MATCH_DAYS)
    .fetch_all(&mut *conn)
    .await?;
    for id in ids {
        if let Some(row) = load_row(conn, user_id, &id).await?
            && !row.atm()
        {
            return Ok(Some(row));
        }
    }
    Ok(None)
}

/// Money between one's own accounts is not spending (a hand-set category is kept).
pub async fn mark_transfer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE transactions SET category = 'transfer' WHERE txn_id = ? AND user_id = ? AND category_locked = 0")
        .bind(txn_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Where a credit's bank moves come from and go.
pub struct BankLink<'a> {
    pub from_account: Option<&'a str>,
    pub to_account: &'a str,
    pub to_txn: &'a str,
    pub from_txn: Option<&'a str>,
}

/// One `source = 'bank'` move per piece: the ledger's record of what an untapped credit was for.
/// They never move a balance (the bank rows did).
pub async fn insert_bank_moves(conn: &mut SqliteConnection, user_id: &str, pieces: &[Piece], l: &BankLink<'_>, now: OffsetDateTime) -> Result<(), AppError> {
    for p in pieces {
        sqlx::query(
            "INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id)
             VALUES (?, ?, ?, ?, ?, 'moved', ?, ?, ?, 'bank', ?, ?)",
        )
        .bind(nanoid::nanoid!())
        .bind(user_id)
        .bind(p.kind)
        .bind(&p.key)
        .bind(p.amount)
        .bind(l.from_account)
        .bind(l.to_account)
        .bind(to_rfc3339(now))
        .bind(l.to_txn)
        .bind(l.from_txn)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "transfers_tests.rs"]
mod tests;

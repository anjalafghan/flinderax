//! Money in (S7-T13), as stored: what explains a spending-account credit, the typed balance that can
//! ask for a gap, and the answer, which is the row's category (locked), or for a gap one typed
//! credit (`ledger::insert_manual`, no balance move: the typed balance already holds it).

use std::collections::HashSet;

use sqlx::SqliteConnection;
use time::{Date, OffsetDateTime};

use crate::{
    db::ledger::{insert_manual, NewManual},
    rules::{
        dates::parse_ymd_prefix,
        money::{
            input::{AccountIn, Role},
            money_in::{self, Explained, MoneyInAnswer, MoneyInIn, TypedCheck, GAP_PAYEE, SAME_DAYS, SAVE, SPEND},
            questions::LedgerRow,
        },
    },
};

use super::cards::local_day_of;

/// The open money-in questions from `from` to `today`. `ledger` is the loader's own-account rows,
/// `move_linked` the rows a move or tap is linked to, `pay` what each pay (and the partner's money)
/// comes to.
#[allow(clippy::too_many_arguments)]
pub async fn open(
    conn: &mut SqliteConnection,
    user_id: &str,
    ledger: &[LedgerRow],
    move_linked: &HashSet<String>,
    accounts: &[AccountIn],
    pay: Vec<i64>,
    from: Date,
    today: Date,
    offset_minutes: i64,
) -> sqlx::Result<Vec<MoneyInIn>> {
    let Some(spending) = accounts.iter().find(|a| a.role == Role::Spending && !a.locked) else { return Ok(Vec::new()) };
    let mut txns = move_linked.clone();
    // A "Moved to HDFC" answer's landing, and a row filed by hand: both already say what it was.
    let said: Vec<String> = sqlx::query_scalar(
        "SELECT landed_txn_id FROM reserve_answers WHERE user_id = ?1 AND landed_txn_id IS NOT NULL
         UNION SELECT txn_id FROM transactions WHERE user_id = ?1 AND direction = 'credit' AND category_locked = 1 AND occurred_on >= ?2",
    )
    .bind(user_id)
    .bind(from.to_string())
    .fetch_all(&mut *conn)
    .await?;
    txns.extend(said);
    let typed: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT account_id, occurred_on, amount_paise FROM transactions
          WHERE user_id = ? AND source = 'manual' AND direction = 'credit' AND category IN (?, ?) AND account_id IS NOT NULL",
    )
    .bind(user_id)
    .bind(SAVE)
    .bind(SPEND)
    .fetch_all(&mut *conn)
    .await?;
    let ex = Explained { txns, pay, typed: typed.into_iter().filter_map(|(a, on, amount)| Some((a, parse_ymd_prefix(&on)?, amount))).collect() };
    let mut out: Vec<MoneyInIn> =
        money_in::asked(ledger, &ex, from, today).into_iter().map(|r| MoneyInIn { id: r.txn_id.clone(), account_id: r.account_id.clone(), on: r.on, amount: r.amount }).collect();
    if let Some(check) = typed_check(conn, &spending.id, offset_minutes).await?
        && let Some(q) = money_in::gap(&check, ledger, &ex, from, today)
    {
        out.push(q);
    }
    Ok(out)
}

/// The account's open balance check (the latest, while no newer real figure superseded it, as
/// `checks::latest` reads it), when it came from a typed balance (or a statement), not a text.
async fn typed_check(conn: &mut SqliteConnection, account_id: &str, offset_minutes: i64) -> sqlx::Result<Option<TypedCheck>> {
    let row: Option<(String, i64, i64, Option<String>)> = sqlx::query_as(
        "SELECT c.at, c.expected_paise, c.bank_paise, c.txn_id FROM balance_checks c JOIN accounts a ON a.account_id = c.account_id
          WHERE c.account_id = ? AND a.balance_as_of IS NOT NULL AND c.at >= a.balance_as_of
          ORDER BY c.at DESC, c.created_at DESC, c.rowid DESC LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(conn)
    .await?;
    Ok(row.and_then(|(at, expected, bank, txn)| {
        if txn.is_some() {
            return None;
        }
        Some(TypedCheck { account_id: account_id.to_string(), on: local_day_of(&at, offset_minutes)?, expected, bank })
    }))
}

/// Review M4: whether a typed money-in row already holds a bank credit of `amount` on `account_id`
/// dated `on` (a typed row on or up to [`SAME_DAYS`] before it, or any day after it in the last
/// 45 days: the typed figure held everything up to its day), so the text moves no balance again.
/// One typed row stands for one text: a typed row a text already stood for (an earlier credit of
/// its amount after it) is spent.
pub async fn typed_stands_for(conn: &mut SqliteConnection, user_id: &str, account_id: &str, txn_id: &str, amount: i64, on: &str) -> sqlx::Result<bool> {
    let typed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions WHERE user_id = ?1 AND account_id = ?2 AND source = 'manual' AND direction = 'credit'
           AND category IN (?3, ?4) AND amount_paise = ?5
           AND julianday(?6) <= julianday(occurred_on) + ?7 AND julianday(?6) >= julianday(occurred_on) - 45",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(SAVE)
    .bind(SPEND)
    .bind(amount)
    .bind(on)
    .bind(SAME_DAYS)
    .fetch_one(&mut *conn)
    .await?;
    if typed == 0 {
        return Ok(false);
    }
    let texts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions t WHERE t.user_id = ?1 AND t.account_id = ?2 AND t.source <> 'manual' AND t.direction = 'credit'
           AND t.amount_paise = ?3 AND t.txn_id <> ?4 AND abs(julianday(t.occurred_on) - julianday(?5)) <= 45
           AND NOT EXISTS (SELECT 1 FROM balance_moves m WHERE m.txn_id = t.txn_id)",
    )
    .bind(user_id)
    .bind(account_id)
    .bind(amount)
    .bind(txn_id)
    .bind(on)
    .fetch_one(&mut *conn)
    .await?;
    Ok(texts < typed)
}

/// Why an answer was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A credit of the gap's amount is already there: that row is the question now.
    AlreadyThere,
}

/// Writes the answer to `q`: the credit is filed under the answer's category, locked; a gap gets one
/// typed credit, dated the check's day, unless a credit of its amount is already there, dated from
/// the pay period's start `from` to the check's day + [`SAME_DAYS`] (`money_in::covers`).
pub async fn answer(conn: &mut SqliteConnection, user_id: &str, q: &MoneyInIn, a: MoneyInAnswer, from: Date, now: OffsetDateTime) -> sqlx::Result<Result<(), Refused>> {
    if q.id.starts_with(money_in::GAP_PREFIX) {
        let there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM transactions WHERE user_id = ? AND account_id = ? AND direction = 'credit' AND amount_paise = ?
               AND occurred_on >= ? AND julianday(occurred_on) <= julianday(?) + ?)",
        )
        .bind(user_id)
        .bind(&q.account_id)
        .bind(q.amount)
        .bind(from.to_string())
        .bind(q.on.to_string())
        .bind(SAME_DAYS)
        .fetch_one(&mut *conn)
        .await?;
        if there {
            return Ok(Err(Refused::AlreadyThere));
        }
        let on = q.on.to_string();
        let row = NewManual { user_id, occurred_on: &on, direction: "credit", amount_paise: q.amount, merchant: Some(GAP_PAYEE), category: a.category(), account_id: Some(&q.account_id), card_id: None };
        insert_manual(conn, &row, now).await?;
        return Ok(Ok(()));
    }
    sqlx::query("UPDATE transactions SET category = ?, category_locked = 1 WHERE txn_id = ? AND user_id = ?").bind(a.category()).bind(&q.id).bind(user_id).execute(conn).await?;
    Ok(Ok(()))
}

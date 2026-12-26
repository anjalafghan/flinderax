//! Which card a payment to a card app was for (`rules::money::card_payment`), as stored: one
//! `card_payments` row per answered payment. The bank's figures stay as read: the payment comes off
//! the card in `cards::activity`, only while nothing newer says what is owed.

use std::collections::HashSet;

use sqlx::SqliteConnection;
use time::{Date, Duration, OffsetDateTime, format_description::well_known::Rfc3339};

use super::cards;
use crate::{
    rules::{
        dates::parse_ymd_prefix,
        money::{
            card_payment::{self, CardPaymentIn, CardThen, SAME_PAYMENT_DAYS},
            questions::{LedgerRow, QUESTION_DAYS},
        },
    },
    time::{end_of_local_day, local_instant, to_rfc3339},
};

/// The payments still to say the card of. `ledger` is the loader's own-account rows; `explained`
/// those a move holds or that only passed through CRED.
pub async fn open(conn: &mut SqliteConnection, user_id: &str, ledger: &[LedgerRow], explained: HashSet<String>, today: Date, offset_minutes: i64) -> sqlx::Result<Vec<CardPaymentIn>> {
    let from = today - Duration::days(QUESTION_DAYS);
    let mut settled = explained;
    settled.extend(sqlx::query_scalar::<_, String>("SELECT txn_id FROM card_payments WHERE user_id = ?").bind(user_id).fetch_all(&mut *conn).await?);
    let taken = cards::placed_credits(conn, user_id).await?;
    let on_cards: Vec<(Date, i64)> = sqlx::query_as::<_, (String, String, i64)>(
        "SELECT txn_id, occurred_on, amount_paise FROM transactions
          WHERE user_id = ? AND card_id IS NOT NULL AND direction = 'credit' AND category IN ('transfer', 'refund') AND occurred_on >= ?
          ORDER BY occurred_on, txn_id",
    )
    .bind(user_id)
    .bind((from - Duration::days(SAME_PAYMENT_DAYS)).to_string())
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .filter(|(txn, ..)| !taken.contains(txn))
    .filter_map(|(_, on, amount)| Some((parse_ymd_prefix(&on)?, amount)))
    .collect();
    let rows = card_payment::unplaced(ledger, &settled, &on_cards, from, today);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let readings = cards::last_readings(conn, user_id).await?;
    let last_4: std::collections::HashMap<String, Option<String>> =
        sqlx::query_as("SELECT card_id, last_4_digits FROM cards WHERE user_id = ?").bind(user_id).fetch_all(&mut *conn).await?.into_iter().collect();
    let mut out = Vec::new();
    for r in rows {
        let (hm, came): (Option<String>, String) = sqlx::query_as("SELECT occurred_time, created_at FROM transactions WHERE txn_id = ?").bind(&r.txn_id).fetch_one(&mut *conn).await?;
        let left = left_at(r.on, hm.as_deref(), &came, offset_minutes);
        // Figures read at that very moment already hold the payment, so what was owed is as of the
        // second before.
        let before = to_rfc3339(left - Duration::seconds(1));
        let left = to_rfc3339(left);
        let then = cards::load_breakdowns_at(conn, user_id, r.on, &before, offset_minutes)
            .await?
            .into_iter()
            .map(|b| CardThen {
                last_4: last_4.get(&b.card_id).cloned().flatten(),
                read_since: readings.get(&b.card_id).is_some_and(|at| *at >= left),
                card_id: b.card_id,
                name: b.card_name,
                due: b.due_now_paise,
                next: b.next_bill_est_paise,
            })
            .collect();
        if let Some(cards) = card_payment::choices(r.amount, then) {
            out.push(CardPaymentIn { txn_id: r.txn_id.clone(), on: r.on, amount: r.amount, payee: r.merchant.clone(), cards });
        }
    }
    Ok(out)
}

/// When the money left: the text's own time, else when the text came (as `cards::Activity::after`
/// reads it), else, for one brought in on a later day, the end of its own day.
fn left_at(on: Date, hm: Option<&str>, came: &str, offset_minutes: i64) -> OffsetDateTime {
    if let Some(at) = hm.and_then(|t| local_instant(on, t, offset_minutes)) {
        return at;
    }
    if cards::local_day_of(came, offset_minutes) == Some(on)
        && let Ok(at) = OffsetDateTime::parse(came, &Rfc3339)
    {
        return at;
    }
    end_of_local_day(on, offset_minutes)
}

/// Keeps the answer: the card, or `None` for "not one of my cards".
pub async fn answer(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, card_id: Option<&str>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO card_payments (txn_id, user_id, card_id, created_at) VALUES (?, ?, ?, ?)")
        .bind(txn_id)
        .bind(user_id)
        .bind(card_id)
        .bind(to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

/// Forgets the answer, so the payment is asked about again. `false` when there was none.
pub async fn clear(conn: &mut SqliteConnection, user_id: &str, txn_id: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query("DELETE FROM card_payments WHERE txn_id = ? AND user_id = ?").bind(txn_id).bind(user_id).execute(conn).await?.rows_affected() > 0)
}

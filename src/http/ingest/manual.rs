//! Transactions typed by hand (money-first cutover, D21): `POST /api/ingest/transactions/create` and
//! `/delete`, the old app's paths. A hand-typed row is `source = 'manual'` with its category locked.
//!
//! - On a cash account it moves the balance by one amount-only move, as an amount-only bank text does.
//! - On a card it adjusts the forecast until a newer reading, never the bank snapshot (D20).
//!   Its card's statement confirms it (same amount, within three days) rather than adding a twin
//!   (ruling T12-m1).
//! - A bank, FD or RD account is refused (preflight F-I6): a bank statement never matches a hand-typed row
//!   (`find_alert_to_confirm`), so the payment would be counted again when its statement line came.
//! - With neither, it goes on the only cash account.
//!
//! Delete takes back only a row typed by hand, never one linked to a date, with its balance moves.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use time::Duration;

use super::{Done, MAX_MANUAL_AGE_DAYS, signed};
use crate::{
    db::{ledger, money::{duplicates, tap_links}},
    http::{
        auth::User,
        error::{AppError, not_found, unprocessable},
        money::{begin_write_settled, duplicates::{keep_both, Anyway, Refused}, finish_write},
    },
    rules::{dates::{parse_ymd, parse_ymd_prefix}, money::{calendar::short_date, how::format_inr}},
    state::AppState,
    validate::{paise_from_text, positive_amount},
};

/// The longest payee name kept.
const MAX_MERCHANT_CHARS: usize = 120;

/// `POST /api/ingest/transactions/create`.
#[derive(Deserialize, ts_rs::TS)]
pub struct CreateTxn {
    /// `YYYY-MM-DD`: today or before, within about three years.
    pub occurred_on: String,
    /// `debit` (paid) or `credit` (received).
    pub direction: String,
    /// Rupees as typed ("120", "₹1,200.50"): the server turns them into paise.
    pub amount: String,
    #[serde(default)]
    #[ts(optional)]
    pub merchant: Option<String>,
    pub category: String,
    /// A cash account (its balance moves). Left out with no card: the only cash account.
    #[serde(default)]
    #[ts(optional)]
    pub account_id: Option<String>,
    /// A card purchase affects estimates only. The bank supplies its own figures.
    #[serde(default)]
    #[ts(optional)]
    pub card_id: Option<String>,
}

#[derive(Serialize, ts_rs::TS)]
pub struct Created {
    pub txn_id: String,
}

/// `POST /api/ingest/transactions/delete`.
#[derive(Deserialize, ts_rs::TS)]
pub struct TxnId {
    pub txn_id: String,
}

/// Everything about a hand entry that needs no database: (day, paise, payee).
fn checked(p: &CreateTxn, today: time::Date) -> Result<(time::Date, i64, Option<String>), AppError> {
    if !matches!(p.direction.as_str(), "debit" | "credit") {
        return Err(unprocessable("direction must be debit or credit"));
    }
    if !crate::rules::categories::is_category(&p.category) {
        return Err(unprocessable("unknown category"));
    }
    let amount = paise_from_text(&p.amount).and_then(positive_amount).map_err(unprocessable)?;
    let day = parse_ymd(p.occurred_on.trim()).ok_or_else(|| unprocessable("occurred_on must look like 2026-11-02"))?;
    if day > today {
        return Err(unprocessable("A transaction can't be dated in the future."));
    }
    if day < today - Duration::days(MAX_MANUAL_AGE_DAYS) {
        return Err(unprocessable("That day is too far back."));
    }
    let merchant = p.merchant.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(str::to_string);
    if merchant.as_ref().is_some_and(|m| m.chars().count() > MAX_MERCHANT_CHARS) {
        return Err(unprocessable("The payee's name is too long."));
    }
    Ok((day, amount, merchant))
}

fn given(id: &Option<String>) -> Option<&str> {
    id.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// `POST /api/ingest/transactions/create`: a cash payment or a card entry typed by hand.
pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<CreateTxn>) -> Result<Json<Created>, Refused> {
    let (day, amount, merchant) = checked(&p, state.today())?;
    let (account_id, card_id) = (given(&p.account_id), given(&p.card_id));
    if account_id.is_some() && card_id.is_some() {
        return Err(unprocessable("Give an account or a card, not both.").into());
    }
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    let account = match (account_id, card_id) {
        (Some(a), _) => match ledger::account(&mut *tx, &user_id, a).await? {
            None => return Err(not_found("Account not found").into()),
            Some(acct) if acct.takes_manual_entries() => Some(a.to_string()),
            Some(_) => return Err(unprocessable("Bank payments arrive by text or statement; add a cash one, or import the statement.").into()),
        },
        (None, Some(c)) => {
            if !ledger::owns_card(&mut *tx, &user_id, c).await? {
                return Err(not_found("Card not found").into());
            }
            None
        }
        (None, None) => Some(ledger::only_cash_account(&mut *tx, &user_id).await?.ok_or_else(|| unprocessable("Pick an account or card"))?),
    };
    let on = day.to_string();
    let row = ledger::NewManual {
        user_id: &user_id,
        occurred_on: &on,
        direction: &p.direction,
        amount_paise: amount,
        merchant: merchant.as_deref(),
        category: &p.category,
        account_id: account.as_deref(),
        card_id,
    };
    let now = state.now();
    let twin = duplicates::typed_already(&mut tx, &row).await?;
    if let Some(t) = &twin && !anyway.0 {
        let who = t.merchant.as_deref().map(|m| format!(" ({m})")).unwrap_or_default();
        let how = if t.manual { "typed by hand" } else { "from the bank" };
        let when = parse_ymd_prefix(&t.on).map(short_date).unwrap_or_default();
        let message = format!("{}{who} on {when} is already here, {how}. Adding it again would count it twice.", format_inr(amount));
        return Err(Refused::Duplicate { message, field: "amount" });
    }
    let txn_id = ledger::insert_manual(&mut tx, &row, now).await?;
    if let Some(t) = twin {
        keep_both(&mut tx, &state, &user_id, &txn_id, &[t.txn_id]).await?;
    }
    if let Some(acct) = &account {
        let at = ledger::entry_instant(day, now, state.utc_offset_minutes);
        ledger::add_hand_move(&mut tx, acct, signed(&p.direction, amount), &at, &txn_id, now).await?;
    }
    settle_after(&state, &user_id, &mut tx, day, &txn_id).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(Created { txn_id }))
}

/// `POST /api/ingest/transactions/delete`: a row typed by hand, with the balance change it made.
pub async fn delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<TxnId>) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write_settled(&state, &user_id).await?;
    let row = ledger::load_txn(&mut *tx, &user_id, &p.txn_id).await?.ok_or_else(|| not_found("Transaction not found"))?;
    if row.source != "manual" {
        return Err(unprocessable("Only a transaction typed by hand can be deleted"));
    }
    if ledger::linked_to_date(&mut *tx, &row.txn_id).await? {
        return Err(AppError(StatusCode::CONFLICT, "This payment belongs to a date. Unlink it on Kept first.".into()));
    }
    ledger::delete_manual(&mut tx, &user_id, &row.txn_id).await?;
    if let Some(day) = crate::rules::dates::parse_ymd_prefix(&row.occurred_on) {
        settle_after(&state, &user_id, &mut tx, day, &row.txn_id).await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(Done { status: true }))
}

/// After a hand entry comes or goes: the day's tap links again (S3-R8), and a balance that moved
/// may close a reserve gap (S2-R25), as `update` does.
async fn settle_after(state: &AppState, user_id: &str, tx: &mut sqlx::SqliteConnection, day: time::Date, txn_id: &str) -> Result<(), AppError> {
    tap_links::relink_days(&mut *tx, user_id, std::iter::once(day), &[txn_id.to_string()], state.today(), state.utc_offset_minutes, state.now()).await?;
    crate::db::money::settle::lower_undated_for(&mut *tx, user_id, state.today(), state.utc_offset_minutes).await?;
    Ok(())
}

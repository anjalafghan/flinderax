//! The moves ledger: "I moved the money", "it was already there", "skip this month" (the old
//! `handlers/moves.rs` and the list and tag of `handlers/transfers.rs`, same paths and bodies).
//!
//! * `POST /api/moves/record {kind, key, amount_paise, mode, from_account_id, to_account_id,
//!   idempotency_key?}` → `{move_id, status}`. A `moved` tap moves both balances now (two
//!   `balance_moves` named after it, `<move_id>:from` / `:to`), except a side whose bank row came in
//!   first: that row is linked to the tap and already moved its balance (R17).
//! * `POST /api/moves/undo {move_id}`: deletes the move and the balance moves it made (a move made
//!   from the bank's rows is refused, 422). A side a
//!   bank row has since shown keeps its money: the tap's move is handed to that row.
//! * `POST /api/moves/less {move_id}` ("I moved less", S2-R50): a tap the bank has shown part of
//!   was only that much; the tap shrinks to what the bank showed, so its unseen rest is no longer
//!   earmarked; a take back's shrinks with it and the rest is its envelope's again (S3-R32). Refused (422) while the bank has shown none of it (undo it instead) or all of it.
//!   Answers with the plan after it.
//! * `GET /api/moves/list` (each with `can_undo`), `GET /api/moves/auto` (the app's own balance
//!   changes), `GET /api/moves/transfers?days=60`, `POST /api/moves/purpose {txn_id,
//!   purpose: savings | card | none}`.
//!
//! Every POST honours `Idempotency-Key` (the auth layer's); `record` also reads the old body field.
//! After each write the goal sync runs (`db::money::settle`) in the same transaction.

use axum::{
    Extension, Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use time::Duration;

use super::{begin_write, finish_write};
use crate::{
    db::{
        ledger,
        money::{
            commitments::load_settings,
            moves::{self, AccountUnseen, AutoPosting, MoveRow, NewMove},
            settle, tap_links,
            transfer_tags::{self, Transfer},
            transfers::{self, Ctx},
        },
    },
    http::{
        auth::User,
        error::{bad_request, not_found, unprocessable, AppError},
    },
    rules::money::{account::Role, transfers::Purpose, Plan},
    state::AppState,
    time::to_rfc3339,
};

/// A retried or double-tapped identical move within this many seconds is the same move, when the
/// request carries no Idempotency-Key (a keyed one is deduplicated by its key).
const DOUBLE_TAP_SECS: i64 = 10;

#[derive(Deserialize, ts_rs::TS)]
pub struct RecordMove {
    #[ts(optional)]
    pub date_offset: Option<bool>,
    /// `card_bill` | `allocation`
    pub kind: String,
    /// card_bill: `<card_id>:<bill due date>`; allocation: the pay period's start date
    pub key: String,
    pub amount_paise: i64,
    /// `moved` (balances are adjusted) | `already_covered` | `skipped`
    pub mode: String,
    #[ts(optional)]
    pub from_account_id: Option<String>,
    #[ts(optional)]
    pub to_account_id: Option<String>,
    /// The old app's own key: sending it again answers with the first move.
    #[serde(default)]
    #[ts(optional)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct MoveId {
    pub move_id: String,
    pub status: bool,
}

#[derive(Deserialize)]
pub struct UndoMove {
    pub move_id: String,
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

fn conflict(msg: &str) -> AppError {
    AppError(StatusCode::CONFLICT, msg.into())
}

/// Runs `work` in one `BEGIN IMMEDIATE` transaction, then the goal sync, then commits.
macro_rules! write_and_settle {
    ($state:expr, $user:expr, |$tx:ident| $work:expr) => {{
        let mut tx = $state.db.begin_with("BEGIN IMMEDIATE").await?;
        let $tx: &mut SqliteConnection = &mut *tx;
        let out = $work;
        settle(&mut *tx, $user, $state.today(), $state.now(), $state.utc_offset_minutes).await?;
        tx.commit().await?;
        out
    }};
}

/// `POST /api/moves/record`.
pub async fn record(State(state): State<AppState>, Extension((user_id, _)): User, headers: HeaderMap, Json(p): Json<RecordMove>) -> Result<Json<MoveId>, AppError> {
    if !matches!(p.kind.as_str(), "card_bill" | "allocation") {
        return Err(bad_request("kind must be card_bill or allocation"));
    }
    if !matches!(p.mode.as_str(), "moved" | "already_covered" | "skipped") {
        return Err(bad_request("mode must be moved, already_covered or skipped"));
    }
    crate::validate::positive_amount(p.amount_paise).map_err(bad_request)?;
    if p.mode == "skipped" && p.kind == "card_bill" {
        return Err(bad_request("card bills can't be skipped"));
    }
    let moving = p.mode == "moved";
    if moving && (p.from_account_id.is_none() || p.to_account_id.is_none()) {
        return Err(bad_request("a move needs from_account_id and to_account_id"));
    }
    if moving && p.from_account_id == p.to_account_id {
        return Err(bad_request("from_account_id and to_account_id must be different"));
    }
    let key = p.idempotency_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if key.is_some_and(|k| k.len() > 100) {
        return Err(bad_request("idempotency_key is too long"));
    }
    // T7-R2: a request with its own Idempotency-Key is deduplicated by that key (`http/idempotency.rs`,
    // or the body key below), so two keyed moves of the same amount are two moves (the web's
    // "Already done" can be ₹X done plus ₹X skippable). Only an unkeyed request gets the double-tap guard.
    let header_key = headers.get("idempotency-key").and_then(|v| v.to_str().ok()).is_some_and(|k| !k.trim().is_empty());
    let keyed = header_key || key.is_some();
    let move_id = nanoid::nanoid!();
    let now = state.now();
    let created_at = to_rfc3339(now);
    let m = NewMove {
        move_id: &move_id,
        user_id: &user_id,
        kind: &p.kind,
        key: &p.key,
        amount_paise: p.amount_paise,
        mode: &p.mode,
        from_account_id: p.from_account_id.as_deref(),
        to_account_id: p.to_account_id.as_deref(),
        idempotency_key: key,
        created_at: &created_at,
    };
    let id = write_and_settle!(state, &user_id, |tx| {
        if p.kind == "card_bill" && !moves::card_is_theirs(tx, &user_id, p.key.split(':').next().unwrap_or_default()).await? {
            return Err(not_found("Card not found"));
        }
        for a in [m.from_account_id, m.to_account_id] {
            if !moves::account_is_theirs(tx, &user_id, a).await? {
                return Err(not_found("Account not found"));
            }
        }
        // S2-R19: money from the reserve back to the spending account is Stage 3's take-back.
        if moving && moves::account_role(tx, m.from_account_id).await? == Some(Role::Reserve) && moves::account_role(tx, m.to_account_id).await? == Some(Role::Spending) {
            return Err(AppError(StatusCode::UNPROCESSABLE_ENTITY, "Money from the reserve back to the spending account can't be recorded as a move yet".into()));
        }
        if let Some(k) = key
            && let Some((id, kind, move_key, amount, mode, from, to)) = moves::by_idempotency_key(tx, &user_id, k).await?
        {
            if kind != p.kind || move_key != p.key || amount != p.amount_paise || mode != p.mode || from != p.from_account_id || to != p.to_account_id {
                return Err(conflict("Idempotency key was already used for a different move"));
            }
            return Ok(Json(MoveId { move_id: id, status: true }));
        }
        if !keyed {
            let since = to_rfc3339(now - Duration::seconds(DOUBLE_TAP_SECS));
            if let Some(id) = moves::recent_same(tx, &m, &since).await? {
                return Ok(Json(MoveId { move_id: id, status: true }));
            }
        }
        if p.date_offset == Some(true) {
            let input =
                crate::db::money::load_input(tx, &user_id, state.today(), state.utc_offset_minutes)
                    .await?;
            let plan = crate::rules::money::plan(&input);
            let available = plan
                .date_transfer
                .as_ref()
                .map_or(0, |n| n.keep_for_cards_paise);
            let live = plan
                .actions
                .iter()
                .filter_map(|a| a.ledger.as_ref())
                .find(|l| l.kind == "card_bill");
            let matches = live.is_some_and(|l| {
                let first = l
                    .parts
                    .first()
                    .map_or(l.amount_paise, |part| part.amount_paise);
                l.key == p.key
                    && p.amount_paise == available.min(first)
                    && l.from_account_id == p.from_account_id
                    && l.to_account_id == p.to_account_id
            });
            if p.mode != "already_covered" || p.kind != "card_bill" || !matches {
                return Err(conflict(
                    "The card or Dates amount changed. Refresh before confirming.",
                ));
            }
        }
        if moving {
            // The tap moves both balances now; whatever the bank has already shown takes its place.
            tap_links::record_tap(tx, &m, None, state.today(), state.utc_offset_minutes, now).await?;
        } else {
            moves::insert_move(tx, &m).await?;
        }
        move_id.clone()
    });
    Ok(Json(MoveId { move_id: id, status: true }))
}

/// `POST /api/moves/undo`.
pub async fn undo(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<UndoMove>) -> Result<Json<Done>, AppError> {
    let now = state.now();
    write_and_settle!(state, &user_id, |tx| {
        // A move joy made from the bank's own rows is not the person's to undo (M1): saying what
        // the credit was for (`/api/moves/purpose`) is how it changes.
        if moves::move_source(tx, &user_id, &p.move_id).await?.as_deref() == Some("bank") {
            return Err(unprocessable("This move was made from the bank's own rows: say what the money was for instead"));
        }
        let seen = moves::rows_of_tap(tx, &user_id, &p.move_id).await?;
        let day = tap_links::tap_day(tx, &p.move_id, state.utc_offset_minutes).await?;
        let row = moves::delete_move(tx, &user_id, &p.move_id).await?.ok_or_else(|| not_found("Move not found"))?;
        // A move joy made from the bank's own rows never touched the balances.
        if row.mode == "moved" && row.source == "tap" {
            let sides = [
                (row.from_account_id.as_deref(), -row.amount_paise, row.from_txn_id.as_deref(), "from"),
                (row.to_account_id.as_deref(), row.amount_paise, row.to_txn_id.as_deref(), "to"),
            ];
            for (account, signed, seen, side) in sides {
                let Some(account) = account else { continue };
                // The tap's own move stands only for what the bank has not shown (the rows it
                // showed keep their own moves): it goes.
                // So do the moves it handed to statement rows (`<tap>:<side>:<txn>`).
                for (id, _) in ledger::moves_named(tx, &format!("{}:{side}:", p.move_id)).await? {
                    ledger::remove_move(tx, &id).await?;
                }
                if !ledger::remove_move(tx, &format!("{}:{side}", p.move_id)).await? && seen.is_none() {
                    // A tap carried over from the old app: its money is in the base it came with,
                    // so it is taken back as of when it was tapped.
                    ledger::add_move(tx, account, -signed, &row.created_at, None, now).await?;
                }
            }
        }
        // The links around it are worked out again (S3-R6): the rows it had taken go to the other
        // taps or are their own again (a transfer joy had split gets its split back).
        if let Some(day) = day {
            let mut ctx = Ctx::load(tx, &user_id, state.today(), state.utc_offset_minutes).await?;
            tap_links::relink(tx, &mut ctx, &user_id, day, day, &seen, now).await?;
        }
    });
    Ok(Json(Done { status: true }))
}

/// `POST /api/moves/less`.
pub async fn less(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<UndoMove>) -> Result<Json<Plan>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let amount = moves::open_tap(&mut tx, &user_id, &p.move_id).await?.ok_or_else(|| not_found("Move not found"))?;
    let (from, to) = transfers::seen_of(&mut tx, &p.move_id).await?;
    let seen = from.max(to);
    if seen <= 0 {
        return Err(unprocessable("The bank hasn't shown any of this move yet: undo it instead"));
    }
    if seen >= amount {
        return Err(unprocessable("The bank has shown all of this move"));
    }
    moves::set_amount(&mut tx, &p.move_id, seen).await?;
    crate::db::money::wants::shrink_to_moved(&mut tx, &user_id, &p.move_id, seen).await?;
    if let Some(day) = tap_links::tap_day(&mut tx, &p.move_id, state.utc_offset_minutes).await? {
        let mut ctx = Ctx::load(&mut tx, &user_id, state.today(), state.utc_offset_minutes).await?;
        tap_links::relink(&mut tx, &mut ctx, &user_id, day, day, &[], state.now()).await?;
    }
    Ok(Json(finish_write(&state, &user_id, tx).await?))
}

/// `GET /api/moves/list`: the latest 50 moves.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<MoveRow>>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(moves::list_moves(&mut conn, &user_id).await?))
}

/// `GET /api/moves/unseen`: each account's "I moved" money the bank has not shown yet, added up on
/// the server (the web only shows it).
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct UnseenOut {
    pub accounts: Vec<AccountUnseen>,
}

pub async fn unseen(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<UnseenOut>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(UnseenOut { accounts: moves::unseen_by_account(&mut conn, &user_id).await? }))
}

/// The app's own balance changes, and whether it still makes them (Pay and settings).
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct AutoPostingsOut {
    pub enabled: bool,
    pub items: Vec<AutoPosting>,
}

/// `GET /api/moves/auto`: the latest 20 balance changes the app made by itself (pay and fixed
/// payments on their dates).
pub async fn auto(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<AutoPostingsOut>, AppError> {
    let mut conn = state.db.acquire().await?;
    let enabled = load_settings(&mut conn, &user_id).await?.auto_post;
    Ok(Json(AutoPostingsOut { enabled, items: moves::list_auto_postings(&mut conn, &user_id).await? }))
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub days: Option<i64>,
}

/// `GET /api/moves/transfers?days=60`: credits into the reserve and what each was for.
pub async fn transfers(State(state): State<AppState>, Extension((user_id, _)): User, Query(q): Query<ListQuery>) -> Result<Json<Vec<Transfer>>, AppError> {
    let since = state.today() - Duration::days(q.days.unwrap_or(60).clamp(1, 400));
    let mut conn = state.db.acquire().await?;
    Ok(Json(transfer_tags::load_transfers(&mut conn, &user_id, since, None).await?))
}

#[derive(Deserialize)]
pub struct SetPurpose {
    pub txn_id: String,
    /// `savings` | `card` | `none` (not a transfer of mine)
    pub purpose: String,
}

/// `POST /api/moves/purpose`: what a credit into the reserve was for.
pub async fn purpose(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SetPurpose>) -> Result<Json<Transfer>, AppError> {
    let purpose = match p.purpose.as_str() {
        "none" => None,
        other => Some(Purpose::parse(other).ok_or_else(|| bad_request("purpose must be savings, card or none"))?),
    };
    let (today, now) = (state.today(), state.now());
    write_and_settle!(state, &user_id, |tx| {
        let mut ctx = Ctx::load(tx, &user_id, today, state.utc_offset_minutes).await?;
        if !transfer_tags::set_purpose(tx, &mut ctx, &user_id, &p.txn_id, purpose, now).await? {
            return Err(bad_request("only a credit into the reserve account can be tagged"));
        }
        // The taps around it may take other rows now (a credit ruled out is nobody's).
        if let Some(row) = transfers::load_row(tx, &user_id, &p.txn_id).await? {
            tap_links::relink(tx, &mut ctx, &user_id, row.on, row.on, &[], now).await?;
        }
    });
    let mut conn = state.db.acquire().await?;
    let mut list = transfer_tags::load_transfers(&mut conn, &user_id, time::Date::MIN, Some(&p.txn_id)).await?;
    list.pop().map(Json).ok_or_else(|| bad_request("transfer not found"))
}

#[derive(Deserialize)]
pub struct Cover {
    offer: crate::rules::money::daily::ReserveOffer,
    amount: Option<String>,
}

/// Assign money already in the paying reserve. This neither pays the card nor
/// moves a balance, and the regular move history can undo it.
pub async fn cover(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<Cover>) -> Result<Json<MoveId>, AppError> {
    let (mut tx, plan) = begin_write(&state, &user_id).await?;
    let Some(offer) = plan.daily.as_ref().and_then(|d| d.offer.as_ref()).filter(|o| **o == body.offer) else {
        return Err(conflict("The bill or available money changed. Refresh to see what is still needed."));
    };
    let amount = match body.amount {
        Some(text) => crate::validate::paise_from_text(&text).map_err(bad_request)?,
        None => offer.max_paise,
    };
    if amount <= 0 || amount > offer.max_paise {
        return Err(bad_request("Enter a positive amount up to the suggested amount."));
    }
    let id = nanoid::nanoid!();
    moves::insert_move(&mut tx, &NewMove {
        move_id: &id,
        user_id: &user_id,
        kind: "card_bill",
        key: &offer.key,
        amount_paise: amount,
        mode: "already_covered",
        from_account_id: None,
        to_account_id: Some(&offer.account_id),
        idempotency_key: None,
        created_at: &to_rfc3339(state.now()),
    }).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(MoveId { move_id: id, status: true }))
}

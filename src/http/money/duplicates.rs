//! The same thing entered twice (`rules::money::duplicates`, ruling 2026-12-22-duplicates).
//!
//! - [`guard`]: every form that adds or renames something the plan counts asks here first. A clash is
//!   a 422 with `code: "duplicate"` naming the record already there; the same request with the header
//!   `X-Add-Anyway: 1` ("Add anyway") saves it and remembers that both are real.
//! - `GET /api/money/duplicates`: the pairs already here (a bank text can add an EMI, an import a row).
//! - `POST /api/money/duplicates/answer`: both are real, or remove the extra bank row.

use axum::{
    extract::{FromRequestParts, State},
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use super::{begin_write, finish_write};
use crate::{
    db::{ledger, money::duplicates as db},
    http::{auth::User, error::{not_found, AppError}},
    rules::{
        dates::month_key_of,
        money::{
            duplicates::{clashes, pair_key, pairs, refusal, Record, RecordKind},
            how::format_inr,
        },
    },
    state::AppState,
};

/// "Add anyway": the person has seen what it looks like and says both are real.
#[derive(Debug, Clone, Copy, Default)]
pub struct Anyway(pub bool);

impl<S: Send + Sync> FromRequestParts<S> for Anyway {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Anyway(parts.headers.get("x-add-anyway").is_some_and(|v| v == "1")))
    }
}

/// Why a save was refused: any other error, or a duplicate (its message, and the input it is about).
pub enum Refused {
    App(AppError),
    Duplicate { message: String, field: &'static str },
}

impl From<AppError> for Refused {
    fn from(e: AppError) -> Self {
        Refused::App(e)
    }
}

impl From<sqlx::Error> for Refused {
    fn from(e: sqlx::Error) -> Self {
        Refused::App(e.into())
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        match self {
            Refused::App(e) => e.into_response(),
            Refused::Duplicate { message, field } => {
                (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({ "code": "duplicate", "message": message, "field": field }))).into_response()
            }
        }
    }
}

/// The ids `new` clashes with, refused unless `anyway`. An edit is compared with the record as it
/// is stored: only what the edit itself makes alike counts.
pub async fn check(conn: &mut SqliteConnection, state: &AppState, user_id: &str, new: &Record, anyway: Anyway, field: &'static str) -> Result<Vec<String>, Refused> {
    let all = db::records(conn, user_id, &month_key_of(state.today())).await?;
    let both_real = db::both_real(conn, user_id).await?;
    let old = all.iter().find(|r| r.kind == new.kind && r.id == new.id);
    let found = clashes(new, old, &all, &both_real);
    match found.first() {
        Some(first) if !anyway.0 => Err(Refused::Duplicate { message: refusal(first), field }),
        _ => Ok(found.iter().map(|r| r.id.clone()).collect()),
    }
}

/// [`check`], remembering "both are real" when it is added anyway.
pub async fn guard(conn: &mut SqliteConnection, state: &AppState, user_id: &str, new: &Record, anyway: Anyway, field: &'static str) -> Result<(), Refused> {
    let ids = check(conn, state, user_id, new, anyway, field).await?;
    keep_both(conn, state, user_id, &new.id, &ids).await?;
    Ok(())
}

pub async fn keep_both(conn: &mut SqliteConnection, state: &AppState, user_id: &str, id: &str, others: &[String]) -> sqlx::Result<()> {
    for other in others {
        db::say_both_real(conn, user_id, &pair_key(id, other), state.now()).await?;
    }
    Ok(())
}

/// One of the two, and where it is changed.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct DuplicateSide {
    pub name: String,
    pub detail: String,
    pub to: String,
}

/// Two records that look like one thing entered twice.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct DuplicatePair {
    pub key: String,
    pub kind: RecordKind,
    pub text: String,
    pub sides: Vec<DuplicateSide>,
    /// "Remove the one on 1 Oct": joy can take the extra bank row out itself. None: it is changed on
    /// its own page.
    pub remove: Option<String>,
}

fn side(r: &Record) -> DuplicateSide {
    let (detail, to) = match (r.kind, &r.emi_on) {
        (RecordKind::Payment, Some(card)) => (format!("EMI on {card}, {} a month", format_inr(r.amount)), "/money/cards"),
        (RecordKind::Payment, None) => (format!("Fixed payment, {}", format_inr(r.amount)), "/money/fixed"),
        (RecordKind::Goal, _) => (format!("Goal, {}", format_inr(r.amount)), "/money/goals"),
        (RecordKind::Account, _) => (r.digits.as_ref().map_or("Account".into(), |d| format!("Account ending {d}")), "/money/accounts"),
        (RecordKind::Card, _) => (r.digits.as_ref().map_or("Card".into(), |d| format!("Card ending {d}")), "/money/cards"),
        (RecordKind::Income, _) => (format!("Income, {}", format_inr(r.amount)), "/money/plan"),
        (RecordKind::Transaction, _) => (format_inr(r.amount), "/money/transactions"),
    };
    DuplicateSide { name: r.name.clone(), detail, to: to.into() }
}

/// "1 Oct", or "31 Dec 2025" for a year that is not this one.
fn day(on: &str, today: time::Date) -> String {
    let Some(d) = crate::rules::dates::parse_ymd_prefix(on) else { return on.to_string() };
    let short = crate::rules::money::calendar::short_date(d);
    if d.year() == today.year() { short } else { format!("{short} {}", d.year()) }
}

fn txn_side(t: &db::TxnRow, today: time::Date) -> DuplicateSide {
    let how = if t.manual { "typed by hand" } else { "from the bank" };
    DuplicateSide {
        name: t.merchant.clone().unwrap_or_else(|| "A payment".into()),
        detail: format!("{} on {}, {}, {how}", format_inr(t.amount_paise), day(&t.on, today), t.place),
        to: "/money/transactions".into(),
    }
}

/// Every pair that looks entered twice.
pub async fn found(conn: &mut SqliteConnection, state: &AppState, user_id: &str) -> sqlx::Result<Vec<DuplicatePair>> {
    let both_real = db::both_real(conn, user_id).await?;
    let all = db::records(conn, user_id, &month_key_of(state.today())).await?;
    let mut out: Vec<DuplicatePair> = pairs(&all, &both_real)
        .into_iter()
        .map(|(a, b)| DuplicatePair {
            key: pair_key(&a.id, &b.id),
            kind: a.kind,
            text: if a.name.eq_ignore_ascii_case(&b.name) { format!("“{}” is here twice", a.name) } else { format!("“{}” and “{}” look like one thing", a.name, b.name) },
            sides: vec![side(a), side(b)],
            remove: None,
        })
        .collect();
    for (a, b) in db::txn_pairs(conn, user_id).await? {
        let key = db::key_of(&a, &b);
        if both_real.contains(&key) {
            continue;
        }
        let which = |t: &db::TxnRow| if t.manual { "Remove the one typed by hand".to_string() } else { format!("Remove the one on {}", day(&t.on, state.today())) };
        out.push(DuplicatePair {
            key,
            kind: RecordKind::Transaction,
            text: format!("{} looks recorded twice", format_inr(a.amount_paise)),
            remove: db::extra(&a, &b).map(which),
            sides: vec![txn_side(&a, state.today()), txn_side(&b, state.today())],
        });
    }
    Ok(out)
}

/// `GET /api/money/duplicates`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<DuplicatePair>>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(found(&mut conn, &state, &user_id).await?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateChoice {
    BothReal,
    Remove,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct DuplicateAnswer {
    pub key: String,
    pub choice: DuplicateChoice,
}

/// `POST /api/money/duplicates/answer`: only a pair on the list now can be answered.
pub async fn answer(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<DuplicateAnswer>) -> Result<Json<Vec<DuplicatePair>>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let gone = || not_found("That pair isn't on the list any more");
    match p.choice {
        DuplicateChoice::BothReal => {
            if !found(&mut tx, &state, &user_id).await?.iter().any(|d| d.key == p.key) {
                return Err(gone());
            }
            db::say_both_real(&mut tx, &user_id, &p.key, state.now()).await?;
        }
        DuplicateChoice::Remove => {
            let (a, b) = db::txn_pairs(&mut tx, &user_id).await?.into_iter().find(|(a, b)| db::key_of(a, b) == p.key).ok_or_else(gone)?;
            let extra = db::extra(&a, &b).ok_or_else(|| AppError(StatusCode::CONFLICT, "Both are used elsewhere (a date, a move or an answer). Undo one of those first.".into()))?;
            ledger::delete_manual(&mut tx, &user_id, &extra.txn_id).await?;
        }
    }
    finish_write(&state, &user_id, tx).await?;
    let mut conn = state.db.acquire().await?;
    Ok(Json(found(&mut conn, &state, &user_id).await?))
}

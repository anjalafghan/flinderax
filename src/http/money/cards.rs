//! Cards (the old `handlers/{card,card_cycle}.rs`, same paths and bodies; PF10 keeps every path the
//! old web or MCP calls).
//!
//! * `POST /api/card/{create,update,delete}`, `GET /api/card/get_all_cards`, `POST /api/card/get_card`.
//! * `POST /api/card/snapshot`: the bank app's four numbers (a `card_snapshots` row, `created_at`
//!   from the app's clock), typed in rupees and read by `validate::paise_from_text` (F-I5), or the
//!   old integer paise. `POST /api/card/breakdown` → the plan's `CardOut` plus the EMIs and
//!   pending charges behind it.
//! * `POST /api/card/emi/{create,update,delete}`, `POST /api/card/pending/{create,clear}`.
//! * `POST /api/card/{history,reset,delete_transaction}`: the old card page's history. The old app
//!   kept it in `card_events`, a mirror of each snapshot's outstanding; those wait for Stage 5 (P11),
//!   so the history here is the snapshots themselves: an entry's id is its snapshot's, reset forgets
//!   every snapshot (as the old reset did), and deleting an entry deletes that snapshot (never the
//!   only one, the starting one or this period's base, S2-R34). `last_total_due_paise` /
//!   `last_delta_paise` are the latest snapshot's outstanding less the payments since it, not the plan's card money.
//!
//! Every write runs in one `BEGIN IMMEDIATE` transaction that ends with a settle (so the S2-R25
//! ratchet runs when card money changes), and honours `Idempotency-Key` (the auth layer's). Values
//! that can't be used answer 422 (S2-R27); someone else's card is 404; a pay-from account that isn't
//! theirs is 400.

use axum::{
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};

use super::{begin_write, duplicates::{check, guard, keep_both, Anyway, Refused}, finish_write, plan::IdOut};
use crate::{
    rules::money::duplicates::{Record, RecordKind},
    db::money::{
        card_art,
        cards::{self as db, CardWrite, EmiRow, EmiWrite, PendingRow, SnapshotDeleted},
        moves::{account_is_theirs, card_is_theirs},
        open_plan,
    },
    http::{
        auth::User,
        error::{bad_request, invalid_field, not_found, unprocessable, AppError},
    },
    rules::{dates::{month_index, month_key_of}, money::cash::CardOut},
    state::AppState,
    time::to_rfc3339,
    validate,
};

const CARD_NOT_FOUND: &str = "Card not found or you don't have permission to modify it";

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardId {
    pub card_id: String,
    pub status: bool,
}

#[derive(Debug, Serialize)]
pub struct Done {
    pub status: bool,
}

const DONE: Json<Done> = Json(Done { status: true });

/// A card colour as one 0xRRGGBB integer.
fn pack(c: (u8, u8, u8)) -> i64 {
    (i64::from(c.0) << 16) | (i64::from(c.1) << 8) | i64::from(c.2)
}

fn unpack(c: i64) -> (u8, u8, u8) {
    (((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8)
}

/// `POST /api/card/create` and `/update`. The limit comes as typed in rupees (`credit_limit`, read
/// by `validate::paise_from_text`; blank is not given) or as the old integer paise, never both.
#[derive(Deserialize, ts_rs::TS)]
pub struct CardPayload {
    /// Required for update.
    #[ts(optional)]
    pub card_id: Option<String>,
    pub card_name: String,
    pub card_bank: String,
    #[ts(type = "[number, number, number]")]
    pub card_primary_color: (u8, u8, u8),
    #[ts(type = "[number, number, number]")]
    pub card_secondary_color: (u8, u8, u8),
    #[ts(optional)]
    pub last_4_digits: Option<String>,
    #[ts(optional)]
    pub statement_day: Option<i64>,
    #[ts(optional)]
    pub due_day: Option<i64>,
    #[ts(optional)]
    pub credit_limit_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub credit_limit: Option<String>,
    #[ts(optional)]
    pub pay_from_account_id: Option<String>,
}

impl CardPayload {
    /// The old checks (each a 422), and the row to write.
    fn checked(&self) -> Result<CardWrite<'_>, AppError> {
        if self.card_name.trim().is_empty() {
            return Err(unprocessable("Give the card a name"));
        }
        for (field, day) in [("statement_day", self.statement_day), ("due_day", self.due_day)] {
            if day.is_some_and(|d| !(1..=31).contains(&d)) {
                return Err(unprocessable(format!("{field} must be between 1 and 31")));
            }
        }
        let typed = self.credit_limit.as_deref().map(str::trim);
        let credit_limit_paise = match (self.credit_limit_paise, typed) {
            (Some(_), Some(_)) => return Err(unprocessable("Give the credit limit once: credit_limit or credit_limit_paise")),
            (_, Some("")) => None,
            (paise, None) => paise,
            (None, Some(text)) => Some(validate::paise_from_text(text).map_err(|e| unprocessable(format!("The credit limit: {e}")))?),
        };
        if let Some(limit) = credit_limit_paise {
            validate::non_negative_amount(limit).map_err(|e| unprocessable(format!("The credit limit: {e}")))?;
        }
        Ok(CardWrite {
            card_name: self.card_name.trim(),
            card_bank: self.card_bank.trim(),
            primary: pack(self.card_primary_color),
            secondary: pack(self.card_secondary_color),
            last_4_digits: self.last_4_digits.as_deref().map(str::trim).filter(|d| !d.is_empty()),
            statement_day: self.statement_day,
            due_day: self.due_day,
            credit_limit_paise,
            pay_from_account_id: self.pay_from_account_id.as_deref().filter(|a| !a.is_empty()),
        })
    }
}

/// A card as the duplicate rule sees it.
fn card_record(id: &str, c: &CardWrite<'_>) -> Record {
    Record { digits: c.last_4_digits.map(str::to_string), ..Record::new(RecordKind::Card, id, c.card_name, 0) }
}

/// An EMI as the duplicate rule sees it: the fixed payment it becomes.
async fn emi_record(tx: &mut sqlx::SqliteConnection, id: &str, card_id: Option<&str>, e: &EmiWrite<'_>, today: time::Date) -> sqlx::Result<Record> {
    let card = match card_id {
        Some(card) => sqlx::query_scalar("SELECT card_name FROM cards WHERE card_id = ?").bind(card).fetch_optional(tx).await?,
        None => crate::db::money::commitments::emi_card(tx, id).await?,
    };
    let first = month_index(today);
    let months = (Some(first), Some(first + i32::try_from(e.months_left).unwrap_or(0) - 1));
    Ok(Record { months, emi_on: Some(card.unwrap_or_default()), ..Record::new(RecordKind::Payment, id, e.label, e.monthly_paise) })
}

/// `POST /api/card/create`.
pub async fn create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<CardPayload>) -> Result<Json<CardId>, Refused> {
    let c = p.checked()?;
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !account_is_theirs(&mut tx, &user_id, c.pay_from_account_id).await? {
        return Err(bad_request("That account isn't one of yours").into());
    }
    let card_id = nanoid::nanoid!();
    guard(&mut tx, &state, &user_id, &card_record(&card_id, &c), anyway, "card_name").await?;
    db::insert_card(&mut tx, &user_id, &card_id, &c, &to_rfc3339(state.now())).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(CardId { card_id, status: true }))
}

/// `POST /api/card/update`: someone else's card is 404 before the account is looked at.
pub async fn update(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<CardPayload>) -> Result<Json<CardId>, Refused> {
    let card_id = p.card_id.clone().ok_or_else(|| unprocessable("card_id is required"))?;
    let c = p.checked()?;
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &card_id).await? {
        return Err(not_found(CARD_NOT_FOUND).into());
    }
    if !account_is_theirs(&mut tx, &user_id, c.pay_from_account_id).await? {
        return Err(bad_request("That account isn't one of yours").into());
    }
    guard(&mut tx, &state, &user_id, &card_record(&card_id, &c), anyway, "card_name").await?;
    db::update_card(&mut tx, &user_id, &card_id, &c).await?;
    // The payments the card pays are paid from its pay-from account (m3). Left out, the card keeps
    // its account (`update_card`), and so do they.
    if let Some(pay_from) = c.pay_from_account_id {
        crate::db::money::commitments::follow_card_pay_from(&mut tx, &user_id, &card_id, Some(pay_from)).await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(CardId { card_id, status: true }))
}

#[derive(Deserialize)]
pub struct CardRef {
    pub card_id: String,
}

/// `POST /api/card/delete`: its snapshots, EMIs and pending charges go with it. Refused (422, saying
/// what to do first) while it pays a running payment, has an EMI running past this month, has a bill
/// unpaid or holds card money for a purchase not billed yet.
pub async fn delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CardRef>) -> Result<Json<CardId>, AppError> {
    let (mut tx, settled) = super::begin_write_settled(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    // A card still in use stays (batch A fix round 1, I3): the payments it pays would lose their
    // payer, and an unpaid bill or held card money would vanish from the plan.
    let month = month_key_of(state.today());
    let paying = db::payments_paid_by(&mut tx, &user_id, &p.card_id, &month).await?;
    if !paying.is_empty() {
        let names = paying.join(", ");
        let verb = if paying.len() == 1 { "is" } else { "are" };
        return Err(unprocessable(format!("{names} {verb} paid by this card. End those payments or move them to another card or account first.")));
    }
    // Nor while one of its EMIs runs past this month (S6-T13): deleting the card would end it with
    // instalments the bank still bills. This month's own instalment may be its last.
    let mut running: Vec<String> = db::emi_rows(&mut tx, &user_id, &p.card_id, state.today()).await?.into_iter().filter(|e| e.months_left > 1).map(|e| e.label).collect();
    if !running.is_empty() {
        running.sort();
        let (verb, them) = if running.len() == 1 { ("has", "it") } else { ("have", "them") };
        return Err(unprocessable(format!("{} {verb} instalments left on this card. End {them} first (on the card or on the payments list).", running.join(", "))));
    }
    if let Some(c) = settled.input.cards.iter().find(|c| c.card_id == p.card_id) {
        if c.due_now > 0 {
            return Err(unprocessable(format!("This card has a bill of ₹{} not paid yet. Pay it first.", validate::plain_rupees(c.due_now))));
        }
        let billed_to = c.statement_date.or(c.last_updated);
        let held: i64 = c.bought.iter().filter(|(on, _)| billed_to.is_none_or(|b| *on > b)).map(|(_, paise)| paise).sum();
        if held > 0 {
            return Err(unprocessable(format!("This card holds ₹{} for a purchase its next bill will carry. Delete it once that bill is paid.", validate::plain_rupees(held))));
        }
    }
    // Its EMIs end in the plan first (their card is about to go, S6-R1).
    crate::db::money::commitments::end_card_emis_of(&mut tx, &user_id, &p.card_id, &month).await?;
    if !db::delete_card(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    let used = card_art::files(&mut tx).await?;
    finish_write(&state, &user_id, tx).await?;
    crate::card_art::sweep(&crate::card_art::folder(&state.photos_dir), &used);
    Ok(Json(CardId { card_id: p.card_id, status: true }))
}

/// One card in the list: colours packed 0xRRGGBB, the latest outstanding and its change.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardListItem {
    pub card_id: String,
    pub card_name: String,
    pub card_bank: String,
    pub card_primary_color: i64,
    pub card_secondary_color: i64,
    pub last_total_due_paise: i64,
    pub last_delta_paise: i64,
    pub last_4_digits: Option<String>,
    /// So the list can show the limit used without a read per card.
    pub credit_limit_paise: Option<i64>,
    /// Its 3D pictures, when some were made.
    pub art: Option<CardArt>,
}

/// A card's 3D pictures (`tools/keepsakes3d`): `still` is all a page loads; `pack` holds the frames of
/// picking it up (`moment`) and of one whole turn (`turn`), fetched when it is touched.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardArt {
    pub name: String,
    pub width: i64,
    pub height: i64,
    pub moment: i64,
    pub turn: i64,
    pub still: String,
    pub pack: String,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardList {
    pub cards: Vec<CardListItem>,
    /// What is due across every card: each card's latest outstanding added up.
    pub total_due_paise: i64,
}

/// `GET /api/card/get_all_cards`.
pub async fn list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<CardList>, AppError> {
    let mut conn = state.db.acquire().await?;
    let mut art = card_art::of_user(&mut conn, &user_id).await?;
    let cards: Vec<CardListItem> = db::card_rows(&mut conn, &user_id, None, state.utc_offset_minutes)
        .await?
        .into_iter()
        .map(|c| CardListItem {
            art: art.remove(&c.card_id).map(|a| {
                let link = |ending: &str| format!("/api/card/art/{}/{}.{ending}", a.card_id, a.file);
                CardArt { still: link("webp"), pack: link("pack"), name: a.name, width: a.width, height: a.height, moment: a.moment, turn: a.turn }
            }),
            card_id: c.card_id,
            card_name: c.card_name,
            card_bank: c.card_bank,
            card_primary_color: c.card_primary_color,
            card_secondary_color: c.card_secondary_color,
            last_total_due_paise: c.last_total_due_paise,
            last_delta_paise: c.last_delta_paise,
            last_4_digits: c.last_4_digits,
            credit_limit_paise: c.credit_limit_paise,
        })
        .collect();
    let total_due_paise = cards.iter().map(|c| c.last_total_due_paise).fold(0i64, i64::saturating_add);
    Ok(Json(CardList { cards, total_due_paise }))
}

/// `GET /api/card/art/{card_id}/{file}`: one of a card's pictures, for its owner only. A new version has
/// a new name, so the browser may keep it.
pub async fn art(State(state): State<AppState>, Extension((user_id, _)): User, Path((card_id, file)): Path<(String, String)>) -> Result<Response, AppError> {
    let missing = || not_found("No such picture");
    let (stem, kind) = match file.rsplit_once('.') {
        Some((stem, "webp")) => (stem, "image/webp"),
        Some((stem, "pack")) => (stem, "application/octet-stream"),
        _ => return Err(missing()),
    };
    let mut conn = state.db.acquire().await?;
    if !card_art::is_theirs(&mut conn, &user_id, &card_id, stem).await? {
        return Err(missing());
    }
    drop(conn);
    let bytes = tokio::fs::read(crate::card_art::folder(&state.photos_dir).join(&file)).await.map_err(|_| missing())?;
    Ok(([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], bytes).into_response())
}

/// One card for its page and edit form: colours as `[r, g, b]`.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardDetail {
    pub card_id: String,
    pub card_name: String,
    pub card_bank: String,
    #[ts(type = "[number, number, number]")]
    pub card_primary_color: (u8, u8, u8),
    #[ts(type = "[number, number, number]")]
    pub card_secondary_color: (u8, u8, u8),
    pub last_4_digits: Option<String>,
    pub last_total_due_paise: i64,
    pub last_delta_paise: i64,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
    pub credit_limit_paise: Option<i64>,
    pub pay_from_account_id: Option<String>,
}

/// `POST /api/card/get_card`.
pub async fn get_card(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CardRef>) -> Result<Json<CardDetail>, AppError> {
    let mut conn = state.db.acquire().await?;
    let c = db::card_rows(&mut conn, &user_id, Some(&p.card_id), state.utc_offset_minutes).await?.into_iter().next().ok_or_else(|| not_found("Card not found or you don't have permission to view it"))?;
    Ok(Json(CardDetail {
        card_id: c.card_id,
        card_name: c.card_name,
        card_bank: c.card_bank,
        card_primary_color: unpack(c.card_primary_color),
        card_secondary_color: unpack(c.card_secondary_color),
        last_4_digits: c.last_4_digits,
        last_total_due_paise: c.last_total_due_paise,
        last_delta_paise: c.last_delta_paise,
        statement_day: c.statement_day,
        due_day: c.due_day,
        credit_limit_paise: c.credit_limit_paise,
        pay_from_account_id: c.pay_from_account_id,
    }))
}

/// The bank app's figures: as typed in rupees (`total_due`, `outstanding`, `unbilled_spent`,
/// `unbilled_credit`, through `validate::paise_from_text`; F-I5), or the old body's integer paise
/// (S2-R32). One figure sent both ways is a 422; a blank text counts as not given.
#[derive(Deserialize, ts_rs::TS)]
pub struct SnapshotPayload {
    pub card_id: String,
    #[serde(default)]
    #[ts(optional)]
    pub total_due: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub outstanding: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub unbilled_spent: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub unbilled_credit: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub total_due_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub outstanding_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub unbilled_spent_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub unbilled_credit_paise: Option<i64>,
    /// For a card's first snapshot: true (default) = owed before tracking began, not new spending.
    #[serde(default)]
    #[ts(optional)]
    pub starting_balance: Option<bool>,
}

/// One figure of a snapshot: the typed text or the old paise, never both (a 422). A refusal names
/// the figure by its form label and `field` either way. `Ok(None)` when neither is given, or the
/// text is blank.
fn snapshot_figure(field: &str, label: &str, text: Option<&str>, paise: Option<i64>) -> Result<Option<i64>, Response> {
    let refused = |msg: &str| invalid_field(field, format!("{label}: {msg}"));
    match (text.map(str::trim).filter(|t| !t.is_empty()), paise) {
        (Some(_), Some(_)) => Err(refused("send the amount as text or paise, not both.")),
        (Some(t), None) => validate::paise_from_text(t).map(Some).map_err(|msg| refused(&msg)),
        (None, Some(p)) => validate::non_negative_amount(p).map(Some).map_err(|msg| refused(&msg)),
        (None, None) => Ok(None),
    }
}

impl SnapshotPayload {
    /// (total due, outstanding, unbilled spent, unbilled credit) in paise, or the 422 to answer.
    fn figures(&self) -> Result<(i64, i64, Option<i64>, Option<i64>), Response> {
        let total_due = snapshot_figure("total_due", "Statement due", self.total_due.as_deref(), self.total_due_paise)?.ok_or_else(|| invalid_field("total_due", "Type the statement due."))?;
        let outstanding = snapshot_figure("outstanding", "Outstanding", self.outstanding.as_deref(), self.outstanding_paise)?.ok_or_else(|| invalid_field("outstanding", "Type the outstanding."))?;
        let spent = snapshot_figure("unbilled_spent", "Spent, not yet billed", self.unbilled_spent.as_deref(), self.unbilled_spent_paise)?;
        let credit = snapshot_figure("unbilled_credit", "Credits, not yet billed", self.unbilled_credit.as_deref(), self.unbilled_credit_paise)?;
        Ok((total_due, outstanding, spent, credit))
    }
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct SnapshotOut {
    pub snapshot_id: String,
    /// The history entry's id: the snapshot's own (the old app's `card_events` mirror is gone).
    pub transaction_id: String,
    pub status: bool,
}

/// `POST /api/card/snapshot`: the bank app's four numbers for a card.
pub async fn snapshot(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SnapshotPayload>) -> Result<Response, AppError> {
    let (total_due, outstanding, spent, credit) = match p.figures() {
        Ok(f) => f,
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    let id = db::insert_snapshot(&mut tx, &p.card_id, total_due, outstanding, spent, credit, p.starting_balance, &to_rfc3339(state.now())).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(SnapshotOut { transaction_id: id.clone(), snapshot_id: id, status: true }).into_response())
}

/// A card's bills as the plan has them, and what is behind them.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct CardBreakdownOut {
    #[serde(flatten)]
    #[ts(flatten)]
    pub card: CardOut,
    /// The old breakdown's name for the card.
    pub card_name: String,
    #[ts(type = "string | null")]
    pub next_statement_date: Option<time::Date>,
    pub loan_not_due_paise: i64,
    /// Bank-reported unbilled spent less unbilled credit, when the snapshot has them.
    pub unbilled_net_paise: Option<i64>,
    /// When the snapshot behind these numbers was entered (`…Z`).
    pub snapshot_at: Option<String>,
    pub emis: Vec<EmiRow>,
    pub pending_charges: Vec<PendingRow>,
    /// The stale pending charges, which the estimate leaves out.
    pub stale_pending_paise: i64,
    /// Payments since the figures were read, already off what is owed.
    pub payments: Vec<db::TakenOff>,
}

/// `POST /api/card/breakdown`: the plan's card (`plan_for`, so the figures are the summary's).
pub async fn breakdown(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CardRef>) -> Result<Json<CardBreakdownOut>, AppError> {
    let mut plan = open_plan(&state, &user_id).await?;
    let card = plan.plan.cards.iter().find(|c| c.card_id == p.card_id).cloned().ok_or_else(|| not_found("Card not found"))?;
    let today = state.today();
    let b = db::load_breakdowns(&mut plan.tx, &user_id, Some(&p.card_id), today, state.utc_offset_minutes).await?.into_iter().next().ok_or_else(|| not_found("Card not found"))?;
    let emis = db::emi_rows(&mut plan.tx, &user_id, &p.card_id, today).await?;
    let pending_charges = db::pending_rows(&mut plan.tx, &p.card_id, today).await?;
    let payments = db::paid_since_reading(&mut plan.tx, &user_id, state.utc_offset_minutes).await?.remove(&p.card_id).unwrap_or_default();
    plan.tx.commit().await?;
    let stale_pending_paise = pending_charges.iter().filter(|c| c.stale).map(|c| c.amount_paise).fold(0i64, i64::saturating_add);
    Ok(Json(CardBreakdownOut {
        card_name: card.name.clone(),
        card,
        next_statement_date: b.next_statement_date,
        loan_not_due_paise: b.loan_not_due_paise,
        unbilled_net_paise: b.unbilled_net_paise,
        snapshot_at: b.last_updated,
        emis,
        pending_charges,
        stale_pending_paise,
        payments,
    }))
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct HistoryItem {
    pub transaction_id: String,
    pub total_due_input_paise: i64,
    pub timestamp: String,
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct HistoryOut {
    pub histories: Vec<HistoryItem>,
}

/// `POST /api/card/history`: the card's snapshots, newest first.
pub async fn history(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CardRef>) -> Result<Json<HistoryOut>, AppError> {
    let mut conn = state.db.acquire().await?;
    if !card_is_theirs(&mut conn, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    let histories = db::history(&mut conn, &p.card_id)
        .await?
        .into_iter()
        .map(|(transaction_id, total_due_input_paise, timestamp)| HistoryItem { transaction_id, total_due_input_paise, timestamp })
        .collect();
    Ok(Json(HistoryOut { histories }))
}

/// `POST /api/card/reset`: forgets every snapshot of the card.
pub async fn reset(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<CardRef>) -> Result<Json<CardId>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    db::reset(&mut tx, &p.card_id).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(CardId { card_id: p.card_id, status: true }))
}

#[derive(Deserialize)]
pub struct EntryRef {
    pub card_id: String,
    pub transaction_id: String,
}

#[derive(Debug, Serialize)]
pub struct EntryDeleted {
    pub transaction_id: String,
    pub status: bool,
}

/// `POST /api/card/delete_transaction`: deletes one history entry (its snapshot), so the card
/// steps back to the one before (S2-R34: the card's only one, its starting one and the base this
/// period's spending is counted from are refused with 422).
pub async fn delete_entry(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<EntryRef>) -> Result<Json<EntryDeleted>, AppError> {
    let (mut tx, plan) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND));
    }
    match db::delete_snapshot(&mut tx, &p.card_id, &p.transaction_id, plan.period.start, state.utc_offset_minutes).await? {
        SnapshotDeleted::Deleted => {}
        SnapshotDeleted::NotFound => return Err(not_found("Transaction not found")),
        SnapshotDeleted::OnlyOne => return Err(unprocessable("This is the card's only balance: reset the card to clear it")),
        SnapshotDeleted::Base => return Err(unprocessable("This is the balance the card's spending is counted from, so it can't be deleted")),
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(EntryDeleted { transaction_id: p.transaction_id, status: true }))
}

/// An EMI as the form sends it: the monthly amount and what is still owed as typed in rupees
/// (`monthly`, `remaining_principal`, read by `validate::paise_from_text`), or the old integer paise.
#[derive(Deserialize)]
pub struct EmiPayload {
    /// Create: the card. Update: the EMI.
    pub card_id: Option<String>,
    pub emi_id: Option<String>,
    pub label: String,
    #[serde(default)]
    pub monthly: Option<String>,
    #[serde(default)]
    pub monthly_paise: Option<i64>,
    #[serde(default)]
    pub remaining_principal: Option<String>,
    #[serde(default)]
    pub remaining_principal_paise: Option<i64>,
    pub months_left: i64,
}

impl EmiPayload {
    /// The old checks (each a 422, naming the field of a figure); the figures are true as of `month`.
    fn checked<'a>(&'a self, month: &'a str) -> Result<EmiWrite<'a>, Response> {
        if self.label.trim().is_empty() {
            return Err(unprocessable("label is required").into_response());
        }
        let figure = |field: &str, text: Option<&str>, paise: Option<i64>| {
            validate::text_or_paise(text, paise)
                .and_then(|v| v.ok_or_else(|| "Type the amount in rupees.".to_string()))
                .and_then(validate::non_negative_amount)
                .map_err(|e| invalid_field(field, e))
        };
        let monthly_paise = figure("monthly", self.monthly.as_deref(), self.monthly_paise)?;
        let remaining_principal_paise = figure("remaining_principal", self.remaining_principal.as_deref(), self.remaining_principal_paise)?;
        validate::months(self.months_left).map_err(|e| unprocessable(e).into_response())?;
        Ok(EmiWrite { label: self.label.trim(), monthly_paise, remaining_principal_paise, months_left: self.months_left, as_of_month: month })
    }
}

/// `POST /api/card/emi/create`: an EMI typed by hand (a text's booking is `db::ingest::book_card_emi`).
pub async fn emi_create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<EmiPayload>) -> Result<Response, Refused> {
    let card_id = p.card_id.clone().ok_or_else(|| unprocessable("card_id is required"))?;
    let month = month_key_of(state.today());
    let e = match p.checked(&month) {
        Ok(e) => e,
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &card_id).await? {
        return Err(not_found(CARD_NOT_FOUND).into());
    }
    // The id is made when it is stored, so "both are real" is remembered after.
    let twins = if e.months_left > 0 {
        let new = emi_record(&mut tx, "", Some(&card_id), &e, state.today()).await?;
        check(&mut tx, &state, &user_id, &new, anyway, "label").await?
    } else {
        Vec::new()
    };
    let id = db::insert_emi(&mut tx, &card_id, &e, &to_rfc3339(state.now())).await?;
    keep_both(&mut tx, &state, &user_id, &id, &twins).await?;
    // The plan reads EMIs from the payments list only (S6-R1).
    crate::db::money::commitments::mirror_card_emi(&mut tx, &id).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(IdOut { id, status: true }).into_response())
}

/// `POST /api/card/emi/update`: the figures are true as of this month again.
pub async fn emi_update(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<EmiPayload>) -> Result<Response, Refused> {
    let emi_id = p.emi_id.clone().ok_or_else(|| unprocessable("emi_id is required"))?;
    let month = month_key_of(state.today());
    let e = match p.checked(&month) {
        Ok(e) => e,
        Err(r) => return Ok(r),
    };
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    // The rule compares with the EMI as it is stored, so it is asked before the write.
    let new = emi_record(&mut tx, &emi_id, None, &e, state.today()).await?;
    let twins = if e.months_left > 0 { check(&mut tx, &state, &user_id, &new, anyway, "label").await } else { Ok(Vec::new()) };
    if !db::update_emi(&mut tx, &user_id, &emi_id, &e).await? {
        return Err(not_found("EMI not found").into());
    }
    keep_both(&mut tx, &state, &user_id, &emi_id, &twins?).await?;
    crate::db::money::commitments::mirror_card_emi(&mut tx, &emi_id).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE.into_response())
}

#[derive(Deserialize)]
pub struct EmiRef {
    pub emi_id: String,
}

/// `POST /api/card/emi/delete`.
pub async fn emi_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<EmiRef>) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !db::delete_emi(&mut tx, &user_id, &p.emi_id).await? {
        return Err(not_found("EMI not found"));
    }
    crate::db::money::commitments::end_card_emi(&mut tx, &user_id, &p.emi_id, &month_key_of(state.today())).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE)
}

/// The amount as typed in rupees (`amount`, read by `validate::paise_from_text`) or the old integer
/// paise, exactly one of them.
#[derive(Deserialize, ts_rs::TS)]
pub struct PendingPayload {
    pub card_id: String,
    pub label: String,
    #[serde(default)]
    #[ts(optional)]
    pub amount_paise: Option<i64>,
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
}

/// `POST /api/card/pending/create`: a card spend not posted yet.
pub async fn pending_create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<PendingPayload>) -> Result<Json<IdOut>, Refused> {
    if p.label.trim().is_empty() {
        return Err(unprocessable("label is required").into());
    }
    let amount = match (p.amount_paise, p.amount.as_deref()) {
        (Some(paise), None) => paise,
        (None, Some(text)) => validate::paise_from_text(text).map_err(unprocessable)?,
        _ => return Err(unprocessable("Give the amount once: amount or amount_paise").into()),
    };
    validate::positive_amount(amount).map_err(unprocessable)?;
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !card_is_theirs(&mut tx, &user_id, &p.card_id).await? {
        return Err(not_found(CARD_NOT_FOUND).into());
    }
    if !anyway.0 && let Some(label) = crate::db::money::duplicates::pending_already(&mut tx, &p.card_id, p.label.trim(), amount).await? {
        return Err(Refused::Duplicate { message: format!("“{label}”, {}, is already waiting on this card. Adding it again would count it twice.", crate::rules::money::how::format_inr(amount)), field: "label" });
    }
    let id = db::insert_pending(&mut tx, &p.card_id, p.label.trim(), amount, &to_rfc3339(state.now())).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(IdOut { id, status: true }))
}

#[derive(Deserialize)]
pub struct PendingRef {
    pub charge_id: String,
}

/// `POST /api/card/pending/clear`: posted (or dropped), so it stops counting toward the next bill.
pub async fn pending_clear(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<PendingRef>) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !db::clear_pending(&mut tx, &user_id, &p.charge_id, &to_rfc3339(state.now())).await? {
        return Err(not_found("Pending charge not found"));
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_pack_and_unpack() {
        assert_eq!(pack((255, 255, 255)), 0xFF_FFFF);
        assert_eq!(pack((1, 2, 3)), 0x01_0203);
        assert_eq!(unpack(0x01_0203), (1, 2, 3));
        assert_eq!(unpack(pack((200, 0, 17))), (200, 0, 17));
    }
}

//! Fixed payments, income and the person's money settings (the old `handlers/plan.rs`, same paths
//! and bodies; amounts are integer paise, as the old bodies sent them).
//!
//! * `/api/plan/commitment/{create,update,delete,put-off,put-off/undo}`, `GET …/list`.
//! * `/api/plan/income/{create,update,delete}`, `GET …/list`.
//! * `GET /api/plan/settings/get`, `POST /api/plan/settings/{update,reset}`.
//!
//! A payment every few months is `frequency = 'monthly'` with `every_months` 2-11 and a
//! `first_month` (the CHECK is not widened); the engine reads it through `Freq::from_columns`.
//! Every write runs in one `BEGIN IMMEDIATE` transaction that ends with a settle, and honours
//! `Idempotency-Key`. Values that can't be used are a 422; an account that isn't theirs a 400.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};

use super::{begin_write, duplicates::{guard, Anyway, Refused}, finish_write};
use crate::{
    rules::{dates::month_key_of, money::duplicates::{Record, RecordKind}},
    db::money::{
        commitments::{self as db, load_commitments, CommitmentOut, CommitmentWrite, IncomeOut, PlanSettings, Table},
        moves::account_is_theirs,
    },
    http::{
        auth::User,
        error::{bad_request, invalid_field, not_found, unprocessable, AppError},
    },
    rules::{
        dates::{month_key_of_index, parse_year_month},
        money::{
            calendar::{put_off as put_off_rule, undo_put_off, PutOffRefusal},
            input::{default_bucket, Bucket},
        },
    },
    state::AppState,
    validate,
};

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

const DONE: Json<Done> = Json(Done { status: true });

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct IdOut {
    pub id: String,
    pub status: bool,
}

#[derive(Deserialize)]
pub struct IdPayload {
    pub id: String,
}

/// Both of an entry's accounts (where given) are the person's own.
async fn accounts_are_theirs(tx: &mut sqlx::SqliteConnection, user_id: &str, ids: [Option<&str>; 2]) -> Result<(), AppError> {
    for id in ids {
        if !account_is_theirs(&mut *tx, user_id, id).await? {
            return Err(bad_request("That account isn't one of yours"));
        }
    }
    Ok(())
}

fn check_day(day: i64, field: &str) -> Result<(), AppError> {
    if (1..=31).contains(&day) { Ok(()) } else { Err(unprocessable(format!("{field} must be between 1 and 31"))) }
}

/// A `YYYY-MM` month, when given (an empty one counts as not given).
fn month<'a>(v: &'a Option<String>, field: &str) -> Result<Option<&'a str>, AppError> {
    match v.as_deref().filter(|s| !s.is_empty()) {
        Some(s) if s.len() != 7 || parse_year_month(s).is_none() => Err(unprocessable(format!("{field} must look like 2026-12"))),
        m => Ok(m),
    }
}

fn check_label(label: &str) -> Result<(), AppError> {
    match label.trim().chars().count() {
        0 => Err(unprocessable("label is required")),
        n if n > 100 => Err(unprocessable("label is too long")),
        _ => Ok(()),
    }
}

// ---------- fixed payments ----------

#[derive(Deserialize, Default, ts_rs::TS)]
pub struct CommitmentPayload {
    /// Required for update, ignored for create.
    #[ts(optional)]
    pub commitment_id: Option<String>,
    pub label: String,
    /// The amount as typed in rupees (read by `validate::paise_from_text`), or the old integer
    /// paise in `amount_paise`: one of them.
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub amount_paise: Option<i64>,
    pub day_of_month: i64,
    #[ts(optional)]
    pub account_id: Option<String>,
    #[ts(optional)]
    pub category: Option<String>,
    /// Defaults from the category when left out.
    #[ts(optional)]
    pub bucket: Option<String>,
    #[ts(optional)]
    pub frequency: Option<String>,
    #[ts(optional)]
    pub due_month: Option<i64>,
    /// 1-11, with a monthly frequency: due every that many months. Left out on update, the stored
    /// value stays.
    #[ts(optional)]
    pub every_months: Option<i64>,
    /// `2026-12`: required with every_months above 1 (on update, the stored one stays).
    #[ts(optional)]
    pub first_month: Option<String>,
    #[ts(optional)]
    pub to_account_id: Option<String>,
    #[ts(optional)]
    pub active: Option<bool>,
    #[ts(optional)]
    pub start_month: Option<String>,
    #[ts(optional)]
    pub end_month: Option<String>,
    /// Paid in small bits through the month. Monthly payments only. Left out on update, the stored
    /// value stays.
    #[ts(optional)]
    pub spread: Option<bool>,
    /// Paid by this card (S6-R1); its money is then the card's pay-from account's, whatever
    /// `account_id` says. Left out on update, the stored value stays; empty clears it.
    #[ts(optional)]
    pub card_id: Option<String>,
    /// `2027-01`: paused up to and including that month. Left out on update, the stored value
    /// stays; empty clears it.
    #[ts(optional)]
    pub paused_until: Option<String>,
}

/// The bucket asked for, else the category's.
fn bucket_for(bucket: Option<&str>, category: &str) -> &'static str {
    match bucket.and_then(Bucket::parse).unwrap_or_else(|| default_bucket(category)) {
        Bucket::Needs => "needs",
        Bucket::Savings | Bucket::Dates => "savings",
        Bucket::Wants => "wants",
    }
}

/// The amount typed (or sent in paise), more than ₹0.
fn typed_amount(text: Option<&str>, paise: Option<i64>) -> Result<i64, AppError> {
    validate::required_amount(text, paise, "the amount").and_then(validate::positive_amount).map_err(|e| unprocessable(format!("The amount: {e}")))
}

impl CommitmentPayload {
    fn amount(&self) -> Result<i64, AppError> {
        typed_amount(self.amount.as_deref(), self.amount_paise)
    }
}

fn check_commitment(p: &CommitmentPayload) -> Result<(), AppError> {
    check_label(&p.label)?;
    p.amount()?;
    check_day(p.day_of_month, "day_of_month")?;
    if p.bucket.as_deref().is_some_and(|b| Bucket::parse(b).is_none()) {
        return Err(unprocessable("bucket must be needs, savings or wants"));
    }
    if p.frequency.as_deref().is_some_and(|f| !matches!(f, "monthly" | "yearly")) {
        return Err(unprocessable("frequency must be monthly or yearly"));
    }
    if p.due_month.is_some_and(|m| !(1..=12).contains(&m)) {
        return Err(unprocessable("due_month must be between 1 and 12"));
    }
    if p.every_months.is_some_and(|n| !(1..=11).contains(&n)) {
        return Err(unprocessable("every_months must be between 1 and 11 (use yearly for every 12)"));
    }
    if p.category.as_deref().is_some_and(|c| c.is_empty() || c.len() > 40) {
        return Err(unprocessable("category must be a short word"));
    }
    // A merged tag (S7-T4) is not filed under any more.
    if let Some((_, to)) = p.category.as_deref().and_then(|c| crate::rules::categories::MERGED.iter().find(|(from, _)| *from == c)) {
        return Err(unprocessable(format!("category is now {}", crate::rules::categories::label(to))));
    }
    month(&p.first_month, "first_month")?;
    month(&p.start_month, "start_month")?;
    month(&p.end_month, "end_month")?;
    month(&p.paused_until, "paused_until")?;
    Ok(())
}

/// What to store from an optional field that update leaves alone when it is left out and clears
/// when it is empty.
fn kept_or_cleared(given: &Option<String>, stored: Option<String>) -> Option<String> {
    match given.as_deref() {
        Some("") => None,
        Some(v) => Some(v.to_string()),
        None => stored,
    }
}

/// The cadence to store: `(every_months, first_month)`. `current` is what is stored now (update).
/// A payment every few months is monthly-frequency with a first month; a plain monthly or a
/// yearly one keeps 1 and no first month, so a stale value can't come back if the cadence changes
/// again later.
fn resolve_cadence(p: &CommitmentPayload, frequency: &str, current: Option<(i64, Option<String>)>) -> Result<(i64, Option<String>), AppError> {
    let every = p.every_months.or(current.as_ref().map(|c| c.0)).unwrap_or(1);
    if frequency == "yearly" {
        if p.every_months.is_some_and(|n| n > 1) {
            return Err(unprocessable("every_months only applies to a monthly payment; a yearly one is every 12 months"));
        }
        return Ok((1, None));
    }
    if every <= 1 {
        return Ok((1, None));
    }
    let first = month(&p.first_month, "first_month")?
        .map(str::to_string)
        .or_else(|| current.and_then(|c| c.1))
        .ok_or_else(|| unprocessable("Say which month it is first due (first_month, like 2026-12)"))?;
    // Due only from its first month on, so an end before that month would never fall due.
    if let (Some(f), Some(e)) = (parse_year_month(&first), month(&p.end_month, "end_month")?.and_then(parse_year_month))
        && f > e
    {
        return Err(unprocessable("first_month is after end_month, so it would never fall due"));
    }
    Ok((every, Some(first)))
}

/// Checks, resolves and writes a fixed payment (on update, what it leaves out keeps the stored value).
pub(crate) async fn save_commitment(state: &AppState, user_id: &str, p: &CommitmentPayload, id: &str, create: bool, anyway: Anyway) -> Result<(), Refused> {
    check_commitment(p)?;
    let (mut tx, _) = begin_write(state, user_id).await?;
    let current = if create {
        None
    } else {
        Some(db::stored_cadence(&mut tx, user_id, id).await?.ok_or_else(|| not_found("Commitment not found"))?)
    };
    accounts_are_theirs(&mut tx, user_id, [p.account_id.as_deref(), p.to_account_id.as_deref()]).await?;
    let card_id = kept_or_cleared(&p.card_id, current.as_ref().and_then(|c| c.6.clone()));
    let paused_until = kept_or_cleared(&p.paused_until, current.as_ref().and_then(|c| c.7.clone()));
    // Paid by a card: its money is the card's pay-from account's.
    let account_id = match &card_id {
        Some(card) => db::card_pay_from(&mut tx, user_id, card).await?.ok_or_else(|| not_found("Card not found"))?,
        None => p.account_id.clone(),
    };
    // A partial update keeps what is stored for the fields it leaves out.
    let frequency = p.frequency.clone().or_else(|| current.as_ref().map(|c| c.0.clone())).unwrap_or_else(|| "monthly".into());
    let category = p.category.clone().or_else(|| current.as_ref().map(|c| c.1.clone())).unwrap_or_else(|| "other".into());
    let active = p.active.or(current.as_ref().map(|c| c.2)).unwrap_or(true);
    let spread = p.spread.or(current.as_ref().map(|c| c.5)).unwrap_or(false);
    if p.spread == Some(true) && frequency != "monthly" {
        return Err(unprocessable("Only a monthly payment can be paid through the month").into());
    }
    let (every_months, first_month) = resolve_cadence(p, &frequency, current.as_ref().map(|c| (c.3, c.4.clone())))?;
    // A card holds a payment's money month by month until its bill (S6-T11): a yearly or
    // every-few-months one would drift, so only a monthly one can be paid by a card for now.
    if card_id.is_some() && (frequency != "monthly" || every_months != 1) {
        return Err(unprocessable("Only monthly payments can be paid by a card for now").into());
    }
    let w = CommitmentWrite {
        label: p.label.trim(),
        amount_paise: p.amount()?,
        day_of_month: p.day_of_month,
        account_id: account_id.as_deref(),
        category: &category,
        bucket: bucket_for(p.bucket.as_deref(), &category),
        frequency: &frequency,
        due_month: p.due_month,
        every_months,
        first_month: first_month.as_deref(),
        to_account_id: p.to_account_id.as_deref(),
        active,
        start_month: month(&p.start_month, "start_month")?,
        end_month: month(&p.end_month, "end_month")?,
        // A payment that is not monthly is never spread.
        spread: spread && frequency == "monthly",
        card_id: card_id.as_deref(),
        paused_until: paused_until.as_deref(),
    };
    // One that is switched off or already over counts nothing, so it can't count anything twice.
    if active && w.end_month.is_none_or(|end| end >= month_key_of(state.today()).as_str()) {
        let months = (w.start_month.and_then(parse_year_month), w.end_month.and_then(parse_year_month));
        let new = Record { months, emi_on: db::emi_card(&mut tx, id).await?, ..Record::new(RecordKind::Payment, id, w.label, w.amount_paise) };
        guard(&mut tx, state, user_id, &new, anyway, "label").await?;
    }
    if create {
        db::insert_commitment(&mut tx, user_id, id, &w, state.now()).await?;
    } else if !db::update_commitment(&mut tx, user_id, id, &w).await? {
        return Err(not_found("Commitment not found").into());
    } else {
        // A card EMI ended here stays ended on the card (m2).
        crate::db::money::commitments::sync_card_emi(&mut tx, user_id, id, w.end_month, false).await?;
    }
    finish_write(state, user_id, tx).await?;
    Ok(())
}

/// The input of the fixed payment form a refusal's message is about (`field` in the 422 body), so
/// the form shows it beside that input. Kept next to the messages above; a test pins each one.
fn commitment_field(msg: &str) -> Option<&'static str> {
    let has = |w: &str| msg.contains(w);
    Some(if msg.starts_with("label") {
        "label"
    } else if has("amount") {
        "amount"
    } else if has("day_of_month") {
        "day"
    } else if has("every_months") {
        "every"
    } else if has("first_month") {
        "first"
    } else if has("due_month") {
        "due"
    } else if msg.starts_with("category") {
        "category"
    } else if has("account") {
        "account"
    } else if has("through the month") {
        "spread"
    } else if has("paused_until") {
        "pause"
    } else {
        return None;
    })
}

/// A 422 from the fixed payment checks, naming its input when it has one.
pub(crate) fn with_field(e: Refused) -> Response {
    let e = match e {
        Refused::App(e) => e,
        twice => return twice.into_response(),
    };
    match (e.0, commitment_field(&e.1)) {
        (StatusCode::UNPROCESSABLE_ENTITY, Some(field)) => invalid_field(field, e.1),
        _ => e.into_response(),
    }
}

pub async fn commitment_create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<CommitmentPayload>) -> Result<Json<IdOut>, Response> {
    let id = nanoid::nanoid!();
    save_commitment(&state, &user_id, &p, &id, true, anyway).await.map_err(with_field)?;
    Ok(Json(IdOut { id, status: true }))
}

pub async fn commitment_update(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<CommitmentPayload>) -> Result<Json<Done>, Response> {
    let id = p.commitment_id.clone().ok_or_else(|| unprocessable("commitment_id is required").into_response())?;
    save_commitment(&state, &user_id, &p, &id, false, anyway).await.map_err(with_field)?;
    Ok(DONE)
}

async fn delete(state: &AppState, user_id: &str, table: Table, id: &str, missing: &str) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(state, user_id).await?;
    if !db::delete_row(&mut tx, user_id, table, id).await? {
        return Err(not_found(missing));
    }
    finish_write(state, user_id, tx).await?;
    Ok(DONE)
}

pub async fn commitment_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<IdPayload>) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    if !db::delete_row(&mut tx, &user_id, Table::Commitments, &p.id).await? {
        return Err(not_found("Commitment not found"));
    }
    // A card EMI deleted here goes from the card too, so no edit there brings it back (m2).
    crate::db::money::commitments::sync_card_emi(&mut tx, &user_id, &p.id, None, true).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE)
}

pub async fn commitment_list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<CommitmentOut>>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(db::list_commitments(&mut conn, &user_id).await?))
}

#[derive(Debug, Serialize, ts_rs::TS)]
pub struct PutOffOut {
    /// `2027-01`: the month it now falls due.
    pub first_month: String,
    /// `2026-12`: the month it was first due, while it is put off. None after the last undo.
    pub waiting_from: Option<String>,
}

/// Puts off (or brings back) a payment every few months: `rule` gives the new `(first, waiting)`.
async fn change_put_off(
    state: &AppState,
    user_id: &str,
    id: &str,
    rule: impl FnOnce(&crate::rules::money::input::CommitmentIn) -> Result<(i32, Option<i32>), AppError>,
) -> Result<Json<PutOffOut>, AppError> {
    let (mut tx, _) = begin_write(state, user_id).await?;
    let c = load_commitments(&mut tx, user_id).await?.into_iter().find(|c| c.id == id).ok_or_else(|| not_found("Commitment not found"))?;
    let (first, waiting) = rule(&c)?;
    let out = PutOffOut { first_month: month_key_of_index(first), waiting_from: waiting.map(month_key_of_index) };
    db::store_put_off(&mut tx, user_id, id, &out.first_month, out.waiting_from.as_deref()).await?;
    finish_write(state, user_id, tx).await?;
    Ok(Json(out))
}

/// `POST /api/plan/commitment/put-off`: "Not this month" for a payment every few months. The next
/// one moves a month on and the schedule counts on from there; nothing more is set aside meanwhile.
pub async fn put_off(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<IdPayload>) -> Result<Json<PutOffOut>, AppError> {
    let today = state.today();
    change_put_off(&state, &user_id, &p.id, |c| {
        put_off_rule(c, today).map(|(f, w)| (f, Some(w))).map_err(|r| {
            unprocessable(match r {
                PutOffRefusal::NotEveryFewMonths => "Only a payment every few months can be put off",
                PutOffRefusal::NothingDue => "Nothing is due to put off",
                PutOffRefusal::PastEnd => "This is its last one: a month later is after its end month",
            })
        })
    })
    .await
}

/// `POST /api/plan/commitment/put-off/undo`: brings a put-off payment back a month.
pub async fn put_off_undo(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<IdPayload>) -> Result<Json<PutOffOut>, AppError> {
    change_put_off(&state, &user_id, &p.id, |c| undo_put_off(c).ok_or_else(|| unprocessable("This payment isn't put off"))).await
}

// ---------- income ----------

#[derive(Deserialize, ts_rs::TS)]
pub struct IncomePayload {
    /// Required for update, ignored for create.
    #[ts(optional)]
    pub income_id: Option<String>,
    pub label: String,
    /// The amount as typed in rupees, or the old integer paise in `amount_paise`: one of them.
    #[serde(default)]
    #[ts(optional)]
    pub amount: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub amount_paise: Option<i64>,
    pub day_of_month: i64,
    #[ts(optional)]
    pub account_id: Option<String>,
}

async fn save_income(state: &AppState, user_id: &str, p: IncomePayload, id: &str, create: bool, anyway: Anyway) -> Result<(), Refused> {
    check_label(&p.label)?;
    let amount_paise = typed_amount(p.amount.as_deref(), p.amount_paise)?;
    check_day(p.day_of_month, "day_of_month")?;
    let (mut tx, _) = begin_write(state, user_id).await?;
    if !create && !db::income_is_theirs(&mut tx, user_id, id).await? {
        return Err(not_found("Income source not found").into());
    }
    accounts_are_theirs(&mut tx, user_id, [p.account_id.as_deref(), None]).await?;
    let i = IncomeOut { income_id: id.into(), label: p.label.trim().into(), amount_paise, day_of_month: p.day_of_month, account_id: p.account_id };
    let new = Record { day: Some(i.day_of_month), ..Record::new(RecordKind::Income, id, &i.label, i.amount_paise) };
    guard(&mut tx, state, user_id, &new, anyway, "label").await?;
    if create {
        db::insert_income(&mut tx, user_id, &i, state.now()).await?;
    } else if !db::update_income(&mut tx, user_id, &i).await? {
        return Err(not_found("Income source not found").into());
    }
    finish_write(state, user_id, tx).await?;
    Ok(())
}

/// A 422 about the amount names its input.
fn income_field(e: Refused) -> Response {
    let e = match e {
        Refused::App(e) => e,
        twice => return twice.into_response(),
    };
    if e.0 == StatusCode::UNPROCESSABLE_ENTITY && e.1.starts_with("The amount") {
        return invalid_field("amount", e.1);
    }
    e.into_response()
}

pub async fn income_create(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<IncomePayload>) -> Result<Json<IdOut>, Response> {
    let id = nanoid::nanoid!();
    save_income(&state, &user_id, p, &id, true, anyway).await.map_err(income_field)?;
    Ok(Json(IdOut { id, status: true }))
}

pub async fn income_update(State(state): State<AppState>, Extension((user_id, _)): User, anyway: Anyway, Json(p): Json<IncomePayload>) -> Result<Json<Done>, Response> {
    let id = p.income_id.clone().ok_or_else(|| unprocessable("income_id is required").into_response())?;
    save_income(&state, &user_id, p, &id, false, anyway).await.map_err(income_field)?;
    Ok(DONE)
}

pub async fn income_delete(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<IdPayload>) -> Result<Json<Done>, AppError> {
    delete(&state, &user_id, Table::Incomes, &p.id, "Income source not found").await
}

pub async fn income_list(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Vec<IncomeOut>>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(db::list_incomes(&mut conn, &user_id).await?))
}

// ---------- settings ----------

pub async fn settings_get(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<PlanSettings>, AppError> {
    let mut conn = state.db.acquire().await?;
    Ok(Json(db::plan_settings(&mut conn, &user_id).await?))
}

fn check_settings(p: &PlanSettings) -> Result<(), AppError> {
    let amount = |v: Option<i64>, what: &str| match v {
        Some(v) => validate::non_negative_amount(v).map(|_| ()).map_err(|e| unprocessable(format!("{what}: {e}"))),
        None => Ok(()),
    };
    amount(p.spending_paise, "The spending allowance")?;
    amount(p.savings_floor_paise, "The savings floor")?;
    amount(p.green_per_week_paise, "Green per week")?;
    if p.spending_paise.is_some() && p.spending_bps.is_some() {
        return Err(unprocessable("Set either spending_paise or spending_bps, not both"));
    }
    if p.spending_bps.is_some_and(|b| !(0..=10_000).contains(&b)) {
        return Err(unprocessable("spending_bps must be between 0 and 10000"));
    }
    check_day(p.allocation_day, "allocation_day")?;
    if !(1..=24).contains(&p.recovery_months) {
        return Err(unprocessable("recovery_months must be between 1 and 24"));
    }
    if !(0..=6).contains(&p.week_start) {
        return Err(unprocessable("week_start must be between 0 and 6"));
    }
    if p.pays_next_month_from_day.is_some_and(|d| !(0..=31).contains(&d)) {
        return Err(unprocessable("pays_next_month_from_day must be between 1 and 31 (0 for the default)"));
    }
    if p.holder_names.as_deref().is_some_and(|n| n.chars().count() > 1000) {
        return Err(unprocessable("holder_names is too long"));
    }
    Ok(())
}

/// `POST /api/plan/settings/update`: the settings, with the allowance, the savings floor and a good
/// week's amount as typed (`spending`: an amount or a share like "25%"; `savings_floor`;
/// `green_per_week`), read on the server. Left out, the `_paise` / `_bps` fields stand (older
/// clients); empty is none (the usual share; no floor; the usual good week).
#[derive(Deserialize, ts_rs::TS)]
pub struct SettingsBody {
    #[serde(flatten)]
    #[ts(flatten)]
    pub settings: PlanSettings,
    #[serde(default)]
    #[ts(optional)]
    pub spending: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub savings_floor: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub green_per_week: Option<String>,
}

impl SettingsBody {
    /// The settings with the typed figures read into them, or the 422 naming the one that isn't.
    fn read(self) -> Result<PlanSettings, Response> {
        let mut p = self.settings;
        fn blank(t: &Option<String>) -> Option<&str> {
            t.as_deref().map(str::trim)
        }
        // Typed and in paise (or a share) both: refused, as on every other form (review m1).
        let both = |field: &str| invalid_field(field, "Send the amount typed or in paise, not both.");
        if self.spending.is_some() && (p.spending_paise.is_some() || p.spending_bps.is_some()) {
            return Err(both("spending"));
        }
        if self.savings_floor.is_some() && p.savings_floor_paise.is_some() {
            return Err(both("savings_floor"));
        }
        if self.green_per_week.is_some() && p.green_per_week_paise.is_some() {
            return Err(both("green_per_week"));
        }
        match blank(&self.spending) {
            None => {}
            Some("") => (p.spending_paise, p.spending_bps) = (None, None),
            Some(t) => match validate::amount_or_share_from_text(t).map_err(|e| invalid_field("spending", e))? {
                Ok(paise) => (p.spending_paise, p.spending_bps) = (Some(paise), None),
                Err(bps) => (p.spending_paise, p.spending_bps) = (None, Some(bps)),
            },
        }
        match blank(&self.savings_floor) {
            None => {}
            Some("") => p.savings_floor_paise = None,
            Some(t) => p.savings_floor_paise = Some(validate::paise_from_text(t).map_err(|e| invalid_field("savings_floor", e))?),
        }
        match blank(&self.green_per_week) {
            None => {}
            // 0 puts the usual back.
            Some("") => p.green_per_week_paise = Some(0),
            Some(t) => p.green_per_week_paise = Some(validate::paise_from_text(t).map_err(|e| invalid_field("green_per_week", e))?),
        }
        Ok(p)
    }
}

pub async fn settings_update(State(state): State<AppState>, Extension((user_id, _)): User, Json(body): Json<SettingsBody>) -> Result<Response, AppError> {
    let p = match body.read() {
        Ok(p) => p,
        Err(r) => return Ok(r),
    };
    check_settings(&p)?;
    // Apply a salary safeguard before the first settle, even on payday.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if let Some(verified) = p.verified_income_only {
        db::income_policy(&mut tx, &user_id, verified).await?;
    }
    if let Some(on) = p.calendar_months {
        db::calendar_months(&mut tx, &user_id, on, state.today()).await?;
    }
    crate::db::money::settled(&mut tx, &user_id, state.today(), state.now(), state.utc_offset_minutes, crate::db::money::Mode::Write).await?;
    // F-I12: frozen weeks are keyed by the day weeks start on, so it is fixed once one is frozen.
    let week_start = crate::db::week::settings(&mut tx, &user_id).await?.week_start;
    if p.week_start != week_start && crate::db::week::has_results(&mut tx, &user_id).await? {
        let day = time::Weekday::Sunday.nth_next(week_start.clamp(0, 6) as u8);
        return Ok(invalid_field("week_start", format!("Your weeks start on {day}; this keeps your good-week history right")));
    }
    db::save_settings(&mut tx, &user_id, &p).await?;
    finish_write(&state, &user_id, tx).await?;
    Ok(Json(DONE.0).into_response())
}

/// Puts the budget settings back to their defaults (allowance by the usual share of income, top-up
/// on the 10th, no savings floor, 3 months to pay back a shortfall, week from Monday, automatic
/// postings on). Holder names and the rest of the row are left alone.
pub async fn settings_reset(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Done>, AppError> {
    let (mut tx, _) = begin_write(&state, &user_id).await?;
    let week_start = crate::db::week::settings(&mut tx, &user_id).await?.week_start;
    let keep_week = crate::db::week::has_results(&mut tx, &user_id).await?;
    db::reset_settings(&mut tx, &user_id).await?;
    // F-I12: a frozen week keeps the day weeks start on.
    if keep_week {
        sqlx::query("UPDATE user_settings SET week_start = ? WHERE user_id = ?").bind(week_start).bind(&user_id).execute(&mut *tx).await?;
    }
    finish_write(&state, &user_id, tx).await?;
    Ok(DONE)
}

//! Dates spending seen from the money side: this month's date budget with your share of it, the
//! bank-alert transactions that match a date (`rules::joy_money`), and settling up with your partner.
//! All of it is read from the Dates tables in this database.

use axum::{
    extract::State,
    response::{IntoResponse, Response},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use time::Date;

use sqlx::SqliteConnection;

use crate::{
    http::error::invalid_field,
    jar::{
        common::{bad_request, AppError},
        couple::couple_of,
    },
    rules::{
        joy_money::{match_dates, your_share, DateSpend, Debit},
        money::{
            calendar::monthly_equivalent,
            input::{Bucket, DatesIn},
        },
    },
    state::AppState,
};

use crate::jar::common::User;

const RECENT: usize = 6;

// ---------- Joy's response (whole rupees) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoyMonth {
    pub month: String,
    pub budget: Option<i64>,
    #[serde(default)]
    pub carry: i64,
    pub spent: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoyEntry {
    pub id: String,
    pub day: String,
    pub amount: i64,
    pub title: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoyPayload {
    #[serde(default)]
    pub currency: String,
    pub monthly_budget: Option<i64>,
    pub months: Vec<JoyMonth>,
    pub entries: Vec<JoyEntry>,
}

use crate::rules::dates::parse_ymd_prefix as parse_date;



/// Labels the debits that match Joy's dates; returns how many changed.
async fn label_dates(db: &sqlx::SqlitePool, user_id: &str, payload: &JoyPayload) -> Result<u64, AppError> {
    // A date linked to the transaction that paid for it is settled: neither is guessed at again.
    let links: Vec<(i64, String)> = sqlx::query_as(
        "SELECT l.history_id, l.txn_id FROM joy_history_txns l JOIN joy_history h ON h.id = l.history_id
           JOIN couples c ON c.couple_id = h.couple_id
          WHERE c.user_0 = ?1 OR c.user_1 = ?1",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let linked: std::collections::HashSet<String> = links.iter().map(|(h, _)| format!("date:{h}")).collect();
    let linked_txns: std::collections::HashSet<String> = links.into_iter().map(|(_, t)| t).collect();
    let entries: Vec<DateSpend> = payload
        .entries
        .iter()
        .filter(|e| !linked.contains(&e.id))
        .filter_map(|e| Some(DateSpend { day: parse_date(&e.day)?, amount: e.amount }))
        .filter(|e| e.amount > 0)
        .collect();
    let Some(from) = entries.iter().map(|e| e.day).min() else { return Ok(0) };
    let from = (from - time::Duration::days(1)).to_string();
    let debits: Vec<Debit> = sqlx::query!(
        r#"SELECT txn_id AS "txn_id!", occurred_on, amount_paise, category FROM transactions
           WHERE user_id = ? AND direction = 'debit' AND occurred_on >= ?
             AND (category IN ('dates', 'date_travel') OR (category_locked = 0 AND category NOT IN ('transfer', 'income')))"#,
        user_id,
        from
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .filter_map(|t| Some(Debit { on: parse_date(&t.occurred_on)?, amount: t.amount_paise, is_date: matches!(t.category.as_str(), "dates" | "date_travel"), txn_id: t.txn_id }))
    .filter(|d| !linked_txns.contains(&d.txn_id))
    .collect();

    let ids = match_dates(&entries, &debits);
    if ids.is_empty() {
        return Ok(0);
    }
    let mut changed = 0;
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    for id in ids {
        changed += sqlx::query!(
            "UPDATE transactions SET category = 'dates' WHERE txn_id = ? AND user_id = ? AND category_locked = 0",
            id,
            user_id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    tx.commit().await?;
    Ok(changed)
}

// ---------- endpoints ----------

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

/// The partner's share as typed in rupees (`partner`, read by `validate::paise_from_text`), or the
/// old integer paise in `partner_paise`: one of them.
#[derive(Deserialize)]
pub struct PartnerPayload {
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub partner_paise: Option<i64>,
}

pub async fn set_partner(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<PartnerPayload>,
) -> Result<Response, AppError> {
    let partner_paise = match crate::validate::required_amount(p.partner.as_deref(), p.partner_paise, "the share").and_then(crate::validate::non_negative_amount) {
        Ok(v) => v,
        Err(e) => return Ok(invalid_field("partner", e)),
    };
    if let Some((couple, who)) = couple_of(&state.db, &user_id).await? {
        let key = format!("COVERS_{}", 1 - who);
        let rupees = partner_paise.to_string();
        sqlx::query!(
            "INSERT INTO joy_settings (couple_id, key, value) VALUES (?, ?, ?) ON CONFLICT(couple_id, key) DO UPDATE SET value = excluded.value",
            couple,
            key,
            rupees
        )
        .execute(&state.db)
        .await?;
        return Ok(Json(Done { status: true }).into_response());
    }
    Err(bad_request("Start Dates or join your partner's first, then set what they cover."))
}

#[derive(Serialize)]
pub struct MonthOut {
    pub month: String,
    /// This month's budget including carry-over, if Joy has one.
    pub budget_paise: Option<i64>,
    pub carry_paise: i64,
    pub spent_paise: i64,
    pub your_share_paise: i64,
    /// Budget minus the partner's part.
    pub your_budget_paise: Option<i64>,
}

#[derive(Serialize)]
pub struct RecentOut {
    pub day: String,
    pub title: String,
    pub kind: String,
    pub amount_paise: i64,
    pub your_share_paise: i64,
}

#[derive(Serialize, Default)]
pub struct Summary {
    /// You are in a couple, so Dates figures exist.
    pub connected: bool,
    pub partner_paise: i64,
    /// What goes each month into an RD kept for Dates (a trips RD): out of what they put in, not
    /// part of the budget to spend.
    pub dates_saving_paise: i64,
    pub month: Option<MonthOut>,
    pub recent: Vec<RecentOut>,
    /// Transactions labelled as dates on this refresh.
    pub labelled: u64,
}

/// `GET /api/joy/summary`: this month's date spending with your share.
pub async fn summary(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Summary>, AppError> {
    let today = state.today();
    let mut conn = state.db.acquire().await?;
    let Some((couple, who)) = couple_of(&mut *conn, &user_id).await? else { return Ok(Json(Summary::default())) };
    let p = local_payload(&mut conn, &couple, Some(who), today, state.utc_offset_minutes).await?;
    let partner = partner_covers(&mut conn, &couple, who, this_month_budget(&p, today), today).await?;
    // Settings show what they put in all told; the part that goes into a trips RD is said beside it.
    let all_in = covers(&mut conn, &couple, 1 - who).await?.unwrap_or(partner);
    let saving = dates_saving(&mut conn, &couple, today).await?;
    // Labelling writes through the pool: this connection goes back first.
    drop(conn);
    let mut out = Summary { connected: true, partner_paise: all_in, dates_saving_paise: saving, ..Default::default() };
    out.labelled = label_dates(&state.db, &user_id, &p).await?;
    fill_month(&mut out, &p, partner, today);
    Ok(Json(out))
}

/// This month's figures and recent entries from a payload, with your share.
fn fill_month(out: &mut Summary, p: &JoyPayload, partner_paise: i64, today: Date) {
    let this_month = crate::rules::dates::month_key(today.year(), today.month() as u8);
    let Some(m) = p.months.iter().find(|m| m.month == this_month).or(p.months.last()) else { return };
    let budget = m.budget.map(|b| b + m.carry);
    let spent = m.spent;
    out.month = Some(MonthOut {
        month: m.month.clone(),
        budget_paise: budget,
        carry_paise: m.carry,
        spent_paise: spent,
        your_share_paise: your_share(spent, budget, partner_paise),
        your_budget_paise: budget.map(|b| (b - partner_paise).max(0)),
    });
    out.recent = p
        .entries
        .iter()
        .filter(|e| e.day.starts_with(&m.month))
        .take(RECENT)
        .map(|e| RecentOut {
            day: e.day.clone(),
            title: e.title.clone(),
            kind: e.kind.clone(),
            amount_paise: e.amount,
            your_share_paise: your_share(e.amount, budget, partner_paise),
        })
        .collect();
}


// ---------- Dates in this app (couples) ----------

const LOCAL_MONTHS: i64 = 6;

/// The same figures Joy's `/api/v1/spending` gave, read from the Dates tables (whole rupees), for
/// the six months up to `today`'s.
pub async fn local_payload(db: &mut SqliteConnection, couple: &str, who: Option<usize>, today: Date, offset_minutes: i64) -> Result<JoyPayload, AppError> {
    use crate::jar::db as jdb;
    // This month from the app's clock (Stage 1 read the database's local clock); the five before it by arithmetic.
    let this_month = crate::rules::dates::month_key_of(today);
    let months_list: Vec<String> = match crate::rules::dates::parse_year_month(&this_month) {
        Some(now) => (0..LOCAL_MONTHS as i32).rev().map(|back| crate::rules::dates::month_key_of_index(now - back)).collect(),
        None => vec![this_month],
    };
    let standing = jdb::setting(&mut *db, couple, "monthly_budget").await?.and_then(|v| v.trim().parse::<i64>().ok()).filter(|b| *b > 0);
    let budgets = jdb::month_budgets(&mut *db, couple).await?;
    let mut months = Vec::new();
    for m in &months_list {
        let row = budgets.get(m).copied();
        months.push(JoyMonth {
            month: m.clone(),
            budget: row.map(|(base, _)| base).or(standing),
            carry: row.map_or(0, |(_, carry)| carry),
            spent: jdb::spent_in_month(&mut *db, couple, m, offset_minutes).await?,
        });
    }
    let (oldest, newest) = (months_list[0].clone(), months_list[months_list.len() - 1].clone());
    // Kept dates (an unrevealed surprise keeps its amount for the partner, but not its name or day: the day shows as the 1st of its month, so the budget adds up and the month still places it), other date spending,
    // and nights out with a regular: the same rules as Joy's spending API.
    let rows: Vec<(String, String, i64, String, String)> = sqlx::query_as(
        "SELECT 'date:' || h.id,
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?4
                     THEN strftime('%Y-%m-01', COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch')
                     ELSE date(COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch') END,
                MAX(h.actual_cost, 0),
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?4
                     THEN 'A surprise date' ELSE COALESCE(a.title, '') END, 'date'
           FROM joy_history h LEFT JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it' AND h.actual_cost IS NOT NULL
            AND COALESCE(h.planned_at, h.picked_at) <= unixepoch()
            AND strftime('%Y-%m', COALESCE(h.planned_at, h.picked_at) + ?5 * 60, 'unixepoch') BETWEEN ?2 AND ?3
         UNION ALL
         SELECT 'other:' || id, spent_on, amount, CASE WHEN trim(note) = '' THEN 'Other date spending' ELSE note END, 'other'
           FROM joy_other_spending WHERE couple_id = ?1 AND strftime('%Y-%m', spent_on) BETWEEN ?2 AND ?3
         UNION ALL
         SELECT 'night:' || v.id, v.day, v.amount, CASE WHEN trim(v.place) = '' THEN r.title ELSE v.place END, 'regular'
           FROM joy_regular_visits v JOIN joy_regulars r ON r.id = v.regular_id
          WHERE r.couple_id = ?1 AND v.status = 'went' AND v.amount > 0 AND strftime('%Y-%m', v.day) BETWEEN ?2 AND ?3
         ORDER BY 2 DESC",
    )
    .bind(couple)
    .bind(&oldest)
    .bind(&newest)
    .bind(who.map_or(-1, |w| w as i64))
    .bind(offset_minutes)
    .fetch_all(&mut *db)
    .await?;
    let entries = rows
        .into_iter()
        .filter(|r| r.2 > 0)
        .map(|(id, day, amount, title, kind)| JoyEntry { id, day, amount, title, kind })
        .collect();
    Ok(JoyPayload { currency: "₹".into(), monthly_budget: standing, months, entries })
}

/// A partner's money as the money planner sees it: only what they have said they put in (never
/// the Dates default), with their name.
pub struct PartnerMoney {
    pub name: Option<String>,
    pub amount: i64,
}

async fn paise_setting(db: &mut SqliteConnection, couple: &str, key: &str) -> Result<Option<i64>, AppError> {
    Ok(crate::jar::db::setting(db, couple, key).await?.and_then(|v| v.trim().parse::<i64>().ok()).map(|v| v.max(0)))
}

/// What the person in `slot` puts in each month (`COVERS_<slot>`). `None` when unset. Money of
/// theirs saved for dates (a trips RD) is an RD account marked for Dates, not a part of this.
async fn covers(db: &mut SqliteConnection, couple: &str, slot: usize) -> Result<Option<i64>, AppError> {
    paise_setting(db, couple, &format!("COVERS_{slot}")).await
}

pub async fn partner_money(db: &mut SqliteConnection, user_id: &str) -> Result<Option<PartnerMoney>, AppError> {
    let Some((couple, who)) = couple_of(&mut *db, user_id).await? else { return Ok(None) };
    let Some(amount) = covers(db, &couple, 1 - who).await?.filter(|a| *a > 0) else { return Ok(None) };
    let slot = who as i64;
    let name: Option<String> = sqlx::query_scalar(
        "SELECT u.user_name FROM couples c JOIN users u ON u.user_id = CASE WHEN ? = 0 THEN c.user_1 ELSE c.user_0 END WHERE c.couple_id = ?",
    )
    .bind(slot)
    .bind(&couple)
    .fetch_optional(db)
    .await?
    .flatten();
    Ok(Some(PartnerMoney { name, amount }))
}

/// What goes into accounts kept for Dates (a trips RD) in `today`'s month, from either of you:
/// the active fixed payments into an RD / FD marked for Dates, each at its monthly equivalent. It
/// comes out of what the person who covers puts in, and is not part of the budget to spend on dates.
pub async fn dates_saving(db: &mut SqliteConnection, couple: &str, today: Date) -> Result<i64, AppError> {
    let users: Vec<(Option<String>, Option<String>)> = sqlx::query_as("SELECT user_0, user_1 FROM couples WHERE couple_id = ?").bind(couple).fetch_all(&mut *db).await?;
    let month = crate::rules::dates::month_index(today);
    let mut total = 0i64;
    for uid in users.into_iter().flat_map(|(a, b)| [a, b]).flatten() {
        total = crate::db::money::commitments::load_commitments(&mut *db, &uid)
            .await?
            .iter()
            .filter(|c| c.active && c.bucket == Bucket::Dates)
            .map(|c| monthly_equivalent(c, month))
            .fold(total, i64::saturating_add);
    }
    Ok(total)
}

/// This month in Dates for the money engine: the monthly budget, what the partner covers of it,
/// and what has gone on dates. `None` outside a couple or with no budget set this month.
///
/// What has gone on dates is the Jar's month (kept dates' costs, other date spending, nights out)
/// plus the caller's own Dates payments no date has yet (final fix): until "Was this one date?"
/// put them on a date they were in the plan's spending but not in Dates, so they came out of
/// Myself. A cost typed by hand on their days is the same money and is not counted twice.
pub async fn dates_month(db: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<Option<DatesIn>, AppError> {
    use crate::jar::db::date_groups as groups;
    let Some((couple, who)) = couple_of(&mut *db, user_id).await? else { return Ok(None) };
    let p = local_payload(db, &couple, Some(who), today, offset_minutes).await?;
    let this_month = crate::rules::dates::month_key_of(today);
    let Some(m) = p.months.iter().find(|m| m.month == this_month) else { return Ok(None) };
    let Some(budget) = m.budget.filter(|b| *b > 0) else { return Ok(None) };
    let partner = partner_covers(db, &couple, who, budget, today).await?;
    let first = today.replace_day(1).unwrap_or(today);
    let last = today.replace_day(today.month().length(today.year())).unwrap_or(today);
    let (first, last) = (crate::rules::dates::fmt_ymd(first), crate::rules::dates::fmt_ymd(last));
    let days = |rows: Vec<(String, i64)>| rows.into_iter().filter_map(|(d, p)| Some((crate::rules::dates::parse_ymd(&d)?, p))).collect::<Vec<_>>();
    let paid = days(groups::waiting_payments(&mut *db, user_id, &first, &last).await?);
    let typed = days(groups::typed_costs(&mut *db, &couple, who, &first, &last, offset_minutes).await?);
    let waiting = crate::rules::date_groups::waiting_paise(&paid, &typed);
    Ok(Some(DatesIn { own_paid: 0, carry: m.carry.max(0), budget, partner_covers: partner.min(budget), spent: m.spent.saturating_add(waiting) }))
}

/// `user_id`'s own payments since `start` that are a date's: filed as Dates or date travel, or
/// linked to a date. The same payments the plan counts as spending: from a card or a spending
/// account, not paid from savings.
pub async fn own_paid(db: &mut SqliteConnection, user_id: &str, start: Date, today: Date) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(SUM(t.amount_paise), 0) FROM transactions t
          WHERE t.user_id = ?1 AND t.direction = 'debit' AND t.occurred_on BETWEEN ?2 AND ?3
            AND (t.category IN ('dates', 'date_travel') OR EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.txn_id = t.txn_id))
            AND (t.card_id IS NOT NULL OR EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = t.account_id AND a.role = {SPENDING} AND a.locked = 0))
            AND NOT EXISTS (SELECT 1 FROM savings_spends s WHERE s.txn_id = t.txn_id)",
        SPENDING = crate::rules::money::account::sql::SPENDING
    )))
    .bind(user_id)
    .bind(start.to_string())
    .bind(today.to_string())
    .fetch_one(db)
    .await
}

/// What the other person puts towards spending on dates each month out of `budget` (the money to
/// spend, a trips RD left out), in paise: their `COVERS_<slot>` less what goes into the RD; else,
/// when only yours is set, the rest of the budget (so the two of you always see shares that add
/// up); else half the budget when there are two of you; else nothing. Money and Dates both use
/// this, so the date pot is the same on both pages.
pub async fn partner_covers(db: &mut SqliteConnection, couple: &str, who: usize, budget: i64, today: Date) -> Result<i64, AppError> {
    if let Some(total) = covers(db, couple, 1 - who).await? {
        return Ok((total - dates_saving(db, couple, today).await?).max(0));
    }
    if let Some(total) = covers(db, couple, who).await? {
        return Ok((budget - (total - dates_saving(db, couple, today).await?).max(0)).max(0));
    }
    let two = sqlx::query_scalar!(
        r#"SELECT (user_0 IS NOT NULL AND user_1 IS NOT NULL) AS "two!: bool" FROM couples WHERE couple_id = ?"#,
        couple
    )
    .fetch_one(&mut *db)
    .await?;
    Ok(if two { budget / 2 } else { 0 })
}

/// This month's Dates budget with carry-over, else the standing one, else 0.
fn this_month_budget(p: &JoyPayload, today: Date) -> i64 {
    let this_month = crate::rules::dates::month_key_of(today);
    p.months.iter().find(|m| m.month == this_month).and_then(|m| m.budget.map(|b| b + m.carry)).or(p.monthly_budget).unwrap_or(0)
}

// ---------- settling up ----------

#[derive(Serialize)]
pub struct Settlement {
    pub id: i64,
    pub payer_is_you: bool,
    pub amount_paise: i64,
    pub on_day: String,
    pub note: String,
}

#[derive(Serialize)]
pub struct SettleOut {
    /// Date payments from your bank (transactions labelled Dates).
    pub you_paid_paise: i64,
    pub partner_paid_paise: i64,
    /// Your share of date spending, in basis points (7000 = 70%).
    pub your_share_bps: i64,
    /// Positive: your partner owes you this. Negative: you owe them.
    pub balance_paise: i64,
    pub settlements: Vec<Settlement>,
}

/// Date money between the two of you since the first settlement window (the last 6 months):
/// what each paid (from each person's own transactions labelled Dates), each one's fair share,
/// and repayments logged so far.
pub async fn settle(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<SettleOut>, AppError> {
    let db = &state.db;
    let (couple, who) = crate::jar::couple::require_couple(db, &user_id).await?;
    let (p, partner) = {
        let mut conn = db.acquire().await?;
        let p = local_payload(&mut conn, &couple, Some(who), state.today(), state.utc_offset_minutes).await?;
        let partner = partner_covers(&mut conn, &couple, who, p.monthly_budget.unwrap_or(0), state.today()).await?;
        (p, partner)
    };
    let budget = p.monthly_budget.unwrap_or(0);
    let your_share_bps = if budget > 0 { ((budget - partner).clamp(0, budget) * 10_000) / budget } else { 5_000 };
    let since = format!("{}-01", p.months.first().map(|m| m.month.as_str()).unwrap_or("1970-01"));
    let users = sqlx::query!(r#"SELECT user_0, user_1 FROM couples WHERE couple_id = ?"#, couple).fetch_one(db).await?;
    let paid_by = |uid: Option<String>| {
        let since = since.clone();
        async move {
            match uid {
                Some(u) => sqlx::query_scalar!(
                    r#"SELECT COALESCE(SUM(amount_paise), 0) AS "s!: i64" FROM transactions
                       WHERE user_id = ? AND category IN ('dates', 'date_travel') AND direction = 'debit' AND occurred_on >= ?"#,
                    u,
                    since
                )
                .fetch_one(db)
                .await,
                None => Ok(0),
            }
        }
    };
    let (mine, theirs) = if who == 0 { (users.user_0, users.user_1) } else { (users.user_1, users.user_0) };
    let (you_paid, partner_paid) = tokio::try_join!(paid_by(mine), paid_by(theirs))?;
    let settlements: Vec<Settlement> = sqlx::query!(
        r#"SELECT id AS "id!", payer, amount_paise, on_day, note FROM joy_settlements WHERE couple_id = ? ORDER BY on_day DESC, id DESC"#,
        couple
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|s| Settlement { id: s.id, payer_is_you: s.payer as usize == who, amount_paise: s.amount_paise, on_day: s.on_day, note: s.note })
    .collect();
    // You owe your share of what they paid; they owe their share of what you paid.
    let they_owe = you_paid * (10_000 - your_share_bps) / 10_000;
    let you_owe = partner_paid * your_share_bps / 10_000;
    let repaid: i64 = settlements.iter().map(|s| if s.payer_is_you { s.amount_paise } else { -s.amount_paise }).sum();
    Ok(Json(SettleOut {
        you_paid_paise: you_paid,
        partner_paid_paise: partner_paid,
        your_share_bps,
        balance_paise: they_owe - you_owe + repaid,
        settlements,
    }))
}

#[derive(Deserialize)]
pub struct SettlePayload {
    /// true: you paid your partner back; false: they paid you.
    pub you_paid: bool,
    /// As typed in rupees (read by `validate::paise_from_text`), or the old integer paise in
    /// `amount_paise`: one of them.
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub amount_paise: Option<i64>,
    pub note: Option<String>,
}

pub async fn settle_record(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<SettlePayload>,
) -> Result<Response, AppError> {
    let amount_paise = match crate::validate::required_amount(p.amount.as_deref(), p.amount_paise, "how much").and_then(crate::validate::positive_amount) {
        Ok(v) => v,
        Err(e) => return Ok(invalid_field("amount", e)),
    };
    let (couple, who) = crate::jar::couple::require_couple(&state.db, &user_id).await?;
    let payer = if p.you_paid { who as i64 } else { 1 - who as i64 };
    let today = state.today().to_string();
    let note = p.note.unwrap_or_default();
    sqlx::query!(
        "INSERT INTO joy_settlements (couple_id, payer, amount_paise, on_day, note) VALUES (?, ?, ?, ?, ?)",
        couple,
        payer,
        amount_paise,
        today,
        note
    )
    .execute(&state.db)
    .await?;
    Ok(Json(Done { status: true }).into_response())
}

#[derive(Deserialize)]
pub struct SettlementId {
    pub id: i64,
}

/// Removes one recorded repayment (a mistake, or one that turned out not to have happened).
pub async fn settle_delete(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<SettlementId>,
) -> Result<Json<Done>, AppError> {
    let (couple, _) = crate::jar::couple::require_couple(&state.db, &user_id).await?;
    let gone = sqlx::query("DELETE FROM joy_settlements WHERE id = ? AND couple_id = ?")
        .bind(p.id)
        .bind(&couple)
        .execute(&state.db)
        .await?
        .rows_affected();
    if gone == 0 {
        return Err(crate::jar::common::not_found("No such repayment"));
    }
    Ok(Json(Done { status: true }))
}

#[derive(Serialize)]
pub struct Cleared {
    pub status: bool,
    pub removed: u64,
}

/// Starts settling up from scratch: every recorded repayment goes, so the balance is again just
/// what each of you paid against your shares.
pub async fn settle_clear(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Cleared>, AppError> {
    let (couple, _) = crate::jar::couple::require_couple(&state.db, &user_id).await?;
    let removed = sqlx::query("DELETE FROM joy_settlements WHERE couple_id = ?")
        .bind(&couple)
        .execute(&state.db)
        .await?
        .rows_affected();
    Ok(Json(Cleared { status: true, removed }))
}

/// Puts what your partner covers back to the default (half the monthly budget when there are two
/// of you, nothing when there is one).
pub async fn partner_reset(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<Done>, AppError> {
    let (couple, who) = crate::jar::couple::require_couple(&state.db, &user_id).await?;
    for key in [format!("COVERS_{}", 1 - who)] {
        sqlx::query("DELETE FROM joy_settings WHERE couple_id = ? AND key = ?")
            .bind(&couple)
            .bind(&key)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(Done { status: true }))
}

/// Never treat an expected deposit as received. Decisions expire if the agreed amount changes.
pub async fn contribution(db: &mut SqliteConnection, user: &str, today: Date, amount: i64) -> Result<crate::rules::money::input::Contribution, AppError> {
    use crate::rules::money::input::Contribution;
    let decision: Option<String> = sqlx::query_scalar(
        "SELECT f.decision FROM dates_funding f JOIN couples c ON c.couple_id = f.couple_id
         WHERE f.user_id = ?1 AND (c.user_0 = ?1 OR c.user_1 = ?1) AND f.month = ?2 AND f.amount_paise = ?3"
    ).bind(user).bind(crate::rules::dates::month_key_of(today)).bind(amount).fetch_optional(&mut *db).await?;
    // An explicit return to waiting overrides detection. A real credit releases a front.
    if matches!(decision.as_deref(), None | Some("fronted")) && matched_credit(db, user, today, amount).await?.is_some() {
        return Ok(Contribution::Received);
    }
    Ok(match decision.as_deref() {
        Some("received") => Contribution::Received,
        Some("fronted") => Contribution::Fronted,
        _ => Contribution::Waiting,
    })
}

/// Resolve against the current ledger so a corrected, removed or duplicated
/// alert cannot keep funding a month. Only the owner can use their reference.
pub async fn matched_credit(db: &mut SqliteConnection, user: &str, today: Date, amount: i64) -> Result<Option<String>, AppError> {
    let id: Option<String> = sqlx::query_scalar(
        "SELECT CASE WHEN count(*) = 1 THEN min(t.txn_id) END
         FROM dates_credit_rules r
         JOIN couples c ON c.couple_id=r.couple_id AND (c.user_0=r.user_id OR c.user_1=r.user_id)
         JOIN accounts a ON a.user_id=r.user_id AND a.account_id=r.account_id AND a.role='spending' AND a.locked=0
         JOIN transactions seed ON seed.txn_id=r.txn_id AND seed.user_id=r.user_id AND seed.account_id=r.account_id
             AND seed.merchant=r.merchant AND seed.amount_paise=r.amount_paise AND seed.direction='credit'
         JOIN transactions t ON t.user_id=r.user_id AND t.account_id=r.account_id AND t.amount_paise=r.amount_paise
         WHERE r.user_id=?1 AND r.amount_paise=?2 AND r.month < substr(?3,1,7)
           AND t.occurred_on BETWEEN date(?3,'start of month','-7 days') AND min(?3,date(?3,'start of month','+6 days'))
           AND t.txn_id<>r.txn_id AND t.source='sms' AND t.direction='credit' AND t.card_id IS NULL
           AND lower(trim(t.merchant))=lower(trim(r.merchant)) AND t.category IN ('gifts','income','uncategorized')
           AND coalesce(t.rail,'') NOT IN ('cred','interest','self') AND t.transfer_confirmed_at IS NULL
           AND length(t.rrn)=12 AND t.rrn NOT GLOB '*[^0-9]*' AND t.rrn<>'000000000000'
           AND NOT EXISTS(SELECT 1 FROM transactions x WHERE x.user_id=r.user_id AND x.rrn=t.rrn AND x.txn_id<>t.txn_id)
           AND NOT EXISTS(SELECT 1 FROM moves m WHERE m.user_id=r.user_id AND m.to_txn_id=t.txn_id)
           AND NOT EXISTS(SELECT 1 FROM reserve_answers x WHERE x.user_id=r.user_id AND x.landed_txn_id=t.txn_id)
           AND NOT EXISTS(SELECT 1 FROM grocery_choices x WHERE x.txn_id=t.txn_id)"
    ).bind(user).bind(amount).bind(today.to_string()).fetch_one(db).await?;
    Ok(id)
}

/// Roll only a reviewed calendar month's funded remainder. Keep the existing jar's
/// first-decision-wins rule. A month with no confirmed funding stays in manual review.
pub async fn roll_confirmed(
    db: &mut SqliteConnection, user: &str, today: Date, offset_minutes: i64, look: bool,
) -> Result<Option<bool>, AppError> {
    use crate::rules::dates::month_key_of;
    let Some(last) = today.replace_day(1).ok().and_then(Date::previous_day) else { return Ok(Some(false)) };
    let month = month_key_of(today);
    let couple: Option<String> = sqlx::query_scalar(
        "SELECT c.couple_id FROM couples c JOIN calendar_cutover k ON k.user_id=?1
         WHERE (c.user_0=?1 OR c.user_1=?1) AND k.first_month<=?2
         AND NOT EXISTS (SELECT 1 FROM joy_month_budget b WHERE b.couple_id=c.couple_id AND b.month=?3)",
    ).bind(user).bind(today.to_string()).bind(&month).fetch_optional(&mut *db).await?;
    let Some(couple) = couple else { return Ok(Some(false)) };
    let Some(PartnerMoney { amount, .. }) = partner_money(db, user).await? else { return Ok(Some(false)) };
    if contribution(db, user, last, amount).await? == crate::rules::money::input::Contribution::Waiting { return Ok(Some(false)) }
    let Some(base) = paise_setting(db, &couple, "monthly_budget").await?.filter(|n| *n > 0) else { return Ok(Some(false)) };
    let Some(prev) = dates_month(db, user, last, offset_minutes).await? else { return Ok(Some(false)) };
    let net = amount.saturating_sub(dates_saving(db, &couple, last).await?);
    if net != prev.partner_covers { return Ok(Some(false)) }
    if look { return Ok(None) }
    let carry = prev.budget.saturating_add(prev.carry).saturating_sub(prev.spent).max(0);
    let changed = sqlx::query("INSERT OR IGNORE INTO joy_month_budget(couple_id, month, base, carry) VALUES (?,?,?,?)")
        .bind(couple).bind(month).bind(base).bind(carry).execute(db).await?.rows_affected();
    Ok(Some(changed == 1))
}

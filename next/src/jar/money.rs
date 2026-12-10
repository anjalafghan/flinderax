//! Dates spending seen from the money side: this month's date budget with your share of it, the
//! bank-alert transactions that match a date (`rules::joy_money`), and settling up with your partner.
//! All of it is read from the Dates tables in this database.

use axum::{extract::State, Extension, Json};
use serde::{Deserialize, Serialize};
use time::Date;

use sqlx::SqliteConnection;

use crate::{
    jar::{
        common::{bad_request, AppError},
        couple::couple_of,
    },
    rules::{
        joy_money::{match_dates, your_share, DateSpend, Debit},
        money::{
            calendar::monthly_equivalent,
            input::{Bucket, DatesIn, PlannedDateIn},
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
    let mut tx = db.begin().await?;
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

#[derive(Deserialize)]
pub struct PartnerPayload {
    pub partner_paise: i64,
}

pub async fn set_partner(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<PartnerPayload>,
) -> Result<Json<Done>, AppError> {
    if p.partner_paise < 0 {
        return Err(bad_request("The partner's share can't be negative"));
    }
    if let Some((couple, who)) = couple_of(&state.db, &user_id).await? {
        let key = format!("COVERS_{}", 1 - who);
        let rupees = p.partner_paise.to_string();
        sqlx::query!(
            "INSERT INTO joy_settings (couple_id, key, value) VALUES (?, ?, ?) ON CONFLICT(couple_id, key) DO UPDATE SET value = excluded.value",
            couple,
            key,
            rupees
        )
        .execute(&state.db)
        .await?;
        return Ok(Json(Done { status: true }));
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
    let p = local_payload(&mut conn, &couple, Some(who), today).await?;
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
pub async fn local_payload(db: &mut SqliteConnection, couple: &str, who: Option<usize>, today: Date) -> Result<JoyPayload, AppError> {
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
            spent: jdb::spent_in_month(&mut *db, couple, m).await?,
        });
    }
    let (oldest, newest) = (months_list[0].clone(), months_list[months_list.len() - 1].clone());
    // Kept dates (an unrevealed surprise keeps its amount for the partner, but not its name or day: the day shows as the 1st of its month, so the budget adds up and the month still places it), other date spending,
    // and nights out with a regular: the same rules as Joy's spending API.
    let rows: Vec<(String, String, i64, String, String)> = sqlx::query_as(
        "SELECT 'date:' || h.id,
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?4
                     THEN strftime('%Y-%m-01', COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime')
                     ELSE date(COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime') END,
                MAX(h.actual_cost, 0),
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?4
                     THEN 'A surprise date' ELSE COALESCE(a.title, '') END, 'date'
           FROM joy_history h LEFT JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it' AND h.actual_cost IS NOT NULL
            AND COALESCE(h.planned_at, h.picked_at) <= unixepoch()
            AND strftime('%Y-%m', COALESCE(h.planned_at, h.picked_at), 'unixepoch', 'localtime') BETWEEN ?2 AND ?3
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
pub async fn dates_month(db: &mut SqliteConnection, user_id: &str, today: Date) -> Result<Option<DatesIn>, AppError> {
    let Some((couple, who)) = couple_of(&mut *db, user_id).await? else { return Ok(None) };
    let p = local_payload(db, &couple, Some(who), today).await?;
    let this_month = crate::rules::dates::month_key_of(today);
    let Some(m) = p.months.iter().find(|m| m.month == this_month) else { return Ok(None) };
    // Carry-over is left out: Dates money left at payday goes to savings with the monthly move.
    let Some(budget) = m.budget.filter(|b| *b > 0) else { return Ok(None) };
    let partner = partner_covers(db, &couple, who, budget, today).await?;
    Ok(Some(DatesIn { budget, partner_covers: partner.min(budget), spent: m.spent }))
}

/// Dates kept for `today` or later whose cost is not yet paid: the estimate, less what linked
/// payments already paid, in paise. A surprise still sealed from this user keeps its amount but not
/// its name. (The old app compared with the instant now; the engine has only the day.)
pub async fn planned_dates(db: &mut SqliteConnection, user_id: &str, today: Date) -> Result<Vec<PlannedDateIn>, AppError> {
    let Some((couple, who)) = couple_of(&mut *db, user_id).await? else { return Ok(Vec::new()) };
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT date(h.planned_at, 'unixepoch', 'localtime'),
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?2
                     THEN 'A surprise date' ELSE COALESCE(a.title, 'A date') END,
                MAX(h.est_cost
                    - CASE WHEN EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id) THEN COALESCE(h.actual_cost, 0) ELSE 0 END, 0)
           FROM joy_history h LEFT JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it'
            -- A cost typed by hand is the whole cost; linked payments (an advance, say) are part of it
            -- and already counted as spent, so only the rest is still held.
            AND (h.actual_cost IS NULL OR EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id))
            AND h.planned_at IS NOT NULL AND date(h.planned_at, 'unixepoch', 'localtime') >= ?3 AND h.est_cost > 0
          ORDER BY h.planned_at, h.id",
    )
    .bind(&couple)
    .bind(who as i64)
    .bind(today.to_string())
    .fetch_all(&mut *db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, label, amount)| Some(PlannedDateIn { date: crate::rules::dates::parse_ymd(&day)?, label, amount }))
        .collect())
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
        let p = local_payload(&mut conn, &couple, Some(who), state.today()).await?;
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
    pub amount_paise: i64,
    pub note: Option<String>,
}

pub async fn settle_record(
    State(state): State<AppState>,
    Extension((user_id, _)): User,
    Json(p): Json<SettlePayload>,
) -> Result<Json<Done>, AppError> {
    if p.amount_paise <= 0 {
        return Err(bad_request("The amount must be more than zero"));
    }
    let (couple, who) = crate::jar::couple::require_couple(&state.db, &user_id).await?;
    let payer = if p.you_paid { who as i64 } else { 1 - who as i64 };
    let today = state.today().to_string();
    let note = p.note.unwrap_or_default();
    sqlx::query!(
        "INSERT INTO joy_settlements (couple_id, payer, amount_paise, on_day, note) VALUES (?, ?, ?, ?, ?)",
        couple,
        payer,
        p.amount_paise,
        today,
        note
    )
    .execute(&state.db)
    .await?;
    Ok(Json(Done { status: true }))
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

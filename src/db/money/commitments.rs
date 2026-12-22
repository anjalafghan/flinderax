//! Fixed payments, income and the person's money settings, as the engine reads them.

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::rules::money::{
    account::sql::DATES,
    calendar::{parse_year_month, Freq},
    input::{Bucket, CommitmentIn, Household, IncomeIn, SettingsIn},
};

/// Every card EMI (`card_emis`) as a savings payment paid by its card (S6-R1): migration 0032's
/// statement, run by the importer after it copies an old database (a test keeps them the same).
pub const CARD_EMIS_TO_COMMITMENTS: &str = "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, active, start_month, end_month, created_at, bucket, frequency, card_id)
SELECT e.emi_id, c.user_id, e.label, e.monthly_paise, COALESCE(c.due_day, 1), c.pay_from_account_id, 'emi', 1,
       COALESCE(e.as_of_month, substr(e.created_at, 1, 7)),
       printf('%04d-%02d',
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) / 12,
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) % 12 + 1),
       e.created_at, 'savings', 'monthly', e.card_id
  FROM card_emis e JOIN cards c ON c.card_id = e.card_id
 WHERE NOT EXISTS (SELECT 1 FROM commitments x WHERE x.commitment_id = e.emi_id);";

/// One card EMI (`?1`, its `emi_id`) written into the payments list as the migration writes them
/// all, after the card form or a bank text added or changed it (S6-R1): added under the EMI's id,
/// or, when it is there, its label, amount, last month (from `months_left` as of its
/// `as_of_month`), card and pay-from account follow; its first month, day and anything else the
/// person set on the payment stay.
const MIRROR_CARD_EMI: &str = "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, active, start_month, end_month, created_at, bucket, frequency, card_id)
SELECT e.emi_id, c.user_id, e.label, e.monthly_paise, COALESCE(c.due_day, 1), c.pay_from_account_id, 'emi', 1,
       COALESCE(e.as_of_month, substr(e.created_at, 1, 7)),
       printf('%04d-%02d',
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) / 12,
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) % 12 + 1),
       e.created_at, 'savings', 'monthly', e.card_id
  FROM card_emis e JOIN cards c ON c.card_id = e.card_id
 WHERE e.emi_id = ?1
ON CONFLICT (commitment_id) DO UPDATE SET label = excluded.label, amount_paise = excluded.amount_paise, end_month = excluded.end_month,
       card_id = excluded.card_id, account_id = excluded.account_id";

/// Writes card EMI `emi_id` into the payments list ([`MIRROR_CARD_EMI`]).
pub async fn mirror_card_emi(conn: &mut SqliteConnection, emi_id: &str) -> sqlx::Result<()> {
    sqlx::query(MIRROR_CARD_EMI).bind(emi_id).execute(conn).await?;
    Ok(())
}

/// A card EMI deleted on the card (or with its card): its payment ends the month before `month`
/// (`YYYY-MM`, this month), so the months it was paid stay; one that never reached a past month is
/// deleted. Only the user's own card-paid payment under that id is touched.
pub async fn end_card_emi(conn: &mut SqliteConnection, user_id: &str, emi_id: &str, month: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM commitments WHERE commitment_id = ?1 AND user_id = ?2 AND card_id IS NOT NULL AND COALESCE(start_month, ?3) >= ?3")
        .bind(emi_id)
        .bind(user_id)
        .bind(month)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE commitments
            SET end_month = printf('%04d-%02d', (CAST(substr(?3, 1, 4) AS INTEGER) * 12 + CAST(substr(?3, 6, 2) AS INTEGER) - 2) / 12,
                                                (CAST(substr(?3, 1, 4) AS INTEGER) * 12 + CAST(substr(?3, 6, 2) AS INTEGER) - 2) % 12 + 1)
          WHERE commitment_id = ?1 AND user_id = ?2 AND card_id IS NOT NULL AND (end_month IS NULL OR end_month >= ?3)",
    )
    .bind(emi_id)
    .bind(user_id)
    .bind(month)
    .execute(conn)
    .await?;
    Ok(())
}

/// [`end_card_emi`] for every EMI on `card_id` (the card is being deleted): none of them is paid
/// from an account instead.
pub async fn end_card_emis_of(conn: &mut SqliteConnection, user_id: &str, card_id: &str, month: &str) -> sqlx::Result<()> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT e.emi_id FROM card_emis e JOIN cards c ON c.card_id = e.card_id WHERE e.card_id = ? AND c.user_id = ?")
        .bind(card_id)
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
    for id in ids {
        end_card_emi(conn, user_id, &id, month).await?;
    }
    Ok(())
}

/// The payments list changed card EMI `id` (m2): the card's EMI follows, so a later edit on the card
/// never brings back what was ended or deleted here. Ended (`end_month`, `YYYY-MM`): its months left
/// as of its `as_of_month` run to that month, never more than it had. Deleted (`None` and
/// `deleted`): the card's EMI goes too.
pub async fn sync_card_emi(conn: &mut SqliteConnection, user_id: &str, id: &str, end_month: Option<&str>, deleted: bool) -> sqlx::Result<()> {
    let owned = "card_id IN (SELECT card_id FROM cards WHERE user_id = ?2)";
    if deleted {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM card_emis WHERE emi_id = ?1 AND {owned}"))).bind(id).bind(user_id).execute(conn).await?;
        return Ok(());
    }
    let Some(end) = end_month else { return Ok(()) };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE card_emis
            SET months_left = MAX(0, MIN(months_left,
                (CAST(substr(?3, 1, 4) AS INTEGER) * 12 + CAST(substr(?3, 6, 2) AS INTEGER))
              - (CAST(substr(COALESCE(as_of_month, substr(created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(as_of_month, substr(created_at, 1, 7)), 6, 2) AS INTEGER)) + 1))
          WHERE emi_id = ?1 AND {owned}"
    )))
    .bind(id)
    .bind(user_id)
    .bind(end)
    .execute(conn)
    .await?;
    Ok(())
}

/// A card's pay-from account changed (m3): the payments it pays are paid from the new one.
pub async fn follow_card_pay_from(conn: &mut SqliteConnection, user_id: &str, card_id: &str, pay_from: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE commitments SET account_id = ?3 WHERE user_id = ?1 AND card_id = ?2").bind(user_id).bind(card_id).bind(pay_from).execute(conn).await?;
    Ok(())
}

/// One stored commitment row.
#[derive(sqlx::FromRow)]
struct CommitmentRow {
    commitment_id: String,
    label: String,
    amount_paise: i64,
    day_of_month: i64,
    account_id: Option<String>,
    bucket: String,
    frequency: String,
    due_month: Option<i64>,
    every_months: i64,
    first_month: Option<String>,
    to_account_id: Option<String>,
    active: bool,
    start_month: Option<String>,
    end_month: Option<String>,
    waiting_from: Option<String>,
    /// Paid into an account kept for Dates.
    for_dates: bool,
    category: String,
    spread: bool,
    card_id: Option<String>,
    paused_until: Option<String>,
}

/// Every fixed payment of the user (active or not), in the order they were made: the old
/// `dashboard::load_commitments`. A payment into an account kept for Dates (a trips RD) is Dates
/// money, whatever its bucket.
pub async fn load_commitments(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<CommitmentIn>> {
    let rows: Vec<CommitmentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.commitment_id, c.label, c.amount_paise, c.day_of_month, c.account_id, c.bucket, c.frequency, c.due_month,
                c.every_months, c.first_month, c.to_account_id, c.active, c.start_month, c.end_month, c.waiting_from,
                EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = c.to_account_id AND a.purpose = {DATES}) AS for_dates,
                c.category, c.spread, c.card_id, c.paused_until
           FROM commitments c WHERE c.user_id = ? ORDER BY c.rowid"
    )))
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|c| CommitmentIn {
            id: c.commitment_id,
            label: c.label,
            amount: c.amount_paise,
            day: c.day_of_month.clamp(1, 31) as u8,
            account_id: c.account_id,
            active: c.active,
            bucket: if c.for_dates { Bucket::Dates } else { Bucket::parse(&c.bucket).unwrap_or(Bucket::Needs) },
            freq: Freq::from_columns(&c.frequency, c.every_months, c.first_month.as_deref()),
            due_month: c.due_month.and_then(|m| u8::try_from(m).ok()),
            to_account_id: c.to_account_id,
            start_month: c.start_month.as_deref().and_then(parse_year_month),
            end_month: c.end_month.as_deref().and_then(parse_year_month),
            waiting_from: c.waiting_from.as_deref().and_then(parse_year_month),
            category: c.category,
            spread: c.spread,
            card_id: c.card_id,
            paused_until: c.paused_until.as_deref().and_then(parse_year_month),
        })
        .collect())
}

/// Every income source of the user with its id, in the order they were made.
pub async fn load_incomes(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<(String, IncomeIn)>> {
    let dates: Option<(String, String)> = sqlx::query_as("SELECT bridge_start, first_month FROM calendar_cutover WHERE user_id = ?")
        .bind(user_id).fetch_optional(&mut *conn).await?;
    let cutover = dates.and_then(|(a, b)| Some(crate::rules::money::calendar::Cutover {
        bridge_start: crate::rules::dates::parse_ymd(&a)?, first_month: crate::rules::dates::parse_ymd(&b)?,
    }));
    let rows: Vec<(String, String, i64, i64, Option<String>)> =
        sqlx::query_as("SELECT income_id, label, amount_paise, day_of_month, account_id FROM income_sources WHERE user_id = ? ORDER BY rowid")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, label, amount, day, account_id)| (id, IncomeIn { cutover, label, amount, day: day.clamp(1, 31) as u8, account_id }))
        .collect())
}

/// The person's money settings (`user_settings`), the defaults where there is no row.
#[derive(Debug, Clone)]
pub struct MoneySettings {
    pub plan: SettingsIn,
    /// Post salary and fixed payments to balances on their dates.
    pub auto_post: bool,
}

type SettingsRow = (Option<i64>, Option<i64>, i64, Option<i64>, i64, bool, Option<i64>, Option<i64>);

/// The old `plan::load_settings`: allocation day 10, recovery over 3 months, auto-posting on.
pub async fn load_settings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<MoneySettings> {
    let row: Option<SettingsRow> = sqlx::query_as(
        "SELECT spending_paise, spending_bps, allocation_day, savings_floor_paise, recovery_months, auto_post,
                green_per_week_paise, pays_next_month_from_day
           FROM user_settings WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    let (spending, spending_bps, allocation_day, savings_floor, recovery_months, auto_post, green, next_from) =
        row.unwrap_or((None, None, 10, None, 3, true, None, None));
    let d = Household::default();
    Ok(MoneySettings {
        plan: SettingsIn {
            spending,
            spending_bps,
            allocation_day: allocation_day.clamp(1, 31) as u8,
            savings_floor,
            recovery_months,
            household: Household {
                green_per_week: green.unwrap_or(d.green_per_week),
                pays_next_month_from_day: next_from.and_then(|v| u8::try_from(v).ok()).unwrap_or(d.pays_next_month_from_day),
                calendar_budget: false,
            },
        },
        auto_post,
    })
}

// ---------- the forms' reads and writes ----------

/// A fixed payment as its form shows it (`GET /api/plan/commitment/list`).
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct CommitmentOut {
    pub commitment_id: String,
    pub label: String,
    pub amount_paise: i64,
    pub day_of_month: i64,
    pub account_id: Option<String>,
    pub category: String,
    /// needs | savings | wants
    pub bucket: String,
    /// monthly | yearly
    pub frequency: String,
    /// 1-12, for a yearly bill.
    pub due_month: Option<i64>,
    /// 1 for a plain monthly bill; 2-11 for one due every that many months.
    pub every_months: i64,
    /// `2026-12`: the first month a bill every few months is due.
    pub first_month: Option<String>,
    /// `2026-12`: the month it was first due, while it is put off.
    pub waiting_from: Option<String>,
    pub to_account_id: Option<String>,
    pub active: bool,
    pub start_month: Option<String>,
    pub end_month: Option<String>,
    /// Paid in small bits through the month by the spending account's debits of its category.
    pub spread: bool,
    /// The card that pays it (S6-R1): its money is the card's pay-from account's (`account_id`).
    pub card_id: Option<String>,
    /// `2027-01`: paused up to and including that month.
    pub paused_until: Option<String>,
    /// A card's EMI, the same record as on the card's page: one entry, counted once.
    pub emi: bool,
}

pub async fn list_commitments(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<CommitmentOut>> {
    sqlx::query_as(
        "SELECT commitment_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month, every_months,
                first_month, waiting_from, to_account_id, active, start_month, end_month, spread, card_id, paused_until,
                EXISTS (SELECT 1 FROM card_emis e WHERE e.emi_id = commitment_id) AS emi
           FROM commitments WHERE user_id = ? ORDER BY day_of_month, rowid",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await
}

/// A fixed payment as its form saves it, already checked and resolved.
pub struct CommitmentWrite<'a> {
    pub label: &'a str,
    pub amount_paise: i64,
    pub day_of_month: i64,
    pub account_id: Option<&'a str>,
    pub category: &'a str,
    pub bucket: &'a str,
    pub frequency: &'a str,
    pub due_month: Option<i64>,
    pub every_months: i64,
    pub first_month: Option<&'a str>,
    pub to_account_id: Option<&'a str>,
    pub active: bool,
    pub start_month: Option<&'a str>,
    pub end_month: Option<&'a str>,
    pub spread: bool,
    pub card_id: Option<&'a str>,
    pub paused_until: Option<&'a str>,
}

pub async fn insert_commitment(conn: &mut SqliteConnection, user_id: &str, id: &str, c: &CommitmentWrite<'_>, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, bucket, frequency, due_month,
                every_months, first_month, to_account_id, active, start_month, end_month, spread, card_id, paused_until, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(user_id)
    .bind(c.label)
    .bind(c.amount_paise)
    .bind(c.day_of_month)
    .bind(c.account_id)
    .bind(c.category)
    .bind(c.bucket)
    .bind(c.frequency)
    .bind(c.due_month)
    .bind(c.every_months)
    .bind(c.first_month)
    .bind(c.to_account_id)
    .bind(c.active)
    .bind(c.start_month)
    .bind(c.end_month)
    .bind(c.spread)
    .bind(c.card_id)
    .bind(c.paused_until)
    .bind(crate::time::to_rfc3339(now))
    .execute(conn)
    .await?;
    Ok(())
}

/// A new first month is a new schedule: it is no longer waiting on one put off. Whether it was theirs.
pub async fn update_commitment(conn: &mut SqliteConnection, user_id: &str, id: &str, c: &CommitmentWrite<'_>) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "UPDATE commitments SET label = ?, amount_paise = ?, day_of_month = ?, account_id = ?, category = ?, bucket = ?, frequency = ?,
                due_month = ?, every_months = ?, first_month = ?, to_account_id = ?, active = ?, start_month = ?, end_month = ?, spread = ?,
                card_id = ?, paused_until = ?,
                waiting_from = CASE WHEN first_month IS ? THEN waiting_from ELSE NULL END
          WHERE commitment_id = ? AND user_id = ?",
    )
    .bind(c.label)
    .bind(c.amount_paise)
    .bind(c.day_of_month)
    .bind(c.account_id)
    .bind(c.category)
    .bind(c.bucket)
    .bind(c.frequency)
    .bind(c.due_month)
    .bind(c.every_months)
    .bind(c.first_month)
    .bind(c.to_account_id)
    .bind(c.active)
    .bind(c.start_month)
    .bind(c.end_month)
    .bind(c.spread)
    .bind(c.card_id)
    .bind(c.paused_until)
    .bind(c.first_month)
    .bind(id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// What an update leaves out keeps: frequency, category, active, every_months, first_month, spread.
pub type StoredCadence = (String, String, bool, i64, Option<String>, bool, Option<String>, Option<String>);

pub async fn stored_cadence(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<StoredCadence>> {
    sqlx::query_as("SELECT frequency, category, active, every_months, first_month, spread, card_id, paused_until FROM commitments WHERE commitment_id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(conn)
        .await
}

/// The card a fixed payment is an EMI on: its name. `None` when it is not a card's EMI.
pub async fn emi_card(conn: &mut SqliteConnection, id: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT c.card_name FROM card_emis e JOIN cards c ON c.card_id = e.card_id WHERE e.emi_id = ?").bind(id).fetch_optional(conn).await
}

/// The account that pays card `card_id`'s bill, when the card is `user_id`'s: `None` when it is not
/// theirs, `Some(None)` when the card has no pay-from account.
pub async fn card_pay_from(conn: &mut SqliteConnection, user_id: &str, card_id: &str) -> sqlx::Result<Option<Option<String>>> {
    sqlx::query_scalar("SELECT pay_from_account_id FROM cards WHERE card_id = ? AND user_id = ?").bind(card_id).bind(user_id).fetch_optional(conn).await
}

/// Stores a put-off (or undone) cadence.
pub async fn store_put_off(conn: &mut SqliteConnection, user_id: &str, id: &str, first_month: &str, waiting_from: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE commitments SET first_month = ?, waiting_from = ? WHERE commitment_id = ? AND user_id = ?")
        .bind(first_month)
        .bind(waiting_from)
        .bind(id)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Deletes a row of `table` (`commitments` or `income_sources`) by its id column. Whether it was theirs.
pub async fn delete_row(conn: &mut SqliteConnection, user_id: &str, table: Table, id: &str) -> sqlx::Result<bool> {
    let sql = match table {
        Table::Commitments => "DELETE FROM commitments WHERE commitment_id = ? AND user_id = ?",
        Table::Incomes => "DELETE FROM income_sources WHERE income_id = ? AND user_id = ?",
    };
    Ok(sqlx::query(sql).bind(id).bind(user_id).execute(conn).await?.rows_affected() > 0)
}

#[derive(Debug, Clone, Copy)]
pub enum Table {
    Commitments,
    Incomes,
}

/// An income source as its form shows it.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct IncomeOut {
    pub income_id: String,
    pub label: String,
    pub amount_paise: i64,
    pub day_of_month: i64,
    pub account_id: Option<String>,
}

pub async fn list_incomes(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<IncomeOut>> {
    sqlx::query_as("SELECT income_id, label, amount_paise, day_of_month, account_id FROM income_sources WHERE user_id = ? ORDER BY day_of_month, rowid")
        .bind(user_id)
        .fetch_all(conn)
        .await
}

pub async fn insert_income(conn: &mut SqliteConnection, user_id: &str, i: &IncomeOut, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(&i.income_id)
        .bind(user_id)
        .bind(&i.label)
        .bind(i.amount_paise)
        .bind(i.day_of_month)
        .bind(&i.account_id)
        .bind(crate::time::to_rfc3339(now))
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn income_is_theirs(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM income_sources WHERE income_id = ? AND user_id = ?)").bind(id).bind(user_id).fetch_one(conn).await
}

/// Whether it was theirs.
pub async fn update_income(conn: &mut SqliteConnection, user_id: &str, i: &IncomeOut) -> sqlx::Result<bool> {
    let r = sqlx::query("UPDATE income_sources SET label = ?, amount_paise = ?, day_of_month = ?, account_id = ? WHERE income_id = ? AND user_id = ?")
        .bind(&i.label)
        .bind(i.amount_paise)
        .bind(i.day_of_month)
        .bind(&i.account_id)
        .bind(&i.income_id)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(r.rows_affected() > 0)
}

/// The person's settings as `GET /api/plan/settings/get` shows them and `update` saves them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, sqlx::FromRow, ts_rs::TS)]
pub struct PlanSettings {
    /// Never post expected income to cash. Omitted by older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub verified_income_only: Option<bool>,
    /// Every budget runs from the 1st to the month's end, as Dates does, instead of payday to payday.
    /// Left out of a save, it stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub calendar_months: Option<bool>,
    /// Monthly spending allowance as an amount. Set this or `spending_bps`, not both.
    pub spending_paise: Option<i64>,
    /// As a share of income in basis points (2500 = 25%). Neither set: the default share.
    pub spending_bps: Option<i64>,
    /// Day of the month the savings and needs money should have reached the reserve.
    pub allocation_day: i64,
    /// Savings in the reserve that card bills must not eat. `null` = no floor.
    pub savings_floor_paise: Option<i64>,
    /// Pay periods over which an overspend is paid back.
    pub recovery_months: i64,
    /// 0 = Sunday .. 6 = Saturday. Left out of a save: Monday.
    #[serde(default = "monday")]
    pub week_start: i64,
    /// Post salary and fixed payments to balances on their dates.
    #[serde(default = "yes")]
    pub auto_post: bool,
    /// Money left a week at or above this is "green". Left out of a save, the stored value stays;
    /// 0 puts the default back.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub green_per_week_paise: Option<i64>,
    /// Pay arriving on or after this day is next month's money. Left out of a save, the stored
    /// value stays; 0 puts the default back.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub pays_next_month_from_day: Option<i64>,
    /// Names on the holder's own accounts, one per line (or comma-separated): money to or from them
    /// is a transfer. Left out of a save, the stored value stays.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub holder_names: Option<String>,
}

fn monday() -> i64 {
    1
}

fn yes() -> bool {
    true
}

impl Default for PlanSettings {
    fn default() -> Self {
        Self {
            verified_income_only: None,
            calendar_months: None,
            spending_paise: None,
            spending_bps: None,
            allocation_day: 10,
            savings_floor_paise: None,
            recovery_months: 3,
            week_start: 1,
            auto_post: true,
            green_per_week_paise: None,
            pays_next_month_from_day: None,
            holder_names: Some(String::new()),
        }
    }
}

pub async fn plan_settings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<PlanSettings> {
    let row: Option<PlanSettings> = sqlx::query_as(
        "SELECT spending_paise, spending_bps, allocation_day, savings_floor_paise, recovery_months, week_start, auto_post,
                green_per_week_paise, pays_next_month_from_day, holder_names,
                (SELECT 1 FROM verified_income_only v WHERE v.user_id = user_settings.user_id UNION SELECT 1 FROM calendar_cutover c WHERE c.user_id = user_settings.user_id) AS verified_income_only,
                (SELECT 1 FROM calendar_cutover c WHERE c.user_id = user_settings.user_id) AS calendar_months
           FROM user_settings WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    Ok(row.unwrap_or_default())
}

/// Saves checked settings. The household rules and holder names change only when sent; a household
/// rule of 0 puts its default back.
pub async fn income_policy(conn: &mut SqliteConnection, user: &str, verified: bool) -> sqlx::Result<()> {
    let statement = if verified { "INSERT OR IGNORE INTO verified_income_only(user_id) VALUES (?)" } else { "DELETE FROM verified_income_only WHERE user_id = ?" };
    sqlx::query(statement).bind(user).execute(conn).await?;
    Ok(())
}

/// Months from the 1st, or payday to payday. Turned on, the period running now goes on to the end of
/// `today`'s month (nothing already moved or put by changes period), and the next starts on the 1st.
pub async fn calendar_months(conn: &mut SqliteConnection, user: &str, on: bool, today: time::Date) -> sqlx::Result<()> {
    use crate::rules::{dates::parse_ymd, money::calendar::{day_in_month_offset, pay_period}};
    let had: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM calendar_cutover WHERE user_id = ?)").bind(user).fetch_one(&mut *conn).await?;
    if had == on {
        return Ok(());
    }
    let next_from = load_settings(conn, user).await?.plan.household.pays_next_month_from_day;
    let incomes: Vec<IncomeIn> = load_incomes(conn, user).await?.into_iter().map(|(_, i)| i).collect();
    let main: Vec<IncomeIn> = incomes.into_iter().max_by_key(|i| i.amount).map(|i| IncomeIn { cutover: None, ..i }).into_iter().collect();
    // A goal skipped for a month still to come is kept under that month's first day, so it moves
    // with it: pay late in a month (from `next_from`) starts the next month's money.
    let late = main.first().is_some_and(|i| i.day >= next_from);
    let ahead: Vec<(String, String)> = sqlx::query_as("SELECT k.goal_id, k.period_key FROM goal_skips k JOIN goals g ON g.goal_id = k.goal_id WHERE g.user_id = ? AND k.period_key > ?")
        .bind(user)
        .bind(today.to_string())
        .fetch_all(&mut *conn)
        .await?;
    for (goal, key) in ahead {
        let Some(d) = parse_ymd(&key) else { continue };
        let moved = match (on, main.first()) {
            (true, _) => day_in_month_offset(d, i32::from(late), 1),
            (false, Some(pay)) => day_in_month_offset(d, -i32::from(late), pay.day),
            (false, None) => continue,
        };
        sqlx::query("UPDATE OR REPLACE goal_skips SET period_key = ? WHERE goal_id = ? AND period_key = ?").bind(moved.to_string()).bind(goal).bind(key).execute(&mut *conn).await?;
    }
    if !on {
        sqlx::query("DELETE FROM calendar_cutover WHERE user_id = ?").bind(user).execute(conn).await?;
        return Ok(());
    }
    let first = day_in_month_offset(today, 1, 1);
    // Never on the 1st itself, nor without pay: the month is then its own start.
    let start = if main.is_empty() { today } else { pay_period(today, &main).start };
    sqlx::query("INSERT OR IGNORE INTO calendar_cutover (user_id, bridge_start, first_month) VALUES (?, ?, ?)")
        .bind(user)
        .bind(start.to_string())
        .bind(first.to_string())
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn save_settings(conn: &mut SqliteConnection, user_id: &str, p: &PlanSettings) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO user_settings (user_id, spending_paise, spending_bps, allocation_day, savings_floor_paise, recovery_months, week_start, auto_post)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET spending_paise = excluded.spending_paise, spending_bps = excluded.spending_bps,
            allocation_day = excluded.allocation_day, savings_floor_paise = excluded.savings_floor_paise,
            recovery_months = excluded.recovery_months, week_start = excluded.week_start, auto_post = excluded.auto_post",
    )
    .bind(user_id)
    .bind(p.spending_paise)
    .bind(p.spending_bps)
    .bind(p.allocation_day)
    .bind(p.savings_floor_paise)
    .bind(p.recovery_months)
    .bind(p.week_start)
    .bind(p.auto_post)
    .execute(&mut *conn)
    .await?;
    if let Some(g) = p.green_per_week_paise {
        sqlx::query("UPDATE user_settings SET green_per_week_paise = NULLIF(?, 0) WHERE user_id = ?").bind(g).bind(user_id).execute(&mut *conn).await?;
    }
    if let Some(d) = p.pays_next_month_from_day {
        sqlx::query("UPDATE user_settings SET pays_next_month_from_day = NULLIF(?, 0) WHERE user_id = ?").bind(d).bind(user_id).execute(&mut *conn).await?;
    }
    if let Some(names) = &p.holder_names {
        sqlx::query("UPDATE user_settings SET holder_names = ? WHERE user_id = ?").bind(names).bind(user_id).execute(&mut *conn).await?;
    }
    Ok(())
}

/// The budget settings back to their defaults; holder names and the rest of the row stay.
pub async fn reset_settings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<()> {
    let d = PlanSettings::default();
    sqlx::query(
        "UPDATE user_settings SET spending_paise = NULL, spending_bps = NULL, allocation_day = ?, savings_floor_paise = NULL,
                recovery_months = ?, week_start = ?, auto_post = ?, green_per_week_paise = NULL, pays_next_month_from_day = NULL
          WHERE user_id = ?",
    )
    .bind(d.allocation_day)
    .bind(d.recovery_months)
    .bind(d.week_start)
    .bind(d.auto_post)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

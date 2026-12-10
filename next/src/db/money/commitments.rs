//! Fixed payments, income and the person's money settings, as the engine reads them.

use sqlx::SqliteConnection;

use crate::rules::money::{
    calendar::{parse_year_month, Freq},
    input::{Bucket, CommitmentIn, Household, IncomeIn, SettingsIn},
};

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
}

/// Every fixed payment of the user (active or not), in the order they were made: the old
/// `dashboard::load_commitments`. A payment into an account kept for Dates (a trips RD) is Dates
/// money, whatever its bucket.
pub async fn load_commitments(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<CommitmentIn>> {
    let rows: Vec<CommitmentRow> = sqlx::query_as(
        "SELECT c.commitment_id, c.label, c.amount_paise, c.day_of_month, c.account_id, c.bucket, c.frequency, c.due_month,
                c.every_months, c.first_month, c.to_account_id, c.active, c.start_month, c.end_month, c.waiting_from,
                EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = c.to_account_id AND a.purpose = 'dates') AS for_dates,
                c.category, c.spread
           FROM commitments c WHERE c.user_id = ? ORDER BY c.rowid",
    )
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
        })
        .collect())
}

/// Every income source of the user with its id, in the order they were made.
pub async fn load_incomes(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<(String, IncomeIn)>> {
    let rows: Vec<(String, String, i64, i64, Option<String>)> =
        sqlx::query_as("SELECT income_id, label, amount_paise, day_of_month, account_id FROM income_sources WHERE user_id = ? ORDER BY rowid")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, label, amount, day, account_id)| (id, IncomeIn { label, amount, day: day.clamp(1, 31) as u8, account_id }))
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
            },
        },
        auto_post,
    })
}

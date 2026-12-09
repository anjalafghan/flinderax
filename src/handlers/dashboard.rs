//! `GET /api/dashboard/summary`: loads everything for the user and runs the pure planner.
//! `GET /api/dashboard/history`: net worth over time and the other tracker panels.

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use time::{Date};

use crate::{
    handlers::{
        autopost,
        card_cycle::{load_breakdowns, spent_this_period},
        common::{today_local, AppError},
        moves::coverage,
        plan::load_settings,
    },
    models::AppState,
    planner::{
        self,
        history::{monthly_net_worth, MonthPoint, Point}, parse_year_month, AccountIn, AllocationState, Bucket, CardIn, CommitmentIn, Freq, IncomeIn,
        DatesIn, PartnerIn, PlanInput, PlannedDateIn, Role, SettingsIn, Summary,
    },
};

fn parse_db_date(ts: &str) -> Option<Date> {
    crate::planner::dates::parse_ymd_prefix(ts)
}

/// The ledger key for a card's bill due on `due` (see `handlers::moves`).
pub(crate) fn bill_key(card_id: &str, due: Option<Date>) -> String {
    format!("{}:{}", card_id, due.map_or("none".to_string(), |d| d.to_string()))
}

/// Everything the planner needs for `user_id` as of `today`.
pub async fn load_input(db: &sqlx::SqlitePool, user_id: &str, today: Date) -> Result<PlanInput, AppError> {
    let accounts: Vec<AccountIn> = sqlx::query!(
        r#"SELECT account_id AS "account_id!", name, balance_paise, locked AS "locked: bool", role,
                  updated_at AS "updated_at: String"
           FROM accounts WHERE user_id = ?"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|a| AccountIn {
        id: a.account_id,
        name: a.name,
        balance: a.balance_paise,
        locked: a.locked,
        role: Role::parse(&a.role),
        updated: parse_db_date(&a.updated_at),
    })
    .collect();

    let incomes: Vec<IncomeIn> = sqlx::query!(
        "SELECT label, amount_paise, day_of_month, account_id FROM income_sources WHERE user_id = ?",
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|i| IncomeIn { label: i.label, amount: i.amount_paise, day: i.day_of_month as u8, account_id: i.account_id })
    .collect();

    let mut incomes = incomes;
    // A partner's monthly money lands in the spending account with the main pay, so it never
    // starts a pay period of its own.
    let partner = match crate::handlers::joy::partner_money(db, user_id).await? {
        Some(p) => {
            let day = incomes.iter().max_by_key(|i| i.amount).map_or(1, |i| i.day);
            let spend = accounts.iter().find(|a| a.role == Role::Spending && !a.locked).map(|a| a.id.clone());
            incomes.push(IncomeIn { label: format!("{}'s share", p.name.as_deref().unwrap_or("Partner")), amount: p.amount, day, account_id: spend });
            PartnerIn { amount: p.amount }
        }
        None => PartnerIn::default(),
    };

    let commitments = load_commitments(db, user_id).await?;

    let period = planner::pay_period(today, &incomes);
    let cov = coverage(db, user_id).await?;
    let spent = spent_this_period(db, user_id, period.start, today).await?;
    let covered = |key: &str| cov.get(key).map_or(0, |c| c.0);

    let cards: Vec<CardIn> = load_breakdowns(db, user_id, None, today)
        .await?
        .into_iter()
        .map(|b| CardIn {
            due_covered: covered(&bill_key(&b.card_id, b.due_date)),
            next_covered: covered(&bill_key(&b.card_id, b.next_due_date)),
            spent_this_period: spent.get(&b.card_id).map(|s| s.0),
            tracked_since: spent.get(&b.card_id).map(|s| s.1),
            card_id: b.card_id,
            name: b.card_name,
            due_now: b.due_now_paise,
            due_date: b.due_date,
            next_bill_est: b.next_bill_est_paise,
            next_due_date: b.next_due_date,
            last_updated: b.last_updated_date,
            pay_from: b.pay_from_account_id,
        })
        .collect();

    let planned_dates = load_planned_dates(db, user_id).await?;
    let goals = crate::handlers::goals::load_goals(db, user_id, period.start).await?;
    let spread: Vec<planner::spend::Spread> = sqlx::query_as::<_, (String, String)>(
        "SELECT commitment_id, category FROM commitments WHERE user_id = ? AND spread = 1 AND active = 1",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|(commitment_id, category)| planner::spend::Spread { commitment_id, category })
    .collect();
    let seen = bank_spend_and_paid(db, user_id, period.start, today, &commitments, &spread).await?;
    let (bank_spent, paid_commitments) = (seen.spent, seen.paid);
    let spread = seen.spread_paid.into_iter().map(|(commitment_id, paid)| planner::SpreadPaid { commitment_id, paid }).collect();
    // Dates is a nice-to-have here: a Dates problem must never take Safe to Spend down with it.
    let dates: Option<DatesIn> = crate::handlers::joy::dates_month(db, user_id, today).await.unwrap_or_else(|_| {
        tracing::warn!("dates month for the planner failed");
        None
    });
    let s = load_settings(db, user_id).await?;
    let (moved, skipped) = cov.get(&period.start.to_string()).copied().unwrap_or((0, 0));
    let set_asides: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT commitment_id, due_on, SUM(amount_paise) FROM bill_set_asides WHERE user_id = ? GROUP BY commitment_id, due_on",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let bill_set_asides = set_asides
        .into_iter()
        .filter_map(|(commitment_id, due, amount)| Some(crate::planner::BillSetAside { commitment_id, due: crate::planner::dates::parse_ymd_prefix(&due)?, amount }))
        .collect();
    Ok(PlanInput {
        today,
        accounts,
        incomes,
        commitments,
        cards,
        settings: SettingsIn {
            spending: s.spending_paise,
            spending_bps: s.spending_bps,
            allocation_day: s.allocation_day as u8,
            savings_floor: s.savings_floor_paise,
            recovery_months: s.recovery_months,
            household: s.household(),
        },
        allocation: AllocationState { moved, skipped },
        planned_dates,
        goals,
        bank_spent,
        partner,
        paid_commitments,
        dates,
        bill_set_asides,
        spread,
    })
}

/// Spent from the spending account(s) from `start` to `today`, less refunds there, leaving out the
/// lines that pay a fixed payment of that account on its date (see `planner::spend`), plus the ids of
/// the fixed payments seen paid in the window.
pub(crate) async fn bank_spend_and_paid(
    db: &sqlx::SqlitePool,
    user_id: &str,
    start: Date,
    today: Date,
    commitments: &[CommitmentIn],
    spread: &[planner::spend::Spread],
) -> Result<planner::spend::SpendSeen, AppError> {
    // Every debit, whatever its category: a bill tagged "bills" still marks its fixed payment paid.
    // Which ones count as spending is decided in `planner::spend`.
    let rows: Vec<(String, bool, i64, String, String)> = sqlx::query_as(
        "SELECT t.occurred_on, t.direction = 'debit', t.amount_paise, t.account_id, t.category
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ? AND a.role = 'spending' AND t.occurred_on >= ? AND t.occurred_on <= ?
            AND (t.direction = 'debit' OR t.category = 'refund')",
    )
    .bind(user_id)
    .bind(start.to_string())
    .bind(today.to_string())
    .fetch_all(db)
    .await?;
    let spend_accounts: Vec<String> =
        sqlx::query_scalar("SELECT account_id FROM accounts WHERE user_id = ? AND role = 'spending'").bind(user_id).fetch_all(db).await?;
    let rows: Vec<planner::spend::BankRow> = rows
        .into_iter()
        .filter_map(|(on, debit, amount, account_id, category)| Some(planner::spend::BankRow { on: parse_db_date(&on)?, amount, debit, account_id, category }))
        .collect();
    Ok(planner::spend::spend_paid_spread(&rows, commitments, spread, &spend_accounts, start, today))
}

/// Dates planned for later whose cost is not yet paid: the estimate, less what the jar covers, in
/// paise. A surprise still sealed from this user keeps its amount but not its name.
async fn load_planned_dates(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<PlannedDateIn>, AppError> {
    let Some((couple, who)) = crate::handlers::couple::couple_of(db, user_id).await? else { return Ok(Vec::new()) };
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT date(h.planned_at, 'unixepoch', 'localtime'),
                CASE WHEN h.surprise = 1 AND h.revealed = 0 AND COALESCE(h.drawn_by, -1) <> ?2
                     THEN 'A surprise date' ELSE COALESCE(a.title, 'A date') END,
                MAX(h.est_cost - COALESCE(h.from_savings, 0)
                    - CASE WHEN EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id) THEN COALESCE(h.actual_cost, 0) ELSE 0 END, 0)
           FROM joy_history h LEFT JOIN joy_activities a ON a.id = h.activity_id
          WHERE h.couple_id = ?1 AND h.outcome = 'did_it'
            -- A cost typed by hand is the whole cost; linked payments (an advance, say) are part of it
            -- and already counted as spent, so only the rest is still held.
            AND (h.actual_cost IS NULL OR EXISTS (SELECT 1 FROM joy_history_txns l WHERE l.history_id = h.id))
            AND h.planned_at IS NOT NULL AND h.planned_at > unixepoch() AND h.est_cost > 0",
    )
    .bind(&couple)
    .bind(who as i64)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(day, label, rupees)| {
            let date = crate::planner::dates::parse_ymd(&day)?;
            Some(PlannedDateIn { date, label, amount: rupees })
        })
        .collect())
}

pub async fn summary(
    State(state): State<AppState>,
    Extension((user_id, _)): Extension<(String, String)>,
) -> Result<Json<Summary>, AppError> {
    let today = today_local();
    crate::backup::maybe_backup(&state.db, today).await;
    crate::housekeeping::daily_once(&state.db, today).await;
    autopost::apply(&state.db, &user_id, today).await?;
    // The goals' share of this month's move is brought in step first, so saved amounts are current.
    let (_, mut summary) = crate::handlers::goals::synced_summary(&state.db, &user_id, today).await?;
    summary.saved_on = saved_on(&state.db, &user_id, summary.period_start).await.unwrap_or_else(|_| {
        tracing::warn!("savings move date for the dashboard failed");
        None
    });
    // A bank balance that does not add up to the recorded money is worth a nudge. Never fatal.
    match crate::handlers::reconcile::load_report(&state.db, &user_id, today).await {
        Ok(report) => {
            for text in report.accounts.iter().filter_map(crate::planner::reconcile::headline) {
                summary.actions.push(planner::Action { text, severity: "warn", ledger: None });
            }
        }
        Err(_) => tracing::warn!("reconcile check for the dashboard failed"),
    }
    match crate::handlers::transfers::unseen_taps(&state.db, &user_id).await {
        Ok(actions) => summary.actions.extend(actions),
        Err(_) => tracing::warn!("unseen transfer check for the dashboard failed"),
    }
    Ok(Json(summary))
}

/// The local day of the latest real move into savings for the pay period starting `period_start`
/// (skips and unmatched bank credits do not count), or `None` when nothing has moved yet.
async fn saved_on(db: &sqlx::SqlitePool, user_id: &str, period_start: time::Date) -> Result<Option<time::Date>, AppError> {
    let offset = format!("{:+} minutes", crate::handlers::common::utc_offset_minutes());
    let day: Option<String> = sqlx::query_scalar(
        "SELECT date(MAX(created_at), ?3) FROM moves
          WHERE user_id = ?1 AND kind = 'allocation' AND move_key = ?2 AND mode != 'skipped'
            AND NOT (source = 'bank' AND to_txn_id IS NULL) AND tap_id IS NULL",
    )
    .bind(user_id)
    .bind(period_start.to_string())
    .bind(offset)
    .fetch_one(db)
    .await?;
    Ok(day.and_then(|d| crate::planner::dates::parse_ymd(&d)))
}

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub months: Option<u32>,
}

#[derive(Serialize)]
pub struct CardUse {
    pub card_id: String,
    pub name: String,
    pub outstanding_paise: i64,
    pub limit_paise: Option<i64>,
    /// outstanding / limit in basis points; `null` without a limit.
    pub utilization_bps: Option<i64>,
}

#[derive(Serialize)]
pub struct Maturity {
    pub account_id: String,
    pub name: String,
    pub kind: String,
    pub balance_paise: i64,
    pub maturity_date: String,
    pub days_left: i64,
}

#[derive(Serialize)]
pub struct AutoPostingRow {
    pub occurs_on: String,
    pub label: String,
    pub account_name: String,
    pub amount_paise: i64,
}

#[derive(Serialize)]
pub struct History {
    pub months: Vec<MonthPoint>,
    pub cards: Vec<CardUse>,
    pub maturities: Vec<Maturity>,
    pub auto_postings: Vec<AutoPostingRow>,
    pub auto_post: bool,
}

/// `GET /api/dashboard/history?months=12`: net worth by month, card usage, FD/RD maturities and
/// recent automatic postings.
pub async fn history(
    State(state): State<AppState>,
    Extension((user_id, _)): Extension<(String, String)>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<History>, AppError> {
    let db = &state.db;
    let today = today_local();
    autopost::apply(db, &user_id, today).await?;
    let months = q.months.unwrap_or(12).clamp(1, 60);

    let accounts = sqlx::query!(
        r#"SELECT account_id AS "account_id!", name, kind, balance_paise, locked AS "locked: bool", maturity_date
           FROM accounts WHERE user_id = ?"#,
        user_id
    )
    .fetch_all(db)
    .await?;
    let locked: HashSet<String> = accounts.iter().filter(|a| a.locked).map(|a| a.account_id.clone()).collect();

    let balances = balance_points(db, &user_id).await?;

    let debts = debt_points(db, &user_id).await?;

    let series = monthly_net_worth(&balances, |id| locked.contains(id), &debts, today, months);

    // Oldest first, so each card keeps its latest balance.
    let latest: HashMap<&str, i64> = debts.iter().map(|s| (s.id.as_str(), s.value)).collect();
    let cards = sqlx::query!(
        r#"SELECT card_id AS "card_id!", card_name, credit_limit_paise FROM cards WHERE user_id = ? ORDER BY rowid"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|c| {
        let outstanding = latest.get(c.card_id.as_str()).copied().unwrap_or(0).max(0);
        let limit = c.credit_limit_paise.filter(|l| *l > 0);
        CardUse {
            utilization_bps: limit.map(|l| outstanding * 10_000 / l),
            card_id: c.card_id,
            name: c.card_name,
            outstanding_paise: outstanding,
            limit_paise: limit,
        }
    })
    .collect();

    let mut maturities: Vec<Maturity> = accounts
        .iter()
        .filter_map(|a| {
            let raw = a.maturity_date.as_ref()?;
            let days_left = (parse_db_date(raw)? - today).whole_days();
            (days_left >= 0).then(|| Maturity {
                account_id: a.account_id.clone(),
                name: a.name.clone(),
                kind: a.kind.clone(),
                balance_paise: a.balance_paise,
                maturity_date: raw.clone(),
                days_left,
            })
        })
        .collect();
    maturities.sort_by_key(|m| m.days_left);

    let auto_postings = sqlx::query_as!(
        AutoPostingRow,
        r#"SELECT p.occurs_on, p.label, a.name AS account_name, p.amount_paise
           FROM auto_postings p JOIN accounts a ON a.account_id = p.account_id
           WHERE p.user_id = ? ORDER BY p.occurs_on DESC, p.created_at DESC LIMIT 10"#,
        user_id
    )
    .fetch_all(db)
    .await?;

    Ok(Json(History {
        months: series,
        cards,
        maturities,
        auto_postings,
        auto_post: load_settings(db, &user_id).await?.auto_post,
    }))
}

/// Every recorded account balance of the user, oldest first: the net-worth history's assets.
pub(crate) async fn balance_points(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<Point>, AppError> {
    Ok(sqlx::query!(
        r#"SELECT h.account_id AS "account_id!", h.balance_paise, h.recorded_at AS "recorded_at: String"
           FROM balance_history h JOIN accounts a ON a.account_id = h.account_id
           WHERE a.user_id = ? ORDER BY h.recorded_at, h.history_id"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .filter_map(|r| Some(Point { at: parse_db_date(&r.recorded_at)?, id: r.account_id, value: r.balance_paise }))
    .collect())
}

/// Every card balance snapshot of the user, oldest first: the net-worth history's debts.
pub(crate) async fn debt_points(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<Point>, AppError> {
    Ok(sqlx::query!(
        r#"SELECT s.card_id AS "card_id!", s.outstanding_paise, s.created_at AS "created_at: String"
           FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id
           WHERE c.user_id = ? ORDER BY s.created_at, s.rowid"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .filter_map(|r| Some(Point { at: parse_db_date(&r.created_at)?, id: r.card_id, value: r.outstanding_paise }))
    .collect())
}

/// Every fixed payment of the user, as the planner reads it.
pub async fn load_commitments(db: &sqlx::SqlitePool, user_id: &str) -> Result<Vec<CommitmentIn>, AppError> {
    Ok(sqlx::query!(
        r#"SELECT commitment_id AS "commitment_id!", label, amount_paise, day_of_month, account_id, bucket, frequency, due_month,
                  every_months, first_month, to_account_id, active AS "active: bool", start_month, end_month, waiting_from,
                  EXISTS (SELECT 1 FROM accounts a WHERE a.account_id = c.to_account_id AND a.purpose = 'dates') AS "for_dates!: bool"
           FROM commitments c WHERE user_id = ?"#,
        user_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|c| CommitmentIn {
        id: c.commitment_id,
        label: c.label,
        amount: c.amount_paise,
        day: c.day_of_month as u8,
        account_id: c.account_id,
        active: c.active,
        // A deposit into an account kept for Dates (a trips RD) is Dates money, whatever its bucket.
        bucket: if c.for_dates { Bucket::Dates } else { Bucket::parse(&c.bucket).unwrap_or(Bucket::Needs) },
        freq: Freq::from_columns(&c.frequency, c.every_months, c.first_month.as_deref()),
        due_month: c.due_month.map(|m| m as u8),
        to_account_id: c.to_account_id,
        start_month: c.start_month.as_deref().and_then(parse_year_month),
        end_month: c.end_month.as_deref().and_then(parse_year_month),
        waiting_from: c.waiting_from.as_deref().and_then(parse_year_month),
    })
    .collect())
}

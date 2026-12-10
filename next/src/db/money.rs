//! The one money loader: everything `rules::money::plan` needs for a person on a day, read from
//! the database (the old `dashboard::load_input` on the new schema), and `plan_for`, which every
//! money GET uses: settle (auto-postings, goal sync), load and plan in one write transaction.
//!
//! Money SQL here never reads the clock: every day it compares with is bound from `today`, so the
//! checker can replay past days.

pub mod cards;
pub mod commitments;
pub mod goals;
pub mod moves;
pub mod settle;

use sqlx::SqliteConnection;
use time::Date;

use crate::{
    http::error::AppError,
    jar::money as dates,
    rules::{
        dates::parse_ymd_prefix,
        money::{
            calendar::pay_period,
            input::{AccountIn, AllocationState, BankRow, BillSetAside, CardIn, IncomeIn, PartnerIn, PlanInput, Role},
            plan, Plan,
        },
    },
    state::AppState,
};

pub use settle::settle;

type AccountRowIn = (String, String, i64, bool, String, Option<String>, String, Option<String>);

/// Every account of the user, in the order they were made.
async fn load_accounts(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<AccountIn>> {
    let rows: Vec<AccountRowIn> = sqlx::query_as(
        "SELECT account_id, name, balance_paise, locked, role, purpose, kind, balance_as_of FROM accounts WHERE user_id = ? ORDER BY rowid",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, balance, locked, role, purpose, kind, balance_as_of)| AccountIn {
            id,
            name,
            balance,
            locked,
            role: Role::parse(&role),
            dates_purpose: purpose.as_deref() == Some("dates"),
            kind,
            balance_as_of,
        })
        .collect())
}

type BankRowIn = (String, String, String, i64, String, String, String);

/// Every row on one of the user's own accounts from `from` to `today`, oldest first.
async fn load_bank_rows(conn: &mut SqliteConnection, user_id: &str, from: Date, today: Date) -> sqlx::Result<Vec<BankRow>> {
    let rows: Vec<BankRowIn> = sqlx::query_as(
        "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.account_id, a.role, t.category
           FROM transactions t JOIN accounts a ON a.account_id = t.account_id
          WHERE t.user_id = ?1 AND a.user_id = ?1 AND t.occurred_on >= ?2 AND t.occurred_on <= ?3
          ORDER BY t.occurred_on, t.created_at, t.txn_id",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(today.to_string())
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, on, direction, amount, account_id, role, category)| {
            Some(BankRow {
                txn_id,
                on: parse_ymd_prefix(&on)?,
                amount,
                debit: direction == "debit",
                account_id,
                role: Role::parse(&role),
                category,
                // CRED pairs are found with the reserve's questions (Task 5).
                pass_through: false,
            })
        })
        .collect())
}

/// Money set aside toward one due date of a bill, summed per due date.
async fn load_set_asides(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<BillSetAside>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT commitment_id, due_on, SUM(amount_paise) FROM bill_set_asides WHERE user_id = ?
          GROUP BY commitment_id, due_on ORDER BY commitment_id, due_on",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(commitment_id, due, amount)| Some(BillSetAside { commitment_id, due: parse_ymd_prefix(&due)?, amount }))
        .collect())
}

/// Everything the engine needs for `user_id` as of `today` (`offset_minutes`: the app's local
/// time, for the local day of stored instants).
pub async fn load_input(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> Result<PlanInput, AppError> {
    let accounts = load_accounts(conn, user_id).await?;
    let mut incomes: Vec<IncomeIn> = commitments::load_incomes(conn, user_id).await?.into_iter().map(|(_, i)| i).collect();
    // A partner's monthly money lands in the spending account with the main pay, so it never
    // starts a pay period of its own.
    let partner = match dates::partner_money(conn, user_id).await? {
        Some(p) => {
            let day = incomes.iter().max_by_key(|i| i.amount).map_or(1, |i| i.day);
            let spend = accounts.iter().find(|a| a.role == Role::Spending && !a.locked).map(|a| a.id.clone());
            incomes.push(IncomeIn { label: format!("{}'s share", p.name.as_deref().unwrap_or("Partner")), amount: p.amount, day, account_id: spend });
            PartnerIn { amount: p.amount }
        }
        None => PartnerIn::default(),
    };
    let commitments = commitments::load_commitments(conn, user_id).await?;
    let period = pay_period(today, &incomes);
    let cov = moves::coverage(conn, user_id).await?;
    let covered = |key: &str| cov.get(key).map_or(0, |c| c.0);
    let spent = cards::spent_this_period(conn, user_id, period.start, today).await?;
    let cards: Vec<CardIn> = cards::load_breakdowns(conn, user_id, None, today, offset_minutes)
        .await?
        .into_iter()
        .map(|b| CardIn {
            due_covered: covered(&moves::bill_key(&b.card_id, b.due_date)),
            next_covered: covered(&moves::bill_key(&b.card_id, b.next_due_date)),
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
    let planned_dates = dates::planned_dates(conn, user_id, today).await?;
    let goals = goals::load_goals(conn, user_id, period.start).await?;
    let bank_rows = load_bank_rows(conn, user_id, period.start, today).await?;
    // Dates is a nice-to-have here: a Dates problem must never take Safe to Spend down with it.
    let dates = dates::dates_month(conn, user_id, today).await.unwrap_or_else(|_| {
        tracing::warn!("dates month for the money engine failed");
        None
    });
    let settings = commitments::load_settings(conn, user_id).await?.plan;
    let (moved, skipped) = cov.get(&period.start.to_string()).copied().unwrap_or((0, 0));
    let bill_set_asides = load_set_asides(conn, user_id).await?;
    Ok(PlanInput {
        today,
        accounts,
        incomes,
        commitments,
        cards,
        settings,
        allocation: AllocationState { moved, skipped },
        planned_dates,
        goals,
        bank_rows,
        answered_bills: Vec::new(),
        partner,
        dates,
        bill_set_asides,
        questions: Vec::new(),
    })
}

/// The plan for `user_id` now: one write transaction settles (auto-postings, goal sync), then
/// loads and plans, so two requests at once settle once and each sees a settled state.
pub async fn plan_for(state: &AppState, user_id: &str) -> Result<(PlanInput, Plan), AppError> {
    let (today, now, offset) = (state.today(), state.now(), state.utc_offset_minutes);
    // IMMEDIATE: take the write lock up front, so a read-then-write never fails to upgrade.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    settle(&mut tx, user_id, today, now, offset).await?;
    let input = load_input(&mut tx, user_id, today, offset).await?;
    tx.commit().await?;
    let plan = plan(&input);
    Ok((input, plan))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    /// Money SQL binds its days from `today`, so the checker can replay past days.
    #[test]
    fn no_now_in_money_sql() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src/db");
        let mut files = vec![std::path::PathBuf::from(format!("{root}/money.rs"))];
        for e in std::fs::read_dir(format!("{root}/money")).unwrap() {
            files.push(e.unwrap().path());
        }
        assert!(files.len() >= 6, "{files:?}");
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            // This test's own needles are split so the file does not find itself.
            for needle in [concat!("'", "now", "'"), concat!("local", "time"), concat!("unix", "epoch()")] {
                assert!(!text.contains(needle), "{} uses {needle}", f.display());
            }
        }
    }

    /// Two plans at once on a real file with several connections: the write transactions take
    /// turns, and the due posting is written once.
    #[tokio::test]
    async fn plans_at_once_on_a_file_settle_once() {
        let dir = std::env::temp_dir().join(format!("joy-next-settle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = super::super::connect_and_migrate(&format!("sqlite://{}", dir.join("t.db").display())).await.unwrap();
        for sql in [
            "INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')",
            "INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, base_paise, role, balance_as_of, balance_source)
             VALUES ('k', 'u', 'Kotak', 'bank', 9500000, 9500000, 'reserve', '2026-10-01T04:00:00Z', 'typed')",
            "INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, created_at)
             VALUES ('rent', 'u', 'Rent', 2200000, 3, 'k', '2026-01-01T00:00:00Z')",
        ] {
            sqlx::query(sql).execute(&db).await.unwrap();
        }
        let state = crate::state::AppState::for_tests(db.clone()).at(datetime!(2026-10-05 04:30:00 UTC));
        let p = || super::plan_for(&state, "u");
        let (a, b, c, d) = tokio::join!(p(), p(), p(), p());
        assert!(a.is_ok() && b.is_ok() && c.is_ok() && d.is_ok());
        let n: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM auto_postings), (SELECT COUNT(*) FROM balance_moves), (SELECT balance_paise FROM accounts WHERE account_id = 'k')",
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(n, (1, 1, 7_300_000));
        db.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Cards as the engine reads them: each card's bill now and the next one from its latest bank-app
//! snapshot, EMIs and pending charges (the old `card_cycle::load_breakdowns`), and what was spent
//! on it this pay period (the old `spent_this_period`). `today` is bound; nothing reads the clock.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::SqliteConnection;
use time::{format_description::well_known::Rfc3339, Date, Duration, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    money::{
        calendar::{due_date_for, last_statement_date, month_index, next_statement_date, parse_year_month},
        card_spend::{spent_for_card, Snap},
        cards::{after_statement, card_amounts, emi_effective, CardNumbers},
    },
};

/// Pending charges older than this no longer count (P15: from `today - 30 days`).
pub const PENDING_DAYS: i64 = 30;

/// One card's bills, as the old breakdown gave them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardBreakdown {
    pub card_id: String,
    pub card_name: String,
    pub due_now_paise: i64,
    pub due_date: Option<Date>,
    pub next_bill_est_paise: i64,
    pub next_statement_date: Option<Date>,
    pub next_due_date: Option<Date>,
    pub loan_not_due_paise: i64,
    pub pay_from_account_id: Option<String>,
    pub unbilled_net_paise: Option<i64>,
    /// The day of the latest snapshot (its UTC day, as the old app read it).
    pub last_updated_date: Option<Date>,
    /// The latest snapshot's instant (`…Z`).
    pub last_updated: Option<String>,
}

/// The local day of an instant stored as RFC 3339 (`…Z`); its first ten characters otherwise.
pub fn local_day_of(ts: &str, offset_minutes: i64) -> Option<Date> {
    match OffsetDateTime::parse(ts, &Rfc3339) {
        Ok(at) => Some(crate::time::local_date(at, offset_minutes)),
        Err(_) => parse_ymd_prefix(ts),
    }
}

/// Each card's EMIs aged to `today`'s month: card id -> (this month's instalments, principal still owed).
async fn emi_sums(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<HashMap<String, (i64, i64)>> {
    let rows: Vec<(String, i64, i64, i64, String)> = sqlx::query_as(
        "SELECT e.card_id, e.monthly_paise, e.remaining_principal_paise, e.months_left, COALESCE(e.as_of_month, substr(e.created_at, 1, 7))
           FROM card_emis e JOIN cards c ON c.card_id = e.card_id
          WHERE c.user_id = ? ORDER BY e.rowid",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let now = month_index(today);
    let mut out: HashMap<String, (i64, i64)> = HashMap::new();
    for (card_id, monthly, remaining, left, as_of) in rows {
        let (monthly, remaining, _) = emi_effective(monthly, remaining, left, parse_year_month(&as_of).unwrap_or(now), now);
        let sum = out.entry(card_id).or_default();
        sum.0 = sum.0.saturating_add(monthly);
        sum.1 = sum.1.saturating_add(remaining);
    }
    Ok(out)
}

type CardRow = (String, String, Option<i64>, Option<i64>, Option<String>, Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<String>);

/// Breakdowns for all of a user's cards (or only `only_card`), in the order they were added.
pub async fn load_breakdowns(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, today: Date, offset_minutes: i64) -> sqlx::Result<Vec<CardBreakdown>> {
    let cards: Vec<CardRow> = sqlx::query_as(
        "SELECT c.card_id, c.card_name, c.statement_day, c.due_day, c.pay_from_account_id,
                s.unbilled_spent_paise, s.unbilled_credit_paise, s.total_due_paise, s.outstanding_paise, s.created_at
           FROM cards c
           LEFT JOIN card_snapshots s ON s.snapshot_id = (
               SELECT snapshot_id FROM card_snapshots WHERE card_id = c.card_id ORDER BY created_at DESC, rowid DESC LIMIT 1)
          WHERE c.user_id = ?1 AND (?2 IS NULL OR c.card_id = ?2)
          ORDER BY c.created_at, c.rowid",
    )
    .bind(user_id)
    .bind(only_card)
    .fetch_all(&mut *conn)
    .await?;
    let emis = emi_sums(&mut *conn, user_id, today).await?;
    let since = (today - Duration::days(PENDING_DAYS)).to_string();
    let pending: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT p.card_id, SUM(p.amount_paise) FROM pending_charges p JOIN cards c ON c.card_id = p.card_id
          WHERE c.user_id = ? AND p.cleared_at IS NULL AND p.created_at >= ? GROUP BY p.card_id",
    )
    .bind(user_id)
    .bind(&since)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();

    Ok(cards
        .into_iter()
        .map(|(card_id, card_name, statement_day, due_day, pay_from, unbilled_spent, unbilled_credit, total_due, outstanding, snapshot_at)| {
            let (emi_monthly, emi_remaining) = emis.get(&card_id).copied().unwrap_or((0, 0));
            let pending_charges = pending.get(&card_id).copied().unwrap_or(0);
            let unbilled_net = unbilled_spent.map(|spent| spent.saturating_sub(unbilled_credit.unwrap_or(0)));
            let mut amounts = card_amounts(CardNumbers {
                total_due: total_due.unwrap_or(0),
                outstanding: outstanding.unwrap_or(0),
                unbilled_net,
                emi_monthly,
                emi_remaining,
                pending_charges,
            });
            let cycle = statement_day.zip(due_day).and_then(|(sd, dd)| Some((u8::try_from(sd).ok()?, u8::try_from(dd).ok()?)));
            // Last read before the latest statement closed: what was unbilled is now the bill.
            let read_on = snapshot_at.as_deref().and_then(|t| local_day_of(t, offset_minutes));
            if let (Some(sd), Some(read_on)) = (statement_day.and_then(|d| u8::try_from(d).ok()), read_on)
                && read_on < last_statement_date(today, sd)
            {
                amounts = after_statement(amounts, pending_charges);
            }
            let (due_date, next_statement, next_due) = match cycle {
                Some((sd, dd)) => {
                    let next = next_statement_date(today, sd);
                    (Some(due_date_for(last_statement_date(today, sd), dd)), Some(next), Some(due_date_for(next, dd)))
                }
                None => (None, None, None),
            };
            CardBreakdown {
                card_id,
                card_name,
                due_now_paise: amounts.due_now_paise,
                due_date,
                next_bill_est_paise: amounts.next_bill_est_paise,
                next_statement_date: next_statement,
                next_due_date: next_due,
                loan_not_due_paise: amounts.loan_not_due_paise,
                pay_from_account_id: pay_from,
                unbilled_net_paise: unbilled_net,
                last_updated_date: snapshot_at.as_deref().and_then(parse_ymd_prefix),
                last_updated: snapshot_at,
            }
        })
        .collect())
}

type SnapRow = (String, i64, i64, Option<i64>, Option<i64>, String, bool, Option<i64>, Option<i64>, String);

/// Spent on each card since the baseline of the pay period starting `period_start`, with that
/// baseline's day (see [`spent_for_card`]). Cards with no snapshot at all are left out, so their
/// spend is "not tracked".
pub async fn spent_this_period(conn: &mut SqliteConnection, user_id: &str, period_start: Date, today: Date) -> sqlx::Result<HashMap<String, (i64, Date)>> {
    let rows: Vec<SnapRow> = sqlx::query_as(
        "SELECT s.card_id, s.total_due_paise, s.outstanding_paise, s.unbilled_spent_paise, s.unbilled_credit_paise, s.created_at,
                s.is_starting, c.statement_day, c.due_day, c.created_at
           FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id
          WHERE c.user_id = ? ORDER BY s.card_id, s.created_at, s.rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let emis = emi_sums(&mut *conn, user_id, today).await?;

    struct PerCard {
        snaps: Vec<Snap>,
        cycle: Option<(u8, u8)>,
        card_created: Option<Date>,
    }
    let mut by_card: HashMap<String, PerCard> = HashMap::new();
    for (card_id, total_due, outstanding, us, uc, created_at, is_starting, sd, dd, card_created) in rows {
        // The snapshot's UTC day, as the old app read it.
        let Some(date) = parse_ymd_prefix(&created_at) else { continue };
        let loan = emis.get(&card_id).map_or(0, |e| e.1);
        let entry = by_card.entry(card_id).or_insert_with(|| PerCard {
            snaps: Vec::new(),
            cycle: sd.zip(dd).and_then(|(a, b)| Some((u8::try_from(a).ok()?, u8::try_from(b).ok()?))),
            card_created: parse_ymd_prefix(&card_created),
        });
        entry.snaps.push(Snap {
            date,
            total_due,
            exposure: match us {
                Some(us) => total_due.saturating_add(us).saturating_sub(uc.unwrap_or(0)),
                None => outstanding.saturating_sub(loan).max(0),
            },
            credit: if us.is_some() { uc.unwrap_or(0) } else { 0 },
            is_starting,
        });
    }
    Ok(by_card
        .into_iter()
        .filter_map(|(card_id, c)| Some((card_id, spent_for_card(&c.snaps, c.cycle, c.card_created, period_start, today)?)))
        .collect())
}

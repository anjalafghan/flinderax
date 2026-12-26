//! Cards as the engine reads them: each card's bill now and the next one from its latest bank-app
//! snapshot, EMIs and pending charges (the old `card_cycle::load_breakdowns`), and what was spent
//! on it this pay period (the old `spent_this_period`). `today` is bound; nothing reads the clock.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::Serialize;
use sqlx::SqliteConnection;
use time::{format_description::well_known::Rfc3339, Date, Duration, OffsetDateTime};

use crate::rules::{
    dates::parse_ymd_prefix,
    money::{
        calendar::{due_date_for, last_statement_date, month_index, next_statement_date, parse_year_month},
        card_payment::{in_two_parts, same_payments, SAME_PAYMENT_DAYS},
        card_spend::{CardSnaps, Snap},
        cards::{after_statement, card_amounts, emi_effective, CardNumbers},
        input::EmiIn,
    },
};

/// Pending charges older than this no longer count (P15: from `today - 30 days`).
pub const PENDING_DAYS: i64 = 30;

/// One card's bills, as the old breakdown gave them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardBreakdown {
    #[serde(skip)]
    pub evidence: crate::rules::money::card_spend::CardEvidence,
    pub card_id: String,
    pub card_name: String,
    pub due_now_paise: i64,
    pub due_date: Option<Date>,
    /// The statement the bill due now came from (`None` without the card's days).
    pub statement_date: Option<Date>,
    pub next_bill_est_paise: i64,
    pub next_statement_date: Option<Date>,
    pub next_due_date: Option<Date>,
    pub loan_not_due_paise: i64,
    pub pay_from_account_id: Option<String>,
    pub unbilled_net_paise: Option<i64>,
    /// The local day of the latest snapshot.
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

/// Every EMI of `user_id`'s cards (or only `only_card`), as stored, in the order they were added,
/// with its id and label: the one EMI query (S3-R13). Each comes with the month its figures speak
/// for: its `as_of_month`, else the month it was added, else (a month that can't be read) `today`'s.
async fn emi_query(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, today: Date) -> sqlx::Result<Vec<(String, String, EmiIn)>> {
    let rows: Vec<(String, String, String, i64, i64, i64, String)> = sqlx::query_as(
        "SELECT e.emi_id, e.label, e.card_id, e.monthly_paise, e.remaining_principal_paise, e.months_left, COALESCE(e.as_of_month, substr(e.created_at, 1, 7))
           FROM card_emis e JOIN cards c ON c.card_id = e.card_id
          WHERE c.user_id = ?1 AND (?2 IS NULL OR e.card_id = ?2) ORDER BY e.created_at, e.rowid",
    )
    .bind(user_id)
    .bind(only_card)
    .fetch_all(conn)
    .await?;
    let now = month_index(today);
    Ok(rows
        .into_iter()
        .map(|(id, label, card_id, monthly, remaining, months_left, as_of)| {
            (id, label, EmiIn { card_id, monthly, remaining, months_left, as_of_month: parse_year_month(&as_of).unwrap_or(now) })
        })
        .collect())
}

/// Every EMI of `user_id`'s cards, as stored, in the order they were added ([`emi_query`]): the
/// card bills ([`emi_sums`]), the card form ([`emi_rows`]) and the plan read it.
pub async fn load_emis(conn: &mut SqliteConnection, user_id: &str, today: Date) -> sqlx::Result<Vec<EmiIn>> {
    Ok(emi_query(conn, user_id, None, today).await?.into_iter().map(|(_, _, e)| e).collect())
}

/// Keep the loan and outstanding balance on the same date, even after a statement rolls.
fn emi_sums(emis: &[EmiIn], card_id: &str, on: Date) -> (i64, i64) {
    let mut sum = (0_i64, 0_i64);
    for e in emis.iter().filter(|e| e.card_id == card_id) {
        let (monthly, remaining, _) = emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, month_index(on));
        sum.0 = sum.0.saturating_add(monthly);
        sum.1 = sum.1.saturating_add(remaining);
    }
    sum
}

type CardRow = (String, String, Option<i64>, Option<i64>, Option<String>, Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<String>, String);

/// Breakdowns for all of a user's cards (or only `only_card`), in the order they were added.
pub async fn load_breakdowns(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, today: Date, offset_minutes: i64) -> sqlx::Result<Vec<CardBreakdown>> {
    breakdowns(conn, user_id, only_card, today, offset_minutes, None).await
}

/// Every card's breakdown as it stood at the instant `at` (`…Z`, on the local day `today`): the
/// last figures read by then and the charges pending then (S2-R51, the import's working of a pair).
pub async fn load_breakdowns_at(conn: &mut SqliteConnection, user_id: &str, today: Date, at: &str, offset_minutes: i64) -> sqlx::Result<Vec<CardBreakdown>> {
    breakdowns(conn, user_id, None, today, offset_minutes, Some(at)).await
}

#[derive(sqlx::FromRow)]
struct Activity {
    card_id: String,
    txn_id: String,
    occurred_on: String,
    occurred_time: Option<String>,
    created_at: String,
    direction: String,
    amount_paise: i64,
    category: String,
    /// The account a payment the person placed on the card left.
    paid_from: Option<String>,
    /// The row's order among those of one instant.
    seq: i64,
}

// A forwarded alert's purchase time matters, not when it was pasted. For
// same-day entries without a time, use entry order. A later reading wins.
impl Activity {
    fn after(&self, day: Date, snapshot: Option<&str>, offset: i64) -> bool {
        let Some(at) = snapshot.and_then(|s| OffsetDateTime::parse(s, &Rfc3339).ok()) else { return true };
        let read_on = crate::time::local_date(at, offset);
        if day != read_on {
            return day > read_on;
        }
        self.occurred_time.as_deref().and_then(|hm| crate::time::local_instant(day, hm, offset))
            .or_else(|| OffsetDateTime::parse(&self.created_at, &Rfc3339).ok()).is_some_and(|t| t > at)
    }
}

/// A payment the person said was for a card, with the credit on that card that reports it too (two
/// when its bank credited it in two parts).
struct Placed {
    row: Activity,
    reported_by: Vec<String>,
}

/// Every payment the person placed on a card (`card_payments`), as known at `at`, each with the
/// card's own credits for it (`card_payment::same_payments`, then `in_two_parts`, card by card). All of them, whatever
/// days are being read: which payment a credit reports must not change with the days asked about.
async fn placed(conn: &mut SqliteConnection, user_id: &str, at: Option<&str>) -> sqlx::Result<Vec<Placed>> {
    let rows: Vec<Activity> = sqlx::query_as(
        "SELECT p.card_id, t.txn_id, t.occurred_on, t.occurred_time, t.created_at, 'credit' AS direction, t.amount_paise, 'transfer' AS category, a.name AS paid_from, t.rowid AS seq
           FROM card_payments p JOIN transactions t ON t.txn_id = p.txn_id JOIN accounts a ON a.account_id = t.account_id
          WHERE p.user_id = ?1 AND p.card_id IS NOT NULL AND (?2 IS NULL OR t.created_at <= ?2)
          ORDER BY t.occurred_on, t.rowid",
    )
    .bind(user_id)
    .bind(at)
    .fetch_all(&mut *conn)
    .await?;
    let mut out: Vec<Placed> = rows.into_iter().map(|row| Placed { row, reported_by: Vec::new() }).collect();
    let Some(first) = out.iter().filter_map(|p| parse_ymd_prefix(&p.row.occurred_on)).min() else { return Ok(out) };
    let credits: Vec<(String, String, String, i64, String)> = sqlx::query_as(
        "SELECT card_id, txn_id, occurred_on, amount_paise, category FROM transactions
          WHERE user_id = ?1 AND card_id IS NOT NULL AND account_id IS NULL AND direction = 'credit' AND category IN ('transfer', 'refund')
            AND occurred_on >= ?2 AND (?3 IS NULL OR created_at <= ?3)
          ORDER BY occurred_on, rowid",
    )
    .bind(user_id)
    .bind((first - Duration::days(SAME_PAYMENT_DAYS)).to_string())
    .bind(at)
    .fetch_all(conn)
    .await?;
    let cards: BTreeSet<String> = out.iter().map(|p| p.row.card_id.clone()).collect();
    for card in cards {
        let paid: Vec<(usize, (Date, i64))> =
            out.iter().enumerate().filter(|(_, p)| p.row.card_id == card).filter_map(|(i, p)| Some((i, (parse_ymd_prefix(&p.row.occurred_on)?, p.row.amount_paise)))).collect();
        let seen: Vec<(&str, bool, (Date, i64))> =
            credits.iter().filter(|c| c.0 == card).filter_map(|c| Some((c.1.as_str(), c.4 == "transfer", (parse_ymd_prefix(&c.2)?, c.3)))).collect();
        let (debits, own): (Vec<_>, Vec<_>) = (paid.iter().map(|p| p.1).collect(), seen.iter().map(|c| c.2).collect());
        let mut used = HashSet::new();
        for (d, c) in same_payments(&debits, &own) {
            used.insert(seen[c].0);
            out[paid[d].0].reported_by.push(seen[c].0.to_string());
        }
        let open: Vec<_> = paid.iter().filter(|p| out[p.0].reported_by.is_empty()).collect();
        let free: Vec<_> = seen.iter().filter(|c| c.1 && !used.contains(c.0)).collect();
        for (d, parts) in in_two_parts(&open.iter().map(|p| p.1).collect::<Vec<_>>(), &free.iter().map(|c| c.2).collect::<Vec<_>>()) {
            out[open[d].0].reported_by.extend(parts.iter().map(|&c| free[c].0.to_string()));
        }
    }
    Ok(out)
}

/// The cards' own credits that report a payment the person placed: they explain no other.
pub async fn placed_credits(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashSet<String>> {
    Ok(placed(conn, user_id, None).await?.into_iter().flat_map(|p| p.reported_by).collect())
}

/// What a card's row is filed as, for the money: a credit that reports a placed payment
/// (`reports`, [`placed_credits`]) is a payment, even where its wording was read as a refund. The one
/// rule for the bill, the month's card spending and the week's.
pub fn filed_as(reports: &HashSet<String>, txn_id: &str, category: String) -> String {
    if reports.contains(txn_id) { "transfer".into() } else { category }
}

/// What happened on the cards from `from` to `to` (as known at `at`), in time order: the rows on a
/// card, and the payments the person said were for one (`card_payments`). A payment the card's own
/// bank reported too ([`placed`]) counts once, as the bank's: its day, and its amount, which is what
/// came off the card ([`filed_as`]).
async fn activity(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, from: &str, to: &str, at: Option<&str>) -> sqlx::Result<Vec<Activity>> {
    let mut rows: Vec<Activity> = sqlx::query_as(
        "SELECT card_id, txn_id, occurred_on, occurred_time, created_at, direction, amount_paise, category, NULL AS paid_from, rowid AS seq
           FROM transactions
          WHERE user_id = ?1 AND card_id IS NOT NULL AND account_id IS NULL AND (?2 IS NULL OR card_id = ?2)
            AND occurred_on BETWEEN ?3 AND ?4 AND (?5 IS NULL OR created_at <= ?5)",
    )
    .bind(user_id)
    .bind(only_card)
    .bind(from)
    .bind(to)
    .bind(at)
    .fetch_all(&mut *conn)
    .await?;
    let placed = placed(conn, user_id, at).await?;
    let reports: HashSet<String> = placed.iter().flat_map(|p| p.reported_by.iter().cloned()).collect();
    for r in &mut rows {
        r.category = filed_as(&reports, &r.txn_id, std::mem::take(&mut r.category));
    }
    rows.extend(placed.into_iter().filter(|p| p.reported_by.is_empty()).map(|p| p.row).filter(|r| {
        only_card.is_none_or(|c| c == r.card_id) && (from..=to).contains(&r.occurred_on.as_str())
    }));
    rows.sort_by(|a, b| (&a.occurred_on, &a.occurred_time, &a.created_at, a.seq).cmp(&(&b.occurred_on, &b.occurred_time, &b.created_at, b.seq)));
    Ok(rows)
}

/// When each card's figures were last read (`…Z`).
pub async fn last_readings(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashMap<String, String>> {
    Ok(sqlx::query_as::<_, (String, String)>("SELECT s.card_id, MAX(s.created_at) FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id WHERE c.user_id = ? GROUP BY s.card_id")
        .bind(user_id)
        .fetch_all(conn)
        .await?
        .into_iter()
        .collect())
}

/// A payment that came off a card since its figures were read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct TakenOff {
    pub txn_id: String,
    pub on: String,
    pub amount_paise: i64,
    /// The account it left, when the person said it was for this card (they can undo that); `null`
    /// when the card's own bank reported it.
    pub paid_from: Option<String>,
}

/// The payments since each card's last reading (card id -> them): what its outstanding is less by.
pub async fn paid_since_reading(conn: &mut SqliteConnection, user_id: &str, offset_minutes: i64) -> sqlx::Result<HashMap<String, Vec<TakenOff>>> {
    let readings = last_readings(conn, user_id).await?;
    let read_on = |card: &str| readings.get(card).and_then(|at| local_day_of(at, offset_minutes));
    let Some(from) = readings.keys().filter_map(|c| read_on(c)).min() else { return Ok(HashMap::new()) };
    let mut out: HashMap<String, Vec<TakenOff>> = HashMap::new();
    for r in activity(conn, user_id, None, &from.to_string(), "9999-12-31", None).await? {
        let Some(at) = readings.get(&r.card_id) else { continue };
        let paid = r.direction == "credit" && r.category == "transfer";
        if paid && parse_ymd_prefix(&r.occurred_on).is_some_and(|day| r.after(day, Some(at), offset_minutes)) {
            out.entry(r.card_id).or_default().push(TakenOff { txn_id: r.txn_id, on: r.occurred_on, amount_paise: r.amount_paise, paid_from: r.paid_from });
        }
    }
    Ok(out)
}

async fn breakdowns(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, today: Date, offset_minutes: i64, at: Option<&str>) -> sqlx::Result<Vec<CardBreakdown>> {
    let cards: Vec<CardRow> = sqlx::query_as(
        "SELECT c.card_id, c.card_name, c.statement_day, c.due_day, c.pay_from_account_id,
                s.unbilled_spent_paise, s.unbilled_credit_paise, s.total_due_paise, s.outstanding_paise, s.created_at, c.created_at
           FROM cards c
           LEFT JOIN card_snapshots s ON s.snapshot_id = (
               SELECT snapshot_id FROM card_snapshots WHERE card_id = c.card_id AND (?3 IS NULL OR created_at <= ?3) ORDER BY created_at DESC, rowid DESC LIMIT 1)
          WHERE c.user_id = ?1 AND (?2 IS NULL OR c.card_id = ?2)
          ORDER BY c.created_at, c.rowid",
    )
    .bind(user_id)
    .bind(only_card)
    .bind(at)
    .fetch_all(&mut *conn)
    .await?;
    if cards.is_empty() {
        return Ok(Vec::new());
    }
    let emis = load_emis(&mut *conn, user_id, today).await?;
    // Read once for all cards. Before the first bank reading, include purchases
    // since tracking began. Do not silently drop unpaid activity as it ages.
    let earliest = cards.iter()
        .filter_map(|c| local_day_of(c.9.as_deref().unwrap_or(&c.10), offset_minutes))
        .min().unwrap_or(today);
    let activity = activity(conn, user_id, only_card, &earliest.to_string(), &today.to_string(), at).await?;
    let since = (today - Duration::days(PENDING_DAYS)).to_string();
    let pending: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>(
        "SELECT p.card_id, SUM(p.amount_paise) FROM pending_charges p JOIN cards c ON c.card_id = p.card_id
          WHERE c.user_id = ?1 AND p.created_at >= ?2
            AND (?3 IS NULL AND p.cleared_at IS NULL OR ?3 IS NOT NULL AND p.created_at <= ?3 AND (p.cleared_at IS NULL OR p.cleared_at > ?3))
          GROUP BY p.card_id",
    )
    .bind(user_id)
    .bind(&since)
    .bind(at)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();

    Ok(cards
        .into_iter()
        .map(|(card_id, card_name, statement_day, due_day, pay_from, unbilled_spent, unbilled_credit, total_due, outstanding, snapshot_at, created_at)| {
            let read_on = snapshot_at.as_deref().and_then(|t| local_day_of(t, offset_minutes));
            let (emi_monthly, emi_remaining) = emi_sums(&emis, &card_id, read_on.unwrap_or(today));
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
            let mut projected_due = false;
            if let (Some(sd), Some(read_on)) = (statement_day.and_then(|d| u8::try_from(d).ok()), read_on)
                && read_on < last_statement_date(today, sd)
            {
                projected_due = true;
                amounts = after_statement(amounts, pending_charges);
            }
            let (statement_date, due_date, next_statement, next_due) = match cycle {
                Some((sd, dd)) => {
                    let (last, next) = (last_statement_date(today, sd), next_statement_date(today, sd));
                    (Some(last), Some(due_date_for(last, dd)), Some(next), Some(due_date_for(next, dd)))
                }
                None => (None, None, None, None),
            };
            let start = read_on.or_else(|| local_day_of(&created_at, offset_minutes)).unwrap_or(today);
            let before = amounts;
            for row in activity.iter().filter(|r| r.card_id == card_id) {
                let Some(day) = parse_ymd_prefix(&row.occurred_on) else { continue };
                if day < start || !row.after(day, snapshot_at.as_deref(), offset_minutes) {
                    continue;
                }
                let closed = statement_date.is_some_and(|s| day <= s && read_on.is_none_or(|d| d < s));
                amounts.activity(row.direction == "debit", &row.category, row.amount_paise, closed);
            }
            let recent_paise = amounts.estimate_change(before);
            projected_due |= amounts.due_now_paise != before.due_now_paise;
            CardBreakdown {
                evidence: crate::rules::money::card_spend::CardEvidence {
                    outstanding_paise: outstanding, unbilled_paise: unbilled_spent, credits_paise: unbilled_credit,
                    principal_paise: emi_remaining, installment_paise: emi_monthly, projected_due, recent_paise,
                    ..Default::default()
                },
                card_id,
                card_name,
                due_now_paise: amounts.due_now_paise,
                due_date,
                statement_date,
                next_bill_est_paise: amounts.next_bill_est_paise,
                next_statement_date: next_statement,
                next_due_date: next_due,
                loan_not_due_paise: amounts.loan_not_due_paise,
                pay_from_account_id: pay_from,
                unbilled_net_paise: unbilled_net,
                last_updated_date: read_on,
                last_updated: snapshot_at,
            }
        })
        .collect())
}

type SnapRow = (String, i64, i64, Option<i64>, Option<i64>, String, bool, Option<i64>, Option<i64>, String);

/// Every card's snapshots, with its cycle and the day it was added (card id -> them). Cards with no
/// snapshot at all are left out, so their spend is "not tracked". A snapshot (and the card) is
/// dated by its local day under `offset_minutes`, as pay periods are: one taken at 01:30 in India
/// counts for that day, not the day before (the old app read the UTC day). An EMI's principal
/// comes off its exposure as of `today`.
pub async fn card_snaps(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> sqlx::Result<HashMap<String, CardSnaps>> {
    let rows: Vec<SnapRow> = sqlx::query_as(
        "SELECT s.card_id, s.total_due_paise, s.outstanding_paise, s.unbilled_spent_paise, s.unbilled_credit_paise, s.created_at,
                s.is_starting, c.statement_day, c.due_day, c.created_at
           FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id
          WHERE c.user_id = ? ORDER BY s.card_id, s.created_at, s.rowid",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let emis = load_emis(&mut *conn, user_id, today).await?;
    // S6-R1: what a statement bills of a card's EMIs is savings, never card spending.
    let card_emis: Vec<crate::rules::money::input::CommitmentIn> =
        super::commitments::load_commitments(&mut *conn, user_id).await?.into_iter().filter(|c| c.is_card_emi()).collect();
    let mut by_card: HashMap<String, CardSnaps> = HashMap::new();
    for (card_id, total_due, outstanding, us, uc, created_at, is_starting, sd, dd, card_created) in rows {
        let Some(date) = local_day_of(&created_at, offset_minutes) else { continue };
        let (_, loan) = emi_sums(&emis, &card_id, date);
        let entry = by_card.entry(card_id.clone()).or_insert_with(|| CardSnaps {
            snaps: Vec::new(),
            cycle: sd.zip(dd).and_then(|(a, b)| Some((u8::try_from(a).ok()?, u8::try_from(b).ok()?))),
            created: local_day_of(&card_created, offset_minutes),
            emis: card_emis.iter().filter(|c| c.card_id.as_deref() == Some(card_id.as_str())).cloned().collect(),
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
    Ok(by_card)
}

/// Spent on each card since the baseline of the pay period starting `period_start`, with that
/// baseline's local day (see [`card_snaps`], [`CardSnaps::spent`]). Cards with no snapshot at all are left out, so their
/// spend is "not tracked".
pub async fn spent_this_period(conn: &mut SqliteConnection, user_id: &str, period_start: Date, today: Date, offset_minutes: i64) -> sqlx::Result<HashMap<String, (i64, Date)>> {
    // A look back at an earlier day reads only what was known by then: a later snapshot holds later
    // spending. A card not read by then had nothing seen on it (it is not an untracked card).
    Ok(card_snaps(conn, user_id, today, offset_minutes)
        .await?
        .into_iter()
        .filter_map(|(card_id, mut c)| {
            c.snaps.retain(|s| s.date <= today);
            if c.snaps.is_empty() { Some((card_id, (0, today))) } else { Some((card_id, c.spent(period_start, today)?)) }
        })
        .collect())
}

/// Envelopes bought on each card (S6-R1): (card id, the day, what came out of the envelope).
pub async fn bought_on_cards(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<(String, Date, i64)>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT t.card_id, t.on_day, t.amount_paise FROM take_backs t JOIN cards c ON c.card_id = t.card_id
          WHERE t.user_id = ?1 AND c.user_id = ?1 ORDER BY t.on_day, t.take_back_id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().filter_map(|(card, on, amount)| Some((card, crate::rules::dates::parse_ymd_prefix(&on)?, amount))).collect())
}

/// The user's card transactions from `from` to `to` (`card_paid::fill` reads them; only spends pay a
/// payment down, refunds are not netted).
pub async fn card_spends(conn: &mut SqliteConnection, user_id: &str, from: Date, to: Date) -> sqlx::Result<Vec<crate::rules::money::input::CardRow>> {
    let rows: Vec<(String, String, String, String, i64, String)> = sqlx::query_as(
        "SELECT t.txn_id, t.card_id, t.occurred_on, t.direction, t.amount_paise, t.category
           FROM transactions t JOIN cards c ON c.card_id = t.card_id
          WHERE t.user_id = ?1 AND c.user_id = ?1 AND t.account_id IS NULL AND t.occurred_on >= ?2 AND t.occurred_on <= ?3
          ORDER BY t.occurred_on, t.txn_id",
    )
    .bind(user_id)
    .bind(from.to_string())
    .bind(to.to_string())
    .fetch_all(&mut *conn)
    .await?;
    let reports = placed_credits(conn, user_id).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(txn_id, card_id, on, direction, amount, category)| {
            let category = filed_as(&reports, &txn_id, category);
            Some(crate::rules::money::input::CardRow { txn_id, card_id, on: crate::rules::dates::parse_ymd_prefix(&on)?, amount, debit: direction == "debit", category })
        })
        .collect())
}

// ---------- the card routes' SQL (`http::money::cards`) ----------

/// The labels of the payments `card_id` pays that are still running in `month` (`YYYY-MM`), its
/// own EMIs left out (they end with the card).
pub async fn payments_paid_by(conn: &mut SqliteConnection, user_id: &str, card_id: &str, month: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT label FROM commitments
          WHERE user_id = ?1 AND card_id = ?2 AND active = 1 AND (end_month IS NULL OR end_month >= ?3)
            AND commitment_id NOT IN (SELECT emi_id FROM card_emis WHERE card_id = ?2)
          ORDER BY label",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(month)
    .fetch_all(conn)
    .await
}


/// What a card is written with (create and update).
pub struct CardWrite<'a> {
    pub card_name: &'a str,
    pub card_bank: &'a str,
    /// Packed 0xRRGGBB.
    pub primary: i64,
    pub secondary: i64,
    pub last_4_digits: Option<&'a str>,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
    pub credit_limit_paise: Option<i64>,
    pub pay_from_account_id: Option<&'a str>,
}

pub async fn insert_card(conn: &mut SqliteConnection, user_id: &str, card_id: &str, c: &CardWrite<'_>, created_at: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits,
                            statement_day, due_day, credit_limit_paise, pay_from_account_id, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(card_id)
    .bind(user_id)
    .bind(c.card_name)
    .bind(c.card_bank)
    .bind(c.primary)
    .bind(c.secondary)
    .bind(c.last_4_digits)
    .bind(c.statement_day)
    .bind(c.due_day)
    .bind(c.credit_limit_paise)
    .bind(c.pay_from_account_id)
    .bind(created_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// The old update: name, bank, colours and last four always; the cycle, limit and pay-from account
/// only when given. False when the card isn't theirs.
pub async fn update_card(conn: &mut SqliteConnection, user_id: &str, card_id: &str, c: &CardWrite<'_>) -> sqlx::Result<bool> {
    let res = sqlx::query(
        "UPDATE cards SET card_name = ?, card_bank = ?, card_primary_color = ?, card_secondary_color = ?, last_4_digits = ?,
                statement_day = COALESCE(?, statement_day), due_day = COALESCE(?, due_day),
                credit_limit_paise = COALESCE(?, credit_limit_paise), pay_from_account_id = COALESCE(?, pay_from_account_id)
          WHERE card_id = ? AND user_id = ?",
    )
    .bind(c.card_name)
    .bind(c.card_bank)
    .bind(c.primary)
    .bind(c.secondary)
    .bind(c.last_4_digits)
    .bind(c.statement_day)
    .bind(c.due_day)
    .bind(c.credit_limit_paise)
    .bind(c.pay_from_account_id)
    .bind(card_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(res.rows_affected() > 0)
}

/// Deletes a card (its snapshots, EMIs and pending charges go with it). False when it isn't theirs.
pub async fn delete_card(conn: &mut SqliteConnection, user_id: &str, card_id: &str) -> sqlx::Result<bool> {
    Ok(sqlx::query("DELETE FROM cards WHERE card_id = ? AND user_id = ?").bind(card_id).bind(user_id).execute(conn).await?.rows_affected() > 0)
}

/// A card as its edit form reads it, with its latest balance and the change from the one before.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CardRowOut {
    pub card_id: String,
    pub card_name: String,
    pub card_bank: String,
    pub card_primary_color: i64,
    pub card_secondary_color: i64,
    pub last_4_digits: Option<String>,
    pub statement_day: Option<i64>,
    pub due_day: Option<i64>,
    pub credit_limit_paise: Option<i64>,
    pub pay_from_account_id: Option<String>,
    /// The latest snapshot's outstanding (0 with none), less the payments since it.
    pub last_total_due_paise: i64,
    /// The latest outstanding less the one before (the latest itself when it is the only one).
    pub last_delta_paise: i64,
}

/// A user's cards (or only `only_card`), in the order they were added. The old running total is
/// read from the snapshots, which the old app mirrored into it (P11: `card_events` stay behind).
pub async fn card_rows(conn: &mut SqliteConnection, user_id: &str, only_card: Option<&str>, offset_minutes: i64) -> sqlx::Result<Vec<CardRowOut>> {
    let mut rows: Vec<CardRowOut> = sqlx::query_as(
        "WITH ranked AS (
             SELECT s.card_id, s.outstanding_paise,
                    ROW_NUMBER() OVER (PARTITION BY s.card_id ORDER BY s.created_at DESC, s.rowid DESC) AS n
               FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id WHERE c.user_id = ?1)
         SELECT c.card_id, c.card_name, c.card_bank, c.card_primary_color, c.card_secondary_color, c.last_4_digits,
                c.statement_day, c.due_day, c.credit_limit_paise, c.pay_from_account_id,
                COALESCE(l.outstanding_paise, 0) AS last_total_due_paise,
                COALESCE(l.outstanding_paise, 0) - COALESCE(p.outstanding_paise, 0) AS last_delta_paise
           FROM cards c
           LEFT JOIN ranked l ON l.card_id = c.card_id AND l.n = 1
           LEFT JOIN ranked p ON p.card_id = c.card_id AND p.n = 2
          WHERE c.user_id = ?1 AND (?2 IS NULL OR c.card_id = ?2)
          ORDER BY c.created_at, c.rowid",
    )
    .bind(user_id)
    .bind(only_card)
    .fetch_all(&mut *conn)
    .await?;
    let paid = paid_since_reading(conn, user_id, offset_minutes).await?;
    for c in &mut rows {
        let paid = paid.get(&c.card_id).into_iter().flatten().map(|p| p.amount_paise).fold(0i64, i64::saturating_add);
        let off = paid.min(c.last_total_due_paise.max(0));
        c.last_total_due_paise -= off;
        c.last_delta_paise -= off;
    }
    Ok(rows)
}

/// Stores the bank app's four numbers. Only a card's first snapshot can be a starting balance
/// (default yes for the first, no afterwards). The snapshot's id.
#[allow(clippy::too_many_arguments)]
pub async fn insert_snapshot(
    conn: &mut SqliteConnection,
    card_id: &str,
    total_due: i64,
    outstanding: i64,
    unbilled_spent: Option<i64>,
    unbilled_credit: Option<i64>,
    starting_balance: Option<bool>,
    created_at: &str,
) -> sqlx::Result<String> {
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM card_snapshots WHERE card_id = ?").bind(card_id).fetch_one(&mut *conn).await?;
    let is_starting = existing == 0 && starting_balance.unwrap_or(true);
    let id = nanoid::nanoid!();
    sqlx::query(
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, is_starting, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(card_id)
    .bind(total_due)
    .bind(outstanding)
    .bind(unbilled_spent)
    .bind(unbilled_credit)
    .bind(is_starting)
    .bind(created_at)
    .execute(conn)
    .await?;
    Ok(id)
}

/// A card's snapshots, newest first, as the old history listed its entries:
/// (snapshot id, outstanding, when).
pub async fn history(conn: &mut SqliteConnection, card_id: &str) -> sqlx::Result<Vec<(String, i64, String)>> {
    sqlx::query_as("SELECT snapshot_id, outstanding_paise, created_at FROM card_snapshots WHERE card_id = ? ORDER BY created_at DESC, rowid DESC")
        .bind(card_id)
        .fetch_all(conn)
        .await
}

/// Forgets every snapshot of a card (the old reset).
pub async fn reset(conn: &mut SqliteConnection, card_id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM card_snapshots WHERE card_id = ?").bind(card_id).execute(conn).await?;
    Ok(())
}

/// What deleting one snapshot of a card did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotDeleted {
    Deleted,
    NotFound,
    /// It is the card's only snapshot.
    OnlyOne,
    /// It is the balance the card's spending is counted from: the starting one, or the base of the
    /// pay period starting `period_start` (the latest on or before it, as [`CardSnaps::spent`] reads it).
    Base,
}

/// Deletes one snapshot of a card (S2-R34), unless it is the card's only one or the balance its
/// spending is counted from: deleting either would make spending be counted from an older or a
/// zero balance, so history would read as this period's spending.
pub async fn delete_snapshot(conn: &mut SqliteConnection, card_id: &str, snapshot_id: &str, period_start: Date, offset_minutes: i64) -> sqlx::Result<SnapshotDeleted> {
    let snaps: Vec<(String, bool, String)> = sqlx::query_as("SELECT snapshot_id, is_starting, created_at FROM card_snapshots WHERE card_id = ? ORDER BY created_at, rowid")
        .bind(card_id)
        .fetch_all(&mut *conn)
        .await?;
    let Some(at) = snaps.iter().position(|s| s.0 == snapshot_id) else { return Ok(SnapshotDeleted::NotFound) };
    if snaps.len() == 1 {
        return Ok(SnapshotDeleted::OnlyOne);
    }
    // The snapshot's local day, as `spent_this_period` reads it.
    let base = snaps.iter().rposition(|s| local_day_of(&s.2, offset_minutes).is_some_and(|d| d <= period_start));
    if snaps[at].1 || base == Some(at) {
        return Ok(SnapshotDeleted::Base);
    }
    sqlx::query("DELETE FROM card_snapshots WHERE snapshot_id = ? AND card_id = ?").bind(snapshot_id).bind(card_id).execute(conn).await?;
    Ok(SnapshotDeleted::Deleted)
}

/// An EMI as the form shows it, aged to `today`'s month.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct EmiRow {
    pub emi_id: String,
    pub label: String,
    /// A finished EMI keeps its monthly amount (so it can be recognised and removed) with 0 months left.
    pub monthly_paise: i64,
    pub remaining_principal_paise: i64,
    pub months_left: i64,
}

/// A pending charge (a card spend not posted yet).
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct PendingRow {
    pub charge_id: String,
    pub label: String,
    pub amount_paise: i64,
    /// Older than [`PENDING_DAYS`]: no longer counted in the next bill, still listed so it can be cleared.
    pub stale: bool,
}

/// `user_id`'s card `card_id`'s EMIs, oldest first, each aged to `today`'s month ([`emi_query`]).
pub async fn emi_rows(conn: &mut SqliteConnection, user_id: &str, card_id: &str, today: Date) -> sqlx::Result<Vec<EmiRow>> {
    let now = month_index(today);
    Ok(emi_query(conn, user_id, Some(card_id), today)
        .await?
        .into_iter()
        .map(|(emi_id, label, e)| {
            let (m, remaining, left) = emi_effective(e.monthly, e.remaining, e.months_left, e.as_of_month, now);
            EmiRow { emi_id, label, monthly_paise: if left == 0 { e.monthly } else { m }, remaining_principal_paise: remaining, months_left: left }
        })
        .collect())
}

/// A card's pending charges not cleared, oldest first; stale ones are dated before `today - PENDING_DAYS`.
pub async fn pending_rows(conn: &mut SqliteConnection, card_id: &str, today: Date) -> sqlx::Result<Vec<PendingRow>> {
    let since = (today - Duration::days(PENDING_DAYS)).to_string();
    let rows: Vec<(String, String, i64, bool)> = sqlx::query_as(
        "SELECT charge_id, label, amount_paise, created_at < ? FROM pending_charges WHERE card_id = ? AND cleared_at IS NULL ORDER BY created_at, rowid",
    )
    .bind(&since)
    .bind(card_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(charge_id, label, amount_paise, stale)| PendingRow { charge_id, label, amount_paise, stale }).collect())
}

/// What an EMI is written with: true as of `as_of_month` ('YYYY-MM').
pub struct EmiWrite<'a> {
    pub label: &'a str,
    pub monthly_paise: i64,
    pub remaining_principal_paise: i64,
    pub months_left: i64,
    pub as_of_month: &'a str,
}

pub async fn insert_emi(conn: &mut SqliteConnection, card_id: &str, e: &EmiWrite<'_>, created_at: &str) -> sqlx::Result<String> {
    let id = nanoid::nanoid!();
    sqlx::query(
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(card_id)
    .bind(e.label)
    .bind(e.monthly_paise)
    .bind(e.remaining_principal_paise)
    .bind(e.months_left)
    .bind(e.as_of_month)
    .bind(created_at)
    .execute(conn)
    .await?;
    Ok(id)
}

/// False when the EMI is not on one of the user's cards.
pub async fn update_emi(conn: &mut SqliteConnection, user_id: &str, emi_id: &str, e: &EmiWrite<'_>) -> sqlx::Result<bool> {
    let res = sqlx::query(
        "UPDATE card_emis SET label = ?, monthly_paise = ?, remaining_principal_paise = ?, months_left = ?, as_of_month = ?
          WHERE emi_id = ? AND card_id IN (SELECT card_id FROM cards WHERE user_id = ?)",
    )
    .bind(e.label)
    .bind(e.monthly_paise)
    .bind(e.remaining_principal_paise)
    .bind(e.months_left)
    .bind(e.as_of_month)
    .bind(emi_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn delete_emi(conn: &mut SqliteConnection, user_id: &str, emi_id: &str) -> sqlx::Result<bool> {
    let res = sqlx::query("DELETE FROM card_emis WHERE emi_id = ? AND card_id IN (SELECT card_id FROM cards WHERE user_id = ?)").bind(emi_id).bind(user_id).execute(conn).await?;
    Ok(res.rows_affected() > 0)
}

pub async fn insert_pending(conn: &mut SqliteConnection, card_id: &str, label: &str, amount: i64, created_at: &str) -> sqlx::Result<String> {
    let id = nanoid::nanoid!();
    sqlx::query("INSERT INTO pending_charges (charge_id, card_id, label, amount_paise, created_at) VALUES (?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(card_id)
        .bind(label)
        .bind(amount)
        .bind(created_at)
        .execute(conn)
        .await?;
    Ok(id)
}

/// Marks a pending charge posted (or dropped) as of `at`. False when it isn't theirs or was cleared.
pub async fn clear_pending(conn: &mut SqliteConnection, user_id: &str, charge_id: &str, at: &str) -> sqlx::Result<bool> {
    let res = sqlx::query(
        "UPDATE pending_charges SET cleared_at = ? WHERE charge_id = ? AND cleared_at IS NULL AND card_id IN (SELECT card_id FROM cards WHERE user_id = ?)",
    )
    .bind(at)
    .bind(charge_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(res.rows_affected() > 0)
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;

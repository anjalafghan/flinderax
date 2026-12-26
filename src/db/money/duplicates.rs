//! What the duplicate rule (`rules::money::duplicates`) reads and writes: the records the plan
//! counts, the bank rows recorded twice, and the pairs the person said are both real.

use std::collections::BTreeSet;

use sqlx::SqliteConnection;
use time::OffsetDateTime;

use crate::{
    db::ledger::NewManual,
    rules::money::{
        calendar::parse_year_month,
        duplicates::{like_name, names_a_date, pair_key, typed_and_seen, Record, RecordKind},
    },
    time::to_rfc3339,
};

#[derive(sqlx::FromRow)]
struct Row {
    kind: String,
    id: String,
    name: String,
    amount: i64,
    day: Option<i64>,
    digits: Option<String>,
    first: Option<String>,
    last: Option<String>,
    emi_on: Option<String>,
}

/// Every live record of the person's that the plan counts: fixed payments (card EMIs are among
/// them) that have not ended before `month` (`YYYY-MM`), goals not put away, accounts, cards and
/// income. Transactions are looked at on their own ([`txn_pairs`]).
pub async fn records(conn: &mut SqliteConnection, user_id: &str, month: &str) -> sqlx::Result<Vec<Record>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT 'payment' AS kind, p.commitment_id AS id, p.label AS name, p.amount_paise AS amount, p.day_of_month AS day, NULL AS digits,
                p.start_month AS first, p.end_month AS last, c.card_name AS emi_on
           FROM commitments p LEFT JOIN card_emis e ON e.emi_id = p.commitment_id LEFT JOIN cards c ON c.card_id = e.card_id
          WHERE p.user_id = ?1 AND p.active = 1 AND (p.end_month IS NULL OR p.end_month >= ?2)
         UNION ALL SELECT 'goal', goal_id, name, target_paise, NULL, NULL, NULL, NULL, NULL FROM goals WHERE user_id = ?1 AND archived = 0
         UNION ALL SELECT 'account', account_id, name, 0, NULL, last_4_digits, NULL, NULL, NULL FROM accounts WHERE user_id = ?1
         UNION ALL SELECT 'card', card_id, card_name, 0, NULL, last_4_digits, NULL, NULL, NULL FROM cards WHERE user_id = ?1
         UNION ALL SELECT 'income', income_id, label, amount_paise, day_of_month, NULL, NULL, NULL, NULL FROM income_sources WHERE user_id = ?1
         ORDER BY 1, 3, 2",
    )
    .bind(user_id)
    .bind(month)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let kind = match r.kind.as_str() {
                "goal" => RecordKind::Goal,
                "account" => RecordKind::Account,
                "card" => RecordKind::Card,
                "income" => RecordKind::Income,
                _ => RecordKind::Payment,
            };
            let at = |m: &Option<String>| m.as_deref().and_then(parse_year_month);
            Record { day: r.day, digits: r.digits, months: (at(&r.first), at(&r.last)), emi_on: r.emi_on, ..Record::new(kind, &r.id, &r.name, r.amount) }
        })
        .collect())
}

/// The pairs the person said are both real.
pub async fn both_real(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<BTreeSet<String>> {
    Ok(sqlx::query_scalar::<_, String>("SELECT pair_key FROM not_duplicates WHERE user_id = ?").bind(user_id).fetch_all(conn).await?.into_iter().collect())
}

pub async fn say_both_real(conn: &mut SqliteConnection, user_id: &str, key: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO not_duplicates (user_id, pair_key, created_at) VALUES (?, ?, ?)").bind(user_id).bind(key).bind(to_rfc3339(now)).execute(conn).await?;
    Ok(())
}

/// One bank row of a pair.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TxnRow {
    pub txn_id: String,
    pub on: String,
    pub amount_paise: i64,
    pub direction: String,
    pub merchant: Option<String>,
    pub manual: bool,
    /// The account or card it is on.
    pub place: String,
    /// Something of the person's or the plan's rests on it: a date, a move, an answer, or (on a row
    /// not typed by hand) a balance.
    pub tied: bool,
    pub created_at: String,
}

const TXN: &str = "SELECT t.txn_id, t.occurred_on AS \"on\", t.amount_paise, t.direction, t.merchant, t.source = 'manual' AS manual,
        COALESCE((SELECT name FROM accounts a WHERE a.account_id = t.account_id), (SELECT card_name FROM cards c WHERE c.card_id = t.card_id), '') AS place,
        (EXISTS (SELECT 1 FROM joy_history_txns h WHERE h.txn_id = t.txn_id)
         OR EXISTS (SELECT 1 FROM moves m WHERE m.to_txn_id = t.txn_id OR m.from_txn_id = t.txn_id)
         OR EXISTS (SELECT 1 FROM reserve_answers r WHERE r.txn_id = t.txn_id OR r.landed_txn_id = t.txn_id)
         OR (t.source <> 'manual' AND EXISTS (SELECT 1 FROM balance_moves b WHERE b.txn_id = t.txn_id))) AS tied,
        t.created_at
   FROM transactions t WHERE t.user_id = ?1 AND t.txn_id = ?2";

/// Payments recorded twice, the earlier day first: two rows of one account or card, one amount and
/// direction, at most a day apart, that carry the same bank reference, or the same statement line
/// naming its own dates; and a card payment typed by hand beside the one the bank sent (3 days).
pub async fn txn_pairs(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<Vec<(TxnRow, TxnRow)>> {
    #[derive(sqlx::FromRow)]
    struct Hit {
        a: String,
        b: String,
        by_ref: bool,
        by_words: bool,
        words: String,
        typed: bool,
        ma: Option<String>,
        mb: Option<String>,
    }
    let hits: Vec<Hit> = sqlx::query_as(
        "SELECT a, b, by_ref, by_words, words, typed, ma, mb FROM (
            SELECT a.txn_id AS a, b.txn_id AS b, a.merchant AS ma, b.merchant AS mb, substr(a.dedupe_key, 17) AS words,
                   (a.rrn = b.rrn AND length(a.rrn) >= 8 AND b.occurred_on <= date(a.occurred_on, '+1 day') AND (a.occurred_on < b.occurred_on OR a.txn_id < b.txn_id)) IS TRUE AS by_ref,
                   (a.dedupe_key LIKE 'stmt:%' AND b.dedupe_key LIKE 'stmt:%' AND b.occurred_on = date(a.occurred_on, '+1 day')
                    AND substr(a.dedupe_key, 17) = substr(b.dedupe_key, 17)) AS by_words,
                   (a.card_id IS NOT NULL AND (a.source = 'manual') <> (b.source = 'manual') AND a.on_statement + b.on_statement < 2
                    AND (a.occurred_on < b.occurred_on OR a.txn_id < b.txn_id)) AS typed
              FROM transactions a
              JOIN transactions b ON b.user_id = a.user_id AND b.occurred_on BETWEEN a.occurred_on AND date(a.occurred_on, '+3 day')
                   AND b.txn_id <> a.txn_id AND b.direction = a.direction AND b.amount_paise = a.amount_paise
                   AND (b.account_id = a.account_id OR b.card_id = a.card_id)
             WHERE a.user_id = ?)
          WHERE by_ref OR by_words OR typed
          ORDER BY a DESC",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for h in hits {
        let one = h.by_ref || (h.by_words && names_a_date(&h.words.replace(':', " "))) || (h.typed && typed_and_seen(h.ma.as_deref(), h.mb.as_deref()));
        if !one {
            continue;
        }
        if let (Some(a), Some(b)) = (txn(conn, user_id, &h.a).await?, txn(conn, user_id, &h.b).await?) {
            out.push((a, b));
        }
    }
    out.sort_by(|x, y| (&y.0.on, &y.0.txn_id).cmp(&(&x.0.on, &x.0.txn_id)));
    Ok(out)
}

async fn txn(conn: &mut SqliteConnection, user_id: &str, id: &str) -> sqlx::Result<Option<TxnRow>> {
    sqlx::query_as(TXN).bind(user_id).bind(id).fetch_optional(conn).await
}

/// The row of a pair that can go: the one typed by hand, else the one nothing rests on (the later
/// recorded when neither has). `None`: something rests on both.
pub fn extra<'a>(a: &'a TxnRow, b: &'a TxnRow) -> Option<&'a TxnRow> {
    let mut free: Vec<&TxnRow> = [a, b].into_iter().filter(|t| !t.tied).collect();
    free.sort_by_key(|t| (t.manual, t.created_at.as_str(), t.txn_id.as_str()));
    free.pop()
}

/// What a payment being typed by hand looks like among the rows of its account or card: the bank's
/// own row on a card (3 days either way), or one typed for the same day and payee.
pub async fn typed_already(conn: &mut SqliteConnection, new: &NewManual<'_>) -> sqlx::Result<Option<TxnRow>> {
    let NewManual { user_id, occurred_on: on, direction, amount_paise: amount, merchant, account_id, card_id, .. } = *new;
    let rows: Vec<(String, String, bool, Option<String>)> = sqlx::query_as(
        "SELECT txn_id, occurred_on, source = 'manual', merchant FROM transactions
          WHERE user_id = ?1 AND direction = ?2 AND amount_paise = ?3 AND (account_id = ?4 OR card_id = ?5)
            AND occurred_on BETWEEN date(?6, '-3 day') AND date(?6, '+3 day')
          ORDER BY ABS(julianday(occurred_on) - julianday(?6)), created_at",
    )
    .bind(user_id)
    .bind(direction)
    .bind(amount)
    .bind(account_id)
    .bind(card_id)
    .bind(on)
    .fetch_all(&mut *conn)
    .await?;
    let hit = rows.into_iter().find(|(_, day, manual, name)| {
        if *manual { day == on && merchant.is_some() == name.is_some() && typed_and_seen(merchant, name.as_deref()) } else { typed_and_seen(merchant, name.as_deref()) }
    });
    match hit {
        Some((id, ..)) => txn(conn, user_id, &id).await,
        None => Ok(None),
    }
}

/// The label of a charge already waiting on the card for the same amount and a like name.
pub async fn pending_already(conn: &mut SqliteConnection, card_id: &str, label: &str, amount: i64) -> sqlx::Result<Option<String>> {
    let waiting: Vec<String> = sqlx::query_scalar("SELECT label FROM pending_charges WHERE card_id = ? AND amount_paise = ? AND cleared_at IS NULL").bind(card_id).bind(amount).fetch_all(conn).await?;
    Ok(waiting.into_iter().find(|l| like_name(l, label)))
}

/// [`pair_key`] of two bank rows.
pub fn key_of(a: &TxnRow, b: &TxnRow) -> String {
    pair_key(&a.txn_id, &b.txn_id)
}

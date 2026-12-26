//! The ingest's SQL: the hook keys, which card or account a text is about, the user's merchant
//! rules, storing a text once, and the inbox of texts the parser could not read.
//!
//! What the ingest writes takes a connection (`&mut SqliteConnection`, or any executor for one
//! statement), so one text is stored in one transaction. "Now" is the app's clock, passed in.

use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::{SqliteConnection, SqliteExecutor, SqlitePool};
use time::{Date, Duration, OffsetDateTime};

use crate::{
    rules::{
        alerts::{Alert, EmiBooking, PayeeRule},
        classify::Rail,
        money::{
            account::{Account, Kind},
            questions::{cred_pairs, top_up_debit, CRED_DAYS, TOP_UP_DAYS},
        },
    },
    time::to_rfc3339,
};

pub mod statement;

// ---------- hook keys ----------

/// The stored form of a hook key: SHA-256 of the key, surrounding whitespace ignored.
pub fn hash_key(key: &str) -> String {
    crate::jar::common::hex(&Sha256::digest(key.trim().as_bytes()))
}

/// Whose key this is.
pub async fn key_owner(db: &SqlitePool, key: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT user_id FROM ingest_keys WHERE key_hash = ?").bind(hash_key(key)).fetch_optional(db).await
}

pub async fn key_used(db: &SqlitePool, user_id: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query("UPDATE ingest_keys SET last_used_at = ? WHERE user_id = ?").bind(to_rfc3339(now)).bind(user_id).execute(db).await?;
    Ok(())
}

/// (created_at, last_used_at) of the user's key, when there is one.
pub async fn key_status(db: &SqlitePool, user_id: &str) -> sqlx::Result<Option<(String, Option<String>)>> {
    sqlx::query_as("SELECT created_at, last_used_at FROM ingest_keys WHERE user_id = ?").bind(user_id).fetch_optional(db).await
}

/// A new key for the user, made at `now` (the old one stops working). Only its hash is stored.
pub async fn rotate_key(db: &SqlitePool, user_id: &str, now: OffsetDateTime) -> sqlx::Result<String> {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let key = format!("fx_{}", URL_SAFE_NO_PAD.encode(bytes));
    sqlx::query(
        "INSERT INTO ingest_keys (user_id, key_hash, created_at) VALUES (?, ?, ?)
         ON CONFLICT(user_id) DO UPDATE SET key_hash = excluded.key_hash,
             created_at = excluded.created_at, last_used_at = NULL",
    )
    .bind(user_id)
    .bind(hash_key(&key))
    .bind(to_rfc3339(now))
    .execute(db)
    .await?;
    Ok(key)
}

// ---------- rules and instruments ----------

/// The user's remembered payees, for [`crate::rules::alerts::rules_for`].
pub async fn load_rules<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Vec<PayeeRule>> {
    let rows: Vec<(String, String, Option<i64>)> = sqlx::query_as("SELECT pattern, category, max_paise FROM merchant_rules WHERE user_id = ?").bind(user_id).fetch_all(db).await?;
    Ok(rows.into_iter().map(|(pattern, category, max_paise)| PayeeRule { pattern, category, max_paise }).collect())
}

/// The names the account holder goes by, so money to or from them reads as a move between their
/// own accounts (`user_settings.holder_names`). The old app saved them one per line; the schema
/// notes them comma-separated: either reads.
pub async fn holder_names<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Vec<String>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT holder_names FROM user_settings WHERE user_id = ?").bind(user_id).fetch_optional(db).await?;
    Ok(split_names(&raw.unwrap_or_default()))
}

/// Holder names as saved: one per line or comma-separated, blanks dropped.
pub fn split_names(raw: &str) -> Vec<String> {
    raw.split(['\n', '\r', ',']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// An account's digits: its own, then any debit cards' ("4821, 5310").
pub fn digit_groups(d: &str) -> impl Iterator<Item = &str> {
    d.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty())
}

/// Which of the user's cards / accounts an alert is about: (card_id, account_id). Banks print 3 or
/// 4 digits, so the stored digits only have to end with the alert's. A text that prints no digits
/// is the account whose names (`accounts.text_names`) it says: a wallet's own texts.
pub async fn match_instrument(db: &mut SqliteConnection, user_id: &str, alert: &Alert, text: &str, mentions_card: bool) -> sqlx::Result<(Option<String>, Option<String>)> {
    let Some(l4) = alert.last4.as_deref() else { return Ok((None, account_named(db, user_id, text).await?)) };
    let cards: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT card_id, last_4_digits FROM cards WHERE user_id = ? AND last_4_digits IS NOT NULL").bind(user_id).fetch_all(&mut *db).await?;
    let card = cards.into_iter().find(|c| c.1.as_deref().is_some_and(|d| d.ends_with(l4))).map(|c| c.0);
    let accounts: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT account_id, last_4_digits FROM accounts WHERE user_id = ? AND last_4_digits IS NOT NULL").bind(user_id).fetch_all(db).await?;
    let account = accounts.into_iter().find(|a| a.1.as_deref().is_some_and(|d| digit_groups(d).any(|g| g.ends_with(l4)))).map(|a| a.0);
    Ok(match (card, account) {
        (Some(c), Some(_)) if mentions_card => (Some(c), None),
        (_, Some(a)) => (None, Some(a)),
        (c, None) => (c, None),
    })
}

/// The first account (in the order they were made) one of whose `text_names` the text says.
async fn account_named(db: &mut SqliteConnection, user_id: &str, text: &str) -> sqlx::Result<Option<String>> {
    let named: Vec<(String, String)> =
        sqlx::query_as("SELECT account_id, text_names FROM accounts WHERE user_id = ? AND text_names IS NOT NULL ORDER BY rowid").bind(user_id).fetch_all(db).await?;
    Ok(named.into_iter().find(|(_, names)| split_names(names).iter().any(|n| says_name(text, n))).map(|(id, _)| id))
}

/// Whether `text` says `name` as whole words, in any case ("RWallet" in "your RWallet Account", not
/// in "MyRWallets").
pub fn says_name(text: &str, name: &str) -> bool {
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    let (text, name) = (words(text), words(name));
    !name.is_empty() && text.windows(name.len()).any(|w| w == name.as_slice())
}

/// The account's own filing: the door's reading of it and the category its debits take when
/// nothing else names one (`accounts.default_category`).
pub async fn account_filing(db: &mut SqliteConnection, account_id: &str) -> sqlx::Result<Option<(Account, Option<String>)>> {
    type FilingRow = (String, String, bool, Option<String>, Option<String>);
    let row: Option<FilingRow> =
        sqlx::query_as("SELECT kind, role, locked, purpose, default_category FROM accounts WHERE account_id = ?").bind(account_id).fetch_optional(db).await?;
    Ok(row.map(|(kind, role, locked, purpose, category)| (Account::from_columns(&kind, &role, locked, purpose.as_deref()), category)))
}

// ---------- storing a text ----------

/// One bank text, read, as it is stored.
pub struct NewAlertTxn<'a> {
    pub txn_id: &'a str,
    pub user_id: &'a str,
    pub occurred_on: &'a str,
    pub occurred_time: Option<&'a str>,
    pub alert: &'a Alert,
    pub category: &'a str,
    pub card_id: Option<&'a str>,
    pub account_id: Option<&'a str>,
    pub source: &'a str,
    pub text: &'a str,
    pub dedupe_key: &'a str,
    /// When it was read (`…Z`, the app's clock).
    pub created_at: &'a str,
    /// Its structural fact (`rules::classify`).
    pub rail: Option<Rail>,
}

/// Stores the text unless one with the same dedupe key is already stored. Returns whether it was new.
pub async fn insert_alert_txn<'e>(db: impl SqliteExecutor<'e>, t: &NewAlertTxn<'_>) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "INSERT INTO transactions
            (txn_id, user_id, occurred_on, occurred_time, direction, amount_paise, merchant, category, card_id, account_id, last4, source, raw_text, dedupe_key, created_at, rail)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id, dedupe_key) DO NOTHING",
    )
    .bind(t.txn_id)
    .bind(t.user_id)
    .bind(t.occurred_on)
    .bind(t.occurred_time)
    .bind(t.alert.direction.as_str())
    .bind(t.alert.amount_paise)
    .bind(&t.alert.merchant)
    .bind(t.category)
    .bind(t.card_id)
    .bind(t.account_id)
    .bind(&t.alert.last4)
    .bind(t.source)
    .bind(t.text)
    .bind(t.dedupe_key)
    .bind(t.created_at)
    .bind(t.rail.map(Rail::as_str))
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The bank reference, so a later statement row finds this alert.
pub async fn set_rrn<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, rrn: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET rrn = ? WHERE txn_id = ? AND user_id = ?").bind(rrn).bind(txn_id).bind(user_id).execute(db).await?;
    Ok(())
}

// ---------- a card buy turned into an EMI ----------

/// The card whose digits end with `last4` (the old `book_emi`'s lookup).
pub async fn card_ending<'e>(db: impl SqliteExecutor<'e>, user_id: &str, last4: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT card_id FROM cards WHERE user_id = ? AND last_4_digits LIKE '%' || ? LIMIT 1").bind(user_id).bind(last4).fetch_optional(db).await
}

/// The purchase an EMI conversion is for: the card's debit of exactly `principal` since `since`
/// (one already filed `emi_purchase` first, then the newest), re-filed `emi_purchase` and locked.
/// Returns its id.
pub async fn refile_emi_purchase(db: &mut SqliteConnection, user_id: &str, card_id: &str, principal: i64, since: &str) -> sqlx::Result<Option<String>> {
    let bought: Option<String> = sqlx::query_scalar(
        "SELECT txn_id FROM transactions
          WHERE user_id = ? AND card_id = ? AND direction = 'debit' AND amount_paise = ? AND occurred_on >= ?
          ORDER BY (category = 'emi_purchase') DESC, occurred_on DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(card_id)
    .bind(principal)
    .bind(since)
    .fetch_optional(&mut *db)
    .await?;
    if let Some(id) = &bought {
        sqlx::query("UPDATE transactions SET category = 'emi_purchase', category_locked = 1 WHERE txn_id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .execute(&mut *db)
            .await?;
    }
    Ok(bought)
}

/// Books a card buy turned into an EMI (`card_emis`, and the payments list, S6-R1) on `card_id`, labelled `label`: the booking's
/// monthly amount for its months, its principal to pay off, as of `month` (`YYYY-MM`, the text's).
/// Once per card, principal, monthly amount and months (the old rule): the same text forwarded
/// twice, even a month later, books one, and two EMIs of the same principal stay two. Whether it
/// booked one.
pub async fn book_card_emi(db: &mut SqliteConnection, card_id: &str, label: &str, b: &EmiBooking, month: &str, now: OffsetDateTime) -> sqlx::Result<bool> {
    let emi_id = nanoid::nanoid!();
    let done = sqlx::query(
        "INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, as_of_month, created_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
          WHERE NOT EXISTS (SELECT 1 FROM card_emis WHERE card_id = ?2 AND monthly_paise = ?4 AND remaining_principal_paise = ?5 AND months_left = ?6)",
    )
    .bind(&emi_id)
    .bind(card_id)
    .bind(label)
    .bind(b.monthly_paise)
    .bind(b.principal_paise)
    .bind(b.months)
    .bind(month)
    .bind(to_rfc3339(now))
    .execute(&mut *db)
    .await?;
    let booked = done.rows_affected() == 1;
    // The plan reads EMIs from the payments list only (S6-R1).
    if booked {
        crate::db::money::commitments::mirror_card_emi(db, &emi_id).await?;
    }
    Ok(booked)
}

// ---------- a card payment passing through (CRED) ----------

/// S2-R4 at ingest: a credit tagged "PAID VIA CRE(D)" with a debit of the same amount from the same
/// owner within `CRED_DAYS` is a card payment passing through, filed `transfer`. The pairs are the
/// engine's own (`questions::cred_pairs`, one to one), over the rows around `first..=last`; a
/// credit with no such debit stays as it was filed (someone may pay through the CRED app), and one
/// set by hand or filed as anything but income is left alone. How many it re-filed.
pub async fn file_cred_pairs(db: &mut SqliteConnection, user_id: &str, first: Date, last: Date) -> sqlx::Result<u64> {
    let near = Duration::days(CRED_DAYS);
    let ledger = crate::db::money::answers::load_ledger(&mut *db, user_id, first - near - near, last + near + near).await?;
    let mut filed = 0;
    for (credit, _) in cred_pairs(&ledger) {
        let Some(row) = ledger.iter().find(|r| r.txn_id == credit) else { continue };
        if row.on < first - near || row.on > last + near {
            continue;
        }
        filed += sqlx::query("UPDATE transactions SET category = 'transfer' WHERE txn_id = ? AND user_id = ? AND category_locked = 0 AND category IN ('income', 'uncategorized')")
            .bind(&credit)
            .bind(user_id)
            .execute(&mut *db)
            .await?
            .rows_affected();
    }
    Ok(filed)
}

// ---------- a wallet's top-up ----------

/// Section 2 at ingest: a wallet's top-up and the spending account's debit that paid it are one
/// move of your own money, so the debit is filed `transfer` (not spending) like the credit. Worked
/// out for each newly read row (`txn_ids`, whichever half came first) by `questions::top_up_debit`,
/// over the rows around its day; rows a move, tap or CRED pair holds, and rows set by hand, are
/// never taken. How many it re-filed. Without a wallet there is nothing to top up.
pub async fn file_top_ups(db: &mut SqliteConnection, user_id: &str, txn_ids: &[String]) -> sqlx::Result<u64> {
    let kinds: Vec<(String, String, bool)> = sqlx::query_as("SELECT kind, role, locked FROM accounts WHERE user_id = ?").bind(user_id).fetch_all(&mut *db).await?;
    if !kinds.iter().any(|(kind, role, locked)| Account::from_columns(kind, role, *locked, None).kind == Kind::Wallet) {
        return Ok(0);
    }
    let around = Duration::days(2 * TOP_UP_DAYS);
    let days: HashMap<String, Date> = sqlx::query_as::<_, (String, String)>("SELECT txn_id, occurred_on FROM transactions WHERE user_id = ? AND txn_id IN (SELECT value FROM json_each(?))")
        .bind(user_id)
        .bind(serde_json::json!(txn_ids).to_string())
        .fetch_all(&mut *db)
        .await?
        .into_iter()
        .filter_map(|(id, on)| Some((id, crate::rules::dates::parse_ymd_prefix(&on)?)))
        .collect();
    let (Some(first), Some(last)) = (days.values().min().copied(), days.values().max().copied()) else { return Ok(0) };
    // Read once for every row; each is then worked out over its own days alone.
    let mut ledger = crate::db::money::answers::load_ledger(&mut *db, user_id, first - around, last + around).await?;
    let mut held = crate::db::money::answers::move_txns(&mut *db, user_id).await?;
    held.extend(
        sqlx::query_scalar::<_, String>("SELECT txn_id FROM transactions WHERE user_id = ? AND category_locked = 1 AND occurred_on >= ? AND occurred_on <= ?")
            .bind(user_id)
            .bind((first - around).to_string())
            .bind((last + around).to_string())
            .fetch_all(&mut *db)
            .await?,
    );
    let mut filed = 0;
    for txn_id in txn_ids {
        let Some(&on) = days.get(txn_id) else { continue };
        // In day order.
        let from = ledger.partition_point(|r| r.on < on - around);
        let to = ledger.partition_point(|r| r.on <= on + around);
        let near = &ledger[from..to];
        let mut taken = held.clone();
        taken.extend(cred_pairs(near).into_iter().flat_map(|(c, d)| [c, d]));
        let Some(debit) = top_up_debit(near, txn_id, &taken) else { continue };
        filed += sqlx::query("UPDATE transactions SET category = 'transfer' WHERE txn_id = ? AND user_id = ? AND category_locked = 0")
            .bind(&debit)
            .bind(user_id)
            .execute(&mut *db)
            .await?
            .rows_affected();
        // The rows after it see it filed.
        if let Some(r) = ledger.iter_mut().find(|r| r.txn_id == debit) {
            r.category = "transfer".into();
        }
    }
    Ok(filed)
}

// ---------- texts the parser could not read ----------

/// How long an unreadable alert stays in the inbox, and how many a person can have at once.
pub const INBOX_DAYS: i64 = 30;
pub const INBOX_MAX: i64 = 200;

fn inbox_window() -> String {
    format!("-{INBOX_DAYS} days")
}

/// Keeps an unreadable text received at `now` for `INBOX_DAYS`, dropping everyone's older ones first.
pub async fn keep_unrecognized(db: &mut SqliteConnection, user_id: &str, text: &str, source: &str, now: OffsetDateTime) -> sqlx::Result<()> {
    let now = to_rfc3339(now);
    sqlx::query("DELETE FROM unrecognized_alerts WHERE received_at < strftime('%Y-%m-%dT%H:%M:%SZ', ?, ?)")
        .bind(&now)
        .bind(inbox_window())
        .execute(&mut *db)
        .await?;
    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM unrecognized_alerts WHERE user_id = ?").bind(user_id).fetch_one(&mut *db).await?;
    if held >= INBOX_MAX {
        return Ok(());
    }
    sqlx::query("INSERT OR IGNORE INTO unrecognized_alerts (alert_id, user_id, text, source, received_at) VALUES (?, ?, ?, ?, ?)")
        .bind(nanoid::nanoid!())
        .bind(user_id)
        .bind(text)
        .bind(source)
        .bind(&now)
        .execute(&mut *db)
        .await?;
    Ok(())
}

/// The user's unread texts from the `INBOX_DAYS` before `now`, newest first: (alert_id, text, source, received_at).
pub async fn unrecognized(db: &SqlitePool, user_id: &str, now: OffsetDateTime) -> sqlx::Result<Vec<(String, String, String, String)>> {
    sqlx::query_as(
        "SELECT alert_id, text, source, received_at FROM unrecognized_alerts
          WHERE user_id = ? AND received_at >= strftime('%Y-%m-%dT%H:%M:%SZ', ?, ?) ORDER BY received_at DESC, rowid DESC",
    )
    .bind(user_id)
    .bind(to_rfc3339(now))
    .bind(inbox_window())
    .fetch_all(db)
    .await
}

pub async fn dismiss_unrecognized(db: &SqlitePool, user_id: &str, alert_id: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM unrecognized_alerts WHERE alert_id = ? AND user_id = ?").bind(alert_id).bind(user_id).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holder_names_read_lines_or_commas() {
        assert_eq!(split_names("A KUMAR"), ["A KUMAR"]);
        assert_eq!(split_names("A KUMAR\nANJU K\r\n"), ["A KUMAR", "ANJU K"]);
        assert_eq!(split_names(" A KUMAR , ANJU K,,"), ["A KUMAR", "ANJU K"]);
        assert!(split_names("").is_empty());
    }

    #[test]
    fn a_name_is_said_as_whole_words_in_any_case() {
        let text = "Rs.30.00 debited from your RWallet Account on Dec 15 2026. Available Balance Rs.221.88. Indian Railway";
        assert!(says_name(text, "RWallet"));
        assert!(says_name(text, "rwallet"));
        assert!(says_name(text, "Indian Railway"));
        assert!(!says_name(text, "Wallet"));
        assert!(!says_name("Rs 500 debited from your IRCTC eWallet", "IRCTC e"));
        assert!(says_name("Rs 500 debited from your IRCTC eWallet", "IRCTC eWallet"));
        assert!(!says_name(text, " , "));
    }

    #[test]
    fn key_hash_ignores_surrounding_whitespace() {
        assert_eq!(hash_key(" fx_abc\n"), hash_key("fx_abc"));
        assert_eq!(hash_key("fx_abc").len(), 64);
    }
}

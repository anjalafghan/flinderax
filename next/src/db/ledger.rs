//! The ledger's SQL: account balances and how fresh they are, the bank's balance snapshots, and the
//! transaction rows the ingest reads and corrects.
//!
//! A balance is always written with when it was known (`balance_as_of`, an RFC 3339 UTC instant)
//! and how (`balance_source`). Only a balance at least as new as the stored one replaces it; a
//! balance the app moved by an amount (a text without "Avl Bal") is an `estimate` and keeps the
//! time the balance was last really known.

use serde::Serialize;
use sqlx::SqliteExecutor;

/// How an account's balance came to be known (`accounts.balance_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceSource {
    /// The bank's own "Avl Bal" in a text.
    BankText,
    /// A statement's closing balance.
    Statement,
    /// Typed in by the person.
    Typed,
    /// Moved by the app by an amount, from the last known balance.
    Estimate,
}

impl BalanceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            BalanceSource::BankText => "bank_text",
            BalanceSource::Statement => "statement",
            BalanceSource::Typed => "typed",
            BalanceSource::Estimate => "estimate",
        }
    }
}

/// Sets `account_id`'s balance as known at `as_of` (RFC 3339 UTC, `…Z`), unless the stored balance
/// is newer. A balance from the same instant is replaced: the later arrival wins, as the old app's
/// same-day rule did. Returns whether it wrote.
pub async fn set_balance<'e>(db: impl SqliteExecutor<'e>, account_id: &str, paise: i64, as_of: &str, source: BalanceSource) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "UPDATE accounts SET balance_paise = ?, balance_as_of = ?, balance_source = ?
          WHERE account_id = ? AND (balance_as_of IS NULL OR balance_as_of <= ?)",
    )
    .bind(paise)
    .bind(as_of)
    .bind(source.as_str())
    .bind(account_id)
    .bind(as_of)
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Moves `account_id`'s balance by `signed` for money that moved at `moved_at`, unless the balance
/// was known after that (then it already counts it). The balance becomes an estimate and keeps the
/// time it was last known; one never known before is dated `received_at`. Returns the account's
/// name and new balance when it moved.
pub async fn shift_estimate<'e>(db: impl SqliteExecutor<'e>, account_id: &str, signed: i64, moved_at: &str, received_at: &str) -> sqlx::Result<Option<(String, i64)>> {
    sqlx::query_as(
        "UPDATE accounts SET balance_paise = balance_paise + ?, balance_source = 'estimate',
                balance_as_of = COALESCE(balance_as_of, ?)
          WHERE account_id = ? AND (balance_as_of IS NULL OR balance_as_of <= ?)
          RETURNING name, balance_paise",
    )
    .bind(signed)
    .bind(received_at)
    .bind(account_id)
    .bind(moved_at)
    .fetch_optional(db)
    .await
}

/// Moves `account_id` by an entry dated `on` (`YYYY-MM-DD`) that was made at `entered_at`, unless a
/// balance known since already counts it: one known after the entry was made, or on a later local
/// day than the entry's. Used with the entry's own sign to make it and the opposite sign to take it
/// back, so both agree. The old app's `shift_unless_covered`, on instants.
pub async fn shift_unless_covered<'e>(
    db: impl SqliteExecutor<'e>,
    account_id: &str,
    signed: i64,
    on: &str,
    entered_at: &str,
    utc_offset_minutes: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE accounts SET balance_paise = balance_paise + ?, balance_source = 'estimate',
                balance_as_of = COALESCE(balance_as_of, strftime('%Y-%m-%dT%H:%M:%SZ','now'))
          WHERE account_id = ?
            AND (balance_as_of IS NULL OR (balance_as_of <= ? AND date(balance_as_of, ?) <= ?))",
    )
    .bind(signed)
    .bind(account_id)
    .bind(entered_at)
    .bind(format!("{utc_offset_minutes:+} minutes"))
    .bind(on)
    .execute(db)
    .await?;
    Ok(())
}

/// Keeps the bank's balance for a day (`as_of` is `YYYY-MM-DD`), whether or not the account's own
/// balance moves. `source` is `alert`, `statement` or `typed`; the same figure twice is one row.
pub async fn record_snapshot<'e>(db: impl SqliteExecutor<'e>, user_id: &str, account_id: &str, as_of: &str, paise: i64, source: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO balance_snapshots (snapshot_id, user_id, account_id, as_of, balance_paise, source)
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(nanoid::nanoid!())
    .bind(user_id)
    .bind(account_id)
    .bind(as_of)
    .bind(paise)
    .bind(source)
    .execute(db)
    .await?;
    Ok(())
}

/// The account's name.
pub async fn account_name<'e>(db: impl SqliteExecutor<'e>, account_id: &str) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT name FROM accounts WHERE account_id = ?").bind(account_id).fetch_one(db).await
}

/// The user's cash wallet, when they keep exactly one.
pub async fn only_cash_account<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Option<String>> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT account_id FROM accounts WHERE user_id = ? AND kind = 'cash' LIMIT 2")
        .bind(user_id)
        .fetch_all(db)
        .await?;
    Ok(if ids.len() == 1 { ids.into_iter().next() } else { None })
}

// ---------- transactions ----------

/// A transaction as the web shows it (the old `TxnRow`).
#[derive(Serialize, sqlx::FromRow, Debug)]
pub struct TxnRow {
    pub txn_id: String,
    pub occurred_on: String,
    pub direction: String,
    pub amount_paise: i64,
    pub merchant: Option<String>,
    pub category: String,
    pub card_id: Option<String>,
    pub account_id: Option<String>,
    /// The card's or account's name.
    pub source_name: Option<String>,
    pub last4: Option<String>,
    pub source: String,
    pub created_at: String,
    /// The category was set by hand, so automatic re-checks leave it alone.
    pub category_locked: bool,
    /// The person's own UPI note ("CAB RIDE TO METRO"), read from the statement narration. Never the
    /// narration itself (it carries the payee's VPA).
    pub note: Option<String>,
}

impl TxnRow {
    /// Turns the raw narration selected into `note` into just the person's remark.
    fn with_note(mut self) -> Self {
        self.note = self.note.as_deref().and_then(|raw| crate::rules::narration::parse(raw).remark);
        self
    }
}

const TXN_COLS: &str = "SELECT t.txn_id, t.occurred_on, t.direction, t.amount_paise, t.merchant, t.category,
        t.card_id, t.account_id, COALESCE(c.card_name, a.name) AS source_name, t.last4, t.source,
        t.created_at, t.category_locked, t.raw_text AS note
   FROM transactions t
   LEFT JOIN cards c ON c.card_id = t.card_id
   LEFT JOIN accounts a ON a.account_id = t.account_id";

pub async fn load_txn<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str) -> sqlx::Result<Option<TxnRow>> {
    Ok(sqlx::query_as::<_, TxnRow>(sqlx::AssertSqlSafe(format!("{TXN_COLS} WHERE t.user_id = ? AND t.txn_id = ?")))
        .bind(user_id)
        .bind(txn_id)
        .fetch_optional(db)
        .await?
        .map(TxnRow::with_note))
}

/// The user's transactions dated in `[from, to)`, newest first.
pub async fn list_txns<'e>(db: impl SqliteExecutor<'e>, user_id: &str, from: &str, to: &str) -> sqlx::Result<Vec<TxnRow>> {
    Ok(sqlx::query_as::<_, TxnRow>(sqlx::AssertSqlSafe(format!(
        "{TXN_COLS} WHERE t.user_id = ? AND t.occurred_on >= ? AND t.occurred_on < ?
          ORDER BY t.occurred_on DESC, t.created_at DESC"
    )))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(db)
    .await?
    .into_iter()
    .map(TxnRow::with_note)
    .collect())
}

/// The raw text a row was read from.
pub async fn raw_text<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str) -> sqlx::Result<Option<String>> {
    Ok(sqlx::query_scalar("SELECT raw_text FROM transactions WHERE txn_id = ? AND user_id = ?")
        .bind(txn_id)
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .flatten())
}

/// A category set by hand: locked, so automatic re-checks leave it alone.
pub async fn set_category_by_hand<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, category: &str, merchant: Option<&str>) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET category = ?, merchant = ?, category_locked = 1 WHERE txn_id = ? AND user_id = ?")
        .bind(category)
        .bind(merchant)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_merchant<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, merchant: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET merchant = ? WHERE txn_id = ? AND user_id = ?").bind(merchant).bind(txn_id).bind(user_id).execute(db).await?;
    Ok(())
}

pub async fn set_amount_and_day<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, amount: i64, day: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE transactions SET amount_paise = ?, occurred_on = ? WHERE txn_id = ? AND user_id = ?")
        .bind(amount)
        .bind(day)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// The user's uncategorised rows that name a payee: (txn_id, merchant).
pub async fn uncategorized_with_merchant<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("SELECT txn_id, merchant FROM transactions WHERE user_id = ? AND category = 'uncategorized' AND merchant IS NOT NULL")
        .bind(user_id)
        .fetch_all(db)
        .await
}

/// Sets a row's category without locking it (an automatic re-check).
pub async fn set_category<'e>(db: impl SqliteExecutor<'e>, user_id: &str, txn_id: &str, category: &str) -> sqlx::Result<u64> {
    Ok(sqlx::query("UPDATE transactions SET category = ? WHERE txn_id = ? AND user_id = ?")
        .bind(category)
        .bind(txn_id)
        .bind(user_id)
        .execute(db)
        .await?
        .rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::SqlitePool;

    async fn db_with_account(as_of: Option<&str>) -> SqlitePool {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
        sqlx::query("INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, balance_as_of, balance_source) VALUES ('a', 'u', 'HDFC', 'bank', 100, ?, ?)")
            .bind(as_of)
            .bind(as_of.map(|_| "typed"))
            .execute(&db)
            .await
            .unwrap();
        db
    }

    async fn state(db: &SqlitePool) -> (i64, Option<String>, Option<String>) {
        sqlx::query_as("SELECT balance_paise, balance_as_of, balance_source FROM accounts WHERE account_id = 'a'").fetch_one(db).await.unwrap()
    }

    #[tokio::test]
    async fn a_balance_gives_way_only_to_one_at_least_as_new() {
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        assert!(!set_balance(&db, "a", 1, "2026-11-05T09:59:59Z", BalanceSource::BankText).await.unwrap());
        assert_eq!(state(&db).await, (100, Some("2026-11-05T10:00:00Z".into()), Some("typed".into())));
        assert!(set_balance(&db, "a", 2, "2026-11-05T10:00:00Z", BalanceSource::BankText).await.unwrap(), "the later arrival of the same instant wins");
        assert!(set_balance(&db, "a", 3, "2026-11-08T18:29:59Z", BalanceSource::Statement).await.unwrap());
        assert_eq!(state(&db).await, (3, Some("2026-11-08T18:29:59Z".into()), Some("statement".into())));
    }

    #[tokio::test]
    async fn an_estimate_keeps_when_the_balance_was_known() {
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        assert_eq!(shift_estimate(&db, "a", -40, "2026-11-05T09:00:00Z", "2026-11-06T00:00:00Z").await.unwrap(), None, "already counted");
        assert_eq!(shift_estimate(&db, "a", -40, "2026-11-05T11:00:00Z", "2026-11-06T00:00:00Z").await.unwrap(), Some(("HDFC".into(), 60)));
        assert_eq!(state(&db).await, (60, Some("2026-11-05T10:00:00Z".into()), Some("estimate".into())));
    }

    #[tokio::test]
    async fn a_hand_entry_is_covered_by_a_balance_known_after_it() {
        // Known at 15:30 IST on 5 Nov.
        let db = db_with_account(Some("2026-11-05T10:00:00Z")).await;
        // Made before the balance was known, dated that day: already counted.
        shift_unless_covered(&db, "a", 10, "2026-11-05", "2026-11-05T09:00:00Z", 330).await.unwrap();
        // Dated the day before but entered after: a later day's balance counts it.
        shift_unless_covered(&db, "a", 10, "2026-11-04", "2026-11-05T11:00:00Z", 330).await.unwrap();
        assert_eq!(state(&db).await.0, 100);
        // Made after, for that day or later: it moves the balance, as an estimate.
        shift_unless_covered(&db, "a", 10, "2026-11-05", "2026-11-05T11:00:00Z", 330).await.unwrap();
        shift_unless_covered(&db, "a", 10, "2026-11-06", "2026-11-06T11:00:00Z", 330).await.unwrap();
        assert_eq!(state(&db).await, (120, Some("2026-11-05T10:00:00Z".into()), Some("estimate".into())));
    }
}

//! Merchant memory (SQL side): the user's category corrections, remembered per merchant key in
//! `merchant_rules` so the next bank text or statement line from the same merchant is categorised
//! the way they last said. `pattern` holds the planner's `merchant_key` for these rows (older rows
//! hold a words-contained pattern and still work). The rules are read into `alerts::categorize`,
//! which puts them before the built-in seed (`rules::merchant::seed`) and the keyword lists.

use sqlx::SqliteExecutor;
use time::OffsetDateTime;

use crate::rules::merchant::merchant_key;

/// True when `category` is one a rule may point at: a real app category that says something
/// (remembering "uncategorized" would only hide the built-in guesses).
pub fn rememberable(category: &str) -> bool {
    category != "uncategorized" && crate::rules::categories::is_category(category)
}

/// Insert or replace the rule for exactly `pattern` at `now`, for any amount; a repeat counts as another confirmation.
pub async fn upsert_pattern<'e>(db: impl SqliteExecutor<'e>, user_id: &str, pattern: &str, category: &str, now: OffsetDateTime) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO merchant_rules (user_id, pattern, category, updated_at, hits)
         VALUES (?, ?, ?, ?, 1)
         ON CONFLICT(user_id, pattern) DO UPDATE
         SET category = excluded.category, updated_at = excluded.updated_at, max_paise = NULL, hits = hits + 1",
    )
    .bind(user_id)
    .bind(pattern)
    .bind(category)
    .bind(crate::time::to_rfc3339(now))
    .execute(db)
    .await?;
    Ok(())
}

/// Remember that `payee` (the raw merchant text) belongs in `category` for this user. Does nothing
/// and returns `false` when the payee has no merchant key (a person's phone number, all noise) or
/// the category is not one worth remembering.
pub async fn remember<'e>(db: impl SqliteExecutor<'e>, user_id: &str, payee: &str, category: &str, now: OffsetDateTime) -> Result<bool, sqlx::Error> {
    let key = merchant_key(payee);
    if key.is_empty() || !rememberable(category) {
        return Ok(false);
    }
    // A payee set to "ask me each time", or only up to an amount, was set on purpose: tagging one
    // payment does not change that.
    let done = sqlx::query(
        "INSERT INTO merchant_rules (user_id, pattern, category, updated_at, hits) VALUES (?, ?, ?, ?, 1)
         ON CONFLICT(user_id, pattern) DO UPDATE SET category = excluded.category, updated_at = excluded.updated_at, hits = hits + 1
          WHERE merchant_rules.category <> 'uncategorized' AND merchant_rules.max_paise IS NULL",
    )
    .bind(user_id)
    .bind(&key)
    .bind(category)
    .bind(crate::time::to_rfc3339(now))
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// A remembered payee, as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow, ts_rs::TS)]
pub struct RememberedPayee {
    pub pattern: String,
    /// `uncategorized`: joy asks each time.
    pub category: String,
    pub max_paise: Option<i64>,
}

pub async fn list<'e>(db: impl SqliteExecutor<'e>, user_id: &str) -> Result<Vec<RememberedPayee>, sqlx::Error> {
    sqlx::query_as("SELECT pattern, category, max_paise FROM merchant_rules WHERE user_id = ? ORDER BY pattern").bind(user_id).fetch_all(db).await
}

/// Sets a remembered payee: its category (or `uncategorized`, "ask me each time") and the amount
/// it holds up to. Whether there was one.
pub async fn set<'e>(db: impl SqliteExecutor<'e>, user_id: &str, r: &RememberedPayee, now: OffsetDateTime) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query("UPDATE merchant_rules SET category = ?, max_paise = ?, updated_at = ? WHERE user_id = ? AND pattern = ?")
        .bind(&r.category)
        .bind(r.max_paise)
        .bind(crate::time::to_rfc3339(now))
        .bind(user_id)
        .bind(&r.pattern)
        .execute(db)
        .await?
        .rows_affected()
        > 0)
}

pub async fn forget<'e>(db: impl SqliteExecutor<'e>, user_id: &str, pattern: &str) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query("DELETE FROM merchant_rules WHERE user_id = ? AND pattern = ?").bind(user_id).bind(pattern).execute(db).await?.rows_affected() > 0)
}

/// The category this user has remembered for an exact merchant key. Never another user's.
pub async fn lookup<'e>(db: impl SqliteExecutor<'e>, user_id: &str, key: &str) -> Result<Option<String>, sqlx::Error> {
    if key.is_empty() {
        return Ok(None);
    }
    sqlx::query_scalar("SELECT category FROM merchant_rules WHERE user_id = ? AND pattern = ?")
        .bind(user_id)
        .bind(key)
        .fetch_optional(db)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::SqlitePool;
    use crate::rules::alerts::{Direction, categorize};

    async fn db() -> SqlitePool {
        let db = crate::test_support::db().await;
        for id in ["u", "other"] {
            sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES (?, ?, 'x', 'user')")
                .bind(id)
                .bind(id)
                .execute(&db)
                .await
                .unwrap();
        }
        db
    }

    async fn rules(db: &SqlitePool, user: &str) -> Vec<(String, String)> {
        sqlx::query_as("SELECT pattern, category FROM merchant_rules WHERE user_id = ?").bind(user).fetch_all(db).await.unwrap()
    }

    #[tokio::test]
    async fn upsert_replaces_the_category_for_the_same_key() {
        let db = db().await;
        assert!(remember(&db, "u", "UPI/CORNER CAFE@okaxis", "food", crate::time::now_utc()).await.unwrap());
        assert!(remember(&db, "u", "Corner Cafe 4412", "dates", crate::time::now_utc()).await.unwrap());
        assert_eq!(lookup(&db, "u", "corner cafe").await.unwrap().as_deref(), Some("dates"));
        assert_eq!(rules(&db, "u").await.len(), 1, "one row per key");
        let hits: i64 = sqlx::query_scalar("SELECT hits FROM merchant_rules WHERE user_id = 'u'").fetch_one(&db).await.unwrap();
        assert_eq!(hits, 2);
    }

    #[tokio::test]
    async fn an_empty_key_or_a_useless_category_is_ignored() {
        let db = db().await;
        for (payee, cat) in [("9876543210@ybl", "people"), ("", "food"), ("UPI/", "food"), ("Corner Cafe", ""), ("Corner Cafe", "nonsense"), ("Corner Cafe", "uncategorized")] {
            assert!(!remember(&db, "u", payee, cat, crate::time::now_utc()).await.unwrap(), "{payee:?} {cat:?}");
        }
        assert!(rules(&db, "u").await.is_empty());
        assert_eq!(lookup(&db, "u", "").await.unwrap(), None);
    }

    #[tokio::test]
    async fn another_users_rule_is_never_used() {
        let db = db().await;
        remember(&db, "other", "Corner Cafe", "dates", crate::time::now_utc()).await.unwrap();
        assert_eq!(lookup(&db, "u", "corner cafe").await.unwrap(), None);
        assert!(rules(&db, "u").await.is_empty());
    }

    #[tokio::test]
    async fn remembered_rules_beat_the_seed_and_the_seed_beats_keywords() {
        let db = db().await;
        let debit = |rules: &[(String, String)], m: &str| categorize(Some(m), Direction::Debit, false, rules);

        // Seed over keywords: "swiggy instamart" is groceries in the seed; the keyword list says swiggy is food.
        assert_eq!(debit(&[], "SWIGGY INSTAMART"), "groceries");
        assert_eq!(debit(&[], "SWIGGY"), "food");
        // "Zepto Cafe" would be food by keyword ("cafe") but the seed knows zepto.
        assert_eq!(debit(&[], "ZEPTO CAFE 4412"), "groceries");

        // The user's correction beats the seed.
        remember(&db, "u", "UPI/SWIGGY@icici", "dates", crate::time::now_utc()).await.unwrap();
        let mine = rules(&db, "u").await;
        assert_eq!(debit(&mine, "SWIGGY BANGALORE 4412"), "dates");
        // ... and for someone else the seed still applies.
        assert_eq!(debit(&rules(&db, "other").await, "SWIGGY BANGALORE 4412"), "food");
    }
}

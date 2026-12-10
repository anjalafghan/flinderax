//! What the moves ledger says is covered: card bills moved to the account that pays them, and each
//! pay period's savings move (the old `moves::coverage`).

use std::collections::HashMap;

use sqlx::SqliteConnection;
use time::Date;

/// The ledger key for a card's bill due on `due` (the old `dashboard::bill_key`).
pub fn bill_key(card_id: &str, due: Option<Date>) -> String {
    format!("{}:{}", card_id, due.map_or("none".to_string(), |d| d.to_string()))
}

/// Move key -> (moved or already covered, skipped). A move made from a bank credit stops counting
/// once that credit is deleted.
pub async fn coverage(conn: &mut SqliteConnection, user_id: &str) -> sqlx::Result<HashMap<String, (i64, i64)>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT move_key, mode, SUM(amount_paise) FROM moves
          WHERE user_id = ? AND NOT (source = 'bank' AND to_txn_id IS NULL)
          GROUP BY move_key, mode",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let mut out: HashMap<String, (i64, i64)> = HashMap::new();
    for (key, mode, total) in rows {
        let e = out.entry(key).or_default();
        if mode == "skipped" {
            e.1 = e.1.saturating_add(total);
        } else {
            e.0 = e.0.saturating_add(total);
        }
    }
    Ok(out)
}

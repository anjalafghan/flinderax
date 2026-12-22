//! Household advances are temporarily funded by Myself. Apply only existing credits,
//! in date order, up to the outstanding amount. No interest, revenue or cash posting.
use crate::rules::money::input::IncomeIn;
use sqlx::SqliteConnection;
use time::Date;

pub use crate::rules::money::input::Groceries;
type Entry = (String, String, String, i64, String, Option<String>, Option<i64>, bool, bool);

pub async fn load(db: &mut SqliteConnection, user: &str, from: Date, today: Date, incomes: &[IncomeIn]) -> sqlx::Result<Groceries> {
    let mut g = Groceries::default();
    let Some(c) = crate::rules::money::calendar::cutover(incomes) else {
        return Ok(g);
    };
    let claims: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM calendar_cutover WHERE user_id = ? AND grocery_claims = 1)").bind(user).fetch_one(&mut *db).await?;
    if !claims {
        return Ok(g);
    }
    let rows: Vec<Entry> = sqlx::query_as(
        "SELECT t.txn_id,t.occurred_on,t.direction,t.amount_paise,t.category,x.choice,x.amount_paise,t.card_id IS NOT NULL,
        (t.direction='debit' OR (
              COALESCE(t.rail,'') NOT IN ('cred','self','interest')
              AND NOT EXISTS(SELECT 1 FROM reserve_answers r WHERE r.user_id=?1 AND r.landed_txn_id=t.txn_id)
              AND NOT EXISTS(SELECT 1 FROM transactions d WHERE d.user_id=?1 AND d.account_id<>t.account_id
                 AND d.direction='debit' AND d.amount_paise=t.amount_paise
                 AND d.occurred_on BETWEEN date(t.occurred_on, '-' || ?4 || ' days') AND MIN(?3,date(t.occurred_on, '+' || ?4 || ' days')))
          ))
          AND NOT EXISTS(SELECT 1 FROM moves m WHERE m.user_id=?1 AND (m.from_txn_id=t.txn_id OR m.to_txn_id=t.txn_id))
        FROM transactions t LEFT JOIN accounts a ON t.account_id=a.account_id AND a.user_id=t.user_id
        LEFT JOIN grocery_choices x ON x.txn_id=t.txn_id
        WHERE t.user_id=?1 AND t.occurred_on BETWEEN ?2 AND ?3
          AND (x.choice IS NOT NULL OR t.direction='credit' OR (t.direction='debit' AND t.category='groceries'))
          AND ((a.role='spending' AND a.locked=0) OR (t.card_id IS NOT NULL AND t.direction='debit'))
        ORDER BY t.occurred_on, t.direction='credit', t.created_at, t.txn_id",
    )
    .bind(user)
    .bind(c.bridge_start.to_string())
    .bind(today.to_string())
    .bind(crate::rules::money::questions::TRANSFER_DAYS)
    .fetch_all(db)
    .await?;
    let mut candidates = Vec::new();
    let start = from.to_string();
    for (id, day, direction, amount, category, choice, confirmed, card, unlinked) in rows {
        if !unlinked {
            if choice.as_deref() == Some("repaid") {
                g.unmatched.push(id);
            }
            continue;
        }
        if direction == "debit" && category == "groceries" {
            if choice.as_deref() == Some("personal") {
                g.personal.push(id);
                continue;
            }
            g.outstanding_paise = g.outstanding_paise.saturating_add(amount);
            // Card spending already reduces Myself through the card snapshot.
            if day >= start && !card {
                g.advanced_paise = g.advanced_paise.saturating_add(amount)
            }
            g.advances.push(id);
        } else if direction == "credit" && choice.is_none() {
            if eligible(&category) && amount <= g.outstanding_paise && !incomes.iter().any(|i| i.amount == amount) {
                candidates.push((id, amount));
            }
        } else if choice.as_deref() == Some("repaid") {
            if direction != "credit" || !eligible(&category) || confirmed != Some(amount) || amount > g.outstanding_paise {
                g.unmatched.push(id);
                continue;
            }
            g.outstanding_paise -= amount;
            if day >= start {
                g.restored_paise = g.restored_paise.saturating_add(amount)
            }
            g.repayments.push(id);
        }
    }
    g.candidates = candidates
        .into_iter()
        .filter_map(|(id, amount)| (amount <= g.outstanding_paise).then_some(id))
        .collect();
    Ok(g)
}

fn eligible(category: &str) -> bool {
    matches!(category, "refund" | "uncategorized" | "other" | "gifts" | "income")
}

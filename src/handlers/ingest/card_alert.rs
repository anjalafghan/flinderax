//! A bank alert on a credit card adds a card snapshot: the latest one moved on by the alert
//! (`planner::card_alert`). The card page, this month's card spending and safe-to-spend all read
//! the latest snapshot, so they follow the alerts until the next figure is typed in.

use tracing::error;

use crate::{
    alerts::{Alert, Direction},
    handlers::{card::record_total, common::AppError},
    planner::card_alert::{apply, owed_from_limit, CardEvent, CardFigures},
};

/// Moves the card's latest snapshot on by `alert`. A card with no snapshot yet is left alone:
/// there is nothing to build on until its first figure is typed in.
///
/// Never fails the import: the transaction is already stored, so a problem here is only logged.
pub(super) async fn update_card(db: &sqlx::SqlitePool, user_id: &str, card_id: &str, alert: &Alert) {
    if let Err(e) = try_update_card(db, user_id, card_id, alert).await {
        error!("card snapshot from an alert failed: {}", e.1);
    }
}

async fn try_update_card(db: &sqlx::SqlitePool, user_id: &str, card_id: &str, alert: &Alert) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    let Some(prev) = sqlx::query!(
        r#"SELECT s.total_due_paise, s.outstanding_paise,
                  s.unbilled_spent_paise AS "unbilled_spent?: i64", s.unbilled_credit_paise AS "unbilled_credit?: i64",
                  c.credit_limit_paise AS "credit_limit?: i64"
           FROM card_snapshots s JOIN cards c ON c.card_id = s.card_id
           WHERE s.card_id = ? AND c.user_id = ?
           ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1"#,
        card_id,
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(());
    };

    let event = match alert.direction {
        Direction::Debit => CardEvent::Spend(alert.amount_paise),
        Direction::Credit if alert.card_payment => CardEvent::Payment(alert.amount_paise),
        Direction::Credit => CardEvent::Credit(alert.amount_paise),
    };
    let next = apply(
        CardFigures {
            total_due: prev.total_due_paise,
            outstanding: prev.outstanding_paise,
            unbilled_spent: prev.unbilled_spent,
            unbilled_credit: prev.unbilled_credit,
        },
        event,
        owed_from_limit(prev.credit_limit, alert.available_limit_paise),
    );

    let snapshot_id = nanoid::nanoid!();
    sqlx::query!(
        "INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, is_starting)
         VALUES (?, ?, ?, ?, ?, ?, 0)",
        snapshot_id,
        card_id,
        next.total_due,
        next.outstanding,
        next.unbilled_spent,
        next.unbilled_credit
    )
    .execute(&mut *tx)
    .await?;
    // Keeps the older card history (and its "last total") in step, as a typed-in snapshot does.
    record_total(&mut tx, card_id, next.outstanding).await?;
    tx.commit().await?;
    Ok(())
}

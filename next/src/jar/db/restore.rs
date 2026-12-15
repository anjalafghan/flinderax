//! Putting the jar back as it was: archived slips come back, put-back rows go.
//! (From the old `db/vetoes.rs`; the vetoes themselves are gone.)

use sqlx::SqlitePool;

/// Every archived slip comes back into the jar, except the one-off slips behind dates you added
/// by hand (those were never meant to be drawn). Returns how many came back.
pub async fn restore_all_archived(db: &SqlitePool, couple: &str) -> sqlx::Result<u64> {
    let done = sqlx::query("UPDATE joy_activities SET archived = 0 WHERE couple_id = ? AND archived = 1 AND custom = 0")
        .bind(couple)
        .execute(db)
        .await?;
    Ok(done.rows_affected())
}

/// The "put back" rows that rerolling leaves in Kept. They also make a slip count as having history,
/// so it can only be archived, not deleted. Returns how many went.
pub async fn clear_putbacks(db: &SqlitePool, couple: &str) -> sqlx::Result<u64> {
    let done = sqlx::query("DELETE FROM joy_history WHERE couple_id = ? AND outcome = 'skipped'")
        .bind(couple)
        .execute(db)
        .await?;
    Ok(done.rows_affected())
}

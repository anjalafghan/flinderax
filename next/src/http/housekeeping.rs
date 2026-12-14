//! Small daily clean-ups (money-first cutover D11). There is no timer (the machine suspends when
//! idle), so the session layer (`auth::require_session`) starts them after the first signed-in
//! request of each local day, in a task of their own: they never slow or fail that request.
//!
//! In order: forget idempotency keys older than a week (`idempotency::prune`: an answer that may
//! still be replayed and a claim still within its 2-minute window are always younger than that),
//! then make the day's on-volume copy (`backup::maybe_backup`). Failures are logged; a failed
//! copy frees the day so a later request tries again.

use crate::state::AppState;

/// Claims today (local) for the housekeeping: true for the first call of the day in this process,
/// across every clone of the state.
pub fn claim(state: &AppState) -> bool {
    let today = state.today();
    let mut last = state.housekeeping_day.lock().unwrap_or_else(|e| e.into_inner());
    if *last == Some(today) {
        return false;
    }
    *last = Some(today);
    true
}

/// Lets a later request run today's housekeeping again (after a failed copy).
fn release(state: &AppState, day: time::Date) {
    let mut last = state.housekeeping_day.lock().unwrap_or_else(|e| e.into_inner());
    if *last == Some(day) {
        *last = None;
    }
}

/// The housekeeping, at most once per local day per process.
pub async fn daily_once(state: AppState) {
    if claim(&state) {
        run(state).await;
    }
}

/// Starts [`daily_once`] in the background when today has not been claimed yet; free otherwise.
pub fn spawn_if_due(state: &AppState) {
    if claim(state) {
        tokio::spawn(run(state.clone()));
    }
}

/// The day's work, once claimed.
async fn run(state: AppState) {
    let day = state.today();
    if let Err(e) = crate::http::idempotency::prune(&state.db, state.now()).await {
        tracing::error!("housekeeping: pruning old idempotency keys failed: {e}");
    }
    if let Some(dir) = state.backup_dir.as_deref()
        && let Err(e) = crate::backup::maybe_backup(&state.db, dir, state.backup_keep, day).await
    {
        tracing::error!("housekeeping: the daily backup failed: {e}");
        release(&state, day);
    }
}

//! Small daily clean-ups (money-first cutover D11). There is no timer (the machine suspends when
//! idle), so the session layer (`auth::require_session`) starts them after the first signed-in
//! request of each local day, in a task of their own: they never slow or fail that request.
//!
//! In order: forget idempotency keys older than a week (`idempotency::prune`: an answer that may
//! still be replayed and a claim still within its 2-minute window are always younger than that),
//! then make the day's on-volume copy (`backup::maybe_backup`, which also clears temp files a
//! crash left behind). Failures are logged. A failed copy is tried again, but at most once an
//! hour ([`RETRY_AFTER`]), so a full disk does not rewrite a database-sized file on every
//! request. A failed prune is simply left to the next day (it only frees space).

use time::Duration;

use crate::state::AppState;

/// How long after a failed copy the housekeeping may run again the same day.
pub const RETRY_AFTER: Duration = Duration::hours(1);

/// Claims the housekeeping for now: true for the first call of the local day in this process
/// (across every clone of the state), or for the first call once a failed run's hour has passed.
pub fn claim(state: &AppState) -> bool {
    let (today, now) = (state.today(), state.now());
    let mut guard = state.housekeeping_day.lock().unwrap_or_else(|e| e.into_inner());
    let due = match (guard.day == Some(today), guard.retry_after) {
        (false, _) => true,
        (true, Some(after)) => now >= after,
        (true, None) => false,
    };
    if due {
        guard.day = Some(today);
        guard.retry_after = None;
    }
    due
}

/// After a failed copy: the same day may try again from `RETRY_AFTER` on.
fn back_off(state: &AppState, day: time::Date) {
    let mut guard = state.housekeeping_day.lock().unwrap_or_else(|e| e.into_inner());
    if guard.day == Some(day) {
        guard.retry_after = Some(state.now() + RETRY_AFTER);
    }
}

/// The housekeeping, when due (see [`claim`]). True when it ran.
pub async fn daily_once(state: AppState) -> bool {
    let due = claim(&state);
    if due {
        run(state).await;
    }
    due
}

/// Starts the housekeeping in the background when it is due; free otherwise.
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
        tracing::error!("housekeeping: the daily backup failed (next try in an hour at the earliest): {e}");
        back_off(&state, day);
    }
}

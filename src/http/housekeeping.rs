//! Small daily clean-ups (money-first cutover D11). There is no timer (the machine suspends when
//! idle), so the session layer (`auth::require_session`) starts them after the first signed-in
//! request of each local day, in a task of their own: they never slow or fail that request.
//!
//! Today that is one thing: forget idempotency keys older than a week (`idempotency::prune`: an
//! answer that may still be replayed and a claim still within its 2-minute window are always
//! younger than that). A failed prune is logged and left to the next day (it only frees space).
//! Backups are not made here: the owner's Mac pulls them (`docs/backups.md`).

use crate::state::AppState;

/// Claims the housekeeping for now: true for the first call of the local day in this process
/// (across every clone of the state).
pub fn claim(state: &AppState) -> bool {
    let today = state.today();
    let mut guard = state.housekeeping_day.lock().unwrap_or_else(|e| e.into_inner());
    let due = *guard != Some(today);
    *guard = Some(today);
    due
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
    if let Err(e) = crate::http::idempotency::prune(&state.db, state.now()).await {
        tracing::error!("housekeeping: pruning old idempotency keys failed: {e}");
    }
}

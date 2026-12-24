//! The money routes. Every one answers from `db::money::plan_for`: one settle, one load, one plan.

pub mod bills;
pub mod card_payments;
pub mod cards;
pub mod duplicates;
pub mod goals;
pub mod groceries;
pub mod funding;
pub mod money_in;
pub mod moves;
pub mod plan;
pub mod planning;
pub mod questions;
pub mod spare;
pub mod summary;
pub mod rollover;
pub mod wants;

use axum::{
    Router,
    routing::{get, post},
};

use sqlx::{Sqlite, Transaction};

use crate::{
    db::money::{settled, Mode, Settled},
    http::{
        auth::protected,
        error::{internal, AppError},
    },
    rules::money::Plan,
    state::AppState,
};

/// A write's transaction (`BEGIN IMMEDIATE`) and the plan as it stood before the write, settled.
pub(crate) async fn begin_write(state: &AppState, user_id: &str) -> Result<(Transaction<'static, Sqlite>, Plan), AppError> {
    let (tx, s) = begin_write_settled(state, user_id).await?;
    Ok((tx, s.plan))
}

/// [`begin_write`], with the settled input beside the plan.
pub(crate) async fn begin_write_settled(state: &AppState, user_id: &str) -> Result<(Transaction<'static, Sqlite>, Settled), AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let s = settled(&mut tx, user_id, state.today(), state.now(), state.utc_offset_minutes, Mode::Write).await?.ok_or_else(|| internal("settling refused to write"))?;
    Ok((tx, s))
}

/// Ends a write: settles again in its transaction (goal sync, postings, and the S2-R22 ratchet, so a
/// write that closes a reserve gap lowers a before-answer's undated amount at once), then commits.
/// The plan after the write.
pub(crate) async fn finish_write(state: &AppState, user_id: &str, tx: Transaction<'static, Sqlite>) -> Result<Plan, AppError> {
    Ok(finish_write_settled(state, user_id, tx).await?.plan)
}

/// [`finish_write`], with the input it planned from.
pub(crate) async fn finish_write_settled(state: &AppState, user_id: &str, mut tx: Transaction<'static, Sqlite>) -> Result<Settled, AppError> {
    let s = settled(&mut tx, user_id, state.today(), state.now(), state.utc_offset_minutes, Mode::Write).await?.ok_or_else(|| internal("settling refused to write"))?;
    tx.commit().await?;
    Ok(s)
}

/// The money routes, signed in.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/dashboard/summary", get(summary::summary))
            .route("/api/money/cover", post(moves::cover))
            .route("/api/moves/record", post(moves::record))
            .route("/api/moves/undo", post(moves::undo))
            .route("/api/moves/less", post(moves::less))
            .route("/api/moves/list", get(moves::list))
            .route("/api/moves/unseen", get(moves::unseen))
            .route("/api/moves/auto", get(moves::auto))
            .route("/api/moves/transfers", get(moves::transfers))
            .route("/api/moves/purpose", post(moves::purpose))
            .route("/api/money/groceries", get(groceries::view).post(groceries::file))
            .route("/api/money/rollover", get(rollover::view).post(rollover::choose))
            .route("/api/money/planning", get(planning::view).post(planning::save))
            .route("/api/money/calendar", get(summary::calendar))
            .route("/api/money/funding", get(funding::view).post(funding::decide))
            .route("/api/money/duplicates", get(duplicates::list))
            .route("/api/money/duplicates/answer", post(duplicates::answer))
            .route("/api/money/questions", get(questions::list))
            .route("/api/money/questions/answer", post(questions::answer))
            .route("/api/money/questions/clear", post(questions::clear))
            .route("/api/money/questions/split/tally", post(questions::split_tally))
            .route("/api/money/money_in/answer", post(money_in::answer))
            .route("/api/money/card_payments/answer", post(card_payments::answer))
            .route("/api/money/card_payments/clear", post(card_payments::clear))
            .route("/api/goals", get(goals::list))
            .route("/api/goals/archived", get(goals::archived))
            .route("/api/goals/create", post(goals::create))
            .route("/api/goals/update", post(goals::update))
            .route("/api/goals/archive", post(goals::archive))
            .route("/api/goals/unarchive", post(goals::unarchive))
            .route("/api/goals/skip", post(goals::skip))
            .route("/api/goals/bought", post(goals::bought))
            .route("/api/goals/contribute", post(goals::contribute))
            .route("/api/plan/commitment/list", get(plan::commitment_list))
            .route("/api/plan/commitment/create", post(plan::commitment_create))
            .route("/api/plan/commitment/update", post(plan::commitment_update))
            .route("/api/plan/commitment/delete", post(plan::commitment_delete))
            .route("/api/plan/commitment/put-off", post(plan::put_off))
            .route("/api/plan/commitment/put-off/undo", post(plan::put_off_undo))
            .route("/api/plan/income/list", get(plan::income_list))
            .route("/api/plan/income/create", post(plan::income_create))
            .route("/api/plan/income/update", post(plan::income_update))
            .route("/api/plan/income/delete", post(plan::income_delete))
            .route("/api/plan/settings/get", get(plan::settings_get))
            .route("/api/plan/settings/update", post(plan::settings_update))
            .route("/api/plan/settings/reset", post(plan::settings_reset))
            .route("/api/plan/surplus", get(spare::surplus))
            .route("/api/plan/afford", post(wants::afford))
            .route("/api/wants", get(wants::list))
            .route("/api/wants/order", post(wants::order))
            .route("/api/wants/monthly", post(wants::monthly))
            .route("/api/wants/pause", post(wants::pause))
            .route("/api/wants/resume", post(wants::resume))
            .route("/api/wants/take-back", post(wants::take_back))
            .route("/api/wants/take-back/preview", post(wants::preview))
            .route("/api/wants/take-back/cancel", post(wants::cancel))
            .route("/api/wants/take-back/moved", post(wants::moved))
            .route("/api/wants/bought", post(wants::bought))
            .route("/api/wants/afford/apply", post(wants::afford_apply))
            .route("/api/plan/spare/apply", post(spare::apply))
            .route("/api/bills", get(bills::list))
            .route("/api/bills/overview", get(bills::overview))
            .route("/api/bills/soon", get(bills::soon))
            .route("/api/bills/suggestions", get(bills::suggestions))
            .route("/api/bills/suggestions/add", post(bills::add_suggestion))
            .route("/api/bills/suggestions/dismiss", post(bills::dismiss))
            .route("/api/bills/suggestions/restore", post(bills::restore))
            .route("/api/card/create", post(cards::create))
            .route("/api/card/update", post(cards::update))
            .route("/api/card/delete", post(cards::delete))
            .route("/api/card/get_all_cards", get(cards::list))
            .route("/api/card/art/{card_id}/{file}", get(cards::art))
            .route("/api/card/get_card", post(cards::get_card))
            .route("/api/card/history", post(cards::history))
            .route("/api/card/reset", post(cards::reset))
            .route("/api/card/delete_transaction", post(cards::delete_entry))
            .route("/api/card/snapshot", post(cards::snapshot))
            .route("/api/card/breakdown", post(cards::breakdown))
            .route("/api/card/emi/create", post(cards::emi_create))
            .route("/api/card/emi/update", post(cards::emi_update))
            .route("/api/card/emi/delete", post(cards::emi_delete))
            .route("/api/card/pending/create", post(cards::pending_create))
            .route("/api/card/pending/clear", post(cards::pending_clear))
            .with_state(state.clone()),
    )
}

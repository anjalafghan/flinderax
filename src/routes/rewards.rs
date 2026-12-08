use axum::{
    routing::{get, post},
    Router,
};
use crate::handlers::{discipline, reward_fund, rewards};
use crate::models::AppState;

pub fn routes(state: AppState) -> Router {
    Router::new()
        .route("/", get(rewards::list))
        .route("/fund", get(reward_fund::fund))
        .route("/suggestions", get(rewards::suggest))
        .route("/create", post(rewards::create))
        .route("/remove", post(rewards::remove))
        .route("/claim", post(rewards::claim))
        .route("/unclaim", post(rewards::unclaim))
        .route("/cap", post(rewards::set_cap))
        .route("/discipline", get(discipline::overview))
        .route("/discipline/create", post(discipline::create))
        .route("/discipline/update", post(discipline::update))
        .route("/discipline/remove", post(discipline::remove))
        .route("/discipline/check", post(discipline::check))
        .route("/discipline/skip", post(discipline::skip))
        .route("/discipline/fund", post(discipline::set_fund))
        .route("/discipline/rewards/create", post(discipline::create_reward))
        .route("/discipline/rewards/remove", post(discipline::remove_reward))
        .route("/discipline/rewards/claim", post(discipline::claim_reward))
        .route("/discipline/rewards/unclaim", post(discipline::unclaim_reward))
        .route("/discipline/rewards/done", post(discipline::reward_done))
        .route("/discipline/perks/create", post(discipline::create_perk))
        .route("/discipline/perks/remove", post(discipline::remove_perk))
        .route("/discipline/perks/spend", post(discipline::spend_perk))
        .with_state(state)
}

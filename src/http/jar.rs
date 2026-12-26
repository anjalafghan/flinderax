//! The Date Jar's route tables (from the old `routes/dates.rs`, `routes/joy.rs` and
//! `routes/couple.rs`), minus the savings jar, quiet marks and vetoes. The handlers live in
//! `crate::jar`.

use axum::{
    Router,
    routing::{get, post},
};

use crate::{
    http::auth::protected,
    jar::{
        self,
        api::{decide, envelope, middle, wishlist},
    },
    state::AppState,
};

/// Everything behind login: mounted at `/api/dates`.
fn dates(state: AppState) -> Router {
    Router::new()
        // The jar and the draw.
        .route("/jar", get(decide::page))
        .route("/pick", post(decide::pick))
        .route("/preview-draw", get(decide::preview_draw))
        .route("/pending-happened", get(jar::pending::pending_did_it_happen))
        .route("/match", post(decide::matching))
        .route("/accept/{id}", post(decide::accept))
        .route("/middle", post(middle::check_in))
        // Slips.
        .route("/slips", get(wishlist::page).post(wishlist::create))
        .route("/slips/new", get(wishlist::new))
        .route("/slips/{id}", get(wishlist::edit).post(wishlist::update))
        .route("/slips/restore-all", post(wishlist::restore_all))
        .route("/slips/{id}/archive", post(wishlist::archive))
        .route("/slips/{id}/restore", post(wishlist::restore))
        .route("/slips/{id}/unshare", post(wishlist::unshare))
        .route("/packs", get(wishlist::packs))
        .route("/packs/add", post(wishlist::add_pack))
        .route("/slips/{id}/delete", post(wishlist::delete))
        .route("/slips/{id}/plan", post(wishlist::plan))
        // Days marked by hand, and filling their slips in.
        .route("/custom", get(wishlist::custom_list))
        .route("/slips/{id}/dress", post(wishlist::dress))
        .route("/slips/{id}/merge", post(wishlist::merge))
        // History (Kept), budget, Plan B and jobs.
        .merge(jar::api::history::router())
        // Regulars, nights, month and year pages.
        .merge(jar::api::regular::router())
        // "Was this one date?": Dates payments grouped into dates (money-first cutover).
        .merge(jar::api::groups::router())
        .with_state(state)
}

/// No login: mounted at `/api/public/dates`. Each is keyed by an unguessable token or a signature.
fn public_dates(state: AppState) -> Router {
    Router::new()
        .route("/e/{token}", get(envelope::page))
        // Signed-URL routes (invite.ics, photos): the handlers verify `jar::api::verify` themselves.
        .merge(jar::api::history::public_router())
        // Signed-URL routes: a regular night's photo.
        .merge(jar::api::regular::public_router())
        .with_state(state)
}

/// Dates seen from the money side: mounted at `/api/joy`.
fn joy(state: AppState) -> Router {
    use jar::money;
    Router::new()
        .route("/summary", get(money::summary))
        .route("/partner", post(money::set_partner))
        .route("/settle", get(money::settle).post(money::settle_record))
        .route("/settle/delete", post(money::settle_delete))
        .route("/settle/clear", post(money::settle_clear))
        .route("/partner/reset", post(money::partner_reset))
        .with_state(state)
}

/// Starting, joining and leaving Dates: mounted at `/api/couple`.
fn couple(state: AppState) -> Router {
    use jar::couple;
    Router::new()
        .route("/", get(couple::status))
        .route("/create", post(couple::create))
        .route("/invite", post(couple::invite))
        .route("/join", post(couple::join))
        .route("/leave", post(couple::leave))
        .with_state(state)
}

/// The Jar's API, mounted where the old app had it. Installs the link signing key.
pub fn routes(state: &AppState) -> Router {
    jar::api::install_url_key(state.url_key.clone());
    Router::new()
        .nest("/api/dates", protected(state, dates(state.clone())))
        .nest("/api/joy", protected(state, joy(state.clone())))
        .nest("/api/couple", protected(state, couple(state.clone())))
        .nest("/api/public/dates", public_dates(state.clone()))
}

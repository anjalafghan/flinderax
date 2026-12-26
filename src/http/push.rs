//! Notifications (Stage 4, ported from the old app's `src/push.rs` and `handlers/push.rs`).
//!
//! * `GET /api/push` → `{public_key, subscribed}`; `POST /api/push/subscribe {endpoint, p256dh, auth}`
//!   (the address must be a browser's push service, [`is_push_service`]; base64url keys),
//!   `POST /api/push/unsubscribe {endpoint}` (only your own). Signed in.
//! * `POST /api/internal/push/run?slot=morning|evening|weekly`: called by the scheduled job with
//!   `Authorization: Bearer <PUSH_RUN_TOKEN>` (compared in constant time; 404 when unset, 401 when
//!   wrong). Each subscribed person gets `rules::digest::body` of their own counts: never a name or
//!   an amount. A subscription the push service says is gone (404/410) is deleted. Sent
//!   once per person, slot and local day (`push_sent`, S4-R25): a retried call sends nothing new,
//!   and a day no device took is given back so a retry can try again.

use std::{future::Future, pin::Pin};

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};

pub use crate::db::push::Subscription;
use crate::{
    db::push as db,
    http::{
        auth::{protected, same, User},
        error::{bad_request, not_found, AppError},
    },
    rules::digest::{body, Slot},
    state::AppState,
};

/// What a browser shows.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub body: String,
    pub url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    /// The push service says this subscription is gone (404/410): forget it.
    Gone,
    Failed,
}

/// Delivers one message to one subscription. The real one speaks Web Push; tests record.
pub trait Sender: Send + Sync {
    fn send<'a>(&'a self, sub: &'a Subscription, message: &'a Message) -> Pin<Box<dyn Future<Output = Delivery> + Send + 'a>>;

    /// The key browsers subscribe with, when there is one.
    fn public_key(&self) -> Option<String> {
        None
    }
}

#[derive(Serialize, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub users: usize,
    pub sent: usize,
    pub removed: usize,
    pub failed: usize,
    /// People whose digest for this slot already went out today.
    pub already_sent: usize,
}

/// Sends the slot's digest to everyone subscribed who has something to hear about, once per person,
/// slot and local day: a second call sends nothing (`already_sent`). The day is claimed before
/// sending and given back when no device took it. A person whose counts can't be worked out, or
/// whose gone device or undelivered day can't be written, is logged and skipped rather than
/// holding up everyone else's.
pub async fn run(state: &AppState, sender: &dyn Sender, slot: Slot) -> Result<Report, AppError> {
    let today = state.today();
    let mut report = Report::default();
    db::prune(&state.db, today).await?;
    let subs = db::subscriptions(&state.db).await?;
    for person in subs.chunk_by(|a, b| a.user_id == b.user_id) {
        let user_id = &person[0].user_id;
        let message = match db::counts(&state.db, user_id, slot, today, state.utc_offset_minutes).await {
            Ok(c) => body(&c, slot).map(|body| Message { title: "joy".into(), body, url: "/".into() }),
            Err(_) => {
                tracing::warn!("push digest counts failed for one person");
                None
            }
        };
        let Some(message) = message else { continue };
        if !db::claim(&state.db, user_id, slot, today, state.now()).await? {
            report.already_sent += 1;
            continue;
        }
        report.users += 1;
        let mut delivered = false;
        for sub in person {
            match sender.send(sub, &message).await {
                Delivery::Sent => {
                    report.sent += 1;
                    delivered = true;
                }
                Delivery::Gone => {
                    if db::remove(&state.db, sub.id).await.is_ok() {
                        report.removed += 1;
                    } else {
                        tracing::warn!("push could not remove a gone subscription for one person");
                    }
                }
                Delivery::Failed => report.failed += 1,
            }
        }
        if !delivered && db::release(&state.db, user_id, slot, today).await.is_err() {
            tracing::warn!("push could not give back an undelivered day for one person");
        }
    }
    Ok(report)
}

/// The uncompressed SEC1 point (65 bytes) of a signing key's public half: a browser's
/// `applicationServerKey`.
fn uncompressed_public(kp: &web_push_native::jwt_simple::algorithms::ES256KeyPair) -> Vec<u8> {
    use web_push_native::p256::elliptic_curve::sec1::ToSec1Point;
    let compressed = kp.public_key().to_bytes();
    web_push_native::p256::PublicKey::from_sec1_bytes(&compressed).map(|k| k.to_sec1_point(false).as_bytes().to_vec()).unwrap_or_default()
}

/// The real sender: encrypts for the browser and posts to its push service, signed with the VAPID
/// key.
pub struct WebPushSender {
    key_pair: web_push_native::jwt_simple::algorithms::ES256KeyPair,
    contact: String,
    client: reqwest::Client,
}

impl WebPushSender {
    /// From `VAPID_PRIVATE_KEY` (the key's 32 bytes, base64url) and `VAPID_CONTACT`. `None` for a
    /// key that does not load.
    pub fn new(private_key_b64url: &str, contact: String) -> Option<Self> {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(private_key_b64url.trim()).ok()?;
        let key_pair = web_push_native::jwt_simple::algorithms::ES256KeyPair::from_bytes(&bytes).ok()?;
        // No redirects: a push service never sends one, and following it would leave the checked address.
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build().ok()?;
        Some(Self { key_pair, contact, client })
    }

    fn public(&self) -> String {
        use base64::Engine as _;
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(uncompressed_public(&self.key_pair))
    }
}

impl Sender for WebPushSender {
    fn public_key(&self) -> Option<String> {
        Some(self.public())
    }

    fn send<'a>(&'a self, sub: &'a Subscription, message: &'a Message) -> Pin<Box<dyn Future<Output = Delivery> + Send + 'a>> {
        Box::pin(async move {
            use base64::Engine as _;
            // One saved before the address was checked on the way in.
            if !is_push_service(&sub.endpoint) {
                return Delivery::Gone;
            }
            let e = base64::engine::general_purpose::URL_SAFE_NO_PAD;
            let built = (|| -> Option<_> {
                let public = web_push_native::p256::PublicKey::from_sec1_bytes(&e.decode(&sub.p256dh).ok()?).ok()?;
                let auth: web_push_native::Auth = e.decode(&sub.auth).ok()?.as_slice().try_into().ok()?;
                let builder = web_push_native::WebPushBuilder::new(sub.endpoint.parse().ok()?, public, auth).with_vapid(&self.key_pair, &self.contact);
                builder.build(serde_json::to_vec(message).ok()?).ok()
            })();
            let Some(request) = built else { return Delivery::Gone };
            let (parts, body) = request.into_parts();
            let mut req = self.client.post(parts.uri.to_string()).body(body);
            for (k, v) in &parts.headers {
                req = req.header(k.as_str(), v.as_bytes());
            }
            match req.send().await {
                Ok(r) if r.status().is_success() => Delivery::Sent,
                Ok(r) if matches!(r.status().as_u16(), 404 | 410) => Delivery::Gone,
                Ok(_) | Err(_) => Delivery::Failed,
            }
        })
    }
}

#[derive(Serialize, ts_rs::TS)]
pub struct PushStatus {
    /// What the browser needs to subscribe; none when the server has no VAPID key.
    pub public_key: Option<String>,
    pub subscribed: bool,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct SubscribeBody {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct UnsubscribeBody {
    pub endpoint: String,
}

#[derive(Serialize)]
pub struct Done {
    pub status: bool,
}

/// Whether `endpoint` is an address of a browser's own push service (Chrome and Android, Safari,
/// Firefox, Edge): https, on the usual port, with no sign-in part. The server itself posts to it, so
/// any other address would let a signed-in person point the server at one of their choosing.
fn is_push_service(endpoint: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(endpoint) else { return false };
    let plain = url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.password().is_none();
    let Some(host) = url.host_str().filter(|_| plain) else { return false };
    host == "fcm.googleapis.com" || [".push.apple.com", ".push.services.mozilla.com", ".notify.windows.com"].iter().any(|s| host.ends_with(s))
}

fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= 200 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '=')
}

pub async fn status(State(state): State<AppState>, Extension((user_id, _)): User) -> Result<Json<PushStatus>, AppError> {
    let subscribed: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM push_subscriptions WHERE user_id = ?)").bind(&user_id).fetch_one(&state.db).await?;
    Ok(Json(PushStatus { public_key: state.push_sender.as_ref().and_then(|s| s.public_key()), subscribed }))
}

/// This browser wants the digests. Sending again is harmless.
pub async fn subscribe(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<SubscribeBody>) -> Result<Json<Done>, AppError> {
    if p.endpoint.len() > 600 || p.endpoint.contains(char::is_whitespace) || !is_push_service(&p.endpoint) {
        return Err(bad_request("That doesn't look like a push address"));
    }
    if !key_ok(&p.p256dh) || !key_ok(&p.auth) {
        return Err(bad_request("The browser's keys look wrong"));
    }
    sqlx::query(
        "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth) VALUES (?, ?, ?, ?)
         ON CONFLICT (endpoint) DO UPDATE SET user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth",
    )
    .bind(&user_id)
    .bind(&p.endpoint)
    .bind(&p.p256dh)
    .bind(&p.auth)
    .execute(&state.db)
    .await?;
    Ok(Json(Done { status: true }))
}

/// Only your own.
pub async fn unsubscribe(State(state): State<AppState>, Extension((user_id, _)): User, Json(p): Json<UnsubscribeBody>) -> Result<Json<Done>, AppError> {
    sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = ? AND user_id = ?").bind(&p.endpoint).bind(&user_id).execute(&state.db).await?;
    Ok(Json(Done { status: true }))
}

#[derive(Deserialize)]
pub struct RunQuery {
    pub slot: String,
}

/// The scheduled round.
pub async fn run_round(State(state): State<AppState>, headers: HeaderMap, Query(q): Query<RunQuery>) -> Result<Json<Report>, AppError> {
    let secret = state.push_run_token.as_deref().ok_or_else(|| not_found("Not found"))?;
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim);
    if !given.is_some_and(|g| same(g.as_bytes(), secret.as_bytes())) {
        return Err(AppError(StatusCode::UNAUTHORIZED, "Not allowed".into()));
    }
    let slot = Slot::parse(&q.slot).ok_or_else(|| bad_request("slot must be morning, evening or weekly"))?;
    let Some(sender) = state.push_sender.clone() else {
        return Err(AppError(StatusCode::SERVICE_UNAVAILABLE, "Notifications are not set up on this server".into()));
    };
    Ok(Json(run(&state, sender.as_ref(), slot).await?))
}

/// The signed-in routes.
pub fn routes(state: &AppState) -> Router {
    protected(
        state,
        Router::new()
            .route("/api/push", get(status))
            .route("/api/push/subscribe", post(subscribe))
            .route("/api/push/unsubscribe", post(unsubscribe))
            .with_state(state.clone()),
    )
}

/// The scheduled round (not signed in: it checks its own secret).
pub fn internal_routes(state: &AppState) -> Router {
    Router::new().route("/api/internal/push/run", post(run_round)).with_state(state.clone())
}

#[cfg(test)]
mod tests {
    use super::WebPushSender;

    #[test]
    fn a_key_round_trips_and_has_a_public_half_browsers_accept() {
        use base64::Engine as _;
        let e = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let kp = web_push_native::jwt_simple::algorithms::ES256KeyPair::generate();
        let sender = WebPushSender::new(&e.encode(kp.to_bytes()), "mailto:a@b.c".into()).expect("the key loads back");
        let raw = e.decode(sender.public()).unwrap();
        assert_eq!((raw.len(), raw[0]), (65, 4), "an uncompressed P-256 point");
        assert!(WebPushSender::new("not a key", "mailto:a@b.c".into()).is_none());
    }

    /// A known vector, so a crypto upgrade can't quietly change the public key live subscriptions
    /// were made against: private key 1 has the P-256 base point as its public half.
    #[test]
    fn the_public_half_of_a_known_key_is_unchanged() {
        use base64::Engine as _;
        let e = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let mut one = [0u8; 32];
        one[31] = 1;
        let sender = WebPushSender::new(&e.encode(one), "mailto:a@b.c".into()).expect("key 1 loads");
        let g = "046B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C2964FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5";
        let hex: String = e.decode(sender.public()).unwrap().iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(hex, g);
    }
}

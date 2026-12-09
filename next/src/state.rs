//! What every handler can reach.

use std::{path::PathBuf, sync::Arc};

use sqlx::SqlitePool;

use crate::{
    config::Config,
    http::{
        auth::{SessionKey, key_from_bytes},
        ratelimit::RateLimiter,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub static_dir: PathBuf,
    /// Minutes local time is ahead of UTC; pass to `time::today_local`.
    pub utc_offset_minutes: i64,
    /// Seals session tokens (`PASETO_KEY`).
    pub paseto_key: Arc<SessionKey>,
    /// `SIGNUP_CODE`, as set; blank means sign-ups are closed.
    pub signup_code: String,
    /// Sign-in and sign-up attempts per window, for this process.
    pub limiter: Arc<RateLimiter>,
    /// Signs links that can't carry a login (photos, calendar invites): `Config::url_key`.
    pub url_key: Arc<[u8]>,
}

/// The link key `AppState::for_tests` uses. Also the `DATES_URL_KEY` the old crate signed
/// `tests/fixtures/old_photo_link.txt` with, so that link verifies here.
pub const TEST_URL_KEY: &[u8] = b"joy-next-test-link-key";

/// The session key `AppState::for_tests` uses: bytes 0x20..=0x3f (not the old-token fixture's key).
pub const TEST_PASETO_KEY: [u8; 32] = {
    let mut k = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        k[i] = 0x20 + i as u8;
        i += 1;
    }
    k
};

impl AppState {
    pub fn new(db: SqlitePool, config: &Config) -> Self {
        AppState {
            db,
            static_dir: config.static_dir.clone(),
            utc_offset_minutes: config.utc_offset_minutes,
            paseto_key: key_from_bytes(config.paseto_key),
            signup_code: config.signup_code.clone(),
            limiter: Arc::default(),
            url_key: config.url_key.clone().into(),
        }
    }

    /// A state over `db` with fixed settings: IST, no web app on disk, `TEST_PASETO_KEY`,
    /// `TEST_URL_KEY`, and the sign-up code `test-signup-code`.
    pub fn for_tests(db: SqlitePool) -> Self {
        AppState {
            db,
            static_dir: PathBuf::from("/nonexistent/joy-next-web"),
            utc_offset_minutes: 330,
            paseto_key: key_from_bytes(TEST_PASETO_KEY),
            signup_code: "test-signup-code".into(),
            limiter: Arc::default(),
            url_key: TEST_URL_KEY.into(),
        }
    }
}

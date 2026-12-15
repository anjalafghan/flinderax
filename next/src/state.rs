//! What every handler can reach.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use sqlx::SqlitePool;
use time::{Date, OffsetDateTime};

use crate::{
    config::Config,
    http::{
        auth::{SessionKey, key_from_bytes},
        ratelimit::RateLimiter,
    },
};

/// The current instant. Every handler and helper reads the time through `AppState::now` (or is
/// handed `now` / `today`), so tests can pin it.
pub type Clock = Arc<dyn Fn() -> OffsetDateTime + Send + Sync>;

/// The real clock.
pub fn system_clock() -> Clock {
    Arc::new(crate::time::now_utc)
}

/// A clock stopped at `at`.
pub fn fixed_clock(at: OffsetDateTime) -> Clock {
    Arc::new(move || at)
}

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub static_dir: PathBuf,
    /// Minutes local time is ahead of UTC (`JOY_UTC_OFFSET_MINUTES`, read once). `today` uses it.
    pub utc_offset_minutes: i64,
    /// Seals session tokens (`PASETO_KEY`).
    pub paseto_key: Arc<SessionKey>,
    /// `SIGNUP_CODE`, as set; blank means sign-ups are closed.
    pub signup_code: String,
    /// Sign-in and sign-up attempts per window, for this process.
    pub limiter: Arc<RateLimiter>,
    /// Signs links that can't carry a login (photos, calendar invites): `Config::url_key`.
    pub url_key: Arc<[u8]>,
    /// The current instant (see [`Clock`]).
    pub clock: Clock,
    /// `PUBLIC_URL`: where the app lives, for links sent to people.
    pub public_url: Arc<str>,
    /// `JOY_PHOTOS_DIR`: the Dates photos, one folder per couple.
    pub photos_dir: Arc<std::path::Path>,
    /// `WEATHER_FAKE_PERCENT`.
    pub weather_fake_percent: Option<u8>,
    /// `BACKUP_DIR`: where the daily copy goes (`None`: no copies, as for an in-memory database).
    pub backup_dir: Option<Arc<Path>>,
    /// `BACKUP_KEEP`: daily copies kept.
    pub backup_keep: usize,
    /// `BACKUP_RUN_TOKEN`: the secret of the `/api/internal` routes (`None`: they are a 404).
    pub backup_run_token: Option<Arc<str>>,
    /// `PUSH_RUN_TOKEN`: the secret of `/api/internal/push/run` (`None`: it is a 404).
    pub push_run_token: Option<Arc<str>>,
    /// The push sender (from `VAPID_PRIVATE_KEY`; `None`: notifications are not set up).
    pub push_sender: Option<Arc<dyn crate::http::push::Sender>>,
    /// When the daily housekeeping last ran in this process, and when a failed one may run again
    /// (`http::housekeeping`). Shared by every clone of the state, so it runs once a day however
    /// many requests arrive.
    pub housekeeping_day: Arc<Mutex<HousekeepingDay>>,
}

/// The daily housekeeping's guard: the local day it last started, and, after a failed copy, the
/// instant before which it is not tried again that day.
#[derive(Clone, Copy, Debug, Default)]
pub struct HousekeepingDay {
    pub day: Option<Date>,
    pub retry_after: Option<OffsetDateTime>,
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

/// The photo folder `AppState::for_tests` uses: one temp dir per test process.
pub fn test_photos_dir() -> PathBuf {
    std::env::temp_dir().join(format!("joy-next-tests-{}", std::process::id()))
}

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
            clock: system_clock(),
            public_url: config.public_url.as_str().into(),
            photos_dir: config.photos_dir.as_path().into(),
            weather_fake_percent: config.weather_fake_percent,
            backup_dir: config.backup_dir.as_deref().map(Into::into),
            backup_keep: config.backup_keep,
            backup_run_token: config.backup_run_token.as_deref().map(Into::into),
            push_run_token: config.push_run_token.as_deref().map(Into::into),
            push_sender: config
                .vapid_private_key
                .as_deref()
                .and_then(|k| crate::http::push::WebPushSender::new(k, config.vapid_contact.clone()))
                .map(|s| Arc::new(s) as Arc<dyn crate::http::push::Sender>),
            housekeeping_day: Arc::default(),
        }
    }

    /// A state over `db` with fixed settings: IST, no web app on disk, `TEST_PASETO_KEY`,
    /// `TEST_URL_KEY`, the sign-up code `test-signup-code`, photos in [`test_photos_dir`], no
    /// backups and no backup secret, and the real clock (pin it with [`AppState::at`]). It never checks the process time zone.
    pub fn for_tests(db: SqlitePool) -> Self {
        AppState {
            db,
            static_dir: PathBuf::from("/nonexistent/joy-next-web"),
            utc_offset_minutes: 330,
            paseto_key: key_from_bytes(TEST_PASETO_KEY),
            signup_code: "test-signup-code".into(),
            limiter: Arc::default(),
            url_key: TEST_URL_KEY.into(),
            clock: system_clock(),
            public_url: "https://joy.fly.dev".into(),
            photos_dir: test_photos_dir().as_path().into(),
            weather_fake_percent: None,
            backup_dir: None,
            backup_keep: 7,
            backup_run_token: None,
            push_run_token: None,
            push_sender: None,
            housekeeping_day: Arc::default(),
        }
    }

    /// This state with its clock stopped at `at`.
    pub fn at(mut self, at: OffsetDateTime) -> Self {
        self.clock = fixed_clock(at);
        self
    }

    /// This state with the push round's secret and sender (tests).
    pub fn with_push<S: crate::http::push::Sender + 'static>(mut self, token: Option<&str>, sender: Option<Arc<S>>) -> Self {
        self.push_run_token = token.map(Into::into);
        self.push_sender = sender.map(|s| s as Arc<dyn crate::http::push::Sender>);
        self
    }

    /// Now, from the clock.
    pub fn now(&self) -> OffsetDateTime {
        (self.clock)()
    }

    /// Today's local calendar day (under `utc_offset_minutes`), from the clock.
    pub fn today(&self) -> Date {
        crate::time::local_date(self.now(), self.utc_offset_minutes)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    #[tokio::test]
    async fn a_pinned_clock_gives_the_local_day() {
        let s = super::AppState::for_tests(crate::test_support::db().await).at(datetime!(2026-11-05 20:00:00 UTC));
        assert_eq!((s.now(), s.today()), (datetime!(2026-11-05 20:00:00 UTC), date!(2026-11-06)));
    }
}

//! What every handler can reach. Later stages add the login and link keys.

use std::path::PathBuf;

use sqlx::SqlitePool;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub static_dir: PathBuf,
    /// Minutes local time is ahead of UTC; pass to `time::today_local`.
    pub utc_offset_minutes: i64,
}

impl AppState {
    pub fn new(db: SqlitePool, config: &Config) -> Self {
        AppState { db, static_dir: config.static_dir.clone(), utc_offset_minutes: config.utc_offset_minutes }
    }

    /// A state over `db` with fixed settings: IST, and no web app on disk.
    pub fn for_tests(db: SqlitePool) -> Self {
        AppState { db, static_dir: PathBuf::from("/nonexistent/joy-next-web"), utc_offset_minutes: 330 }
    }
}

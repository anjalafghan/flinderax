//! Test databases: one migrated template per test binary, copied into each new pool (SQLite
//! serialize/deserialize), so no test migrates on its own. Shared by the unit tests and, through the
//! `test-support` feature, the API tests (`tests/api/common.rs`).

use sqlx::{
    SqlitePool,
    sqlite::{SqliteOwnedBuf, SqlitePoolOptions},
};
use tokio::sync::OnceCell;

static TEMPLATE: OnceCell<Vec<u8>> = OnceCell::const_new();

/// The migrated template, as a database file image.
async fn template() -> &'static [u8] {
    TEMPLATE
        .get_or_init(|| async {
            let pool = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
            sqlx::migrate!().run(&pool).await.unwrap();
            let mut conn = pool.acquire().await.unwrap();
            let bytes = conn.serialize(None).await.unwrap().to_vec();
            drop(conn);
            pool.close().await;
            bytes
        })
        .await
}

/// A fresh, fully migrated in-memory database of its own.
pub async fn db() -> SqlitePool {
    let bytes = template().await;
    SqlitePoolOptions::new()
        .max_connections(1)
        .after_connect(move |conn, _| {
            Box::pin(async move { conn.deserialize(None, SqliteOwnedBuf::try_from(bytes).expect("template is not empty"), false).await })
        })
        .connect("sqlite::memory:")
        .await
        .unwrap()
}

/// A fresh, fully migrated database in the file `path` (replaced if it exists), for tests that
/// need a real file: `VACUUM INTO` from an in-memory database writes into memory, not to disk.
pub async fn file_db(path: &std::path::Path) -> SqlitePool {
    std::fs::write(path, template().await).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(path).foreign_keys(true);
    SqlitePoolOptions::new().max_connections(2).connect_with(options).await.unwrap()
}

/// The usual test state (`AppState::for_tests`) over `db`.
pub fn state(db: SqlitePool) -> crate::state::AppState {
    crate::state::AppState::for_tests(db)
}

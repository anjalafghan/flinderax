//! Shared helpers for unit tests: a migrated in-memory database and an `AppState` on top of it.
//!
//! Running every migration for every test was most of the suite's time, so the migrations run once
//! per test binary into a template; each test's database starts as a copy of it (SQLite
//! serialize/deserialize). Every new connection a pool opens gets the copy too, so a pool that
//! reconnects never comes back empty.

use std::sync::Arc;

use sqlx::{
    SqlitePool,
    sqlite::{SqliteOwnedBuf, SqlitePoolOptions},
};
use tokio::sync::OnceCell;

use crate::models::AppState;

static TEMPLATE: OnceCell<Vec<u8>> = OnceCell::const_new();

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
            Box::pin(async move {
                let buf = SqliteOwnedBuf::try_from(bytes).expect("template is not empty");
                conn.deserialize(None, buf, false).await
            })
        })
        .connect("sqlite::memory:")
        .await
        .unwrap()
}

/// A fresh database with these plain users (password `x`, role `user`; the name is the id).
pub async fn db_with_users(ids: &[&str]) -> SqlitePool {
    let db = db().await;
    for id in ids {
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES (?, ?, 'x', 'user')")
            .bind(id)
            .bind(id)
            .execute(&db)
            .await
            .unwrap();
    }
    db
}

/// The app's state over `db`, with the fixed test signing key.
pub fn state(db: SqlitePool) -> AppState {
    let key = rusty_paseto::prelude::PasetoSymmetricKey::<rusty_paseto::core::V4, rusty_paseto::core::Local>::from(
        rusty_paseto::prelude::Key::from(&[7u8; 32]),
    );
    AppState { db, paseto_key: Arc::new(key) }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn each_copy_is_migrated_and_independent() {
        let (a, b) = (super::db_with_users(&["a"]).await, super::db().await);
        let n = |db: sqlx::SqlitePool| async move { sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users").fetch_one(&db).await.unwrap() };
        assert_eq!((n(a.clone()).await, n(b).await), (1, 0));
        let migrations: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations").fetch_one(&a).await.unwrap();
        assert_eq!(migrations as usize, sqlx::migrate!().iter().count());
        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys").fetch_one(&a).await.unwrap();
        assert_eq!(fk, 1, "foreign keys stay on in a copy");
    }
}

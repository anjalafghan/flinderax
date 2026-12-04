//! Error reporting without a third-party service: every 5xx answered by an authenticated API route
//! (panics included, caught inside the layer) adds one to `server_errors` for that day, route
//! template and status. The backup puller (`scripts/pull-backup.sh`) prints the last days' counts
//! from `POST /api/internal/errors`, so failures show up in the daily cron mail. Details stay in the
//! Fly logs; nothing here names a user, a real path or a message.

use axum::{
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
};
use sqlx::SqlitePool;

use crate::{handlers::common::AppError, models::AppState};

/// Days of counts kept.
const KEEP_DAYS: i64 = 30;

pub async fn record(db: &SqlitePool, route: &str, status: u16) {
    let res = sqlx::query(
        "INSERT INTO server_errors (day, route, status, count) VALUES (date('now'), ?, ?, 1)
         ON CONFLICT (day, route, status) DO UPDATE SET count = count + 1",
    )
    .bind(route)
    .bind(status)
    .execute(db)
    .await;
    if let Err(e) = res {
        tracing::error!("could not count a server error: {e}");
    }
}

/// Middleware: counts the response when it is a 5xx.
pub async fn layer(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let route = req.extensions().get::<MatchedPath>().map_or("unmatched", |m| m.as_str()).to_string();
    let res = next.run(req).await;
    if res.status().is_server_error() {
        record(&state.db, &route, res.status().as_u16()).await;
    }
    res
}

pub async fn prune(db: &SqlitePool) -> sqlx::Result<u64> {
    let done = sqlx::query("DELETE FROM server_errors WHERE day < date('now', ?)")
        .bind(format!("-{KEEP_DAYS} days"))
        .execute(db)
        .await?;
    Ok(done.rows_affected())
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct ErrorCount {
    day: String,
    route: String,
    status: i64,
    count: i64,
}

/// `POST /api/internal/errors?days=N` (default 7): the counts, newest first. Same secret as the
/// backup pull.
pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<axum::Json<Vec<ErrorCount>>, AppError> {
    crate::handlers::backup::authorized(&headers)?;
    let days: i64 = q.get("days").and_then(|d| d.parse().ok()).filter(|d| (1..=KEEP_DAYS).contains(d)).unwrap_or(7);
    let rows = sqlx::query_as::<_, ErrorCount>(
        "SELECT day, route, status, count FROM server_errors WHERE day >= date('now', ?)
         ORDER BY day DESC, count DESC, route",
    )
    .bind(format!("-{} days", days - 1))
    .fetch_all(&state.db)
    .await
    .map_err(|e| AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(axum::Json(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn db() -> SqlitePool {
        let db = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn counts_per_day_route_and_status_and_prunes_old_days() {
        let db = db().await;
        record(&db, "/api/plan/", 500).await;
        record(&db, "/api/plan/", 500).await;
        record(&db, "/api/plan/", 504).await;
        let rows: Vec<(String, i64, i64)> = sqlx::query_as("SELECT route, status, count FROM server_errors ORDER BY status").fetch_all(&db).await.unwrap();
        assert_eq!(rows, vec![("/api/plan/".into(), 500, 2), ("/api/plan/".into(), 504, 1)]);

        sqlx::query("INSERT INTO server_errors (day, route, status, count) VALUES (date('now', '-31 days'), '/old', 500, 9)").execute(&db).await.unwrap();
        assert_eq!(prune(&db).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn the_layer_counts_5xx_and_panics_but_not_4xx() {
        use axum::{Router, body::Body, routing::get};
        use tower::ServiceExt;
        let db = db().await;
        let key = rusty_paseto::prelude::PasetoSymmetricKey::from(rusty_paseto::prelude::Key::from(&[7u8; 32]));
        let state = AppState { db: db.clone(), paseto_key: std::sync::Arc::new(key) };
        let app = Router::new()
            .route("/fail", get(|| async { StatusCode::INTERNAL_SERVER_ERROR }))
            .route("/bad", get(|| async { StatusCode::BAD_REQUEST }))
            .route("/boom", get(|| async { if true { panic!("boom") } else { StatusCode::OK } }))
            .layer(tower_http::catch_panic::CatchPanicLayer::new())
            .layer(axum::middleware::from_fn_with_state(state, layer));
        for path in ["/fail", "/bad", "/boom"] {
            app.clone().oneshot(axum::http::Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
        }
        let rows: Vec<(String, i64)> = sqlx::query_as("SELECT route, count FROM server_errors ORDER BY route").fetch_all(&db).await.unwrap();
        assert_eq!(rows, vec![("/boom".into(), 1), ("/fail".into(), 1)]);
    }
}

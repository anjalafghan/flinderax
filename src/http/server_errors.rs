//! Error counts without a third-party service: every 5xx answered by a matched route adds one to
//! `server_errors` for that day, route TEMPLATE and status. `joy errors` (`cli.rs`, run over `fly ssh` by
//! the backup job) reads them. Never a real path, a query or a body: only the template.

use axum::{
    extract::{MatchedPath, Request, State},
    middleware::Next,
    response::Response,
};
use sqlx::SqlitePool;

use crate::state::AppState;

/// One more for (`day`, `route`, `status`). A failure to count is logged and ignored.
pub async fn count(db: &SqlitePool, day: &str, route: &str, status: u16) {
    let res = sqlx::query("INSERT INTO server_errors (day, route, status, count) VALUES (?, ?, ?, 1) ON CONFLICT (day, route, status) DO UPDATE SET count = count + 1")
        .bind(day)
        .bind(route)
        .bind(i64::from(status))
        .execute(db)
        .await;
    if let Err(e) = res {
        tracing::error!("could not count a server error: {e}");
    }
}

/// Middleware (after routing): counts the response when it is a 5xx.
pub async fn layer(State(state): State<AppState>, req: Request, next: Next) -> Response {
    // A route layer only runs for matched routes, so the template is always there.
    let route = req.extensions().get::<MatchedPath>().map_or_else(|| "unmatched".to_string(), |m| m.as_str().to_string());
    let res = next.run(req).await;
    if res.status().is_server_error() {
        count(&state.db, &state.today().to_string(), &route, res.status().as_u16()).await;
    }
    res
}

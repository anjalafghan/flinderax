//! The API's error type: `{"code": "not_found", "message": "No such slip", "field": null}`, the
//! same body and `code` words as the old app (`/src/handlers/common.rs`), so clients keep working.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use tracing::error;

pub struct AppError(pub StatusCode, pub String);

/// A short, stable word for an error's status, so clients can decide what to do without reading prose.
pub fn error_code(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "bad_request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not_found",
        409 => "conflict",
        413 => "too_large",
        422 => "invalid",
        429 => "too_many_requests",
        s if s >= 500 => "internal",
        _ => "error",
    }
}

impl IntoResponse for AppError {
    /// `field` is for a message about one input of a form (none of the generic ones are yet).
    fn into_response(self) -> Response {
        // Internal details (SQL errors etc.) stay in the logs, never in the response body.
        let message = if self.0.is_server_error() {
            error!("{}: {}", self.0, self.1);
            "Internal server error".to_string()
        } else {
            self.1
        };
        (self.0, Json(serde_json::json!({ "code": error_code(self.0), "message": message, "field": null }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError(StatusCode::INTERNAL_SERVER_ERROR, format!("database error: {e}"))
    }
}

pub fn bad_request(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::BAD_REQUEST, msg.into())
}

/// A 422: the request was understood but its values can't be used.
pub fn unprocessable(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::UNPROCESSABLE_ENTITY, msg.into())
}

/// A 422 about one input of a form: the body names it in `field`, so the form can show the message
/// beside it.
pub fn invalid_field(field: &str, msg: impl Into<String>) -> Response {
    let status = StatusCode::UNPROCESSABLE_ENTITY;
    (status, Json(serde_json::json!({ "code": error_code(status), "message": msg.into(), "field": field }))).into_response()
}

pub fn not_found(msg: impl Into<String>) -> AppError {
    AppError(StatusCode::NOT_FOUND, msg.into())
}

/// A table or column name, checked to be only that: ASCII letters, digits, `_` and `.` (a
/// `dates.` table). No value, and no SQL, can be one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SchemaName<'a>(&'a str);

impl<'a> SchemaName<'a> {
    pub(crate) fn new(name: &'a str) -> Option<Self> {
        let ok = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.');
        ok.then_some(Self(name))
    }
}

/// A 500 whose message is safe to show: a constant `what` and a table and column name, never data
/// or SQL. Logged and sent, so the person can say what failed. Every other 5xx keeps its detail in
/// the log (`into_response`).
pub(crate) fn shown_internal(what: &'static str, table: SchemaName<'_>, column: SchemaName<'_>) -> Response {
    let (status, msg) = (StatusCode::INTERNAL_SERVER_ERROR, format!("{what} {}.{}", table.0, column.0));
    error!("{status}: {msg}");
    (status, Json(serde_json::json!({ "code": error_code(status), "message": msg, "field": null }))).into_response()
}

/// A server fault: the detail goes to the log (see `into_response`), never to the client.
pub fn internal(e: impl std::fmt::Display) -> AppError {
    AppError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    async fn body(e: AppError) -> (StatusCode, serde_json::Value) {
        let res = e.into_response();
        let status = res.status();
        (status, serde_json::from_slice(&to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap())
    }

    #[tokio::test]
    async fn helpers_keep_the_old_codes_and_body() {
        let cases = [
            (bad_request("Bad day"), 400, "bad_request", "Bad day"),
            (unprocessable("Too big"), 422, "invalid", "Too big"),
            (not_found("No such slip"), 404, "not_found", "No such slip"),
        ];
        for (e, status, code, message) in cases {
            let (s, json) = body(e).await;
            assert_eq!(s.as_u16(), status);
            assert_eq!(json, serde_json::json!({"code": code, "message": message, "field": null}));
        }
    }

    #[tokio::test]
    async fn a_server_fault_never_shows_its_detail() {
        let (s, json) = body(internal("no such table: secrets")).await;
        assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(json["code"], "internal");
        assert_eq!(json["message"], "Internal server error");
        let (_, json) = body(AppError::from(sqlx::Error::RowNotFound)).await;
        assert_eq!(json["message"], "Internal server error");
    }

    async fn shown(res: Response) -> (StatusCode, serde_json::Value) {
        let status = res.status();
        (status, serde_json::from_slice(&to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap())
    }

    #[tokio::test]
    async fn a_shown_fault_names_a_table_and_column_and_nothing_else() {
        let (t, c) = (SchemaName::new("dates.joy_history").unwrap(), SchemaName::new("plan_b").unwrap());
        let (s, json) = shown(shown_internal("The export could not read", t, c)).await;
        assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(json["message"], "The export could not read dates.joy_history.plan_b");
        // Anything that is not a schema name (a value, SQL) is not a name.
        for bad in ["", "x y", "a;DROP", "it's", "₹100", "a\nb"] {
            assert!(SchemaName::new(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn every_status_has_a_word() {
        let word = |n: u16| error_code(StatusCode::from_u16(n).unwrap());
        let got: Vec<_> = [400, 401, 403, 404, 409, 413, 422, 429, 500, 503, 418].map(word).into();
        assert_eq!(got, ["bad_request", "unauthorized", "forbidden", "not_found", "conflict", "too_large", "invalid", "too_many_requests", "internal", "internal", "error"]);
    }
}

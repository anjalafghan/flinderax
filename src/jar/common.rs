//! What the Jar took from the old `handlers::common`, in one place: the error helpers, the
//! signed-in user, constant-time compare and hex. Today's local date is `AppState::today`.

pub use crate::http::{
    auth::{User, same},
    error::{AppError, bad_request, internal, not_found, unprocessable},
};

/// Lower-case hex of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

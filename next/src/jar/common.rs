//! What the Jar took from the old `handlers::common`, in one place: the error helpers, the
//! signed-in user, constant-time compare, hex, and today's local date.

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

/// Today in the household's time zone (`JOY_UTC_OFFSET_MINUTES`, default IST), read the way the
/// old app read it: from the environment, per call.
pub fn today_local() -> time::Date {
    crate::time::today_local(crate::config::utc_offset_minutes(|k| std::env::var(k).ok()))
}

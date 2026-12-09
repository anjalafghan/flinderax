//! Clocks. Stored instants are RFC 3339 UTC ending in `Z`; "today" is a local calendar day under an
//! explicit UTC offset (IST is +330), never the process `TZ`.

use time::{Date, Duration, OffsetDateTime, UtcOffset, macros::format_description};

pub fn now_utc() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

/// Today's calendar day `offset_minutes` ahead of UTC (`JOY_UTC_OFFSET_MINUTES`, +330 for IST).
pub fn today_local(offset_minutes: i64) -> Date {
    local_date(now_utc(), offset_minutes)
}

/// The local day of `instant` under `offset_minutes`.
pub fn local_date(instant: OffsetDateTime, offset_minutes: i64) -> Date {
    (instant.to_offset(UtcOffset::UTC) + Duration::minutes(offset_minutes)).date()
}

/// `2026-12-09T10:11:12Z`: UTC, whole seconds, the same text SQLite's
/// `strftime('%Y-%m-%dT%H:%M:%SZ','now')` column defaults write, so stored instants sort as text.
pub fn to_rfc3339(instant: OffsetDateTime) -> String {
    instant
        .to_offset(UtcOffset::UTC)
        .format(format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z"))
        .expect("a UTC instant always formats")
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn rfc3339_is_utc_whole_seconds_with_z() {
        assert_eq!(to_rfc3339(datetime!(2026-12-09 10:11:12.987 UTC)), "2026-12-09T10:11:12Z");
        assert_eq!(to_rfc3339(datetime!(2026-12-10 01:30:00 +05:30)), "2026-12-09T20:00:00Z");
    }

    #[test]
    fn local_day_follows_the_offset_not_the_process_tz() {
        let late = datetime!(2026-07-04 20:00:00 UTC);
        assert_eq!(local_date(late, 330), time::macros::date!(2026-07-05));
        assert_eq!(local_date(late, 0), time::macros::date!(2026-07-04));
        assert_eq!(local_date(datetime!(2026-01-01 02:00:00 UTC), -300), time::macros::date!(2025-12-31));
    }

    #[test]
    fn today_local_is_now_shifted() {
        let before = local_date(now_utc(), 330);
        let today = today_local(330);
        assert!(today == before || today == before + Duration::days(1));
    }
}

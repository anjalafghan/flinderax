//! Clocks. Stored instants are RFC 3339 UTC ending in `Z`; "today" is a local calendar day under an
//! explicit UTC offset (IST is +330), never the process `TZ`.

use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, UtcOffset, macros::format_description};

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

/// An old app instant as the new schema stores it: `CURRENT_TIMESTAMP` text (`2026-12-09 04:34:25`,
/// which SQLite writes in UTC) becomes `2026-12-09T04:34:25Z`; text already in that form passes
/// through. `None` for anything else, a real calendar date and time or nothing.
pub fn parse_old_sqlite_ts(s: &str) -> Option<String> {
    let old = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    let z = format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
    let at = PrimitiveDateTime::parse(s, old).or_else(|_| PrimitiveDateTime::parse(s, z)).ok()?;
    let out = to_rfc3339(at.assume_utc());
    // Exactly the two shapes, nothing the parser might also accept (a sign, a wider year).
    (out == s || out == format!("{}Z", s.replacen(' ', "T", 1))).then_some(out)
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn unix_to_rfc3339(secs: i64) -> Option<String> {
    OffsetDateTime::from_unix_timestamp(secs).ok().map(to_rfc3339)
}

/// The instant a local calendar day and wall-clock time stand for, `offset_minutes` ahead of UTC:
/// a bank text's "on 2026-11-02 at 13:45" (IST) is `2026-11-02T08:15:00Z`. `hm` is `HH:MM`.
pub fn local_instant(day: Date, hm: &str, offset_minutes: i64) -> Option<OffsetDateTime> {
    let (h, m) = hm.split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.get(..2).unwrap_or(m).parse().ok()?);
    let at = day.with_hms(h, m, 0).ok()?;
    Some(at.assume_utc() - Duration::minutes(offset_minutes))
}

/// The last second of a local calendar day, as an instant: the end of 2026-11-08 in IST is
/// `2026-11-08T18:29:59Z`.
pub fn end_of_local_day(day: Date, offset_minutes: i64) -> OffsetDateTime {
    day.with_hms(23, 59, 59).expect("23:59:59 is a time").assume_utc() - Duration::minutes(offset_minutes)
}

/// The local wall-clock time of `instant`, `HH:MM`.
pub fn local_hm(instant: OffsetDateTime, offset_minutes: i64) -> String {
    let t = (instant.to_offset(UtcOffset::UTC) + Duration::minutes(offset_minutes)).time();
    format!("{:02}:{:02}", t.hour(), t.minute())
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

    #[test]
    fn old_sqlite_timestamps_become_utc_z() {
        assert_eq!(parse_old_sqlite_ts("2026-12-09 04:34:25").as_deref(), Some("2026-12-09T04:34:25Z"));
        assert_eq!(parse_old_sqlite_ts("2026-12-09T04:34:25Z").as_deref(), Some("2026-12-09T04:34:25Z"));
        assert_eq!(parse_old_sqlite_ts("2024-02-29 23:59:59").as_deref(), Some("2024-02-29T23:59:59Z"));
        for bad in [
            "", "2026-12-09", "2026-12-09 04:34", "2026-12-09 04:34:25.123", "2026-12-09T04:34:25", "2026-12-09T04:34:25+05:30",
            "2026-12-09 04:34:25Z", "2026-13-09 04:34:25", "2025-02-29 10:00:00", "2026-12-09 24:00:00", " 2026-12-09 04:34:25",
            "2026-12-09 04:34:25 ", "1764000000", "yesterday", "+2026-12-09 04:34:25",
        ] {
            assert_eq!(parse_old_sqlite_ts(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn unix_seconds_become_utc_z() {
        assert_eq!(unix_to_rfc3339(0).as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(unix_to_rfc3339(1764000000).as_deref(), Some("2025-11-24T16:00:00Z"));
        assert_eq!(unix_to_rfc3339(i64::MAX), None);
    }

    #[test]
    fn local_wall_clock_times_become_utc_instants() {
        use time::macros::date;
        assert_eq!(local_instant(date!(2026-11-02), "13:45", 330).map(to_rfc3339).as_deref(), Some("2026-11-02T08:15:00Z"));
        assert_eq!(local_instant(date!(2026-11-02), "01:00", 330).map(to_rfc3339).as_deref(), Some("2026-11-01T19:30:00Z"));
        assert_eq!(local_instant(date!(2026-11-02), "25:00", 330), None);
        assert_eq!(local_instant(date!(2026-11-02), "noon", 330), None);
        assert_eq!(to_rfc3339(end_of_local_day(date!(2026-11-08), 330)), "2026-11-08T18:29:59Z");
        assert_eq!(local_hm(datetime!(2026-11-02 08:15:00 UTC), 330), "13:45");
    }
}

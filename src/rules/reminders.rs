//! The reminders calendar feed's events (pure; `today` is passed in). Each event is the next
//! occurrence only: calendars re-read the feed every 12 hours, so the next one always follows.
//!
//! * A person's date (birthday, anniversary, remembrance, other) on its next day. The feed is a
//!   link, and calendar apps sync it to other servers, so it never carries a name: "Birthday
//!   (family)".
//! * A card's bill on its next due day (the due day, or the month's last day when the month is
//!   shorter). No amounts.
//! * The weekly check on the week's last day (the day before the week starts again).

use time::{Date, Duration, Month};

/// A person's date as the feed needs it.
pub struct PersonDate {
    pub date_id: String,
    pub kind: String,
    pub circle: String,
    pub month: u8,
    pub day: u8,
}

/// A card with a due day.
pub struct CardDue {
    pub card_id: String,
    pub name: String,
    pub due_day: u8,
}

/// One all-day event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub on: Date,
    pub summary: String,
    pub description: String,
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "birthday" => "Birthday",
        "anniversary" => "Anniversary",
        "remembrance" => "Remembrance",
        _ => "A date",
    }
}

fn circle_label(circle: &str) -> &'static str {
    match circle {
        "family" => "family",
        "close" => "close friend",
        "friend" => "friend",
        "work" => "work",
        _ => "someone",
    }
}

/// `day` of `month` in `year`, or the month's last day when it is shorter (29 Feb → 28 Feb).
fn clamped(year: i32, month: Month, day: u8) -> Option<Date> {
    let last = month.length(year);
    Date::from_calendar_date(year, month, day.clamp(1, last)).ok()
}

/// The next day on or after `today` that is `day` of `month` (clamped).
fn next_yearly(today: Date, month: u8, day: u8) -> Option<Date> {
    let m = Month::try_from(month).ok()?;
    let this = clamped(today.year(), m, day)?;
    if this >= today { Some(this) } else { clamped(today.year() + 1, m, day) }
}

/// The next day on or after `today` that is `day` of a month (clamped).
fn next_monthly(today: Date, day: u8) -> Option<Date> {
    let this = clamped(today.year(), today.month(), day)?;
    if this >= today {
        return Some(this);
    }
    let next = today.month().next();
    let year = if next == Month::January { today.year() + 1 } else { today.year() };
    clamped(year, next, day)
}

/// The feed's events for one person, sorted by day. `week_start`: 0 = Sunday.
pub fn events(today: Date, week_start: i64, dates: &[PersonDate], cards: &[CardDue], url: &str) -> Vec<Event> {
    let mut out = Vec::new();
    for d in dates {
        if let Some(on) = next_yearly(today, d.month, d.day) {
            out.push(Event {
                uid: format!("person-date-{}@joy", d.date_id),
                on,
                summary: format!("{} ({})", kind_label(&d.kind), circle_label(&d.circle)),
                description: format!("Open People in joy: {url}/people"),
            });
        }
    }
    for c in cards {
        if let Some(on) = next_monthly(today, c.due_day) {
            out.push(Event {
                uid: format!("card-due-{}@joy", c.card_id),
                on,
                summary: format!("Card bill due: {}", c.name),
                description: format!("Pay it in full. The card in joy: {url}/money/cards/{}", c.card_id),
            });
        }
    }
    // The week's last day: one before `week_start`, 0 = Sunday.
    let last = (week_start.rem_euclid(7) + 6) % 7;
    let ahead = (last - i64::from(today.weekday().number_days_from_sunday())).rem_euclid(7);
    out.push(Event {
        uid: "weekly-check@joy".into(),
        on: today + Duration::days(ahead),
        summary: "Weekly check".into(),
        description: format!("Tick the week and look back on it: {url}/me/week"),
    });
    out.sort_by(|a, b| a.on.cmp(&b.on).then_with(|| a.uid.cmp(&b.uid)));
    out
}

/// Text as an iCalendar value: backslash, semicolon, comma and line breaks escaped.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\r', "").replace('\n', "\\n")
}

/// A content line folded at 75 octets (never inside a character), CRLF-ended.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for ch in line.chars() {
        let n = ch.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(ch);
        width += n;
    }
    out.push_str("\r\n");
    out
}

fn ymd(d: Date) -> String {
    format!("{:04}{:02}{:02}", d.year(), u8::from(d.month()), d.day())
}

/// The feed as an iCalendar file. `stamp` is DTSTAMP (UTC, `YYYYMMDDTHHMMSSZ`).
pub fn render(events: &[Event], stamp: &str) -> String {
    let mut s = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//joy//reminders//EN\r\nX-WR-CALNAME:joy reminders\r\nREFRESH-INTERVAL;VALUE=DURATION:PT12H\r\nX-PUBLISHED-TTL:PT12H\r\n");
    for e in events {
        s.push_str("BEGIN:VEVENT\r\n");
        s.push_str(&fold(&format!("UID:{}", e.uid)));
        s.push_str(&format!("DTSTAMP:{stamp}\r\n"));
        s.push_str(&format!("DTSTART;VALUE=DATE:{}\r\n", ymd(e.on)));
        s.push_str(&format!("DTEND;VALUE=DATE:{}\r\n", ymd(e.on + Duration::days(1))));
        s.push_str(&fold(&format!("SUMMARY:{}", escape(&e.summary))));
        s.push_str(&fold(&format!("DESCRIPTION:{}", escape(&e.description))));
        s.push_str("TRANSP:TRANSPARENT\r\nEND:VEVENT\r\n");
    }
    s.push_str("END:VCALENDAR\r\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    const URL: &str = "https://joy.example";

    fn pd(id: &str, kind: &str, circle: &str, month: u8, day: u8) -> PersonDate {
        PersonDate { date_id: id.into(), kind: kind.into(), circle: circle.into(), month, day }
    }

    #[test]
    fn a_persons_date_is_on_its_next_day_and_never_named() {
        let today = date!(2026 - 12 - 18);
        let e = events(today, 1, &[pd("a", "birthday", "family", 12, 18), pd("b", "anniversary", "close", 3, 2), pd("c", "other", "x", 12, 1)], &[], URL);
        let find = |uid: &str| e.iter().find(|x| x.uid == uid).unwrap().clone();
        assert_eq!((find("person-date-a@joy").on, find("person-date-a@joy").summary.as_str()), (today, "Birthday (family)"));
        assert_eq!((find("person-date-b@joy").on, find("person-date-b@joy").summary.as_str()), (date!(2027 - 03 - 02), "Anniversary (close friend)"));
        assert_eq!((find("person-date-c@joy").on, find("person-date-c@joy").summary.as_str()), (date!(2027 - 12 - 01), "A date (someone)"));
    }

    #[test]
    fn text_can_never_start_a_line_of_its_own() {
        assert_eq!(escape("Card\r\nBEGIN:VALARM\rX;1,2"), "Card\\nBEGIN:VALARMX\\;1\\,2");
    }

    #[test]
    fn a_29_february_date_falls_on_the_28th_in_other_years() {
        let on = |today| events(today, 1, &[pd("a", "birthday", "friend", 2, 29)], &[], URL).into_iter().find(|e| e.uid == "person-date-a@joy").unwrap().on;
        assert_eq!(on(date!(2027 - 01 - 10)), date!(2027 - 02 - 28));
        assert_eq!(on(date!(2028 - 01 - 10)), date!(2028 - 02 - 29));
    }

    #[test]
    fn a_card_is_due_on_its_next_due_day_clamped_to_the_month() {
        let card = |day| CardDue { card_id: "k".into(), name: "Card A".into(), due_day: day };
        let on = |today, day| events(today, 1, &[], &[card(day)], URL).into_iter().find(|e| e.uid == "card-due-k@joy").unwrap().on;
        assert_eq!(on(date!(2026 - 12 - 18), 12), date!(2027 - 01 - 12));
        assert_eq!(on(date!(2026 - 12 - 18), 18), date!(2026 - 12 - 18));
        assert_eq!(on(date!(2027 - 01 - 31), 31), date!(2027 - 01 - 31));
        assert_eq!(on(date!(2027 - 02 - 01), 31), date!(2027 - 02 - 28));
        let e = events(date!(2026 - 12 - 18), 1, &[], &[card(12)], URL);
        assert!(e.iter().any(|e| e.summary == "Card bill due: Card A" && !e.description.contains('₹')));
    }

    #[test]
    fn the_weekly_check_is_on_the_weeks_last_day() {
        // 18 Dec 2026 is a Friday. Weeks from Monday end on Sunday the 20th; from Sunday, on Saturday the 19th.
        let on = |today, ws| events(today, ws, &[], &[], URL).into_iter().find(|e| e.uid == "weekly-check@joy").unwrap().on;
        assert_eq!(on(date!(2026 - 12 - 18), 1), date!(2026 - 12 - 20));
        assert_eq!(on(date!(2026 - 12 - 18), 0), date!(2026 - 12 - 19));
        assert_eq!(on(date!(2026 - 12 - 20), 1), date!(2026 - 12 - 20));
    }

    #[test]
    fn the_file_is_a_calendar_with_escaped_folded_lines() {
        let e = vec![Event { uid: "u@joy".into(), on: date!(2026 - 12 - 31), summary: "A, b; c".into(), description: "x".repeat(100) }];
        let s = render(&e, "20261218T000000Z");
        assert!(s.starts_with("BEGIN:VCALENDAR\r\n") && s.ends_with("END:VCALENDAR\r\n"));
        assert!(s.contains("DTSTART;VALUE=DATE:20261231\r\nDTEND;VALUE=DATE:20270101\r\n"));
        assert!(s.contains("SUMMARY:A\\, b\\; c\r\n"));
        assert!(s.lines().all(|l| l.len() <= 75), "{s}");
        assert!(s.contains("\r\n x"));
        assert_eq!(render(&[], "20261218T000000Z").matches("VEVENT").count(), 0);
    }
}

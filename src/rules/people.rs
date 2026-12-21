//! People: when a catch-up is due, which dates come round, and what to nudge about (ported from the
//! old app's `planner/people.rs`, without gifts). Pure: `today` comes in.

use serde::Serialize;
use time::{util::is_leap_year, Date, Duration, Month};

use super::money::calendar::short_date;

/// A person is "soon" this many days before the catch-up date.
pub const CATCH_UP_SOON_DAYS: i64 = 7;
/// The upcoming list looks this many days ahead.
pub const UPCOMING_DAYS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Due {
    Overdue,
    Soon,
    Ok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum DateKind {
    Birthday,
    Anniversary,
    Remembrance,
    Other,
}

impl DateKind {
    pub fn parse(s: &str) -> Option<DateKind> {
        Some(match s {
            "birthday" => DateKind::Birthday,
            "anniversary" => DateKind::Anniversary,
            "remembrance" => DateKind::Remembrance,
            "other" => DateKind::Other,
            _ => return None,
        })
    }
    fn word(self) -> &'static str {
        match self {
            DateKind::Birthday => "birthday",
            DateKind::Anniversary => "anniversary",
            DateKind::Remembrance => "remembrance day",
            DateKind::Other => "date",
        }
    }
}

/// A person as the rules see them.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonIn {
    pub id: String,
    pub name: String,
    pub every_days: Option<i64>,
    pub last_contact_on: Option<Date>,
    /// The day the person was added: the clock starts here until the first catch-up.
    pub created_on: Date,
    pub archived: bool,
    /// `family`, `close`, `friend`, `work` or `other`.
    pub circle: String,
    pub note: String,
}

impl PersonIn {
    /// The last catch-up (or the day added) plus the cadence. `None` without a cadence.
    pub fn next_due_on(&self) -> Option<Date> {
        self.last_contact_on.unwrap_or(self.created_on).checked_add(Duration::days(self.every_days?))
    }

    /// Overdue once past, soon within a week, else ok. `None` without a cadence.
    pub fn status(&self, today: Date) -> Option<Due> {
        let days = (self.next_due_on()? - today).whole_days();
        Some(if days < 0 {
            Due::Overdue
        } else if days <= CATCH_UP_SOON_DAYS {
            Due::Soon
        } else {
            Due::Ok
        })
    }
}

/// A date that comes round every year.
#[derive(Debug, Clone, PartialEq)]
pub struct DateIn {
    pub date_id: String,
    pub person_id: String,
    pub kind: DateKind,
    pub label: String,
    pub month: u8,
    pub day: u8,
    pub year: Option<i32>,
    pub remind_days: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FollowupIn {
    pub followup_id: String,
    pub person_id: String,
    pub text: String,
    pub due_on: Option<Date>,
    pub done: bool,
}

/// The day in `year`; 29 Feb becomes 28 Feb when the year has no 29th.
fn date_in_year(year: i32, month: u8, day: u8) -> Option<Date> {
    let m = Month::try_from(month).ok()?;
    let day = if month == 2 && day == 29 && !is_leap_year(year) { 28 } else { day };
    Date::from_calendar_date(year, m, day).ok()
}

/// The next time (month, day) comes round on or after `today`.
pub fn next_occurrence(month: u8, day: u8, today: Date) -> Date {
    match date_in_year(today.year(), month, day) {
        Some(d) if d >= today => d,
        _ => date_in_year(today.year() + 1, month, day).unwrap_or(today),
    }
}

/// How old, or how many years, on that occurrence. `None` when the year is not known.
pub fn turns(year: Option<i32>, occurrence: Date) -> Option<i64> {
    year.map(|y| i64::from(occurrence.year() - y))
}

/// Whether (month, day) exists in some year: 29 Feb does, 30 Feb and 31 Apr do not.
pub fn possible_day(month: u8, day: u8) -> bool {
    Month::try_from(month).is_ok_and(|m| day >= 1 && day <= m.length(2000))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PersonRow {
    pub person_id: String,
    pub name: String,
    pub every_days: Option<i64>,
    pub last_contact_on: Option<String>,
    pub next_due_on: Option<String>,
    /// Days until the next catch-up; negative when overdue. `None` without a cadence.
    pub due_in_days: Option<i64>,
    pub status: Option<Due>,
    pub archived: bool,
    /// `family`, `close` (close friends), `friend`, `work` or `other`: the list groups by it.
    pub circle: String,
    pub note: String,
}

/// A date and when it next comes round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DateRow {
    pub date_id: String,
    pub person_id: String,
    pub name: String,
    pub kind: DateKind,
    pub label: String,
    pub month: i64,
    pub day: i64,
    pub year: Option<i64>,
    pub remind_days: i64,
    pub next_on: String,
    pub days_away: i64,
    pub turns: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum NudgeKind {
    Followup,
    CatchUp,
    Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PeopleNudge {
    pub kind: NudgeKind,
    pub person_id: String,
    pub text: String,
}

/// The circles a person can be in, in the order the list shows them.
pub const CIRCLES: &[&str] = &["family", "close", "friend", "work", "other"];
/// How a catch-up can happen.
pub const CATCH_UP_KINDS: &[&str] = &["call", "message", "met", "visit", "meal", "other"];

/// What the push digest counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PeopleCounts {
    pub catch_ups_due: i64,
    pub followups_due: i64,
    pub dates_soon: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PeopleOut {
    pub people: Vec<PersonRow>,
    /// Dates in the next 60 days, soonest first.
    pub upcoming: Vec<DateRow>,
    /// Most pressing first: follow-ups due, catch-ups overdue, dates within their reminder.
    pub nudges: Vec<PeopleNudge>,
    /// The first nudge: Today's one People line.
    pub nudge: Option<PeopleNudge>,
    pub counts: PeopleCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FactRow {
    pub fact_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FollowupRow {
    pub followup_id: String,
    pub text: String,
    pub due_on: Option<String>,
    pub done_on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CatchUpRow {
    pub catch_up_id: String,
    pub on_day: String,
    /// How: `call`, `message`, `met`, `visit`, `meal` or `other`; `None` for a one-tap catch-up.
    pub kind: Option<String>,
    pub cost_paise: Option<i64>,
    pub note: String,
}

/// One person's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PersonOut {
    pub person: PersonRow,
    pub dates: Vec<DateRow>,
    pub facts: Vec<FactRow>,
    pub followups: Vec<FollowupRow>,
    /// The last ten, newest first.
    pub catch_ups: Vec<CatchUpRow>,
}

pub fn person_row(p: &PersonIn, today: Date) -> PersonRow {
    PersonRow {
        person_id: p.id.clone(),
        name: p.name.clone(),
        every_days: p.every_days,
        last_contact_on: p.last_contact_on.map(|d| d.to_string()),
        next_due_on: p.next_due_on().map(|d| d.to_string()),
        due_in_days: p.next_due_on().map(|d| (d - today).whole_days()),
        status: p.status(today),
        archived: p.archived,
        circle: p.circle.clone(),
        note: p.note.clone(),
    }
}

/// A date's next coming-round; `name` is the person's.
pub fn date_row(d: &DateIn, name: &str, today: Date) -> DateRow {
    let on = next_occurrence(d.month, d.day, today);
    DateRow {
        date_id: d.date_id.clone(),
        person_id: d.person_id.clone(),
        name: name.to_string(),
        kind: d.kind,
        label: d.label.clone(),
        month: d.month.into(),
        day: d.day.into(),
        year: d.year.map(Into::into),
        remind_days: d.remind_days,
        next_on: on.to_string(),
        days_away: (on - today).whole_days(),
        turns: turns(d.year, on),
    }
}

/// The list page: everyone, the dates coming up and what to nudge about. Archived people stay in
/// the list (flagged) but are never nudged about.
pub fn people_out(people: &[PersonIn], dates: &[DateIn], followups: &[FollowupIn], today: Date) -> PeopleOut {
    let live = |id: &str| people.iter().find(|p| p.id == id).filter(|p| !p.archived);
    let mut nudges = Vec::new();

    let mut due: Vec<&FollowupIn> = followups.iter().filter(|f| !f.done && f.due_on.is_some_and(|d| d <= today) && live(&f.person_id).is_some()).collect();
    due.sort_by_key(|f| (f.due_on, f.followup_id.clone()));
    let followups_due = due.len() as i64;
    for f in due {
        let p = live(&f.person_id).expect("filtered above");
        nudges.push(PeopleNudge { kind: NudgeKind::Followup, person_id: p.id.clone(), text: format!("Follow up with {}: {}", p.name, f.text) });
    }

    let mut overdue: Vec<&PersonIn> = people.iter().filter(|p| !p.archived && p.status(today) == Some(Due::Overdue)).collect();
    overdue.sort_by_key(|p| (p.next_due_on(), p.id.clone()));
    let catch_ups_due = overdue.len() as i64;
    for p in overdue {
        nudges.push(PeopleNudge { kind: NudgeKind::CatchUp, person_id: p.id.clone(), text: format!("{} is due a catch-up", p.name) });
    }

    let mut upcoming: Vec<(DateRow, &DateIn)> = dates
        .iter()
        .filter_map(|d| {
            let p = people.iter().find(|p| p.id == d.person_id)?;
            Some((date_row(d, &p.name, today), d)).filter(|(r, _)| r.days_away <= UPCOMING_DAYS)
        })
        .collect();
    upcoming.sort_by(|(a, _), (b, _)| (a.days_away, &a.name, &a.date_id).cmp(&(b.days_away, &b.name, &b.date_id)));
    let mut dates_soon = 0;
    for (r, d) in &upcoming {
        if live(&d.person_id).is_some() && r.days_away <= d.remind_days {
            dates_soon += 1;
            let on = next_occurrence(d.month, d.day, today);
            let what = if d.kind == DateKind::Other && !d.label.is_empty() { d.label.clone() } else { d.kind.word().to_string() };
            let years = r.turns.map(|n| format!(" (turns {n})")).unwrap_or_default();
            nudges.push(PeopleNudge { kind: NudgeKind::Date, person_id: d.person_id.clone(), text: format!("{}'s {what} is on {}{years}", r.name, short_date(on)) });
        }
    }

    PeopleOut {
        people: people.iter().map(|p| person_row(p, today)).collect(),
        upcoming: upcoming.into_iter().map(|(r, _)| r).collect(),
        nudge: nudges.first().cloned(),
        nudges,
        counts: PeopleCounts { catch_ups_due, followups_due, dates_soon },
    }
}

#[cfg(test)]
#[path = "people_tests.rs"]
mod tests;

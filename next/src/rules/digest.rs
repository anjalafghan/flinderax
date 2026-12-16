//! The push digests (Stage 4): a morning one about today, an evening one about tomorrow (and, on
//! a week's first day, how last week ended, M18), and a weekly one about people and health. Counts
//! only: never a name or an amount, so a lock screen reveals nothing. Pure.

use time::{Date, Duration};

use crate::rules::{
    health::{self, MarkIn},
    people::{next_occurrence, people_out, DateIn, DateKind, FollowupIn, PersonIn},
    week::{message::end_of_week_push, Verdict},
};

/// When a digest goes out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Morning,
    Evening,
    Weekly,
}

impl Slot {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "morning" => Some(Self::Morning),
            "evening" => Some(Self::Evening),
            "weekly" => Some(Self::Weekly),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Evening => "evening",
            Self::Weekly => "weekly",
        }
    }
}

/// What is on a day, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KindCounts {
    pub bills: usize,
    pub dates: usize,
    pub birthdays: usize,
    /// Other yearly days (anniversaries, remembrances, the rest).
    pub days: usize,
    pub followups: usize,
}

/// Everything a digest counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DigestCounts {
    pub today: KindCounts,
    pub tomorrow: KindCounts,
    /// Urgent money moves (a payment that needs money moved first).
    pub money_moves: usize,
    /// Reserve withdrawals not answered yet.
    pub money_questions: usize,
    pub dates_to_confirm: usize,
    pub texts_to_sort: usize,
    pub food_questions: usize,
    /// Last week's verdict and the run ending with it, on the week's first day only.
    pub week_end: Option<(Verdict, i64)>,
    pub catch_ups_due: usize,
    pub followups_due: usize,
    pub health_due: bool,
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "Today: 2 bills, 1 date." or nothing.
fn day_line(lead: &str, k: &KindCounts) -> Option<String> {
    let parts: Vec<String> = [(k.bills, "bill", "bills"), (k.dates, "date", "dates"), (k.birthdays, "birthday", "birthdays"), (k.days, "special day", "special days"), (k.followups, "follow-up", "follow-ups")]
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, one, many)| count(*n, one, many))
        .collect();
    (!parts.is_empty()).then(|| format!("{lead}: {}.", parts.join(", ")))
}

/// "Needs you: …." from the counts that are not zero, or nothing.
fn needs(parts: &[(usize, &str, &str)]) -> Option<String> {
    let parts: Vec<String> = parts.iter().filter(|(n, ..)| *n > 0).map(|(n, one, many)| count(*n, one, many)).collect();
    (!parts.is_empty()).then(|| format!("Needs you: {}.", parts.join(", ")))
}

const MONEY_MOVES: (&str, &str) = ("money move to make", "money moves to make");

/// The digest's words for `slot`, or `None` when there is nothing to say.
pub fn body(c: &DigestCounts, slot: Slot) -> Option<String> {
    let lines: Vec<String> = match slot {
        Slot::Morning => [
            day_line("Today", &c.today),
            needs(&[
                (c.money_moves, MONEY_MOVES.0, MONEY_MOVES.1),
                (c.money_questions, "money question", "money questions"),
                (c.dates_to_confirm, "date to confirm", "dates to confirm"),
                (c.texts_to_sort, "bank text to sort", "bank texts to sort"),
                (c.food_questions, "food question", "food questions"),
            ]),
        ]
        .into_iter()
        .flatten()
        .collect(),
        Slot::Evening => [c.week_end.map(|(v, run)| end_of_week_push(&v, run)), day_line("Tomorrow", &c.tomorrow), needs(&[(c.money_moves, MONEY_MOVES.0, MONEY_MOVES.1)])]
            .into_iter()
            .flatten()
            .collect(),
        Slot::Weekly => {
            let mut parts = Vec::new();
            if c.catch_ups_due > 0 {
                parts.push(count(c.catch_ups_due, "catch-up due", "catch-ups due"));
            }
            if c.followups_due > 0 {
                parts.push(count(c.followups_due, "follow-up due", "follow-ups due"));
            }
            if c.health_due {
                parts.push("time for your weight and waist".to_string());
            }
            if parts.is_empty() { Vec::new() } else { vec![format!("This week: {}.", parts.join(", "))] }
        }
    };
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// What People and Health add to `c` on `today`: today's and tomorrow's birthdays, other yearly
/// days and follow-ups, the catch-ups and follow-ups due (as People counts them), and whether the
/// weight and waist are due. Archived people and done follow-ups count for nothing. Counts only.
pub fn with_people(mut c: DigestCounts, people: &[PersonIn], dates: &[DateIn], followups: &[FollowupIn], marks: &[MarkIn], today: Date) -> DigestCounts {
    let live = |id: &str| people.iter().any(|p| p.id == id && !p.archived);
    for (day, k) in [(today, &mut c.today), (today + Duration::days(1), &mut c.tomorrow)] {
        for d in dates.iter().filter(|d| live(&d.person_id) && next_occurrence(d.month, d.day, day) == day) {
            if d.kind == DateKind::Birthday {
                k.birthdays += 1;
            } else {
                k.days += 1;
            }
        }
        k.followups += followups.iter().filter(|f| !f.done && f.due_on == Some(day) && live(&f.person_id)).count();
    }
    let counts = people_out(people, dates, followups, today).counts;
    c.catch_ups_due = usize::try_from(counts.catch_ups_due).unwrap_or(0);
    c.followups_due = usize::try_from(counts.followups_due).unwrap_or(0);
    c.health_due = health::due(marks, today).is_some();
    c
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;

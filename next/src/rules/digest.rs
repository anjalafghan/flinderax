//! The push digests (Stage 4): a morning one about today, an evening one about tomorrow (and, on
//! a week's first day, how last week ended, M18), and a weekly one about people and health. Counts
//! only: never a name or an amount, so a lock screen reveals nothing. Pure.

use crate::rules::week::{message::end_of_week_push, Verdict};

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
}

/// What is on a day, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KindCounts {
    pub bills: usize,
    pub dates: usize,
    pub birthdays: usize,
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
    let parts: Vec<String> = [(k.bills, "bill", "bills"), (k.dates, "date", "dates"), (k.birthdays, "birthday", "birthdays"), (k.followups, "follow-up", "follow-ups")]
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

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;

//! The same thing entered twice (ruling 2026-12-22-duplicates): one rule for everything the plan
//! counts, instead of a workaround for each case. A new record that looks like one already here is
//! refused, saying which, unless the person says both are real; pairs already here are listed.
//! Pure: the records are passed in.

use std::collections::BTreeSet;

use super::how::format_inr;

/// What a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    /// A fixed payment. A card's EMI is one too, with [`Record::emi_on`].
    Payment,
    Goal,
    Account,
    Card,
    Income,
    Transaction,
}

/// One record the plan counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub kind: RecordKind,
    pub id: String,
    pub name: String,
    /// A payment's or income's amount, a goal's target.
    pub amount: i64,
    pub day: Option<i64>,
    /// The last digits an account or card goes by.
    pub digits: Option<String>,
    /// The first and last month a payment runs (month index); open ends are `None`.
    pub months: (Option<i32>, Option<i32>),
    /// The card a payment is an EMI on.
    pub emi_on: Option<String>,
}

impl Record {
    pub fn new(kind: RecordKind, id: &str, name: &str, amount: i64) -> Self {
        Record { kind, id: id.into(), name: name.trim().into(), amount, day: None, digits: None, months: (None, None), emi_on: None }
    }

    /// "the EMI “AC” on Main Card, ₹3,815".
    pub fn described(&self) -> String {
        let name = &self.name;
        let amount = format_inr(self.amount);
        match (self.kind, &self.emi_on) {
            (RecordKind::Payment, Some(card)) => format!("the EMI “{name}” on {card}, {amount} a month"),
            (RecordKind::Payment, None) => format!("the fixed payment “{name}”, {amount}"),
            (RecordKind::Goal, _) => format!("the goal “{name}”, {amount}"),
            (RecordKind::Account, _) => format!("the account “{name}”"),
            (RecordKind::Card, _) => format!("the card “{name}”"),
            (RecordKind::Income, _) => format!("the income “{name}”, {amount}"),
            (RecordKind::Transaction, _) => format!("“{name}”, {amount}"),
        }
    }
}

/// Words that say what sort of record it is, not which one.
const FILLER: &[&str] = &["emi", "emis", "payment", "payments", "monthly", "yearly", "my", "the", "for"];

/// The words of a name that tell it from others: lower case, no punctuation, no [`FILLER`].
fn words(name: &str) -> BTreeSet<String> {
    let all: BTreeSet<String> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let telling: BTreeSet<String> = all.iter().filter(|w| !FILLER.contains(&w.as_str())).cloned().collect();
    if telling.is_empty() { all } else { telling }
}

fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    !a.is_empty() && a == b
}

/// One name says all the other does: "Claude" and "Claude subscription".
pub fn like_name(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    !a.is_empty() && !b.is_empty() && (a.is_subset(&b) || b.is_subset(&a))
}

fn digit_groups(d: &Option<String>) -> impl Iterator<Item = &str> {
    d.as_deref().unwrap_or_default().split(|c: char| !c.is_ascii_digit()).filter(|g| g.len() >= 4)
}

/// Whether two payments run in any same month.
fn overlap(a: &Record, b: &Record) -> bool {
    let before = |x: &Record, y: &Record| matches!((x.months.1, y.months.0), (Some(end), Some(start)) if end < start);
    !before(a, b) && !before(b, a)
}

/// Whether two records look like one thing entered twice.
pub fn same_thing(a: &Record, b: &Record) -> bool {
    use RecordKind::*;
    if a.id == b.id {
        return false;
    }
    // The same amount and a name that says as much; or an EMI typed in by hand under another name.
    let alike = || same_name(&a.name, &b.name) || a.amount == b.amount && like_name(&a.name, &b.name);
    match (a.kind, b.kind) {
        (Payment, Payment) => overlap(a, b) && (alike() || a.amount == b.amount && a.emi_on.is_some() != b.emi_on.is_some()),
        // Paid as a fixed payment and saved for as a goal: the money is put aside twice.
        (Goal, Goal) | (Payment, Goal) | (Goal, Payment) => alike(),
        (Account, Account) | (Card, Card) => same_name(&a.name, &b.name) || digit_groups(&a.digits).any(|g| digit_groups(&b.digits).any(|h| g == h)),
        (Income, Income) => same_name(&a.name, &b.name) || a.amount == b.amount && a.day == b.day,
        _ => false,
    }
}

/// The key of a pair, whichever way round.
pub fn pair_key(a: &str, b: &str) -> String {
    if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

/// What `new` clashes with among `all`. `old` is the record as it was before an edit: what it
/// already looked like is not this edit's doing.
pub fn clashes<'a>(new: &Record, old: Option<&Record>, all: &'a [Record], both_real: &BTreeSet<String>) -> Vec<&'a Record> {
    all.iter()
        .filter(|r| same_thing(new, r) && !old.is_some_and(|o| same_thing(o, r)) && !both_real.contains(&pair_key(&new.id, &r.id)))
        .collect()
}

/// Every pair already here that looks like one thing.
pub fn pairs<'a>(all: &'a [Record], both_real: &BTreeSet<String>) -> Vec<(&'a Record, &'a Record)> {
    let mut out = Vec::new();
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            if same_thing(a, b) && !both_real.contains(&pair_key(&a.id, &b.id)) {
                out.push((a, b));
            }
        }
    }
    out
}

/// What a refused save says.
pub fn refusal(existing: &Record) -> String {
    format!("This looks like {}, which is already here. Adding both would count it twice.", existing.described())
}

/// A payment typed by hand beside one that came from the bank (same card, amount and direction, a
/// few days apart): one payment, unless both say who was paid and they differ.
pub fn typed_and_seen(typed: Option<&str>, seen: Option<&str>) -> bool {
    match (typed, seen) {
        (Some(a), Some(b)) => like_name(a, b),
        _ => true,
    }
}

/// Whether a statement line's words name one payment and no other: they hold a full date, as an
/// interest line's period does ("int pd 3745 01 07 2026 to 30 09 2026"). `normalized` is
/// `rules::alerts::normalize` of it.
pub fn names_a_date(normalized: &str) -> bool {
    let w: Vec<&str> = normalized.split(' ').collect();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    w.windows(3).any(|w| digits(w[0], 2) && digits(w[1], 2) && digits(w[2], 4))
}

#[cfg(test)]
#[path = "duplicates_tests.rs"]
mod tests;

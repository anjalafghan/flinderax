//! Health: a weight and a waist every three months, and check-ups. Pure: `today` comes in.
//! Values are tenths (70.5 kg is 705); the web draws the series.

use serde::Serialize;
use time::Date;

use super::money::calendar::{add_months, clamped};

pub const EVERY_MONTHS: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Weight,
    Waist,
    Checkup,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "weight" => Kind::Weight,
            "waist" => Kind::Waist,
            "checkup" => Kind::Checkup,
            _ => return None,
        })
    }
}

/// One reading as the rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkIn {
    pub id: String,
    pub kind: Kind,
    pub on: Date,
    pub value_x10: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Point {
    /// The reading's id, for `POST /api/health/delete`.
    pub mark_id: String,
    #[ts(type = "string")]
    pub on: Date,
    pub value_x10: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct HealthOut {
    /// Oldest first.
    pub weight: Vec<Point>,
    pub waist: Vec<Point>,
    #[ts(type = "string | null")]
    pub last_checkup: Option<Date>,
    pub due: Option<String>,
    /// When the next weight and waist are due; `None` while either has never been taken.
    #[ts(type = "string | null")]
    pub next_due: Option<Date>,
}

/// "70.5" as 705. At most one decimal; no sign.
pub fn tenths(text: &str) -> Option<i64> {
    let t = text.trim();
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 5 || !digits(whole) || frac.len() > 1 || !digits(frac) || (t.contains('.') && frac.is_empty()) {
        return None;
    }
    Some(whole.parse::<i64>().ok()? * 10 + frac.parse::<i64>().unwrap_or(0))
}

fn series(readings: &[MarkIn], kind: Kind) -> Vec<Point> {
    let mut points: Vec<Point> = readings.iter().filter(|m| m.kind == kind).filter_map(|m| Some(Point { mark_id: m.id.clone(), on: m.on, value_x10: m.value_x10? })).collect();
    points.sort_by_key(|p| p.on);
    points
}

/// The latest reading's day plus three months, clamped to the month's length.
fn due_on(points: &[Point]) -> Option<Date> {
    let last = points.last()?.on;
    let (y, m) = add_months(last.year(), last.month(), EVERY_MONTHS);
    Some(clamped(y, m, last.day()))
}

pub fn next_due(readings: &[MarkIn]) -> Option<Date> {
    due_on(&series(readings, Kind::Weight)).zip(due_on(&series(readings, Kind::Waist))).map(|(a, b)| a.min(b))
}

/// The nudge, when weight or waist has no reading or its latest is three months old.
pub fn due(readings: &[MarkIn], today: Date) -> Option<String> {
    let (weight, waist) = (series(readings, Kind::Weight), series(readings, Kind::Waist));
    if weight.is_empty() && waist.is_empty() {
        return Some("Add your weight and waist to start".into());
    }
    let late = |p: &[Point]| due_on(p).is_none_or(|d| d <= today);
    (late(&weight) || late(&waist)).then(|| "Time for this quarter's weight and waist".into())
}

pub fn health_out(readings: &[MarkIn], today: Date) -> HealthOut {
    HealthOut {
        weight: series(readings, Kind::Weight),
        waist: series(readings, Kind::Waist),
        last_checkup: readings.iter().filter(|m| m.kind == Kind::Checkup).map(|m| m.on).max(),
        due: due(readings, today),
        next_due: next_due(readings),
    }
}

#[cfg(test)]
#[path = "health_tests.rs"]
mod tests;

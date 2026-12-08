//! Discipline: things you do every week, the rewards you promise yourself for keeping them, and a
//! fund of their own set aside from savings. Pure: the rows and `today` in, the weeks and states out.
//!
//! The rules:
//! 1. A discipline asks for `per_week` days a week (the gym 4, reading 7). A week is *kept* when it
//!    was done on that many days, or when it was let off (a skip).
//! 2. One skip a calendar month for each discipline (the month the week starts in), for the week
//!    you are in or the one before, and only for a week not already kept. Being ill or away should
//!    not undo two months of work; a skip is how it doesn't.
//! 3. Weeks count from the week a discipline was added. This week counts once it is kept; until
//!    then it is in progress and breaks nothing.
//! 4. A reward unlocks after `weeks_target` kept weeks of its discipline, counted from the week it
//!    was set (not in a row: a missed week delays it, it doesn't reset it). A reward with no
//!    discipline counts *full weeks*: weeks in which every discipline you had then was kept.
//! 5. A reward's cost, if it has one, comes out of the discipline fund, which is paid into once a
//!    month from savings.

use serde::Serialize;
use time::{Date, Duration};

use super::dates::month_key_of;

/// Most disciplines kept going at once: a few done well beats many half done.
pub const MAX_ACTIVE: i64 = 8;
/// Longest a reward can ask for: two years of weeks.
pub const MAX_WEEKS_TARGET: i64 = 104;

/// Weekday number with Sunday as 0, the same as `user_settings.week_start`.
fn weekday_num(d: Date) -> i64 {
    i64::from(d.weekday().number_days_from_sunday())
}

/// The first day of the week `d` falls in, for weeks starting on `week_start` (0 = Sunday).
pub fn week_start_of(d: Date, week_start: i64) -> Date {
    d - Duration::days((weekday_num(d) - week_start).rem_euclid(7))
}

/// One discipline's rows.
#[derive(Debug, Clone)]
pub struct DisciplineIn {
    pub per_week: i64,
    pub started_on: Date,
    /// Days it was done, any order.
    pub checks: Vec<Date>,
    /// First days of the weeks let off.
    pub skips: Vec<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Week {
    pub start: Date,
    /// Days done this week.
    pub done: i64,
    pub skipped: bool,
    pub kept: bool,
}

/// Every week from the one it started in to the one `today` is in, oldest first.
pub fn weeks(d: &DisciplineIn, today: Date, week_start: i64) -> Vec<Week> {
    let first = week_start_of(d.started_on, week_start);
    let last = week_start_of(today, week_start);
    let mut out = Vec::new();
    let mut w = first;
    while w <= last {
        let end = w + Duration::days(7);
        let done = d.checks.iter().filter(|c| **c >= w && **c < end).count() as i64;
        let skipped = d.skips.contains(&w);
        out.push(Week { start: w, done, skipped, kept: skipped || done >= d.per_week });
        w = end;
    }
    out
}

/// Kept weeks in a row, ending with the latest kept week. This week, while not yet kept, is in
/// progress and neither counts nor breaks the run.
pub fn run(weeks: &[Week]) -> i64 {
    let mut ws = weeks;
    if let Some((last, rest)) = ws.split_last()
        && !last.kept
    {
        ws = rest;
    }
    ws.iter().rev().take_while(|w| w.kept).count() as i64
}

/// Kept weeks starting on or after `from_week`.
pub fn kept_since(weeks: &[Week], from_week: Date) -> i64 {
    weeks.iter().filter(|w| w.start >= from_week && w.kept).count() as i64
}

/// Why a week can't be let off, or `None` when it can.
pub fn skip_refusal(d: &DisciplineIn, week: Date, today: Date, week_start: i64) -> Option<&'static str> {
    let this = week_start_of(today, week_start);
    if week_start_of(week, week_start) != week {
        return Some("That isn't the first day of a week.");
    }
    if week != this && week != this - Duration::days(7) {
        return Some("Only this week or last week can be let off.");
    }
    if week < week_start_of(d.started_on, week_start) {
        return Some("That week is before you started.");
    }
    if d.skips.contains(&week) {
        return Some("That week is already let off.");
    }
    let end = week + Duration::days(7);
    if d.checks.iter().filter(|c| **c >= week && **c < end).count() as i64 >= d.per_week {
        return Some("That week is already kept.");
    }
    let month = month_key_of(week);
    if d.skips.iter().any(|s| month_key_of(*s) == month) {
        return Some("You've let one week off this month already.");
    }
    None
}

/// Whether a week can still be let off (the same rules as `skip_refusal`).
pub fn can_skip(d: &DisciplineIn, week: Date, today: Date, week_start: i64) -> bool {
    skip_refusal(d, week, today, week_start).is_none()
}

/// Why a day can't be ticked or unticked, or `None` when it can: this week or last, not in the
/// future, not before it started.
pub fn check_refusal(started_on: Date, day: Date, today: Date, week_start: i64) -> Option<&'static str> {
    if day > today {
        return Some("That day hasn't happened yet.");
    }
    if day < week_start_of(today, week_start) - Duration::days(7) {
        return Some("Only this week and last week can be changed.");
    }
    if day < started_on {
        return Some("That's before you started this one.");
    }
    None
}

/// Full weeks from `from_week` to this week: weeks in which every discipline you had then (started
/// on or before the week's last day) was kept. A week with none counts for nothing. This week only
/// counts once it is full.
pub fn full_weeks_since(all: &[Vec<Week>], from_week: Date, today: Date, week_start: i64) -> i64 {
    let last = week_start_of(today, week_start);
    let mut n = 0;
    let mut w = from_week;
    while w <= last {
        let mut any = false;
        let mut all_kept = true;
        for weeks in all {
            if let Some(wk) = weeks.iter().find(|x| x.start == w) {
                any = true;
                all_kept &= wk.kept;
            }
        }
        if any && all_kept {
            n += 1;
        }
        w += Duration::days(7);
    }
    n
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardState {
    Locked,
    Earned,
    Claimed,
}

pub fn reward_state(progress: i64, target: i64, claimed: bool) -> RewardState {
    if claimed {
        RewardState::Claimed
    } else if progress >= target {
        RewardState::Earned
    } else {
        RewardState::Locked
    }
}

/// The months to pay into the fund now: from `since` to this month, those not yet paid, oldest
/// first. Months are 'YYYY-MM'.
pub fn months_due(since: &str, today: Date, paid: &[String]) -> Vec<String> {
    let Some(mut d) = super::dates::parse_ymd(&format!("{since}-01")) else { return Vec::new() };
    let this = month_key_of(today);
    let mut out = Vec::new();
    // Bounded: a fund can't have been running for more than a hundred years.
    for _ in 0..1200 {
        let key = month_key_of(d);
        if key > this {
            break;
        }
        if !paid.contains(&key) {
            out.push(key);
        }
        // The first of the next month.
        d = (d + Duration::days(32)).replace_day(1).unwrap_or(d);
    }
    out
}

/// What the fund holds: all it was paid, less what rewards took.
pub fn balance(paid_in: i64, spent: i64) -> i64 {
    paid_in.saturating_sub(spent).max(0)
}

/// The longest run of kept weeks. This week, while not yet kept, is left out (it is in progress).
pub fn best_run(weeks: &[Week]) -> i64 {
    let mut best = 0;
    let mut cur = 0;
    let last = weeks.len().saturating_sub(1);
    for (i, w) in weeks.iter().enumerate() {
        if w.kept {
            cur += 1;
            best = best.max(cur);
        } else if i != last {
            cur = 0;
        }
    }
    best
}

/// Stars: one for each week kept by doing it. A let-off week keeps a run going but earns none.
pub fn stars(weeks: &[Week], per_week: i64) -> i64 {
    weeks.iter().filter(|w| w.done >= per_week).count() as i64
}

/// Let-offs still free this month (0 or 1): one a calendar month, by the month the week starts in.
pub fn skips_left(d: &DisciplineIn, today: Date, week_start: i64) -> i64 {
    let month = month_key_of(week_start_of(today, week_start));
    i64::from(!d.skips.iter().any(|s| month_key_of(*s) == month))
}

/// What an abstain discipline watches: merchant words (any case) and, or, a category.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    pub words: Vec<String>,
    pub category: Option<String>,
}

impl Watch {
    /// "Swiggy, zomato " -> ["swiggy", "zomato"].
    pub fn parse(words: &str, category: Option<&str>) -> Watch {
        Watch {
            words: words.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect(),
            category: category.map(str::trim).filter(|c| !c.is_empty()).map(str::to_lowercase),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.category.is_none()
    }

    /// Whether a debit breaks it.
    pub fn hits(&self, merchant: Option<&str>, category: &str) -> bool {
        let m = merchant.unwrap_or("").to_lowercase();
        self.words.iter().any(|w| m.contains(w.as_str())) || self.category.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(category))
    }
}

/// The clean days of an abstain discipline: every day from it starting until yesterday with no
/// debit that breaks it. Today only counts once it is over, since a debit can still come in.
pub fn clean_days(started_on: Date, today: Date, broken: &[Date]) -> Vec<Date> {
    let mut out = Vec::new();
    let mut d = started_on;
    while d < today {
        if !broken.contains(&d) {
            out.push(d);
        }
        d += Duration::days(1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    // Weeks start on Monday (1). 2026-12-07 is a Monday.
    const MON: i64 = 1;

    fn gym(checks: &[Date], skips: &[Date]) -> DisciplineIn {
        DisciplineIn { per_week: 3, started_on: date!(2026 - 11 - 18), checks: checks.to_vec(), skips: skips.to_vec() }
    }

    #[test]
    fn weeks_start_where_the_setting_says() {
        assert_eq!(week_start_of(date!(2026 - 12 - 09), MON), date!(2026 - 12 - 07));
        assert_eq!(week_start_of(date!(2026 - 12 - 07), MON), date!(2026 - 12 - 07));
        assert_eq!(week_start_of(date!(2026 - 12 - 09), 0), date!(2026 - 12 - 06));
    }

    #[test]
    fn a_week_is_kept_by_enough_days_or_a_skip() {
        let d = gym(
            &[date!(2026 - 11 - 18), date!(2026 - 11 - 19), date!(2026 - 11 - 20), date!(2026 - 11 - 24)],
            &[date!(2026 - 11 - 30)],
        );
        let ws = weeks(&d, date!(2026 - 12 - 09), MON);
        assert_eq!(ws.len(), 4);
        assert_eq!(ws.iter().map(|w| (w.done, w.kept)).collect::<Vec<_>>(), vec![(3, true), (1, false), (0, true), (0, false)]);
        // This week is in progress: it doesn't break the run of one (the skipped week).
        assert_eq!(run(&ws), 1);
        assert_eq!(kept_since(&ws, date!(2026 - 11 - 16)), 2);
        assert_eq!(kept_since(&ws, date!(2026 - 11 - 23)), 1);
    }

    #[test]
    fn this_week_counts_once_kept() {
        let d = DisciplineIn { per_week: 1, started_on: date!(2026 - 12 - 01), checks: vec![date!(2026 - 12 - 02), date!(2026 - 12 - 08)], skips: vec![] };
        let ws = weeks(&d, date!(2026 - 12 - 09), MON);
        assert_eq!(run(&ws), 2);
    }

    #[test]
    fn one_skip_a_month_for_this_week_or_last() {
        let today = date!(2026 - 12 - 09);
        let d = gym(&[], &[]);
        assert!(can_skip(&d, date!(2026 - 12 - 07), today, MON));
        assert!(can_skip(&d, date!(2026 - 11 - 30), today, MON));
        assert_eq!(skip_refusal(&d, date!(2026 - 11 - 23), today, MON), Some("Only this week or last week can be let off."));
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 08), today, MON), Some("That isn't the first day of a week."));
        // A week starting in November used November's skip; December's is still free.
        let d = gym(&[], &[date!(2026 - 11 - 30)]);
        assert!(can_skip(&d, date!(2026 - 12 - 07), today, MON));
        let d = gym(&[], &[date!(2026 - 12 - 07)]);
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 07), today, MON), Some("That week is already let off."));
        // A kept week needs no skip.
        let d = gym(&[date!(2026 - 12 - 07), date!(2026 - 12 - 08), date!(2026 - 12 - 09)], &[]);
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 07), today, MON), Some("That week is already kept."));
    }

    #[test]
    fn ticks_only_this_week_and_last() {
        let today = date!(2026 - 12 - 09);
        let start = date!(2026 - 11 - 18);
        assert_eq!(check_refusal(start, date!(2026 - 12 - 09), today, MON), None);
        assert_eq!(check_refusal(start, date!(2026 - 11 - 30), today, MON), None);
        assert_eq!(check_refusal(start, date!(2026 - 11 - 29), today, MON), Some("Only this week and last week can be changed."));
        assert_eq!(check_refusal(start, date!(2026 - 12 - 10), today, MON), Some("That day hasn't happened yet."));
        assert_eq!(check_refusal(date!(2026 - 12 - 08), date!(2026 - 12 - 07), today, MON), Some("That's before you started this one."));
    }

    #[test]
    fn full_weeks_need_every_discipline_you_had_then() {
        let today = date!(2026 - 12 - 09);
        let a = DisciplineIn { per_week: 1, started_on: date!(2026 - 11 - 23), checks: vec![date!(2026 - 11 - 24), date!(2026 - 12 - 01), date!(2026 - 12 - 08)], skips: vec![] };
        // Added the week of 30 Nov and missed that week; kept this one.
        let b = DisciplineIn { per_week: 1, started_on: date!(2026 - 11 - 30), checks: vec![date!(2026 - 12 - 07)], skips: vec![] };
        let all = vec![weeks(&a, today, MON), weeks(&b, today, MON)];
        // 23 Nov: only a, kept. 30 Nov: b missed. 7 Dec: both kept.
        assert_eq!(full_weeks_since(&all, date!(2026 - 11 - 23), today, MON), 2);
        assert_eq!(full_weeks_since(&all, date!(2026 - 11 - 30), today, MON), 1);
        assert_eq!(full_weeks_since(&[], date!(2026 - 11 - 30), today, MON), 0);
    }

    #[test]
    fn rewards_unlock_and_stay_claimed() {
        assert_eq!(reward_state(3, 4, false), RewardState::Locked);
        assert_eq!(reward_state(4, 4, false), RewardState::Earned);
        assert_eq!(reward_state(1, 4, true), RewardState::Claimed);
    }

    #[test]
    fn the_fund_pays_each_month_once() {
        let today = date!(2026 - 12 - 09);
        assert_eq!(months_due("2026-10", today, &[]), vec!["2026-10", "2026-11", "2026-12"]);
        assert_eq!(months_due("2026-10", today, &["2026-10".into(), "2026-11".into()]), vec!["2026-12"]);
        assert!(months_due("2027-01", today, &[]).is_empty());
        assert!(months_due("nonsense", today, &[]).is_empty());
        assert_eq!(balance(300_000, 120_000), 180_000);
        assert_eq!(balance(100, 500), 0);
    }

    #[test]
    fn the_best_run_and_stars() {
        let k = |kept: bool, done: i64, skipped: bool| Week { start: date!(2026 - 11 - 02), done, skipped, kept };
        let ws = vec![k(true, 3, false), k(true, 0, true), k(false, 1, false), k(true, 3, false), k(false, 0, false)];
        // The last week is in progress: the run of one before it stands.
        assert_eq!(best_run(&ws), 2);
        assert_eq!(stars(&ws, 3), 2, "a let-off week earns no star");
        assert_eq!(best_run(&[]), 0);
    }

    #[test]
    fn one_let_off_left_until_used_this_month() {
        let today = date!(2026 - 12 - 09);
        assert_eq!(skips_left(&gym(&[], &[]), today, MON), 1);
        assert_eq!(skips_left(&gym(&[], &[date!(2026 - 11 - 30)]), today, MON), 1);
        assert_eq!(skips_left(&gym(&[], &[date!(2026 - 12 - 07)]), today, MON), 0);
    }

    #[test]
    fn abstain_days_come_from_the_bank_feed() {
        let w = Watch::parse(" Swiggy, ZOMATO ,", None);
        assert!(w.hits(Some("CREDPAYSWIGGY1"), "food"));
        assert!(w.hits(Some("Zomato Media Private"), "uncategorized"));
        assert!(!w.hits(Some("Blue Tokai"), "food"));
        assert!(!w.hits(None, "food"));
        let shop = Watch::parse("", Some("Shopping"));
        assert!(shop.hits(Some("Amazon"), "shopping"));
        assert!(Watch::parse(" , ", Some(" ")).is_empty());

        let today = date!(2026 - 12 - 09);
        let days = clean_days(date!(2026 - 12 - 05), today, &[date!(2026 - 12 - 06)]);
        assert_eq!(days, vec![date!(2026 - 12 - 05), date!(2026 - 12 - 07), date!(2026 - 12 - 08)], "today isn't over yet");
    }
}

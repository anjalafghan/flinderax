//! Discipline: things you do every week, the rewards you promise yourself for keeping them, and a
//! fund of their own set aside from savings. Pure: the rows and `today` in, the weeks and states out.
//!
//! The rules:
//! 1. A discipline asks for `per_week` days a week (the gym 4, reading 7). A week is *kept* when it
//!    was done on that many days, or when it was let off (a skip).
//! 2. One skip a calendar month for each discipline (the month the week starts in), for the week
//!    you are in or the one before, and only for a week not already kept. Being ill or away should
//!    not undo two months of work; a skip is how it doesn't.
//! 3. Weeks count from the week a discipline was added. That first week asks only for the days
//!    left in it (added on a Friday, a 5-a-week one needs the 3 days to Sunday), so starting
//!    mid-week never costs a week. This week counts once it is kept; until then it is in progress
//!    and breaks nothing.
//! 4. A reward unlocks after `weeks_target` kept weeks of its discipline, counted from the week it
//!    was set (not in a row: a missed week delays it, it doesn't reset it). A reward with no
//!    discipline counts *full weeks*: weeks in which every discipline you had then was kept.
//! 5. A reward's cost, if it has one, comes out of the discipline fund, which is paid into once a
//!    month from savings.

use serde::Serialize;
use time::{Date, Duration};

pub use super::dates::week_start_of;
use super::dates::{month_key_of, month_key_of_index};
use super::{month_index, parse_year_month};

/// Most disciplines kept going at once: a few done well beats many half done.
pub const MAX_ACTIVE: i64 = 8;
/// Longest a reward can ask for: two years of weeks.
pub const MAX_WEEKS_TARGET: i64 = 104;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Week {
    pub start: Date,
    /// Days done this week.
    pub done: i64,
    /// Days it asks for: `per_week`, or fewer in the week it started (only the days left in it).
    pub need: i64,
    pub skipped: bool,
    pub kept: bool,
}

/// Days done in the week starting `w`.
fn done_in(d: &DisciplineIn, w: Date) -> i64 {
    let end = w + Duration::days(7);
    d.checks.iter().filter(|c| **c >= w && **c < end).count() as i64
}

/// Days the week starting `w` asks for: `per_week`, but in the week it started no more than the
/// days left from its first day.
fn need_in(d: &DisciplineIn, w: Date) -> i64 {
    let left = (w + Duration::days(7) - d.started_on).whole_days();
    d.per_week.min(left.max(1))
}

/// Every week from the one it started in to the one `today` is in, oldest first.
pub fn weeks(d: &DisciplineIn, today: Date, week_start: i64) -> Vec<Week> {
    let first = week_start_of(d.started_on, week_start);
    let last = week_start_of(today, week_start);
    let mut out = Vec::new();
    let mut w = first;
    while w <= last {
        let (done, need) = (done_in(d, w), need_in(d, w));
        let skipped = d.skips.contains(&w);
        out.push(Week { start: w, done, need, skipped, kept: skipped || done >= need });
        w += Duration::days(7);
    }
    out
}

/// Whether `week` is the week `today` is in or the one before: the only ones that can change.
pub fn is_recent_week(week: Date, today: Date, week_start: i64) -> bool {
    let this = week_start_of(today, week_start);
    week == this || week == this - Duration::days(7)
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
    if week_start_of(week, week_start) != week {
        return Some("That isn't the first day of a week.");
    }
    if !is_recent_week(week, today, week_start) {
        return Some("Only this week or last week can be let off.");
    }
    if week < week_start_of(d.started_on, week_start) {
        return Some("That week is before you started.");
    }
    if d.skips.contains(&week) {
        return Some("That week is already let off.");
    }
    if done_in(d, week) >= need_in(d, week) {
        return Some("That week is already kept.");
    }
    let month = month_key_of(week);
    if d.skips.iter().any(|s| month_key_of(*s) == month) {
        return Some("You've let one week off this month already.");
    }
    None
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

/// Full weeks, from the first week any discipline started to this one: a week is kept when every
/// discipline you had then was kept. Feed it to `run` and `kept_since` like one discipline's weeks.
pub fn full_weeks(all: &[&[Week]], today: Date, week_start: i64) -> Vec<Week> {
    let Some(first) = all.iter().filter_map(|ws| ws.first().map(|w| w.start)).min() else { return Vec::new() };
    let last = week_start_of(today, week_start);
    // Each discipline's weeks run on from its first one, so a week's place is its offset from that.
    let at = |ws: &[Week], w: Date| ws.first().and_then(|f| ws.get(usize::try_from((w - f.start).whole_weeks()).ok()?)).copied();
    let mut out = Vec::new();
    let mut w = first;
    while w <= last {
        let here: Vec<Week> = all.iter().filter_map(|ws| at(ws, w)).collect();
        out.push(Week { start: w, done: 0, need: 0, skipped: false, kept: !here.is_empty() && here.iter().all(|x| x.kept) });
        w += Duration::days(7);
    }
    out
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
    let Some(from) = parse_year_month(since) else { return Vec::new() };
    (from..=month_index(today)).map(month_key_of_index).filter(|m| !paid.contains(m)).collect()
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
pub fn stars(weeks: &[Week]) -> i64 {
    weeks.iter().filter(|w| w.need > 0 && w.done >= w.need).count() as i64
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

/// A bank debit, as an abstain discipline reads it.
pub struct Debit {
    pub day: Date,
    pub merchant: Option<String>,
    pub category: String,
}

/// An abstain discipline's clean days, and whether today is clean so far. A day is clean when it is
/// over with no debit the discipline watches for; today only counts once it is over, since a debit
/// can still come in.
pub fn abstain_days(watch: &Watch, started_on: Date, today: Date, debits: &[Debit]) -> (Vec<Date>, bool) {
    let broken: Vec<Date> = debits.iter().filter(|d| watch.hits(d.merchant.as_deref(), &d.category)).map(|d| d.day).collect();
    let mut clean = Vec::new();
    let mut d = started_on;
    while d < today {
        if !broken.contains(&d) {
            clean.push(d);
        }
        d += Duration::days(1);
    }
    (clean, !broken.contains(&today))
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
    fn the_first_week_asks_only_for_the_days_left() {
        // Started on Wednesday 9 Dec: 5 days to Sunday.
        let daily = DisciplineIn { per_week: 7, started_on: date!(2026 - 12 - 09), checks: vec![], skips: vec![] };
        let gym = DisciplineIn { per_week: 4, ..daily.clone() };
        let today = date!(2026 - 12 - 16);
        let (wd, wg) = (weeks(&daily, today, MON), weeks(&gym, today, MON));
        assert_eq!((wd[0].need, wd[1].need), (5, 7));
        assert_eq!((wg[0].need, wg[1].need), (4, 4));
        // Added on the Sunday: one day is enough.
        let late = DisciplineIn { per_week: 4, started_on: date!(2026 - 12 - 13), checks: vec![date!(2026 - 12 - 13)], skips: vec![] };
        let w = weeks(&late, today, MON);
        assert!(w[0].kept && w[0].need == 1);
        assert_eq!(stars(&w), 1);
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
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 07), today, MON), None);
        assert_eq!(skip_refusal(&d, date!(2026 - 11 - 30), today, MON), None);
        assert_eq!(skip_refusal(&d, date!(2026 - 11 - 23), today, MON), Some("Only this week or last week can be let off."));
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 08), today, MON), Some("That isn't the first day of a week."));
        // A week starting in November used November's skip; December's is still free.
        let d = gym(&[], &[date!(2026 - 11 - 30)]);
        assert_eq!(skip_refusal(&d, date!(2026 - 12 - 07), today, MON), None);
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
        let (wa, wb) = (weeks(&a, today, MON), weeks(&b, today, MON));
        let full = full_weeks(&[&wa, &wb], today, MON);
        // 23 Nov: only a, kept. 30 Nov: b missed. 7 Dec: both kept.
        assert_eq!(full.iter().map(|w| w.kept).collect::<Vec<_>>(), vec![true, false, true]);
        assert_eq!(kept_since(&full, date!(2026 - 11 - 23)), 2);
        assert_eq!(kept_since(&full, date!(2026 - 11 - 30)), 1);
        assert_eq!(run(&full), 1);
        assert!(full_weeks(&[], today, MON).is_empty());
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
        assert_eq!(months_due("2025-11", date!(2026 - 02 - 01), &[]), vec!["2025-11", "2025-12", "2026-01", "2026-02"]);
    }

    #[test]
    fn the_best_run_and_stars() {
        let k = |kept: bool, done: i64, skipped: bool| Week { start: date!(2026 - 11 - 02), done, need: 3, skipped, kept };
        let ws = vec![k(true, 3, false), k(true, 0, true), k(false, 1, false), k(true, 3, false), k(false, 0, false)];
        // The last week is in progress: the run of one before it stands.
        assert_eq!(best_run(&ws), 2);
        assert_eq!(stars(&ws), 2, "a let-off week earns no star");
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
        let debit = |day, merchant: &str| Debit { day, merchant: Some(merchant.into()), category: "food".into() };
        let debits = [debit(date!(2026 - 12 - 06), "Swiggy"), debit(date!(2026 - 12 - 07), "Blue Tokai")];
        let (days, today_clean) = abstain_days(&w, date!(2026 - 12 - 05), today, &debits);
        assert_eq!(days, vec![date!(2026 - 12 - 05), date!(2026 - 12 - 07), date!(2026 - 12 - 08)], "today isn't over yet");
        assert!(today_clean);
        let (_, today_clean) = abstain_days(&w, date!(2026 - 12 - 05), today, &[debit(today, "zomato")]);
        assert!(!today_clean);
    }
}

//! Local-time planning only. Never infer an achievement from a scheduled slot.
use super::dates::parse_ymd;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, ts_rs::TS, sqlx::FromRow)]
pub struct HabitHours {
    pub weekdays: i64,
    pub office: i64,
    pub start_min: i64,
    pub end_min: i64,
    pub commute: i64,
}

#[derive(Serialize, Deserialize, ts_rs::TS, sqlx::FromRow, Default)]
pub struct HabitSchedule {
    pub preferred: i64,
    pub at_min: i64,
    pub minutes: i64,
    pub minimum: String,
}

#[derive(Serialize, ts_rs::TS, sqlx::FromRow)]
pub struct HabitChoice {
    pub day: String,
    pub kind: String,
    pub destination: Option<String>,
}

#[derive(Serialize, ts_rs::TS, sqlx::FromRow)]
pub struct HabitHistory {
    pub name: String,
    pub target: i64,
    pub paused: bool,
    #[sqlx(skip)]
    pub days: Vec<String>,
}

#[derive(Serialize, ts_rs::TS, sqlx::FromRow)]
pub struct PersonalHabit {
    pub habit_id: String,
    pub name: String,
    pub target: i64,
    pub from_dates: bool,
    pub paused: bool,
    #[sqlx(flatten)]
    pub schedule: HabitSchedule,
    #[sqlx(skip)]
    pub days: Vec<String>,
    #[sqlx(skip)]
    pub manual: Vec<String>,
    #[sqlx(skip)]
    pub choices: Vec<HabitChoice>,
    #[sqlx(skip)]
    pub previous: Option<HabitHistory>,
    #[sqlx(skip)]
    pub due: bool,
    #[sqlx(skip)]
    pub conflict: Option<String>,
    #[sqlx(skip)]
    pub alternatives: Vec<String>,
}

#[derive(Serialize, ts_rs::TS)]
pub struct HabitBoard {
    pub today: String,
    pub week: Vec<String>,
    pub habits: Vec<PersonalHabit>,
    pub outings: Vec<HabitOuting>,
    pub hours: Option<HabitHours>,
    pub low_energy: bool,
}

/// The only date facts the planner uses. A plan can block a time but never counts as done.
#[derive(sqlx::FromRow, Serialize, ts_rs::TS)]
pub struct HabitOuting {
    pub id: i64,
    pub day: String,
    pub title: String,
    pub confirmed: bool,
    pub at_min: i64,
    pub minutes: i64,
    /// Someone gave it a time. Without one, `at_min` is only when it was put in, so it blocks nothing.
    #[serde(skip)]
    #[ts(skip)]
    pub timed: bool,
    #[serde(skip)]
    #[ts(skip)]
    pub duration: String,
    #[sqlx(skip)]
    pub linked: Vec<String>,
}

fn bit(day: &str) -> i64 {
    1 << parse_ymd(day)
        .expect("server calendar")
        .weekday()
        .number_days_from_sunday()
}

fn due(h: &PersonalHabit, day: &str) -> bool {
    !h.paused
        && !h.from_dates
        && !h.days.iter().any(|d| d == day)
        && !h.choices.iter().any(|c| c.day == day)
        && (h.schedule.preferred & bit(day) != 0
            || h.choices
                .iter()
                .any(|c| c.destination.as_deref() == Some(day)))
}

fn conflict(board: &HabitBoard, h: &PersonalHabit, day: &str) -> Option<&'static str> {
    let s = &h.schedule;
    let overlaps = |start: i64, end: i64| s.at_min < end && start < s.at_min + s.minutes;
    if let Some(work) = &board.hours {
        let commute = if work.office & bit(day) != 0 {
            work.commute
        } else {
            0
        };
        if work.weekdays & bit(day) != 0
            && overlaps(work.start_min - commute, work.end_min + commute)
        {
            return Some(if commute > 0 {
                "work or travel"
            } else {
                "work"
            });
        }
    }
    let date = parse_ymd(day)?;
    for o in board.outings.iter().filter(|o| o.timed) {
        let Some(d) = parse_ymd(&o.day) else { continue };
        let from = (d - date).whole_days() * 1440 + o.at_min;
        if overlaps(from, from.saturating_add(o.minutes)) {
            return Some("a date");
        }
    }
    if board.habits.iter().any(|other| {
        other.habit_id != h.habit_id
            && due(other, day)
            && overlaps(
                other.schedule.at_min,
                other.schedule.at_min + other.schedule.minutes,
            )
    }) {
        return Some("another habit");
    }
    None
}

pub fn suggest(board: &mut HabitBoard) {
    for i in 0..board.habits.len() {
        let h = &board.habits[i];
        if !due(h, &board.today) {
            continue;
        }
        let why = conflict(board, h, &board.today).map(str::to_owned);
        let options = board
            .week
            .iter()
            .filter(|d| **d > board.today && !due(h, d) && conflict(board, h, d).is_none())
            .cloned()
            .collect();
        let h = &mut board.habits[i];
        h.due = true;
        h.conflict = why;
        h.alternatives = options;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn habit(id: &str, preferred: i64, at_min: i64) -> PersonalHabit {
        PersonalHabit {
            habit_id: id.into(), name: id.into(), target: 3, from_dates: false, paused: false,
            schedule: HabitSchedule { preferred, at_min, minutes: 30, minimum: String::new() },
            days: vec![], manual: vec![], choices: vec![], previous: None, due: false, conflict: None, alternatives: vec![],
        }
    }

    /// The week of Monday 28 December 2026, seen from its Wednesday.
    fn board(habits: Vec<PersonalHabit>) -> HabitBoard {
        let week = ["2026-12-28", "2026-12-29", "2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02", "2027-01-03"];
        HabitBoard { today: "2026-12-30".into(), week: week.map(String::from).into(), habits, outings: vec![], hours: None, low_energy: false }
    }

    fn outing(day: &str, at_min: i64, minutes: i64) -> HabitOuting {
        HabitOuting { id: 1, day: day.into(), title: String::new(), confirmed: false, at_min, minutes, timed: true, duration: String::new(), linked: vec![] }
    }

    fn planned(mut b: HabitBoard) -> HabitBoard {
        suggest(&mut b);
        b
    }

    const WED: i64 = 8;

    #[test]
    fn back_to_back_is_not_a_clash_and_one_shared_minute_is() {
        for (start, clash) in [(1230, None), (1229, Some("a date")), (1080, None), (1081, Some("a date"))] {
            let mut b = board(vec![habit("read", WED, 1200)]);
            b.outings = vec![outing("2026-12-30", start, 120)];
            assert_eq!(planned(b).habits[0].conflict.as_deref(), clash, "a date from {start}");
        }
    }

    #[test]
    fn a_weekend_away_over_new_year_takes_every_day_it_covers() {
        let mut b = board(vec![habit("read", WED, 1200)]);
        b.outings = vec![outing("2026-12-31", 600, 2 * 1440)];
        assert_eq!(planned(b).habits[0].alternatives, ["2027-01-02", "2027-01-03"]);
    }

    #[test]
    fn a_moved_habit_holds_its_new_day_until_it_is_paused() {
        let mut moved = habit("run", 0, 1200);
        moved.choices = vec![HabitChoice { day: "2026-12-29".into(), kind: "move".into(), destination: Some("2027-01-01".into()) }];
        let mut b = board(vec![habit("read", WED, 1200), moved]);
        suggest(&mut b);
        assert_eq!(b.habits[0].alternatives, ["2026-12-31", "2027-01-02", "2027-01-03"]);
        b.habits[1].paused = true;
        assert_eq!(planned(b).habits[0].alternatives.len(), 4);
    }

    #[test]
    fn a_day_already_done_or_rested_asks_for_nothing() {
        let mut done = habit("read", 127, 1200);
        done.days = vec!["2026-12-30".into()];
        let mut rested = habit("run", 127, 1200);
        rested.choices = vec![HabitChoice { day: "2026-12-30".into(), kind: "rest".into(), destination: None }];
        assert!(planned(board(vec![done, rested])).habits.iter().all(|h| !h.due && h.conflict.is_none()));
    }
}

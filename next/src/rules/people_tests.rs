//! People's rules. Today is Sunday 2026-12-13.

use time::{macros::date, Date};

use super::*;

const TODAY: Date = date!(2026 - 12 - 13);

fn person(id: &str, every: Option<i64>, last: Option<Date>) -> PersonIn {
    PersonIn { id: id.into(), name: format!("Friend {id}"), every_days: every, last_contact_on: last, created_on: date!(2026 - 01 - 01), archived: false, circle: "other".into(), note: String::new() }
}

fn pdate(id: &str, person: &str, month: u8, day: u8, year: Option<i32>, remind: i64) -> DateIn {
    DateIn { date_id: id.into(), person_id: person.into(), kind: DateKind::Birthday, label: String::new(), month, day, year, remind_days: remind }
}

fn followup(id: &str, person: &str, due: Option<Date>) -> FollowupIn {
    FollowupIn { followup_id: id.into(), person_id: person.into(), text: "send the photos".into(), due_on: due, done: false }
}

#[test]
fn overdue_after_the_cadence() {
    let p = person("A", Some(30), Some(date!(2026 - 11 - 10)));
    assert_eq!(p.next_due_on(), Some(date!(2026 - 12 - 10)));
    assert_eq!(p.status(TODAY), Some(Due::Overdue));
    // Never caught up: the clock starts on the day the person was added.
    let mut q = person("B", Some(30), None);
    q.created_on = date!(2026 - 11 - 20);
    assert_eq!(q.next_due_on(), Some(date!(2026 - 12 - 20)));
    assert_eq!(q.status(TODAY), Some(Due::Soon));
    assert_eq!(person("C", None, None).status(TODAY), None);
}

#[test]
fn soon_is_within_a_week_and_ok_beyond() {
    assert_eq!(person("A", Some(30), Some(date!(2026 - 11 - 20))).status(TODAY), Some(Due::Soon));
    assert_eq!(person("A", Some(30), Some(date!(2026 - 12 - 13))).status(TODAY), Some(Due::Ok));
}

#[test]
fn feb_29_is_the_28th_in_a_common_year() {
    assert_eq!(next_occurrence(2, 29, date!(2027 - 01 - 10)), date!(2027 - 02 - 28));
    assert_eq!(next_occurrence(2, 29, date!(2027 - 03 - 01)), date!(2028 - 02 - 29));
    assert_eq!(next_occurrence(12, 13, TODAY), TODAY);
    assert_eq!(next_occurrence(12, 12, TODAY), date!(2027 - 12 - 12));
    assert_eq!(turns(Some(1990), date!(2027 - 02 - 28)), Some(37));
    assert_eq!(turns(None, TODAY), None);
    assert!(possible_day(2, 29) && !possible_day(2, 30) && !possible_day(4, 31));
}

#[test]
fn nudges_most_pressing_first() {
    let people = vec![person("A", Some(30), Some(date!(2026 - 11 - 10))), person("B", Some(30), Some(date!(2026 - 10 - 01))), person("C", Some(30), Some(date!(2026 - 12 - 12)))];
    let dates = vec![pdate("d1", "C", 12, 15, Some(1990), 7)];
    let followups = vec![followup("f1", "C", Some(date!(2026 - 12 - 13)))];
    let out = people_out(&people, &dates, &followups, TODAY);
    let texts: Vec<&str> = out.nudges.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Follow up with Friend C: send the photos",
            // B's catch-up was due first (31 Oct), then A's (10 Dec).
            "Friend B is due a catch-up",
            "Friend A is due a catch-up",
            "Friend C's birthday is on 15 Dec (turns 36)",
        ]
    );
    assert_eq!(out.nudge.as_ref().map(|n| n.text.as_str()), Some(texts[0]));
    assert_eq!(out.counts, PeopleCounts { catch_ups_due: 2, followups_due: 1, dates_soon: 1 });
}

#[test]
fn a_followup_that_is_done_or_not_due_or_archived_people_ask_nothing() {
    let mut done = followup("f1", "A", Some(date!(2026 - 12 - 01)));
    done.done = true;
    let later = followup("f2", "A", Some(date!(2026 - 12 - 14)));
    let undated = followup("f3", "A", None);
    let mut gone = person("G", Some(30), Some(date!(2026 - 01 - 01)));
    gone.archived = true;
    let out = people_out(&[person("A", None, None), gone], &[], &[done, later, undated], TODAY);
    assert!(out.nudges.is_empty(), "{:?}", out.nudges);
    assert_eq!(out.nudge, None);
    assert_eq!(out.people.len(), 2);
}

#[test]
fn a_date_shows_only_inside_its_reminder_window() {
    let people = vec![person("A", None, None)];
    let dates = vec![pdate("near", "A", 12, 20, None, 7), pdate("far", "A", 12, 21, None, 7), pdate("same_day", "A", 12, 13, None, 0)];
    let out = people_out(&people, &dates, &[], TODAY);
    let ids: Vec<&str> = out.nudges.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(ids, ["Friend A's birthday is on 13 Dec", "Friend A's birthday is on 20 Dec"]);
    // The upcoming list looks 60 days ahead, soonest first.
    let up: Vec<&str> = out.upcoming.iter().map(|d| d.date_id.as_str()).collect();
    assert_eq!(up, ["same_day", "near", "far"]);
}

use proptest::prelude::*;

use super::*;
use crate::rules::week::verdict;

fn good() -> Verdict {
    verdict(3, 5, 0, 100, 3, 5)
}

#[test]
fn evening_on_the_last_day_carries_the_week() {
    let c = DigestCounts { week_end: Some((good(), 2)), tomorrow: KindCounts { bills: 1, ..Default::default() }, money_moves: 1, ..Default::default() };
    let b = body(&c, Slot::Evening).unwrap();
    assert!(b.starts_with("3 of 3 this week, your second good week in a row."), "{b}");
    assert_eq!(b, "3 of 3 this week, your second good week in a row. Tomorrow: 1 bill. Needs you: 1 money move to make.");
    let missed = DigestCounts { week_end: Some((verdict(1, 5, 0, 100, 3, 5), 0)), ..Default::default() };
    assert_eq!(body(&missed, Slot::Evening).unwrap(), "2 of 3 this week. Next week is a fresh start.");
    // The morning never carries the week.
    assert!(body(&DigestCounts { week_end: Some((good(), 2)), ..Default::default() }, Slot::Morning).is_none());
}

#[test]
fn the_morning_counts_today_and_what_needs_you() {
    let c = DigestCounts {
        today: KindCounts { bills: 2, dates: 1, birthdays: 0, days: 0, followups: 1 },
        tomorrow: KindCounts { bills: 5, ..Default::default() },
        money_moves: 1,
        money_questions: 2,
        dates_to_confirm: 1,
        texts_to_sort: 3,
        food_questions: 1,
        ..Default::default()
    };
    assert_eq!(
        body(&c, Slot::Morning).unwrap(),
        "Today: 2 bills, 1 date, 1 follow-up. Needs you: 1 money move to make, 2 money questions, 1 date to confirm, 3 bank texts to sort, 1 food question."
    );
    let only = DigestCounts { tomorrow: KindCounts { birthdays: 1, ..Default::default() }, dates_to_confirm: 2, ..Default::default() };
    assert_eq!(body(&only, Slot::Evening).unwrap(), "Tomorrow: 1 birthday.", "the evening only warns of money to move");
    assert_eq!(body(&only, Slot::Morning).unwrap(), "Needs you: 2 dates to confirm.");
}

#[test]
fn the_weekly_counts_people_and_health() {
    let c = DigestCounts { catch_ups_due: 2, followups_due: 1, health_due: true, ..Default::default() };
    assert_eq!(body(&c, Slot::Weekly).unwrap(), "This week: 2 catch-ups due, 1 follow-up due, time for your weight and waist.");
}

#[test]
fn nothing_means_no_message() {
    for slot in [Slot::Morning, Slot::Evening, Slot::Weekly] {
        assert!(body(&DigestCounts::default(), slot).is_none());
    }
    let tomorrow_only = DigestCounts { today: KindCounts { bills: 1, ..Default::default() }, ..Default::default() };
    assert!(body(&tomorrow_only, Slot::Evening).is_none());
    assert_eq!(Slot::parse("evening"), Some(Slot::Evening));
    assert_eq!(Slot::parse("noon"), None);
}

#[test]
fn people_and_health_add_counts_never_names() {
    use crate::rules::{
        health::{Kind, MarkIn},
        people::{DateIn, DateKind, FollowupIn, PersonIn},
    };
    use time::macros::date;
    let today = date!(2026 - 12 - 13);
    let person = |id: &str, every: Option<i64>, archived: bool| PersonIn {
        id: id.into(),
        name: format!("Friend {id}"),
        every_days: every,
        last_contact_on: Some(date!(2026 - 10 - 01)),
        created_on: date!(2026 - 01 - 01),
        archived,
        circle: "other".into(),
        note: String::new(),
    };
    let day = |id: &str, p: &str, kind: DateKind, m: u8, d: u8| DateIn { date_id: id.into(), person_id: p.into(), kind, label: String::new(), month: m, day: d, year: None, remind_days: 7 };
    let fu = |id: &str, p: &str, due: Option<time::Date>, done: bool| FollowupIn { followup_id: id.into(), person_id: p.into(), text: "send the photos".into(), due_on: due, done };
    let people = [person("A", Some(30), false), person("B", None, false), person("Z", Some(30), true)];
    let dates = [
        day("d1", "A", DateKind::Birthday, 12, 13),
        day("d2", "B", DateKind::Anniversary, 12, 13),
        day("d3", "B", DateKind::Birthday, 12, 14),
        day("d4", "Z", DateKind::Birthday, 12, 13),
    ];
    let followups = [fu("f1", "A", Some(today), false), fu("f2", "B", Some(date!(2026 - 12 - 14)), false), fu("f3", "A", Some(date!(2026 - 12 - 01)), false), fu("f4", "A", Some(today), true), fu("f5", "Z", Some(today), false)];
    let marks = [MarkIn { id: String::new(), kind: Kind::Weight, on: date!(2026 - 01 - 01), value_x10: Some(700) }];
    let c = with_people(DigestCounts::default(), &people, &dates, &followups, &marks, today);
    // Archived people (Z) count for nothing; a done follow-up neither.
    assert_eq!(c.today, KindCounts { birthdays: 1, days: 1, followups: 1, ..Default::default() });
    assert_eq!(c.tomorrow, KindCounts { birthdays: 1, followups: 1, ..Default::default() });
    assert_eq!((c.catch_ups_due, c.followups_due, c.health_due), (1, 2, true));
    let b = body(&c, Slot::Morning).unwrap();
    assert_eq!(b, "Today: 1 birthday, 1 special day, 1 follow-up.");
    for slot in [Slot::Morning, Slot::Evening, Slot::Weekly] {
        let text = body(&c, slot).unwrap_or_default();
        assert!(!text.contains("Friend") && !text.contains("photos"), "{text}");
    }
    let fresh = [MarkIn { id: String::new(), kind: Kind::Weight, on: today, value_x10: Some(700) }, MarkIn { id: String::new(), kind: Kind::Waist, on: today, value_x10: Some(800) }];
    assert!(!with_people(DigestCounts::default(), &[], &[], &[], &fresh, today).health_due);
}

fn kinds() -> impl Strategy<Value = KindCounts> {
    (0usize..1000, 0usize..1000, 0usize..1000, 0usize..1000, 0usize..1000).prop_map(|(bills, dates, birthdays, days, followups)| KindCounts { bills, dates, birthdays, days, followups })
}

proptest! {
    #[test]
    fn no_names_or_amounts(today in kinds(), tomorrow in kinds(), n in prop::collection::vec(0usize..1000, 7), run in 0i64..60, met in 0i64..4, health in any::<bool>()) {
        let v = verdict(i64::from(met >= 1) * 3, i64::from(met >= 2) * 5, if met >= 3 { 0 } else { 200 }, 100, 3, 5);
        let c = DigestCounts { today, tomorrow, money_moves: n[0], money_questions: n[1], dates_to_confirm: n[2], texts_to_sort: n[3], food_questions: n[4], week_end: Some((v, run)), catch_ups_due: n[5], followups_due: n[6], health_due: health };
        for slot in [Slot::Morning, Slot::Evening, Slot::Weekly] {
            if let Some(b) = body(&c, slot) {
                prop_assert!(!b.contains('₹'), "{b}");
                let mut digits = 0;
                for ch in b.chars() {
                    digits = if ch.is_ascii_digit() { digits + 1 } else { 0 };
                    prop_assert!(digits < 4, "{b}");
                }
            }
        }
    }
}

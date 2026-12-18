use time::{macros::date, Date};

use super::*;

fn mark(kind: Kind, on: Date, v: Option<i64>) -> MarkIn {
    MarkIn { id: format!("{on}-{kind:?}"), kind, on, value_x10: v }
}

#[test]
fn due_every_three_months() {
    let r = [mark(Kind::Weight, date!(2026 - 09 - 13), Some(705)), mark(Kind::Waist, date!(2026 - 10 - 01), Some(820))];
    assert_eq!(due(&r, date!(2026 - 12 - 12)), None);
    assert_eq!(due(&r, date!(2026 - 12 - 13)).as_deref(), Some("Time for this quarter's weight and waist"));
    // The latest reading counts, not the first.
    let r = [mark(Kind::Weight, date!(2026 - 01 - 01), Some(700)), mark(Kind::Weight, date!(2026 - 11 - 20), Some(705)), mark(Kind::Waist, date!(2026 - 11 - 20), Some(820))];
    assert_eq!(due(&r, date!(2026 - 12 - 13)), None);
    // A waist never taken makes it due; nothing at all reads as a start.
    let r = [mark(Kind::Weight, date!(2026 - 12 - 01), Some(705))];
    assert_eq!(due(&r, date!(2026 - 12 - 13)).as_deref(), Some("Time for this quarter's weight and waist"));
    assert_eq!(due(&[], date!(2026 - 12 - 13)).as_deref(), Some("Add your weight and waist to start"));
    // A check-up is not a measure.
    assert_eq!(due(&[mark(Kind::Checkup, date!(2026 - 12 - 01), None)], date!(2026 - 12 - 13)).as_deref(), Some("Add your weight and waist to start"));
}

#[test]
fn three_months_after_the_31st_is_clamped() {
    let r = [mark(Kind::Weight, date!(2026 - 08 - 31), Some(705)), mark(Kind::Waist, date!(2026 - 08 - 31), Some(820))];
    assert_eq!(health_out(&r, date!(2026 - 11 - 29)).next_due, Some(date!(2026 - 11 - 30)));
    assert!(due(&r, date!(2026 - 11 - 29)).is_none());
    assert!(due(&r, date!(2026 - 11 - 30)).is_some());
}

#[test]
fn series_are_oldest_first() {
    let r = [
        mark(Kind::Weight, date!(2026 - 09 - 13), Some(705)),
        mark(Kind::Weight, date!(2025 - 09 - 13), Some(720)),
        mark(Kind::Waist, date!(2026 - 03 - 01), Some(830)),
        mark(Kind::Checkup, date!(2026 - 02 - 01), None),
        mark(Kind::Checkup, date!(2025 - 02 - 01), None),
    ];
    let out = health_out(&r, date!(2026 - 12 - 13));
    assert_eq!(out.weight.iter().map(|p| p.value_x10).collect::<Vec<_>>(), [720, 705]);
    assert_eq!(out.weight[0].on, date!(2025 - 09 - 13));
    assert_eq!(out.waist.len(), 1);
    assert_eq!(out.last_checkup, Some(date!(2026 - 02 - 01)));
}

#[test]
fn typed_values_become_tenths() {
    assert_eq!(tenths("70.5"), Some(705));
    assert_eq!(tenths(" 70 "), Some(700));
    assert_eq!(tenths("70.55"), None);
    assert_eq!(tenths("70."), None);
    assert_eq!(tenths("-1"), None);
    assert_eq!(tenths("abc"), None);
    assert_eq!(tenths(".5"), None);
}

#[test]
fn next_due_is_the_earlier_of_weight_and_waist() {
    let r = [mark(Kind::Weight, date!(2026 - 09 - 13), Some(705)), mark(Kind::Waist, date!(2026 - 11 - 20), Some(820))];
    assert_eq!(health_out(&r, date!(2026 - 12 - 01)).next_due, Some(date!(2026 - 12 - 13)));
    let r = [mark(Kind::Weight, date!(2026 - 11 - 20), Some(705)), mark(Kind::Waist, date!(2026 - 09 - 13), Some(820))];
    assert_eq!(health_out(&r, date!(2026 - 12 - 01)).next_due, Some(date!(2026 - 12 - 13)));
}

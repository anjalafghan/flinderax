//! The week's card spending (S4-R10) and its pay periods (S4-R9).

use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::rules::money::card_spend::Snap;
use crate::rules::week::week_spent;

fn pay(day: u8) -> IncomeIn {
    IncomeIn { cutover: None, label: "Salary".into(), amount: 10_000_000, day, account_id: Some("hdfc".into()) }
}

fn snap(date: Date, total_due: i64, exposure: i64, credit: i64) -> Snap {
    Snap { date, total_due, exposure, credit, is_starting: false }
}

#[test]
fn periods_walk_back_to_the_one_holding_from() {
    let got = periods(date!(2026 - 12 - 30), &[pay(25)], date!(2026 - 11 - 01));
    assert_eq!(
        got,
        vec![
            (date!(2026 - 10 - 25), date!(2026 - 11 - 24)),
            (date!(2026 - 11 - 25), date!(2026 - 12 - 24)),
            (date!(2026 - 12 - 25), date!(2026 - 12 - 30)),
        ]
    );
    assert_eq!(periods(date!(2026 - 12 - 30), &[pay(25)], date!(2026 - 12 - 28)), vec![(date!(2026 - 12 - 25), date!(2026 - 12 - 30))]);
    // No income: a period a day (the engine's own rule).
    assert_eq!(periods(date!(2026 - 12 - 16), &[], date!(2026 - 12 - 14)).len(), 3);
}

fn bare(snaps: CardSnaps) -> CardWeekIn {
    CardWeekIn { snaps, charges: Vec::new() }
}

/// Monday weeks from 23 Nov to `last`, each clipped to `[start, last]`.
fn weeks(days: &[(Date, i64)], start: Date, last: Date) -> Vec<i64> {
    let mut monday = date!(2026 - 11 - 23);
    let mut out = Vec::new();
    while monday <= last {
        out.push(card_spent(days, monday.max(start), (monday + Duration::days(6)).min(last)));
        monday += Duration::days(7);
    }
    out
}

/// One card through a whole pay period (25 Nov to 24 Dec) with no charge rows: purchases, a
/// cashback, a statement, more purchases, each seen only in snapshots. Σ of every week's card spend
/// clipped to the period is the month's card spend on its last day; the cashback shows less than
/// was already counted, so nothing is taken off then: it offsets the next week's rise.
#[test]
fn a_periods_weeks_add_up_to_the_months_card_spend() {
    let card = CardSnaps {
        snaps: vec![
            snap(date!(2026 - 11 - 20), 0, 1_000_000, 0),
            snap(date!(2026 - 12 - 01), 0, 3_000_000, 0),
            snap(date!(2026 - 12 - 05), 0, 2_500_000, 0),
            snap(date!(2026 - 12 - 12), 2_500_000, 4_000_000, 0),
            snap(date!(2026 - 12 - 20), 2_500_000, 5_000_000, 0),
        ],
        cycle: Some((10, 28)),
        created: Some(date!(2026 - 06 - 01)), emis: Vec::new()
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let month = card.spent(start, last).unwrap().0;
    assert_eq!(month, 4_000_000);
    let days = card_days(&[bare(card.clone())], &[(start, last)], 1);
    assert_eq!(card_spent(&days, start, last), month);
    let w = weeks(&days, start, last);
    assert_eq!(w.iter().sum::<i64>(), month, "{w:?}");
    assert_eq!(w, vec![0, 2_000_000, 1_000_000, 1_000_000, 0]);
    // week_spent reads the card days (and never the card's rows).
    assert_eq!(week_spent(&[], &days, &[], date!(2026 - 11 - 30), date!(2026 - 12 - 06)), 2_000_000);
}

/// A week across two pay periods takes each part from its own period's figure.
#[test]
fn a_week_across_payday_takes_each_part_from_its_period() {
    let card = CardSnaps {
        snaps: vec![snap(date!(2026 - 12 - 10), 0, 1_000_000, 0), snap(date!(2026 - 12 - 16), 0, 1_400_000, 0), snap(date!(2026 - 12 - 18), 0, 1_900_000, 0)],
        cycle: None,
        created: None, emis: Vec::new()
    };
    let ps = periods(date!(2026 - 12 - 20), &[pay(17)], date!(2026 - 12 - 14));
    assert_eq!(ps, vec![(date!(2026 - 11 - 17), date!(2026 - 12 - 16)), (date!(2026 - 12 - 17), date!(2026 - 12 - 20))]);
    let days = card_days(&[bare(card.clone())], &ps, 1);
    // The old period: ₹4,000 on the 16th. The new one starts from the 16th's snapshot: ₹5,000 on the 18th.
    assert_eq!(card_spent(&days, date!(2026 - 12 - 14), date!(2026 - 12 - 20)), 900_000);
    assert_eq!(card_spent(&days, date!(2026 - 12 - 17), date!(2026 - 12 - 20)), card.spent(date!(2026 - 12 - 17), date!(2026 - 12 - 20)).unwrap().0);
}

#[test]
fn a_card_with_no_snapshot_counts_its_purchases() {
    let c = CardWeekIn { snaps: CardSnaps::default(), charges: vec![(date!(2026 - 12 - 02), 50_000)] };
    let days = card_days(&[c], &[(date!(2026 - 12 - 01), date!(2026 - 12 - 20))], 1);
    assert_eq!(days, vec![(date!(2026 - 12 - 01), 50_000)]);
}

/// S4-R12, the reviewer's probe: cycle (1, 14); ₹40,000 charged on 30 Nov and billed on 1 Dec;
/// ₹30,000 more charged on 8 Dec; the bill paid early, on Fri 11 Dec. The week of 7 Dec reads the
/// ₹30,000 charged in it, not -₹10,000: the payment never counts, and the weeks still add up to
/// the month's ₹70,000.
#[test]
fn a_bill_paid_early_leaves_the_week_its_charges() {
    let c = CardWeekIn {
        snaps: CardSnaps {
            snaps: vec![
                snap(date!(2026 - 11 - 20), 0, 0, 0),
                snap(date!(2026 - 11 - 30), 0, 4_000_000, 0),
                snap(date!(2026 - 12 - 02), 4_000_000, 4_000_000, 0),
                snap(date!(2026 - 12 - 09), 4_000_000, 7_000_000, 0),
                snap(date!(2026 - 12 - 11), 0, 3_000_000, 4_000_000),
            ],
            cycle: Some((1, 14)),
            created: Some(date!(2026 - 06 - 01)), emis: Vec::new()
        },
        charges: vec![(date!(2026 - 11 - 30), 4_000_000), (date!(2026 - 12 - 08), 3_000_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let month = c.snaps.spent(start, last).unwrap().0;
    assert_eq!(month, 7_000_000);
    let days = card_days(std::slice::from_ref(&c), &[(start, last)], 1);
    let w = weeks(&days, start, last);
    assert_eq!(w, vec![0, 4_000_000, 3_000_000, 0, 0]);
    assert_eq!(w.iter().sum::<i64>(), month);
    // Read on 13 Dec (before the due day), the week of 7 Dec is the same ₹30,000.
    let days = card_days(std::slice::from_ref(&c), &[(start, date!(2026 - 12 - 13))], 1);
    assert_eq!(card_spent(&days, date!(2026 - 12 - 07), date!(2026 - 12 - 13)), 3_000_000);
}

/// A charge counts in the week it was made, though the snapshot that shows it comes the week
/// after; a purchase with no text is counted when a snapshot shows it; a refund row takes off in
/// its own week, and a week never reads below 0: the excess is dropped at the end of that week,
/// never carried (S4-R18).
#[test]
fn charges_count_in_their_own_week() {
    let c = CardWeekIn {
        snaps: CardSnaps {
            snaps: vec![snap(date!(2026 - 11 - 20), 0, 0, 0), snap(date!(2026 - 12 - 09), 0, 1_500_000, 0), snap(date!(2026 - 12 - 22), 0, 1_600_000, 0)],
            cycle: None,
            created: None, emis: Vec::new()
        },
        // ₹10,000 on 4 Dec, seen on the 9th along with ₹5,000 never texted; a ₹6,000 refund row on
        // 16 Dec against ₹2,000 charged that week; ₹5,000 the week after.
        charges: vec![(date!(2026 - 12 - 04), 1_000_000), (date!(2026 - 12 - 15), 200_000), (date!(2026 - 12 - 16), -600_000), (date!(2026 - 12 - 22), 500_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let days = card_days(std::slice::from_ref(&c), &[(start, last)], 1);
    let w = weeks(&days, start, last);
    // An unverified difference in the snapshot does not add a purchase to another week.
    assert_eq!(w, vec![0, 1_000_000, 0, 0, 500_000], "{days:?}");
}

/// S4-R16 (N1): pay on the 25th; cycle (10, 28); ₹40,000 billed on 10 Dec and paid early on
/// 23 Dec, before its 28 Dec due day, which falls after the period closes; ₹30,000 charged on
/// 22 Dec. The week of 21 Dec reads its ₹30,000 on the period's last day, after the period closes
/// and when it freezes (4 Jan): the payment's dip is never put on a week.
#[test]
fn a_bill_paid_early_across_payday_never_takes_off_a_week() {
    let c = CardWeekIn {
        snaps: CardSnaps {
            snaps: vec![
                snap(date!(2026 - 11 - 20), 0, 0, 0),
                snap(date!(2026 - 12 - 02), 0, 4_000_000, 0),
                snap(date!(2026 - 12 - 11), 4_000_000, 4_000_000, 0),
                snap(date!(2026 - 12 - 23), 0, 3_000_000, 0),
            ],
            cycle: Some((10, 28)),
            created: Some(date!(2026 - 06 - 01)), emis: Vec::new()
        },
        charges: vec![(date!(2026 - 12 - 01), 4_000_000), (date!(2026 - 12 - 22), 3_000_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    assert_eq!(c.snaps.spent_on(start, last), 3_000_000, "the month as read on its last day");
    for today in [last, date!(2026 - 12 - 30), date!(2027 - 01 - 04)] {
        let days = card_days(std::slice::from_ref(&c), &[(start, last)], 1);
        let w = weeks(&days, start, last);
        assert_eq!(w[4], 3_000_000, "read on {today}: {w:?}");
        assert!(w.iter().sum::<i64>() >= c.snaps.spent_on(start, last), "Σ weeks ≥ the month");
    }
}

/// A snapshot before the purchase arrives must not duplicate it.
#[test]
fn a_snapshot_before_its_row_never_takes_off_a_later_week() {
    let c = CardWeekIn {
        snaps: CardSnaps {
            snaps: vec![snap(date!(2026 - 11 - 20), 0, 0, 0), snap(date!(2026 - 12 - 15), 0, 500_000, 0), snap(date!(2026 - 12 - 23), 0, 1_300_000, 0)],
            cycle: None,
            created: None, emis: Vec::new()
        },
        charges: vec![(date!(2026 - 12 - 16), 500_000), (date!(2026 - 12 - 22), 800_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let days = card_days(std::slice::from_ref(&c), &[(start, last)], 1);
    let w = weeks(&days, start, last);
    assert_eq!((w[3], w[4]), (500_000, 800_000), "{w:?}");
    assert!(w.iter().sum::<i64>() >= c.snaps.spent_on(start, last));
}

#[test]
fn a_refund_is_not_undone_by_a_stale_snapshot() {
    let c = CardWeekIn {
        snaps: CardSnaps { snaps: vec![snap(date!(2026 - 11 - 20), 0, 0, 0), snap(date!(2026 - 12 - 02), 0, 1_000_000, 0)], cycle: None, created: None , emis: Vec::new()},
        charges: vec![(date!(2026 - 12 - 01), 1_000_000), (date!(2026 - 12 - 03), -600_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let w = weeks(&card_days(std::slice::from_ref(&c), &[(start, last)], 1), start, last);
    assert_eq!(w, vec![0, 400_000, 0, 0, 0]);
}

/// A card whose only row is a refund: the readings say what was spent (they hold the refund), and
/// the refund takes nothing off another card's week.
#[test]
fn a_refund_alone_leaves_the_readings_to_say_what_was_spent() {
    let back = |snaps| CardWeekIn {
        snaps: CardSnaps { snaps, cycle: None, created: None, emis: Vec::new() },
        charges: vec![(date!(2026 - 12 - 08), -100_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let read = back(vec![snap(date!(2026 - 11 - 20), 0, 0, 0), snap(date!(2026 - 12 - 09), 0, 700_000, 0)]);
    assert_eq!(weeks(&card_days(&[read], &[(start, last)], 1), start, last), vec![0, 0, 700_000, 0, 0]);
    let bought = CardWeekIn { snaps: CardSnaps::default(), charges: vec![(date!(2026 - 12 - 09), 300_000)] };
    assert_eq!(weeks(&card_days(&[back(Vec::new()), bought], &[(start, last)], 1), start, last), vec![0, 0, 300_000, 0, 0]);
}

/// S4-R17 (N2): cycle (1, 14); a ₹40,000 bill paid on time; no snapshot from 2 Dec until 21 Dec;
/// ₹5,000 charged on 16 Dec. The due day adds the bill back to the month's figure before any
/// snapshot shows the payment; that is no new spending, so the week of 14 Dec reads its ₹5,000,
/// not ₹45,000. Only a snapshot's day reveals a residual.
#[test]
fn a_due_day_without_a_snapshot_reveals_nothing() {
    let c = CardWeekIn {
        snaps: CardSnaps {
            snaps: vec![
                snap(date!(2026 - 11 - 20), 0, 0, 0),
                snap(date!(2026 - 11 - 30), 0, 4_000_000, 0),
                snap(date!(2026 - 12 - 02), 4_000_000, 4_000_000, 0),
                snap(date!(2026 - 12 - 21), 0, 500_000, 0),
            ],
            cycle: Some((1, 14)),
            created: Some(date!(2026 - 06 - 01)), emis: Vec::new()
        },
        charges: vec![(date!(2026 - 11 - 30), 4_000_000), (date!(2026 - 12 - 16), 500_000)],
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    assert_eq!(c.snaps.spent_on(start, date!(2026 - 12 - 14)), 8_000_000, "the month adds the bill back on its due day");
    let w = weeks(&card_days(std::slice::from_ref(&c), &[(start, last)], 1), start, last);
    assert_eq!(w, vec![0, 4_000_000, 0, 500_000, 0]);
    assert!(w.iter().sum::<i64>() >= c.snaps.spent_on(start, last));
}

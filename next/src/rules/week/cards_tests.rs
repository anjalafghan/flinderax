//! The week's card spending (S4-R10) and its pay periods (S4-R9).

use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::rules::money::card_spend::Snap;
use crate::rules::week::week_spent;

fn pay(day: u8) -> IncomeIn {
    IncomeIn { label: "Salary".into(), amount: 10_000_000, day, account_id: Some("hdfc".into()) }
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

/// One card through a whole pay period (25 Nov to 24 Dec): a purchase, a cashback, a statement,
/// more purchases. Σ days over the period is the month's card spend on its last day, and so is Σ
/// of every week's card spend clipped to the period; a cashback reads as money back that week.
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
        created: Some(date!(2026 - 06 - 01)),
    };
    let (start, last) = (date!(2026 - 11 - 25), date!(2026 - 12 - 24));
    let month = card.spent(start, last).unwrap().0;
    assert_eq!(month, 4_000_000);
    let days = card_days(std::slice::from_ref(&card), &[(start, last)]);
    assert_eq!(card_spent(&days, start, last), month);
    // Monday weeks from 23 Nov: each week's card part, clipped to the period, sums to the month.
    let mut monday = date!(2026 - 11 - 23);
    let mut sum = 0;
    let mut weeks = Vec::new();
    while monday <= last {
        let w = card_spent(&days, monday.max(start), (monday + Duration::days(6)).min(last));
        weeks.push(w);
        sum += w;
        monday += Duration::days(7);
    }
    assert_eq!(sum, month, "{weeks:?}");
    assert_eq!(weeks, vec![0, 1_500_000, 1_500_000, 1_000_000, 0]);
    // week_spent reads the card days (and never the card's rows).
    assert_eq!(week_spent(&[], &days, &[], date!(2026 - 11 - 30), date!(2026 - 12 - 06)), 1_500_000);
}

/// A week across two pay periods takes each part from its own period's figure.
#[test]
fn a_week_across_payday_takes_each_part_from_its_period() {
    let card = CardSnaps {
        snaps: vec![snap(date!(2026 - 12 - 10), 0, 1_000_000, 0), snap(date!(2026 - 12 - 16), 0, 1_400_000, 0), snap(date!(2026 - 12 - 18), 0, 1_900_000, 0)],
        cycle: None,
        created: None,
    };
    let ps = periods(date!(2026 - 12 - 20), &[pay(17)], date!(2026 - 12 - 14));
    assert_eq!(ps, vec![(date!(2026 - 11 - 17), date!(2026 - 12 - 16)), (date!(2026 - 12 - 17), date!(2026 - 12 - 20))]);
    let days = card_days(std::slice::from_ref(&card), &ps);
    // The old period: ₹4,000 on the 16th. The new one starts from the 16th's snapshot: ₹5,000 on the 18th.
    assert_eq!(card_spent(&days, date!(2026 - 12 - 14), date!(2026 - 12 - 20)), 900_000);
    assert_eq!(card_spent(&days, date!(2026 - 12 - 17), date!(2026 - 12 - 20)), card.spent(date!(2026 - 12 - 17), date!(2026 - 12 - 20)).unwrap().0);
}

#[test]
fn a_card_with_no_snapshot_counts_nothing() {
    let days = card_days(&[CardSnaps::default()], &[(date!(2026 - 12 - 01), date!(2026 - 12 - 20))]);
    assert!(days.is_empty());
}

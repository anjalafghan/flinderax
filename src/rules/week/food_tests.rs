//! The food nudge and the eating-out cap line. Monday weeks; today is Wednesday 2026-12-16.

use time::macros::date;
use time::Date;

use super::food::{cap_line, is_eating_out, nudges};
use super::week_tests::row;
use super::{Habit, TickIn};
use crate::rules::money::period::Period;

const MONDAY: i64 = 1;
const TODAY: Date = date!(2026 - 12 - 16);

#[test]
fn eating_out_is_food_or_a_delivery_merchant_but_never_groceries() {
    assert!(is_eating_out("food", "a cafe"));
    assert!(is_eating_out("uncategorized", "SWIGGY.IN"));
    assert!(is_eating_out("other", "Zomato Ltd"));
    // F-I16: Swiggy Instamart is filed as groceries.
    assert!(!is_eating_out("groceries", "swiggy instamart"));
    assert!(!is_eating_out("shopping", "a shop"));
}

#[test]
fn food_nudge_edges() {
    let mut refund = row("refund", date!(2026 - 12 - 10), 20_000, false, "food", "a cafe");
    refund.row.debit = false;
    let rows = vec![
        row("tue", date!(2026 - 12 - 15), 30_000, true, "food", "a cafe"),
        row("tue2", date!(2026 - 12 - 15), 10_000, true, "food", "another cafe"),
        row("groceries", date!(2026 - 12 - 14), 30_000, true, "groceries", "a market"),
        row("instamart", date!(2026 - 12 - 12), 30_000, true, "groceries", "Swiggy Instamart"),
        refund,
        row("answered", date!(2026 - 12 - 09), 30_000, true, "food", "a cafe"),
        row("too old", date!(2026 - 12 - 06), 30_000, true, "food", "a cafe"),
        row("swiggy", date!(2026 - 12 - 11), 30_000, true, "uncategorized", "swiggy.in"),
    ];
    let ticks = vec![
        TickIn { day: date!(2026 - 12 - 09), habit: Habit::Healthy, done: false },
        // A gym tick doesn't answer the food question.
        TickIn { day: date!(2026 - 12 - 15), habit: Habit::Gym, done: true },
    ];
    let got = nudges(&rows, &ticks, TODAY, MONDAY);
    let got: Vec<(Date, &str, i64)> = got.iter().map(|n| (n.day, n.text.as_str(), n.orders)).collect();
    assert_eq!(got, vec![(date!(2026 - 12 - 11), "Was Friday healthy?", 1), (date!(2026 - 12 - 15), "Was Tuesday healthy?", 2)]);
}

fn december() -> Period {
    Period { start: date!(2026 - 11 - 30), payday1: date!(2026 - 12 - 30), payday2: date!(2027 - 01 - 30), days_left: 14, days_total: 30 }
}

#[test]
fn cap_line_says_when_it_starts_again() {
    let rows = vec![
        row("before", date!(2026 - 11 - 29), 900_000, true, "food", "a cafe"),
        row("a", date!(2026 - 12 - 02), 240_000, true, "food", "a cafe"),
        row("b", date!(2026 - 12 - 10), 200_000, true, "uncategorized", "zomato"),
        row("groceries", date!(2026 - 12 - 10), 500_000, true, "groceries", "a market"),
    ];
    assert_eq!(
        cap_line(&rows, Some(400_000), &december(), date!(2026 - 12 - 30)).as_deref(),
        Some("Eating out is ₹400 over your ₹4,000 this month; it starts again on 30 Dec.")
    );
    assert_eq!(cap_line(&rows[..2], Some(400_000), &december(), date!(2026 - 12 - 30)).as_deref(), Some("Eating out ₹2,400 of your ₹4,000 this month"));
    assert_eq!(cap_line(&rows, None, &december(), date!(2026 - 12 - 30)), None);
    assert_eq!(cap_line(&rows, Some(0), &december(), date!(2026 - 12 - 30)), None);
}

#[test]
fn a_refunded_order_leaves_the_cap() {
    let rows = vec![
        row("a", date!(2026 - 12 - 02), 300_000, true, "food", "a cafe"),
        row("b", date!(2026 - 12 - 03), 150_000, true, "uncategorized", "Swiggy"),
        // The Swiggy order came back, filed as a refund; a food credit counts the same.
        row("b back", date!(2026 - 12 - 04), 150_000, false, "refund", "Swiggy"),
        row("a part", date!(2026 - 12 - 05), 50_000, false, "food", "a cafe"),
        // A shop's refund is not eating out.
        row("shop back", date!(2026 - 12 - 05), 90_000, false, "refund", "a shop"),
    ];
    assert_eq!(cap_line(&rows, Some(400_000), &december(), date!(2026 - 12 - 30)).as_deref(), Some("Eating out ₹2,500 of your ₹4,000 this month"));
    // Never below ₹0.
    assert_eq!(cap_line(&rows[2..], Some(400_000), &december(), date!(2026 - 12 - 30)).as_deref(), Some("Eating out ₹0 of your ₹4,000 this month"));
}

#[test]
fn cap_line_leaves_out_dates_and_pass_through() {
    let mut date_night = row("d", date!(2026 - 12 - 05), 300_000, true, "food", "a cafe");
    date_night.dates_linked = true;
    let mut cred = row("c", date!(2026 - 12 - 05), 300_000, true, "food", "a cafe");
    cred.row.pass_through = true;
    let rows = vec![date_night, cred, row("a", date!(2026 - 12 - 05), 100_000, true, "food", "a cafe")];
    assert_eq!(cap_line(&rows, Some(400_000), &december(), date!(2026 - 12 - 30)).as_deref(), Some("Eating out ₹1,000 of your ₹4,000 this month"));
}

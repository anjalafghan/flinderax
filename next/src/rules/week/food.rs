//! The food nudge and the eating-out cap line. Ported from the old `planner/diet.rs` (delivery
//! merchants, eating-out cap). Pure.

use std::collections::{BTreeMap, HashSet};

use time::{Date, Duration};

use super::{Habit, SpendRowIn, TickIn};
use crate::rules::dates::week_start_of;
use crate::rules::ingest::format_inr;
use crate::rules::money::period::Period;

/// Merchants (lowercase fragments) that mean eating out.
pub const DELIVERY: [&str; 8] = ["swiggy", "zomato", "eatsure", "box8", "domino", "faasos", "magicpin", "eatclub"];

/// Categories a delivery merchant turns into eating out. Never `groceries`: Swiggy Instamart is
/// filed there (F-I16).
const MERCHANT_CATEGORIES: [&str; 3] = ["food", "uncategorized", "other"];

/// Eating out: category `food`, or a delivery merchant filed under food, uncategorized or other.
pub fn is_eating_out(category: &str, merchant: &str) -> bool {
    if category == "food" {
        return true;
    }
    let m = merchant.to_lowercase();
    MERCHANT_CATEGORIES.contains(&category) && DELIVERY.iter().any(|d| m.contains(d))
}

fn eating_out_debit(s: &SpendRowIn) -> bool {
    s.row.debit && !s.row.pass_through && is_eating_out(&s.row.category, &s.merchant)
}

/// Money back on an eating-out order: a credit filed as eating out, or a refund from a delivery
/// merchant.
fn eating_out_refund(s: &SpendRowIn) -> bool {
    let r = &s.row;
    !r.debit
        && !r.pass_through
        && (is_eating_out(&r.category, &s.merchant) || (r.category == "refund" && is_eating_out("other", &s.merchant)))
}

/// "Was Tuesday healthy?" for a day with eating out and no healthy answer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct FoodNudge {
    #[ts(type = "string")]
    pub day: Date,
    pub text: String,
    /// Eating-out debits that day.
    pub orders: i64,
}

/// One nudge per day of this week and last (up to today) with an eating-out debit and no
/// `Healthy` tick row, done or not; oldest first.
pub fn nudges(rows: &[SpendRowIn], ticks: &[TickIn], today: Date, week_start: i64) -> Vec<FoodNudge> {
    let first = week_start_of(today, week_start) - Duration::days(7);
    let answered: HashSet<Date> = ticks.iter().filter(|t| t.habit == Habit::Healthy).map(|t| t.day).collect();
    let mut orders: BTreeMap<Date, i64> = BTreeMap::new();
    for s in rows.iter().filter(|s| eating_out_debit(s) && s.row.on >= first && s.row.on <= today && !answered.contains(&s.row.on)) {
        *orders.entry(s.row.on).or_default() += 1;
    }
    orders.into_iter().map(|(day, orders)| FoodNudge { day, text: format!("Was {} healthy?", day.weekday()), orders }).collect()
}

/// `30 Dec`.
pub fn day_mon(d: Date) -> String {
    let month = d.month().to_string();
    format!("{} {}", d.day(), month.get(..3).unwrap_or(&month))
}

/// The eating-out line against a monthly cap: eating-out debits since the period's start less
/// refunded orders, never below 0 (Dates and pass-through rows left out), or how far over, and when it starts again (`next_start`, the
/// next period's first day). `None` without a cap.
pub fn cap_line(rows: &[SpendRowIn], cap: Option<i64>, period: &Period, next_start: Date) -> Option<String> {
    let cap = cap.filter(|c| *c > 0)?;
    let eaten = rows
        .iter()
        .filter(|s| !s.dates_linked && s.row.on >= period.start && s.row.on < next_start)
        .map(|s| {
            if eating_out_debit(s) {
                s.row.amount
            } else if eating_out_refund(s) {
                s.row.amount.saturating_neg()
            } else {
                0
            }
        })
        .fold(0i64, i64::saturating_add)
        .max(0);
    Some(if eaten > cap {
        format!("Eating out is {} over your {} this month; it starts again on {}.", format_inr(eaten - cap), format_inr(cap), day_mon(next_start))
    } else {
        format!("Eating out {} of your {} this month", format_inr(eaten), format_inr(cap))
    })
}

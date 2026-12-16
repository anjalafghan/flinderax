//! Spots subscriptions and other repeating payments in the debits, so they can be added as fixed
//! payments with one tap, and notices when one gets more expensive. Ported from the old
//! `planner/recurring.rs` (the "N spotted" card under Bills). Pure: no DB, no clock.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;
use time::Date;

use super::calendar::month_name;
use crate::rules::ingest::format_inr;

/// A debit as the detector needs it.
#[derive(Debug, Clone)]
pub struct Seen {
    /// Normalised merchant (`rules::alerts::normalize`).
    pub merchant: String,
    /// The merchant as shown.
    pub label: String,
    pub on: Date,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Monthly,
    Yearly,
}

/// A repeating payment that is not a fixed payment yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Recurring {
    /// Normalised: what a dismissal and an add name it by.
    pub merchant: String,
    pub label: String,
    pub every: Every,
    /// The latest amount.
    pub amount_paise: i64,
    /// Day of the month it usually comes out.
    pub day: u8,
    /// For yearly ones, the month (1-12).
    pub month: Option<u8>,
    #[ts(type = "string")]
    pub last_on: Date,
    pub times: usize,
    /// The amount before the latest one, when the latest is more than 2% higher.
    pub was_paise: Option<i64>,
    /// "₹649 every month, seen 3 times · went up from ₹599".
    pub note: String,
}

/// The fixed payment a spotted one becomes ("Add as a fixed payment").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPayment {
    pub label: String,
    pub amount_paise: i64,
    pub day_of_month: i64,
    pub category: &'static str,
    pub frequency: &'static str,
    pub due_month: Option<i64>,
}

impl Recurring {
    pub fn as_payment(&self) -> NewPayment {
        NewPayment {
            label: self.label.trim().chars().take(80).collect(),
            amount_paise: self.amount_paise,
            day_of_month: i64::from(self.day),
            category: "subscription",
            frequency: match self.every {
                Every::Monthly => "monthly",
                Every::Yearly => "yearly",
            },
            due_month: self.month.map(i64::from),
        }
    }
}

const MONTH_DAYS: (i64, i64) = (26, 35);
const YEAR_DAYS: (i64, i64) = (350, 380);
/// Repeats within this share of each other (25%) are the same bill, so a price rise doesn't
/// break the chain.
const SAME_AMOUNT_BPS: i64 = 2_500;
const RISE_BPS: i64 = 200;

fn similar(a: i64, b: i64) -> bool {
    (a - b).abs() * 10_000 <= a.max(b) * SAME_AMOUNT_BPS
}

fn note(every: Every, amount: i64, month: Option<u8>, times: usize, was: Option<i64>) -> String {
    let when = match (every, month) {
        (Every::Yearly, Some(m)) => format!("every year in {}", time::Month::try_from(m).map(month_name).unwrap_or("its month")),
        (Every::Yearly, None) => "every year".into(),
        (Every::Monthly, _) => "every month".into(),
    };
    let rise = was.map(|w| format!(" · went up from {}", format_inr(w))).unwrap_or_default();
    format!("{} {when}, seen {times} times{rise}", format_inr(amount))
}

/// Repeating payments in `debits` that aren't already covered by one of `known` (normalised
/// labels of existing fixed payments, and dismissed merchants). Monthly needs 2 gaps of about a
/// month (3 payments); yearly needs 1 gap of about a year. Biggest first.
pub fn detect(debits: &[Seen], known: &[String]) -> Vec<Recurring> {
    let mut by_merchant: BTreeMap<&str, Vec<&Seen>> = BTreeMap::new();
    for d in debits.iter().filter(|d| !d.merchant.is_empty() && d.amount > 0) {
        by_merchant.entry(d.merchant.as_str()).or_default().push(d);
    }
    let mut out = Vec::new();
    for (merchant, mut list) in by_merchant {
        if known.iter().any(|k| !k.is_empty() && (merchant.contains(k.as_str()) || k.contains(merchant))) {
            continue;
        }
        list.sort_by_key(|d| d.on);
        let Some(&last) = list.last() else { continue };
        // Walk back from the latest payment through similar amounts at a steady gap.
        for (every, (lo, hi), needed) in [(Every::Monthly, MONTH_DAYS, 2usize), (Every::Yearly, YEAR_DAYS, 1)] {
            let mut chain = vec![last];
            for d in list.iter().rev().skip(1) {
                let prev = chain[chain.len() - 1];
                let gap = (prev.on - d.on).whole_days();
                if gap < lo {
                    continue; // a second charge in the same cycle (a top-up): skip it
                }
                if gap > hi || !similar(d.amount, prev.amount) {
                    break;
                }
                chain.push(d);
            }
            if chain.len() > needed {
                let was = chain.get(1).map(|p| p.amount).filter(|p| (last.amount - p) * 10_000 > p * RISE_BPS);
                let month = (every == Every::Yearly).then(|| last.on.month() as u8);
                out.push(Recurring {
                    merchant: merchant.to_string(),
                    label: last.label.clone(),
                    every,
                    amount_paise: last.amount,
                    day: last.on.day(),
                    month,
                    last_on: last.on,
                    times: chain.len(),
                    was_paise: was,
                    note: note(every, last.amount, month, chain.len(), was),
                });
                break;
            }
        }
    }
    out.sort_by_key(|a| (Reverse(a.amount_paise), a.merchant.clone()));
    out
}

#[cfg(test)]
#[path = "recurring_tests.rs"]
mod tests;

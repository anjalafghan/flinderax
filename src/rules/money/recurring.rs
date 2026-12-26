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
    /// What the row is filed under.
    pub category: String,
    /// The card it was charged to (None: an account).
    pub card_id: Option<String>,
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
    /// The category it would be filed under: the latest debit's, or `bills` when that
    /// says nothing (so a card's paydown, which matches by category, lines up).
    pub category: String,
    /// Every payment in the chain was on this card and it is monthly: the fixed payment is paid
    /// by the card (S6-R1), so the swipes are not counted again as spending.
    pub card_id: Option<String>,
    /// Why it can't be added with one tap (a yearly card charge, or more than one card or
    /// account): add it by hand. None: "Add as fixed payment" is offered.
    pub by_hand: Option<String>,
    /// The debits said nothing, so `category` is the fallback: offered as a want. A chain
    /// filed `bills` (a phone, electricity) stays a need.
    #[serde(skip)]
    #[ts(skip)]
    pub fell_back: bool,
}

/// The fixed payment a spotted one becomes ("Add as a fixed payment").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPayment {
    pub label: String,
    pub amount_paise: i64,
    pub day_of_month: i64,
    pub category: String,
    /// `needs` | `wants` (a subscription is a want).
    pub bucket: &'static str,
    pub frequency: &'static str,
    pub due_month: Option<i64>,
    pub card_id: Option<String>,
}

/// The category a spotted payment falls back to.
pub const FALLBACK_CATEGORY: &str = "bills";

/// Never offered as a subscription: money kept or owed, not spent (a SIP, an RD, a loan's EMI,
/// a transfer). The SQL leaves these categories out too.
pub const NOT_SUBSCRIPTIONS: &[&str] = &["transfer", "income", "investments", "emi", "emi_purchase", "refund", "lent", "cash"];
/// Merchant words that mean savings or a loan, whatever the row is filed under.
const SAVINGS_WORDS: &[&str] = &["sip", "rd", "emi", "loan", "mutual"];

impl Recurring {
    /// The fixed payment it becomes, or None when it must be added by hand (`by_hand`).
    pub fn as_payment(&self) -> Option<NewPayment> {
        if self.by_hand.is_some() {
            return None;
        }
        Some(NewPayment {
            label: self.label.trim().chars().take(80).collect(),
            amount_paise: self.amount_paise,
            day_of_month: i64::from(self.day),
            bucket: match super::input::default_bucket(&self.category) {
                _ if self.fell_back => "wants",
                super::input::Bucket::Wants => "wants",
                _ => "needs",
            },
            category: self.category.clone(),
            frequency: match self.every {
                Every::Monthly => "monthly",
                Every::Yearly => "yearly",
            },
            due_month: self.month.map(i64::from),
            card_id: self.card_id.clone(),
        })
    }
}

/// `words` appear in `text` as whole words, in order ("gas" in "indane gas", not "rd" in "cardekho").
fn has_words(text: &str, words: &str) -> bool {
    !words.is_empty() && format!(" {text} ").contains(&format!(" {words} "))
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
    let spendable = |d: &&Seen| {
        !d.merchant.is_empty() && d.amount > 0 && !NOT_SUBSCRIPTIONS.contains(&d.category.as_str()) && !SAVINGS_WORDS.iter().any(|w| has_words(&d.merchant, w))
    };
    for d in debits.iter().filter(spendable) {
        by_merchant.entry(d.merchant.as_str()).or_default().push(d);
    }
    let mut out = Vec::new();
    for (merchant, mut list) in by_merchant {
        if known.iter().any(|k| has_words(merchant, k) || has_words(k, merchant)) {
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
                let first_card = &chain[0].card_id;
                let one_source = chain.iter().all(|d| d.card_id == *first_card);
                let by_hand = match (one_source, first_card, every) {
                    (false, _, _) => Some("Paid from more than one card or account: add it by hand under Fixed payments".to_string()),
                    (true, Some(_), Every::Yearly) => Some("Charged to a card once a year: add it by hand under Fixed payments".to_string()),
                    _ => None,
                };
                let filed = Some(last.category.as_str()).filter(|c| !c.is_empty() && !matches!(*c, "uncategorized" | "other"));
                let category = filed.unwrap_or(FALLBACK_CATEGORY);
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
                    category: category.to_string(),
                    card_id: if by_hand.is_none() { first_card.clone() } else { None },
                    by_hand,
                    fell_back: filed.is_none(),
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

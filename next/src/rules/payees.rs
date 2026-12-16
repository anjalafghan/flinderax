//! Sort by payee (the old `handlers/payees.rs`, restore A9): the payees that carry the most
//! uncategorised spending, each with its rows' count, money and last day, and a suggested category.
//! Pure: the rows come in, the list goes out. Money is paise.
//!
//! A row's payee is its merchant, or the payee read from its narration when the merchant is blank
//! (statement lines). Payees compare case-insensitively with runs of spaces collapsed.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

use crate::rules::{
    alerts::{self, Direction},
    narration,
};

/// How many payees the list shows by default, and at most.
pub const DEFAULT_LIMIT: usize = 40;
pub const MAX_LIMIT: usize = 200;
/// A payee is suggested as a person only when its typical payment is at least ₹500.
const PERSON_MIN_MEDIAN_PAISE: i64 = 50_000;

/// Words that mark a business name. A name holding one is never suggested as a person.
const BUSINESS_WORDS: &[&str] = &[
    "pvt", "ltd", "llp", "limited", "private", "store", "stores", "shop", "traders", "trading", "enterprises", "services", "solutions", "technologies", "tech", "industries", "company", "co", "corp",
    "corporation", "agency", "associates", "hospital", "clinic", "medical", "pharma", "bank", "fund", "trust", "foundation", "academy", "school", "college", "institute", "university", "hotel",
    "restaurant", "cafe", "foods", "mart", "motors", "garage", "centre", "center", "digital", "online", "mobile", "electronics", "fashion", "sons", "bros", "and", "group", "society", "association",
    "club", "gym", "salon", "tailors", "dairy", "kitchen",
];

/// One uncategorised, unlocked debit: its day (`YYYY-MM-DD`), paise, merchant and raw text.
#[derive(Debug, Clone)]
pub struct Uncategorised {
    pub on: String,
    pub amount_paise: i64,
    pub merchant: Option<String>,
    pub raw: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PayeeRow {
    /// The name as last seen: what `POST /api/ingest/payees/categorize` takes back.
    pub payee: String,
    pub count: i64,
    pub paise: i64,
    pub last_on: String,
    /// This payee's share of `total_uncategorized_paise`, in basis points (1/100 of a percent).
    pub share_bps: i64,
    /// A category from the keyword rules, else `people` for a person's name, else none.
    pub suggestion: Option<String>,
    /// One raw narration for the payee, with long reference numbers masked.
    pub sample: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PayeeList {
    /// Every uncategorised debit counted, including payees cut off by the limit.
    pub total_uncategorized_paise: i64,
    /// The money in the payees listed.
    pub covered_paise: i64,
    pub payees: Vec<PayeeRow>,
}

/// The name a row is listed under: its merchant, else the narration's payee.
fn payee_name(merchant: Option<&str>, raw: Option<&str>) -> Option<String> {
    merchant.map(str::trim).filter(|m| !m.is_empty()).map(str::to_string).or_else(|| raw.and_then(|r| narration::parse(r).payee))
}

/// The key a row or a payee name is grouped and matched by. `None` when there is no name.
pub fn payee_key(merchant: Option<&str>, raw: Option<&str>) -> Option<String> {
    let key = payee_name(merchant, raw)?.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    (!key.is_empty()).then_some(key)
}

fn mask_references(raw: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\d{12,}").expect("valid regex")).replace_all(raw, "XXXXXXXXXXXX").into_owned()
}

/// Two to four alphabetic words, no business word, and a typical payment of ₹500 or more.
fn looks_like_person(name: &str, median_paise: i64) -> bool {
    let words: Vec<&str> = name.split_whitespace().collect();
    (2..=4).contains(&words.len())
        && words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphabetic()))
        && !words.iter().any(|w| BUSINESS_WORDS.contains(&w.to_ascii_lowercase().as_str()))
        && median_paise >= PERSON_MIN_MEDIAN_PAISE
}

/// A category from the keyword rules, else "people" for a person's name, else nothing.
fn suggest(name: &str, median_paise: i64) -> Option<String> {
    let category = alerts::categorize(Some(name), Direction::Debit, false, &[]);
    if category != "uncategorized" {
        Some(category)
    } else if looks_like_person(name, median_paise) {
        Some("people".into())
    } else {
        None
    }
}

struct Group {
    name: String,
    count: i64,
    paise: i64,
    last_on: String,
    sample: String,
    amounts: Vec<i64>,
}

/// The payees of `rows` (newest first, as read), most money first, at most `limit`.
pub fn list(rows: &[Uncategorised], limit: usize) -> PayeeList {
    let mut total = 0i64;
    let mut groups: HashMap<String, Group> = HashMap::new();
    for r in rows {
        total = total.saturating_add(r.amount_paise);
        let Some(key) = payee_key(r.merchant.as_deref(), r.raw.as_deref()) else { continue };
        let g = groups.entry(key).or_insert_with(|| Group {
            name: payee_name(r.merchant.as_deref(), r.raw.as_deref()).unwrap_or_default(),
            count: 0,
            paise: 0,
            last_on: r.on.clone(),
            sample: mask_references(r.raw.as_deref().or(r.merchant.as_deref()).unwrap_or_default()),
            amounts: Vec::new(),
        });
        g.count += 1;
        g.paise = g.paise.saturating_add(r.amount_paise);
        if r.on > g.last_on {
            g.last_on = r.on.clone();
        }
        g.amounts.push(r.amount_paise);
    }
    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by(|a, b| b.paise.cmp(&a.paise).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    groups.truncate(limit.clamp(1, MAX_LIMIT));
    let mut covered = 0i64;
    let payees = groups
        .into_iter()
        .map(|mut g| {
            g.amounts.sort_unstable();
            let median = g.amounts[g.amounts.len() / 2];
            covered = covered.saturating_add(g.paise);
            PayeeRow {
                suggestion: suggest(&g.name, median),
                share_bps: if total > 0 { (i128::from(g.paise) * 10_000 / i128::from(total)) as i64 } else { 0 },
                payee: g.name,
                count: g.count,
                paise: g.paise,
                last_on: g.last_on,
                sample: g.sample,
            }
        })
        .collect();
    PayeeList { total_uncategorized_paise: total, covered_paise: covered, payees }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(on: &str, paise: i64, merchant: Option<&str>, raw: Option<&str>) -> Uncategorised {
        Uncategorised { on: on.into(), amount_paise: paise, merchant: merchant.map(str::to_string), raw: raw.map(str::to_string) }
    }

    fn seed() -> Vec<Uncategorised> {
        vec![
            row("2026-12-11", 3_000, None, Some("UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI")),
            row("2026-12-09", 60_000, Some("RAVI KUMAR"), None),
            row("2026-12-07", 50_000, Some("ravi   kumar"), None),
            row("2026-12-06", 80_000, Some("SPARSH LEELA RESTAUR"), None),
            row("2026-11-26", 120_000, Some("SPARSH LEELA RESTAUR"), None),
            // No name at all: counted in the total, listed under no payee.
            row("2026-11-20", 7_000, None, None),
        ]
    }

    #[test]
    fn groups_sort_and_share() {
        let l = list(&seed(), DEFAULT_LIMIT);
        assert_eq!(l.total_uncategorized_paise, 320_000);
        let names: Vec<(&str, i64, i64)> = l.payees.iter().map(|p| (p.payee.as_str(), p.count, p.paise)).collect();
        assert_eq!(names, vec![("SPARSH LEELA RESTAUR", 2, 200_000), ("RAVI KUMAR", 2, 110_000), ("ASHA STORES", 1, 3_000)]);
        assert_eq!(l.covered_paise, 313_000);
        // 200_000 / 320_000 = 6250 bps; 110_000 / 320_000 = 3437.5, rounded down.
        assert_eq!((l.payees[0].share_bps, l.payees[1].share_bps), (6250, 3437));
        assert_eq!(l.payees[0].last_on, "2026-12-06");
        assert!(l.payees[2].sample.contains("XXXXXXXXXXXX") && !l.payees[2].sample.contains("612345678902"));
    }

    #[test]
    fn the_limit_cuts_payees_not_the_total() {
        let l = list(&seed(), 1);
        assert_eq!((l.payees.len(), l.total_uncategorized_paise, l.covered_paise), (1, 320_000, 200_000));
    }

    #[test]
    fn suggestions_name_a_restaurant_and_a_person() {
        let l = list(&seed(), DEFAULT_LIMIT);
        let by = |n: &str| l.payees.iter().find(|p| p.payee == n).unwrap().suggestion.clone();
        assert_eq!(by("SPARSH LEELA RESTAUR").as_deref(), Some("food"));
        // The median of 60k and 50k is 60k (₹500 or more), and the name is two alphabetic words.
        assert_eq!(by("RAVI KUMAR").as_deref(), Some("people"));
        assert_eq!(by("ASHA STORES"), None);
    }

    #[test]
    fn a_person_needs_words_size_and_no_business_word() {
        assert!(looks_like_person("RAVI KUMAR", 60_000));
        assert!(!looks_like_person("RAVI KUMAR", 49_999));
        assert!(!looks_like_person("RAVI", 60_000));
        assert!(!looks_like_person("RAVI KUMAR SHARMA SINGH SAHAB", 60_000));
        assert!(!looks_like_person("RAVI STORES", 60_000));
        assert!(!looks_like_person("RAVI K2", 60_000));
    }

    #[test]
    fn keys_ignore_case_and_spaces_and_fall_back_to_the_narration() {
        assert_eq!(payee_key(Some("  ravi   KUMAR "), None).as_deref(), Some("ravi kumar"));
        assert_eq!(payee_key(None, Some("UPI-ASHA STORES-Q123456789@YBL-YESB0YBLUPI-612345678902-UPI")).as_deref(), Some("asha stores"));
        assert_eq!(payee_key(Some("  "), None), None);
    }
}

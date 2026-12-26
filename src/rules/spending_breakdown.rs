//! Money › Spending's breakdown (restore A7, the old SpendingOverview / Analytics, merged): this pay
//! period's spending per category and its biggest payees, money in against money out, and the last
//! six months of both. Pure: the rows, the period and today come in. Money is paise.
//!
//! As the old analytics had it: spending is a debit of a spending category (`alerts::is_spending`:
//! not a transfer, investment, refund, a buy put on EMI or money lent); money in is the credits filed
//! as income; refunds are credits filed as refunds, said on their own. Every account and card counts.

use std::collections::HashMap;

use serde::Serialize;
use time::Date;

use crate::rules::{
    alerts::is_spending,
    categories,
    dates::{month_index, month_key_of_index},
};

/// How many months the trend shows, this one included.
pub const MONTHS: i32 = 6;
/// How many payees are named.
pub const TOP_PAYEES: usize = 5;

/// One transaction as the breakdown reads it. `payee`: the merchant, else the narration's payee.
#[derive(Debug, Clone)]
pub struct Row {
    pub on: Date,
    pub debit: bool,
    pub amount_paise: i64,
    pub category: String,
    pub payee: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CategorySpend {
    pub category: String,
    /// As shown (`rules::categories::label`, or the plan's own line: "On cards", "From the reserve").
    pub label: String,
    pub paise: i64,
    pub count: i64,
    /// Its share of the period's spending, in basis points (1/100 of a percent).
    pub share_bps: i64,
}

/// One group of categories (S7-T4): Food, Travel, ... A category with no group (a row not filed
/// yet) and the plan's own lines (cards, the reserve) are each a group of their own, keyed by it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GroupSpend {
    pub key: String,
    pub label: String,
    pub paise: i64,
    pub count: i64,
    /// Its share of the period's spending, in basis points.
    pub share_bps: i64,
    /// What went on it by the same day of the last period; `None` with no last period to compare.
    pub before_paise: Option<i64>,
    /// Most spent first.
    pub categories: Vec<CategorySpend>,
}

/// The periods before, each counted only as far as this one has got, so a half-gone month is never
/// set against a whole one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Before {
    /// The last period's day this one has got as far as.
    #[ts(type = "string")]
    pub by: Date,
    /// Spent by that day.
    pub paise: i64,
    /// The average of the last three periods by the same day; `None` until there are three.
    pub average_paise: Option<i64>,
    /// The first day any card was read, when that is after the earliest period compared: what went on
    /// cards before it is not in these figures.
    #[ts(type = "string | null")]
    pub cards_from: Option<Date>,
}

/// One earlier period up to the same point: its day, what was spent and on what (as `breakdown`'s own).
pub struct Earlier {
    pub from: Date,
    pub by: Date,
    pub spent_paise: i64,
    pub spent: Vec<(String, i64, i64)>,
}

/// How many earlier periods the average is over.
pub const EARLIER: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PayeeSpend {
    pub payee: String,
    pub paise: i64,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct MonthFlow {
    /// `YYYY-MM`.
    pub month: String,
    pub in_paise: i64,
    pub out_paise: i64,
    /// The bigger of in and out across the months shown is 10 000: what each bar is drawn against.
    pub in_bps: i64,
    pub out_bps: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SpendingBreakdown {
    /// The pay period: its first day and the next payday (not included).
    #[ts(type = "string")]
    pub start: Date,
    #[ts(type = "string")]
    pub until: Date,
    /// The period's last day (the day before `until`).
    #[ts(type = "string")]
    pub end: Date,
    pub in_paise: i64,
    pub out_paise: i64,
    pub refunds_paise: i64,
    /// Money in less money out (negative when more went out).
    pub net_paise: i64,
    pub before: Option<Before>,
    /// Most spent first.
    pub categories: Vec<CategorySpend>,
    /// The same, under their groups, most spent first; they add up to `out_paise`.
    pub groups: Vec<GroupSpend>,
    pub payees: Vec<PayeeSpend>,
    /// Oldest first, this month last.
    pub months: Vec<MonthFlow>,
}

fn is_spend(r: &Row) -> bool {
    r.debit && is_spending(&r.category)
}

fn is_income(r: &Row) -> bool {
    !r.debit && r.category == "income"
}

/// The label of a line of the plan's spending: a category's, or the plan's own lines'.
fn line_label(key: &str) -> String {
    match key {
        "cards" => "On cards".into(),
        "from_reserve" => "From the reserve".into(),
        k => categories::label(k).to_string(),
    }
}

/// The group a category's spending is shown under: its key.
fn group_key(category: &str) -> &str {
    categories::group_of(category).map_or(category, |g| g.key())
}

/// `b` with what the earlier periods (newest first) had come to by the same day.
pub fn compared(mut b: SpendingBreakdown, earlier: &[Earlier], cards_from: Option<Date>) -> SpendingBreakdown {
    let (Some(last), Some(oldest)) = (earlier.first(), earlier.last()) else { return b };
    let cards_from = cards_from.filter(|d| *d > oldest.from);
    let sum: i64 = earlier.iter().take(EARLIER).map(|e| e.spent_paise).fold(0, i64::saturating_add);
    b.before = Some(Before { by: last.by, paise: last.spent_paise, average_paise: (earlier.len() >= EARLIER).then(|| sum / EARLIER as i64), cards_from });
    for g in &mut b.groups {
        g.before_paise = Some(last.spent.iter().filter(|(c, _, _)| group_key(c) == g.key).map(|s| s.1).fold(0, i64::saturating_add));
    }
    b
}

/// `categories` (most spent first) under their groups, most spent first (ties by key).
fn grouped(categories: &[CategorySpend], out_paise: i64) -> Vec<GroupSpend> {
    let mut groups: Vec<GroupSpend> = Vec::new();
    for c in categories {
        let (key, label) = match categories::group_of(&c.category) {
            Some(g) => (g.key().to_string(), g.label().to_string()),
            None => (c.category.clone(), c.label.clone()),
        };
        let g = match groups.iter().position(|g| g.key == key) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(GroupSpend { key, label, paise: 0, count: 0, share_bps: 0, before_paise: None, categories: Vec::new() });
                groups.last_mut().expect("just pushed")
            }
        };
        g.paise = g.paise.saturating_add(c.paise);
        g.count += c.count;
        g.categories.push(c.clone());
    }
    for g in &mut groups {
        g.share_bps = bps(g.paise, out_paise);
    }
    groups.sort_by(|a, b| b.paise.cmp(&a.paise).then_with(|| a.key.cmp(&b.key)));
    groups
}

fn bps(part: i64, whole: i64) -> i64 {
    if whole <= 0 { 0 } else { (i128::from(part) * 10_000 / i128::from(whole)) as i64 }
}

/// The breakdown of `rows` for the period `start..until` and the six months up to `today`. Rows
/// after `today` are left out. "Spent" and its categories are the plan's own (`spent_paise` is the plan's `spending.spent_paise`; `spent`, from
/// `rules::money::spending::spent_by_category`: (category, paise, rows)), so the page and the
/// allowance never disagree; the payees and the six months read the rows.
pub fn breakdown(rows: &[Row], start: Date, until: Date, today: Date, spent_paise: i64, spent: &[(String, i64, i64)]) -> SpendingBreakdown {
    let rows: Vec<&Row> = rows.iter().filter(|r| r.on <= today && r.amount_paise > 0).collect();
    let period: Vec<&Row> = rows.iter().copied().filter(|r| r.on >= start && r.on < until).collect();
    let sum = |it: &mut dyn Iterator<Item = &&Row>| it.map(|r| r.amount_paise).fold(0i64, i64::saturating_add);
    let in_paise = sum(&mut period.iter().filter(|r| is_income(r)));
    let out_paise = spent_paise;
    let refunds_paise = sum(&mut period.iter().filter(|r| !r.debit && r.category == "refund"));

    let mut by_payee: HashMap<String, (String, i64, i64)> = HashMap::new();
    for r in period.iter().filter(|r| is_spend(r)) {
        let Some(name) = r.payee.as_deref().map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()) else { continue };
        let p = by_payee.entry(name.to_lowercase()).or_insert_with(|| (name, 0, 0));
        p.1 = p.1.saturating_add(r.amount_paise);
        p.2 += 1;
    }
    let mut categories: Vec<CategorySpend> =
        spent.iter().map(|(c, paise, count)| CategorySpend { category: c.clone(), label: line_label(c), paise: *paise, count: *count, share_bps: bps(*paise, out_paise) }).collect();
    categories.sort_by(|a, b| b.paise.cmp(&a.paise).then_with(|| a.category.cmp(&b.category)));
    let groups = grouped(&categories, out_paise);
    let mut payees: Vec<PayeeSpend> = by_payee.into_values().map(|(payee, paise, count)| PayeeSpend { payee, paise, count }).collect();
    payees.sort_by(|a, b| b.paise.cmp(&a.paise).then_with(|| a.payee.cmp(&b.payee)));
    payees.truncate(TOP_PAYEES);

    let now = month_index(today);
    let first = now - MONTHS + 1;
    let mut months: Vec<(i32, i64, i64)> = (first..=now).map(|i| (i, 0, 0)).collect();
    for r in &rows {
        let Some(m) = months.get_mut((month_index(r.on) - first) as usize).filter(|_| month_index(r.on) >= first) else { continue };
        if is_income(r) {
            m.1 = m.1.saturating_add(r.amount_paise);
        } else if is_spend(r) {
            m.2 = m.2.saturating_add(r.amount_paise);
        }
    }
    let top = months.iter().map(|m| m.1.max(m.2)).max().unwrap_or(0);
    let months = months
        .into_iter()
        .map(|(i, in_paise, out_paise)| MonthFlow { month: month_key_of_index(i), in_paise, out_paise, in_bps: bps(in_paise, top), out_bps: bps(out_paise, top) })
        .collect();

    SpendingBreakdown { start, until, end: until.previous_day().unwrap_or(until), in_paise, out_paise, refunds_paise, net_paise: in_paise.saturating_sub(out_paise), before: None, categories, groups, payees, months }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn row(on: Date, debit: bool, paise: i64, category: &str, payee: Option<&str>) -> Row {
        Row { on, debit, amount_paise: paise, category: category.into(), payee: payee.map(str::to_string) }
    }

    fn rows() -> Vec<Row> {
        vec![
            row(date!(2026 - 12 - 01), false, 5_000_000, "income", Some("DEMO CORP")),
            row(date!(2026 - 12 - 02), true, 40_000, "food", Some("CAFE EXAMPLE")),
            row(date!(2026 - 12 - 05), true, 20_000, "food", Some("cafe   example")),
            row(date!(2026 - 12 - 06), true, 90_000, "shopping", Some("SHOP EXAMPLE")),
            row(date!(2026 - 12 - 07), true, 10_000, "uncategorized", None),
            // Not spending: a transfer, an investment, money lent; a refund is said on its own.
            row(date!(2026 - 12 - 08), true, 1_000_000, "transfer", Some("KOTAK")),
            row(date!(2026 - 12 - 08), true, 500_000, "investments", Some("SIP")),
            row(date!(2026 - 12 - 09), true, 30_000, "lent", Some("A FRIEND")),
            row(date!(2026 - 12 - 10), false, 5_000, "refund", Some("SHOP EXAMPLE")),
            // Before the period: in the trend, not the period.
            row(date!(2026 - 11 - 20), true, 70_000, "food", Some("CAFE EXAMPLE")),
            row(date!(2026 - 07 - 15), true, 11_000, "travel", Some("PUMP")),
            // Before the six months, and after today: neither.
            row(date!(2026 - 06 - 30), true, 99_000, "food", None),
            row(date!(2026 - 12 - 20), true, 99_000, "food", None),
        ]
    }

    /// The plan's spending for the period (`spent_by_category`), as the handler passes it.
    fn spent() -> Vec<(String, i64, i64)> {
        vec![("food".into(), 60_000, 2), ("uncategorized".into(), 10_000, 1), ("shopping".into(), 90_000, 1)]
    }

    #[test]
    fn the_period_by_category_and_payee() {
        let b = breakdown(&rows(), date!(2026 - 12 - 01), date!(2027 - 01 - 01), date!(2026 - 12 - 16), 160_000, &spent());
        assert_eq!((b.in_paise, b.out_paise, b.refunds_paise, b.net_paise), (5_000_000, 160_000, 5_000, 4_840_000));
        assert_eq!(b.end, date!(2026 - 12 - 31));
        let cats: Vec<(&str, i64, i64, i64)> = b.categories.iter().map(|c| (c.category.as_str(), c.paise, c.count, c.share_bps)).collect();
        assert_eq!(cats, vec![("shopping", 90_000, 1, 5625), ("food", 60_000, 2, 3750), ("uncategorized", 10_000, 1, 625)]);
        let payees: Vec<(&str, i64, i64)> = b.payees.iter().map(|p| (p.payee.as_str(), p.paise, p.count)).collect();
        assert_eq!(payees, vec![("SHOP EXAMPLE", 90_000, 1), ("CAFE EXAMPLE", 60_000, 2)]);
    }

    #[test]
    fn six_months_of_in_and_out() {
        let b = breakdown(&rows(), date!(2026 - 12 - 01), date!(2027 - 01 - 01), date!(2026 - 12 - 16), 160_000, &spent());
        let months: Vec<(&str, i64, i64)> = b.months.iter().map(|m| (m.month.as_str(), m.in_paise, m.out_paise)).collect();
        assert_eq!(months, vec![("2026-07", 0, 11_000), ("2026-08", 0, 0), ("2026-09", 0, 0), ("2026-10", 0, 0), ("2026-11", 0, 70_000), ("2026-12", 5_000_000, 160_000)]);
        assert_eq!((b.months[5].in_bps, b.months[5].out_bps, b.months[4].out_bps), (10_000, 320, 140));
    }

    /// S7-T4: the categories under their groups, the plan's own lines (cards, the reserve) and an
    /// unfiled row each a group of their own; the groups add up to Spent exactly.
    #[test]
    fn groups_hold_their_tags_and_add_up_to_spent() {
        let spent: Vec<(String, i64, i64)> = vec![
            ("food".into(), 60_000, 2),
            ("travel".into(), 30_000, 1),
            ("office_travel".into(), 5_500, 2),
            ("groceries".into(), 20_000, 1),
            ("cards".into(), 40_000, 0),
            ("uncategorized".into(), 10_000, 1),
        ];
        let b = breakdown(&[], date!(2026 - 12 - 01), date!(2027 - 01 - 01), date!(2026 - 12 - 16), 165_500, &spent);
        let groups: Vec<(&str, &str, i64, i64)> = b.groups.iter().map(|g| (g.key.as_str(), g.label.as_str(), g.paise, g.share_bps)).collect();
        assert_eq!(
            groups,
            [("food", "Food", 80_000, 4833), ("cards", "On cards", 40_000, 2416), ("travel", "Travel", 35_500, 2145), ("uncategorized", "Uncategorised", 10_000, 604)]
        );
        assert_eq!(b.groups.iter().map(|g| g.paise).sum::<i64>(), b.out_paise);
        let travel: Vec<(&str, &str, i64)> = b.groups[2].categories.iter().map(|c| (c.category.as_str(), c.label.as_str(), c.paise)).collect();
        assert_eq!(travel, [("travel", "My travel", 30_000), ("office_travel", "Office travel", 5_500)]);
        assert_eq!(b.groups[0].count, 3);
    }

    #[test]
    fn compared_with_the_same_day_of_the_periods_before() {
        let now = || breakdown(&rows(), date!(2026 - 12 - 01), date!(2027 - 01 - 01), date!(2026 - 12 - 16), 160_000, &spent());
        let e = |m: i64, total: i64| Earlier { from: date!(2026 - 11 - 01), by: date!(2026 - 11 - 16), spent_paise: total, spent: vec![("food".into(), m, 1), ("groceries".into(), 5_000, 1)] };
        assert_eq!(compared(now(), &[], None).before, None);
        let two = compared(now(), &[e(70_000, 200_000), e(1, 100_000)], Some(date!(2026 - 11 - 01)));
        assert_eq!(two.before, Some(Before { by: date!(2026 - 11 - 16), paise: 200_000, average_paise: None, cards_from: None }));
        // Food holds eating out and groceries; a group with nothing then is 0, not unknown.
        let by: Vec<(&str, Option<i64>)> = two.groups.iter().map(|g| (g.key.as_str(), g.before_paise)).collect();
        assert!(by.contains(&("food", Some(75_000))) && by.contains(&("uncategorized", Some(0))), "{by:?}");
        let three = compared(now(), &[e(1, 200_000), e(1, 100_000), e(1, 0)], Some(date!(2026 - 11 - 11))).before.unwrap();
        // The cards were first read part of the way in: it says from when.
        assert_eq!((three.average_paise, three.cards_from), (Some(100_000), Some(date!(2026 - 11 - 11))));
    }

    #[test]
    fn nothing_yet_is_all_zero() {
        let b = breakdown(&[], date!(2026 - 12 - 01), date!(2027 - 01 - 01), date!(2026 - 12 - 16), 0, &[]);
        assert_eq!((b.out_paise, b.categories.len(), b.payees.len(), b.months.len()), (0, 0, 0, 6));
        assert!(b.months.iter().all(|m| m.in_bps == 0 && m.out_bps == 0));
    }
}

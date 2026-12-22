use time::macros::date;

use super::*;
use crate::rules::money::input::{BankRow, Role};
use crate::rules::money::test_fixtures::fixture;

fn base() -> MonthReview {
    MonthReview {
        start: date!(2026 - 10 - 30),
        end: date!(2026 - 11 - 29),
        income_paise: 9_500_000,
        planned_income_paise: 9_500_000,
        spent_paise: 400_000,
        allowance_paise: 539_700,
        dates_spent_paise: None,
        dates_allowance_paise: None,
        moved_to_savings_paise: 0,
        planned_move_paise: 0,
        goals: vec![],
        good_weeks: 0,
        weeks: 0,
        top: vec![],
        sentences: vec![],
        before: None,
        previous: None,
        next: None,
    }
}

#[test]
fn within_allowance_leads_with_spare() {
    let r = MonthReview { moved_to_savings_paise: 10_000, planned_move_paise: 20_000, ..base() };
    assert_eq!(sentences(&r)[0], "You spent ₹4,000 of your ₹5,397: ₹1,397 to spare.");
}

#[test]
fn over_says_when_it_starts_again() {
    let r = MonthReview { spent_paise: 600_000, ..base() };
    assert_eq!(sentences(&r), vec!["You spent ₹6,000, ₹603 over your ₹5,397; the new allowance started on 30 Nov.".to_string()]);
}

#[test]
fn short_move_says_where_the_rest_is() {
    let r = MonthReview { moved_to_savings_paise: 100_000, planned_move_paise: 300_000, ..base() };
    assert_eq!(sentences(&r)[1], "₹1,000 of ₹3,000 went to savings; the rest is in this period's move.");
    let full = MonthReview { moved_to_savings_paise: 300_000, planned_move_paise: 300_000, ..base() };
    assert_eq!(sentences(&full)[1], "₹3,000 went to savings, all of the plan.");
}

#[test]
fn good_news_comes_before_bad() {
    let r = MonthReview { spent_paise: 600_000, moved_to_savings_paise: 300_000, planned_move_paise: 300_000, good_weeks: 3, weeks: 4, ..base() };
    let s = sentences(&r);
    assert_eq!(s[0], "₹3,000 went to savings, all of the plan.");
    assert_eq!(s[1], "3 good weeks of 4.");
    assert!(s[2].starts_with("You spent ₹6,000"));
}

#[test]
fn no_weeks_no_week_sentence() {
    assert!(sentences(&base()).iter().all(|s| !s.contains("good weeks")));
    let with = MonthReview { good_weeks: 2, weeks: 4, ..base() };
    assert!(sentences(&with).contains(&"2 good weeks of 4.".to_string()));
}

fn row(id: &str, on: time::Date, amount: i64, category: &str) -> BankRow {
    BankRow { txn_id: id.into(), on, amount, debit: true, account_id: "hdfc".into(), role: Role::Spending, spends: true, category: category.into(), personal_extra: false, pass_through: false, moved: false }
}

#[test]
fn top_groups_by_category_and_keeps_five() {
    let mut input = fixture();
    let (from, to) = (date!(2026 - 10 - 01), date!(2026 - 10 - 05));
    input.bank_rows = vec![
        row("a", date!(2026 - 10 - 02), 3_000, "eating_out"),
        row("b", date!(2026 - 10 - 03), 2_000, "eating_out"),
        row("c", date!(2026 - 10 - 03), 9_000, "shopping"),
        row("d", date!(2026 - 10 - 03), 100, "c1"),
        row("e", date!(2026 - 10 - 03), 200, "c2"),
        row("f", date!(2026 - 10 - 03), 300, "c3"),
        row("g", date!(2026 - 10 - 03), 400, "c4"),
        row("h", date!(2026 - 10 - 09), 99_999, "late"),
    ];
    input.commitments.clear();
    let top = top_categories(&input, from, to);
    assert_eq!(top.len(), 5);
    assert_eq!((top[0].category.as_str(), top[0].paise), ("Shopping", 9_000));
    assert_eq!((top[1].category.as_str(), top[1].paise), ("Eating out", 5_000));
    assert!(top.iter().all(|c| c.category != "Late" && c.category != "C1"), "{top:?}");
}

fn credit(id: &str, on: time::Date, amount: i64, category: &str, pass_through: bool) -> BankRow {
    BankRow { debit: false, pass_through, ..row(id, on, amount, category) }
}

#[test]
fn income_is_what_actually_came_in() {
    let mut input = fixture();
    let (from, to) = (date!(2026 - 10 - 30), date!(2026 - 11 - 29));
    input.bank_rows = vec![
        credit("late-pay", date!(2026 - 11 - 03), 9_000_000, "income", false),
        credit("extra", date!(2026 - 11 - 15), 100_000, "income", false),
        credit("refund", date!(2026 - 11 - 16), 50_000, "refund", false),
        credit("own-move", date!(2026 - 11 - 17), 700_000, "transfer", false),
        credit("cred", date!(2026 - 11 - 18), 30_000, "income", true),
        credit("next-period", date!(2026 - 11 - 30), 9_500_000, "income", false),
        row("spend", date!(2026 - 11 - 05), 1_000, "income"),
    ];
    assert_eq!(income_received(&input, from, to), 9_100_000);
}

#[test]
fn one_good_week_is_singular() {
    let r = MonthReview { good_weeks: 1, weeks: 4, ..base() };
    assert!(sentences(&r).contains(&"1 good week of 4.".to_string()));
}

//! The weekly check. Monday weeks (week_start 1); today is Wednesday 2026-12-16.

use proptest::prelude::*;
use time::macros::date;
use time::{Date, Duration};

use super::message::{end_of_week, end_of_week_push};
use super::*;
use crate::rules::money::input::{Bucket, CommitmentIn, Role};
use crate::rules::money::spending::spend_seen;
use crate::rules::money::test_fixtures::{commitment, fixture, HDFC};

const MONDAY: i64 = 1;
const TODAY: Date = date!(2026 - 12 - 16);

pub(super) fn row(id: &str, on: Date, paise: i64, debit: bool, category: &str, merchant: &str) -> SpendRowIn {
    SpendRowIn {
        row: BankRow {
            txn_id: id.into(),
            on,
            amount: paise,
            debit,
            account_id: "hdfc".into(),
            role: Role::Spending, spends: true,
            category: category.into(),
            personal_extra: false, pass_through: false,
            moved: false,
        },
        merchant: merchant.into(),
        from_card: false,
        dates_linked: false,
        spread_covered: 0,
        matched: false,
    }
}

#[test]
fn check_refusal_this_week_and_last_only() {
    assert_eq!(check_refusal(date!(2026 - 12 - 17), TODAY, MONDAY), Some("That day hasn't happened yet."));
    assert_eq!(check_refusal(date!(2026 - 12 - 06), TODAY, MONDAY), Some("Only this week and last week can be changed."));
    assert_eq!(check_refusal(date!(2026 - 12 - 07), TODAY, MONDAY), None);
    assert_eq!(check_refusal(date!(2026 - 12 - 16), TODAY, MONDAY), None);
}

#[test]
fn spent_within_means_is_the_weeks_share() {
    // A synthetic personal allowance (F-M19): ₹6,000 over 30 days → ₹1,400 a week.
    assert_eq!(share(600_000, 30), 140_000);
    assert_eq!(share(100_000, 30), 23_333, "floored");
    assert_eq!(share(600_000, 0), 0);
    assert_eq!(share(-5, 30), 0);
    assert!(verdict(3, 5, 140_000, 140_000, 3, 5).within_means);
    assert!(!verdict(3, 5, 140_001, 140_000, 3, 5).within_means);
}

#[test]
fn a_good_week_needs_all_three() {
    let v = verdict(3, 5, 200_000, 250_000, 3, 5);
    assert_eq!((v.met, v.good, v.gym_met, v.healthy_met, v.within_means), (3, true, true, true, true));
    let v = verdict(2, 5, 200_000, 250_000, 3, 5);
    assert_eq!((v.met, v.good, v.gym_met), (2, false, false));
}

#[test]
fn week_spent_counts_only_personal() {
    let (from, to) = (date!(2026 - 12 - 14), date!(2026 - 12 - 20));
    let mut card = row("card", date!(2026 - 12 - 15), 70_000, true, "shopping", "a shop");
    card.row.account_id = "card1".into();
    (card.row.role, card.row.spends) = (Role::Other, false);
    card.from_card = true;
    let mut dates = row("date", date!(2026 - 12 - 15), 90_000, true, "food", "a cafe");
    dates.dates_linked = true;
    // The money engine matched it to a fixed payment due that day (S4-R9).
    let mut fixed_row = row("fixed", date!(2026 - 12 - 16), 120_000, true, "uncategorized", "someone");
    fixed_row.matched = true;
    let rows = vec![
        row("food", date!(2026 - 12 - 14), 50_000, true, "food", "a cafe"),
        card,
        row("rent", date!(2026 - 12 - 15), 100_000, true, "rent", "landlord"),
        row("refund", date!(2026 - 12 - 15), 30_000, false, "refund", "a shop"),
        dates,
        fixed_row,
    ];
    let treats = [(date!(2026 - 12 - 15), 40_000), (date!(2026 - 12 - 01), 99_999)];
    // The card counts by the month's card figure (S4-R10), never by its row: the row is here too
    // and is not counted twice.
    let card_days = [(date!(2026 - 12 - 15), 70_000), (date!(2026 - 12 - 21), 5_000)];
    assert_eq!(week_spent(&rows, &card_days, &treats, from, to), 50_000 + 70_000 - 30_000 - 40_000);
}

#[test]
fn week_spent_leaves_out_other_weeks_pass_through_and_emergencies() {
    let (from, to) = (date!(2026 - 12 - 14), date!(2026 - 12 - 20));
    let mut cred = row("cred", date!(2026 - 12 - 14), 10_000, true, "shopping", "x");
    cred.row.pass_through = true;
    let mut reserve = row("res", date!(2026 - 12 - 14), 10_000, true, "shopping", "x");
    (reserve.row.role, reserve.row.spends) = (Role::Reserve, false);
    let rows = vec![
        row("before", date!(2026 - 12 - 13), 10_000, true, "food", "x"),
        row("after", date!(2026 - 12 - 21), 10_000, true, "food", "x"),
        cred,
        reserve,
        row("er", date!(2026 - 12 - 15), 1_000_000, true, "health", "hospital"),
        row("big refund", date!(2026 - 12 - 15), 5_000, false, "refund", "x"),
    ];
    assert_eq!(week_spent(&rows, &[], &[], from, to), 995_000, "health counts, net of refund");
}

#[test]
fn run_counts_good_weeks_in_a_row() {
    let w = |n: i64| date!(2026 - 11 - 16) + Duration::weeks(n);
    // F-I11: the not-good week breaks the run, so this week (good) and the one before count.
    assert_eq!(run(&[(w(0), true, true), (w(1), true, true), (w(2), false, true), (w(3), true, true), (w(4), true, false)]), 2);
    assert_eq!(run(&[(w(0), true, true), (w(1), true, true), (w(2), true, false)]), 3);
    // This week not good yet: neither counts nor breaks.
    assert_eq!(run(&[(w(0), true, true), (w(1), true, true), (w(2), false, true), (w(3), true, true), (w(4), false, false)]), 1);
    // Last week, decided and not good, breaks it.
    assert_eq!(run(&[(w(0), true, true), (w(1), false, true), (w(2), false, false)]), 0);
    assert_eq!(run(&[]), 0);
    assert_eq!(best_run(&[(w(0), true, true), (w(1), true, true), (w(2), false, true), (w(3), true, true), (w(4), false, false)]), 2);
    assert_eq!(best_run(&[(w(0), false, true), (w(1), true, true), (w(2), true, true), (w(3), false, false)]), 2);
}

#[test]
fn ordinals() {
    assert_eq!(ordinal(2), "second");
    assert_eq!(ordinal(3), "third");
    assert_eq!(ordinal(10), "tenth");
    assert_eq!(ordinal(11), "11th");
    assert_eq!(ordinal(12), "12th");
    assert_eq!(ordinal(13), "13th");
    assert_eq!(ordinal(21), "21st");
    assert_eq!(ordinal(22), "22nd");
    assert_eq!(ordinal(23), "23rd");
    assert_eq!(ordinal(111), "111th");
}

#[test]
fn end_of_week_copy() {
    let good = verdict(3, 5, 0, 1, 3, 5);
    let monday = date!(2026 - 12 - 21);
    assert_eq!(end_of_week(&good, 2, Some(75_000), monday), "3 of 3 this week, your second good week in a row. Treat jar ₹750.");
    assert_eq!(end_of_week(&good, 1, Some(75_000), monday), "3 of 3 this week: a good week. Treat jar ₹750.");
    let no_gym = verdict(2, 5, 0, 1, 3, 5);
    assert_eq!(end_of_week(&no_gym, 0, Some(75_000), monday), "2 of 3 this week, nearly there. Next week, the gym makes it a good one.");
    let only_gym = verdict(3, 0, 2, 1, 3, 5);
    assert_eq!(
        end_of_week(&only_gym, 0, Some(0), monday),
        "1 of 3 this week, nearly there. Next week, eating well and spending within your means makes it a good one."
    );
    let none = verdict(0, 0, 2, 1, 3, 5);
    assert_eq!(
        end_of_week(&none, 0, None, monday),
        "A fresh week starts Monday. The gym, eating well and spending within your means make it a good one."
    );
    // Push: counts only, never an amount.
    assert_eq!(end_of_week_push(&good, 2), "3 of 3 this week, your second good week in a row.");
    assert_eq!(end_of_week_push(&good, 1), "3 of 3 this week: a good week.");
    assert_eq!(end_of_week_push(&no_gym, 0), "2 of 3 this week. Next week is a fresh start.");
    assert_eq!(end_of_week_push(&none, 0), "0 of 3 this week. Next week is a fresh start.");
    for (v, r) in [(good, 1), (good, 5), (no_gym, 0), (only_gym, 0), (none, 0)] {
        assert!(!end_of_week_push(&v, r).contains('₹'));
    }
}

#[test]
fn week_spent_leaves_out_what_pays_a_spread_payment() {
    // S4-R7: an office-travel-style spread payment paid by fares; the money engine says the fare
    // pays it, so the week is still within means.
    let (from, to) = (date!(2026 - 12 - 14), date!(2026 - 12 - 20));
    let mut fare = row("fare", date!(2026 - 12 - 15), 60_000, true, "transport", "a cab");
    fare.spread_covered = 50_000;
    let rows = vec![row("food", date!(2026 - 12 - 14), 100_000, true, "food", "a cafe"), fare];
    let spent = week_spent(&rows, &[], &[], from, to);
    assert_eq!(spent, 100_000 + 10_000, "only the fare past the spread payment is spending");
    assert!(verdict(3, 5, spent, share(600_000, 30), 3, 5).within_means);
}

#[test]
fn the_week_counts_what_the_month_counts_around_a_fixed_payment() {
    // S4-R9 (the review's probe): a ₹1,200 payment due 12 Dec, ₹1,200 debits on 12 and 14 Dec.
    // The month matches the 12th and counts the 14th; so must the week of 14-20 Dec.
    let fixed = CommitmentIn { id: "fixed".into(), ..commitment("Fixed", 1_200, 12, Some(HDFC), Bucket::Needs) };
    let bank = |id: &str, on: Date| row(id, on, 120_000, true, "uncategorized", "someone").row;
    let mut input = fixture();
    input.bank_rows = vec![bank("d12", date!(2026 - 12 - 12)), bank("d14", date!(2026 - 12 - 14))];
    input.commitments = vec![fixed];
    let seen = spend_seen(&input, date!(2026 - 11 - 30), date!(2026 - 12 - 20));
    assert_eq!(seen.spent, 120_000);
    assert_eq!(seen.matched, vec!["d12".to_string()]);
    let rows: Vec<SpendRowIn> = input
        .bank_rows
        .iter()
        .map(|r| SpendRowIn { matched: seen.matched.contains(&r.txn_id), ..row(&r.txn_id, r.on, r.amount, true, "uncategorized", "someone") })
        .collect();
    assert_eq!(week_spent(&rows, &[], &[], date!(2026 - 12 - 14), date!(2026 - 12 - 20)), 120_000);

    // A card debit equal to a fixed payment charged to that card is the month's spending too: the
    // month counts the card's own figure (S4-R10), which the card days carry; the row never counts.
    let mut card = row("card", date!(2026 - 12 - 14), 120_000, true, "uncategorized", "someone");
    card.row.account_id = "card1".into();
    (card.row.role, card.row.spends) = (Role::Other, false);
    card.from_card = true;
    assert_eq!(week_spent(std::slice::from_ref(&card), &[], &[], date!(2026 - 12 - 14), date!(2026 - 12 - 20)), 0);
    assert_eq!(week_spent(&[card], &[(date!(2026 - 12 - 14), 120_000)], &[], date!(2026 - 12 - 14), date!(2026 - 12 - 20)), 120_000);
}

#[test]
fn end_of_week_without_a_jar_leaves_out_the_jar() {
    // S4-R8: no jar, or one that hasn't started: no "Treat jar ₹0."
    let good = verdict(3, 5, 0, 1, 3, 5);
    let monday = date!(2026 - 12 - 21);
    assert_eq!(end_of_week(&good, 1, None, monday), "3 of 3 this week: a good week.");
    assert_eq!(end_of_week(&good, 3, None, monday), "3 of 3 this week, your third good week in a row.");
    assert_eq!(end_of_week(&good, 1, Some(0), monday), "3 of 3 this week: a good week. Treat jar ₹0.");
}

proptest! {
    #[test]
    fn prop_week_spent_is_between_zero_and_the_debits(
        rows in proptest::collection::vec((0i64..14, 1i64..500_000, any::<bool>(), 0usize..5, any::<bool>()), 0..20),
        treats in proptest::collection::vec((0i64..14, 0i64..200_000), 0..4),
    ) {
        const CATS: [&str; 5] = ["food", "shopping", "rent", "refund", "uncategorized"];
        let start = date!(2026 - 12 - 07);
        let rows: Vec<SpendRowIn> = rows
            .iter()
            .enumerate()
            .map(|(i, (d, amt, debit, c, linked))| {
                let mut r = row(&i.to_string(), start + Duration::days(*d), *amt, *debit, CATS[*c], "m");
                r.dates_linked = *linked;
                r
            })
            .collect();
        let treats: Vec<(Date, i64)> = treats.iter().map(|(d, a)| (start + Duration::days(*d), *a)).collect();
        let (from, to) = (date!(2026 - 12 - 14), date!(2026 - 12 - 20));
        let s = week_spent(&rows, &[], &treats, from, to);
        let debits: i64 = rows.iter().filter(|r| r.row.debit && r.row.on >= from && r.row.on <= to).map(|r| r.row.amount).sum();
        prop_assert!(s >= 0 && s <= debits);
        // A moved treat never raises the week's spend.
        prop_assert!(week_spent(&rows, &[], &[], from, to) >= s);
    }

    #[test]
    fn prop_run_is_at_most_the_best_run(goods in proptest::collection::vec(any::<bool>(), 0..20), this_good in any::<bool>()) {
        let mut weeks: Vec<(Date, bool, bool)> =
            goods.iter().enumerate().map(|(i, g)| (date!(2026 - 01 - 05) + Duration::weeks(i as i64), *g, true)).collect();
        weeks.push((date!(2026 - 01 - 05) + Duration::weeks(goods.len() as i64), this_good, false));
        let r = run(&weeks);
        prop_assert!(r <= best_run(&weeks));
        prop_assert!(r as usize <= weeks.len());
    }
}

use time::macros::date;

use super::*;
use crate::rules::money::input::{AnswerIn, PlanInput};
use crate::rules::money::questions::{AnswerKind, AnswerPart};
use crate::rules::money::test_fixtures::{fixture, gold, owner_shape, HDFC, KOTAK};
use crate::rules::money::{plan, Plan};

/// `gold()` with its ₹31,870 withdrawal answered "Invested": it took ₹6,345 out of Backup (no
/// refill pace) and ₹494 out of Emergency (refilling at ₹24,000 a month).
fn gold_dipped() -> Plan {
    let mut i = gold();
    i.answers.push(AnswerIn {
        txn_id: "t-gold".into(),
        parts: vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: 3_187_000, goal_id: None, commitment_id: None }],
    });
    plan(&i)
}

/// The fixture with no reserve: everything is paid from HDFC.
fn no_reserve() -> PlanInput {
    let mut i = fixture();
    i.accounts.retain(|a| a.id != KOTAK);
    for c in &mut i.commitments {
        c.account_id = Some(HDFC.into());
    }
    for c in &mut i.cards {
        c.pay_from = Some(HDFC.into());
    }
    i
}

#[test]
fn myself_is_safe_to_spend_of_personal_allowance() {
    for p in [plan(&fixture()), plan(&owner_shape()), plan(&gold())] {
        let m = p.pots.myself;
        assert_eq!(m.left_paise, p.safe_to_spend.paise);
        assert_eq!(m.of_paise, p.spending.personal_allowance_paise);
        assert_eq!(m.held_back_paise, (p.spending.personal_left_paise - p.safe_to_spend.paise).max(0));
        assert_eq!(m.days_left, p.period.days_left);
    }
}

#[test]
fn dates_is_for_dates_of_dates_allowance() {
    let p = plan(&owner_shape());
    let d = p.pots.dates.expect("owner_shape has a Dates budget");
    let spending = p.spending.dates.unwrap();
    assert_eq!(d.left_paise, p.cash.for_dates);
    assert_eq!(d.of_paise, spending.allowance_paise);
    assert_eq!(d.held_back_paise, (spending.left_paise - p.cash.for_dates).max(0));
}

#[test]
fn per_day_floors_and_zero_days_is_left() {
    assert_eq!(per_day(100_000, 7), 14_285);
    assert_eq!(per_day(100_000, 0), 100_000);
    assert_eq!(per_day(-7, 2), -4, "rounded down");
    let p = pot(100_000, 200_000, 150_000, 0);
    assert_eq!((p.per_day_paise, p.held_back_paise), (100_000, 50_000));
    assert_eq!(pot(100_000, 200_000, 90_000, 3).held_back_paise, 0, "never below 0 (M-1)");
}

#[test]
fn needs_sums_plan_fixed() {
    for p in [plan(&fixture()), plan(&gold())] {
        assert!(!p.fixed.is_empty());
        assert_eq!(p.pots.needs.left_paise, p.fixed.iter().map(|f| f.left_paise).sum::<i64>());
        assert_eq!(p.pots.needs.of_paise, p.fixed.iter().map(|f| f.amount_paise).sum::<i64>());
    }
}

#[test]
fn savings_refill_matches_back_on_track_by() {
    let p = gold_dipped();
    let s = &p.pots.savings;
    let dipped: Vec<_> = p.budget.goals.iter().filter(|g| g.back_on_track_by.is_some()).collect();
    assert_eq!(dipped.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["emergency"], "Backup's draw has no pace");
    assert_eq!(s.dipped_paise, 49_400);
    assert_eq!(s.back_on_track_by, Some(date!(2027 - 01 - 01)));
    assert_eq!(s.back_on_track_by, dipped.iter().filter_map(|g| g.back_on_track_by).max());
    assert_eq!(s.refill.last().map(|r| r.month.as_str()), Some("2026-12"), "the month before January");
    let lack: i64 = dipped.iter().map(|g| (g.target_paise - g.saved_paise).max(0)).sum();
    assert_eq!(s.refill.iter().map(|r| r.paise).sum::<i64>(), s.dipped_paise.min(lack));
    assert_eq!(s.account_id.as_deref(), Some(KOTAK));
    assert_eq!(s.gap_paise, 0);
}

#[test]
fn refill_spreads_over_months_at_the_pace() {
    use crate::rules::money::input::{GoalBucket, GoalDraw, GoalIn};
    // ₹5,000 taken in November, refilling at ₹2,000 a month: Nov 2,000, Dec 2,000, Jan 1,000;
    // back on track 1 Feb. Seen on 10 Dec: November has refilled already.
    let mut g = GoalIn::new("g", "G", 10_000_000, 1, GoalBucket::Needs);
    g.saved = 5_000_000;
    g.draws = vec![GoalDraw { amount: 500_000, on: date!(2026 - 11 - 20), refill_monthly: 200_000 }];
    let rows = crate::rules::money::goals::refills(&g);
    let m = |d| crate::rules::dates::month_index(d);
    assert_eq!(rows, [(m(date!(2026 - 11 - 01)), 200_000), (m(date!(2026 - 12 - 01)), 200_000), (m(date!(2027 - 01 - 01)), 100_000)]);
    let mut i = gold();
    i.goals.push(g);
    let p = plan(&i);
    let s = &p.pots.savings;
    assert_eq!(s.back_on_track_by, Some(date!(2027 - 02 - 01)));
    assert_eq!(s.refill, [RefillMonth { month: "2026-12".into(), paise: 200_000 }, RefillMonth { month: "2027-01".into(), paise: 100_000 }]);
}

#[test]
fn pots_without_dates_or_reserve() {
    let p = plan(&no_reserve());
    assert!(p.pots.dates.is_none());
    assert_eq!(p.pots.savings, SavingsOut::default());
    assert!(p.pots.savings.refill.is_empty());
    assert!(!p.month_line.is_empty());
}

#[test]
fn month_line_leads_with_good_then_first_fix() {
    let mut rich = owner_shape();
    rich.accounts[0].balance += 5_000_000;
    let fine = plan(&rich);
    let d = fine.pots.dates.unwrap();
    assert_eq!((fine.spending.overspend_paise, fine.pots.savings.gap_paise, fine.pots.savings.dipped_paise), (0, 0, 0));
    assert_eq!(fine.month_line, format!("On track: {} left for you and {} for Dates until 30 Oct.", format_inr(fine.pots.myself.left_paise), format_inr(d.left_paise)));
    assert_eq!(fine.month_line, "On track: ₹4,164.34 left for you and ₹16,000 for Dates until 30 Oct.");

    let alone = plan(&fixture());
    assert_eq!(alone.month_line, format!("On track: {} left for you until 30 Oct.", format_inr(alone.pots.myself.left_paise)));

    let short = plan(&gold());
    assert_eq!(short.month_line, "Spending is on track; savings are ₹6,839 short of what they hold for goals and bills.");

    let dipped = gold_dipped();
    assert_eq!(dipped.month_line, "Spending is on track; savings are ₹494 short, back on track by January.");
}

#[test]
fn month_line_overspent_says_when_the_allowance_starts_again() {
    let mut p = plan(&owner_shape());
    p.spending.overspend_paise = 123_400;
    p.month_line = month_line(&p);
    assert_eq!(p.month_line, "Savings are on track; spending is ₹1,234 over, and your allowance starts again on 30 Oct.");
    p.pots.savings.dipped_paise = 50_000;
    assert_eq!(month_line(&p), "Spending is ₹1,234 over, and your allowance starts again on 30 Oct.");
    p.spending.overspend_paise = 0;
    p.pots.savings.dipped_paise = 0;
    p.pots.savings.gap_paise = 70_000;
    assert_eq!(month_line(&p), "Spending is on track; savings are ₹700 short of what they hold for goals and bills.");
}


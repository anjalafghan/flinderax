//! The week as the plan says it. Monday weeks; pay on the 17th.

use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::rules::money::input::{BankRow, Bucket, CommitmentIn, IncomeIn, Role, TakeBackIn};
use crate::rules::money::test_fixtures::{commitment, fixture, HDFC};
use crate::rules::money::{budget, plan};
use crate::rules::week::{TickIn, WeekIn};

fn bank(id: &str, on: Date, paise: i64, category: &str) -> BankRow {
    BankRow { txn_id: id.into(), on, amount: paise, debit: true, account_id: HDFC.into(), role: Role::Spending, spends: true, category: category.into(), personal_extra: false, pass_through: false, moved: false }
}

fn spend(r: &BankRow) -> SpendRowIn {
    SpendRowIn { row: r.clone(), merchant: "someone".into(), from_card: false, dates_linked: false, spread_covered: 0, matched: false }
}

/// The fixture on `today`, paid on the 17th, with `rows` (oldest first) read as the loader reads
/// them: those from the pay period's start as the plan's own bank rows, the rest as the week's
/// ledger, every one a week row.
fn input(today: Date, rows: &[BankRow], commitments: Vec<CommitmentIn>) -> PlanInput {
    let mut i = fixture();
    i.today = today;
    i.incomes = vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 7_549_900, day: 17, account_id: Some(HDFC.into()) }];
    i.commitments = commitments;
    let start = Period::of(today, &i.incomes).start;
    i.bank_rows = rows.iter().filter(|r| r.on >= start).cloned().collect();
    i.week = WeekIn {
        week_start_day: 1,
        gym_target: 3,
        healthy_target: 5,
        rows: rows.iter().map(spend).collect(),
        ledger: rows.iter().filter(|r| r.on < start).cloned().collect(),
        ..WeekIn::default()
    };
    i
}

fn out(i: &PlanInput) -> WeekOut {
    let period = Period::of(i.today, &i.incomes);
    week_out(i, &budget::budget(i, budget::period_money_month(&period, i)), &period, None)
}

/// S4-R9: the week of 14-20 Dec spans payday (17 Dec). A ₹1,200 payment due the 15th is matched in
/// the old period, a ₹800 one due the 18th in the new; a spread ₹300 fare payment takes ₹300 of a
/// ₹500 fare in each period. The week counts the ₹500 meal and ₹200 of each fare, as the months do.
#[test]
fn a_week_across_payday_takes_each_part_from_its_own_period() {
    let travel = CommitmentIn { id: "travel".into(), category: "transport".into(), spread: true, ..commitment("Travel", 300, 1, Some(HDFC), Bucket::Needs) };
    let commitments = vec![
        CommitmentIn { id: "a".into(), ..commitment("A", 1_200, 15, Some(HDFC), Bucket::Needs) },
        CommitmentIn { id: "b".into(), ..commitment("B", 800, 18, Some(HDFC), Bucket::Needs) },
        travel,
    ];
    let rows = [
        bank("d15", date!(2026 - 12 - 15), 120_000, "uncategorized"),
        bank("fare15", date!(2026 - 12 - 15), 50_000, "transport"),
        bank("meal16", date!(2026 - 12 - 16), 50_000, "food"),
        bank("d18", date!(2026 - 12 - 18), 80_000, "uncategorized"),
        bank("fare18", date!(2026 - 12 - 18), 50_000, "transport"),
    ];
    let i = input(date!(2026 - 12 - 20), &rows, commitments);
    let w = out(&i);
    assert_eq!(w.this.start, date!(2026 - 12 - 14));
    assert_eq!(w.this.spent_paise, 50_000 + 20_000 + 20_000);
    let flagged = flagged(&i, &Period::of(i.today, &i.incomes));
    let get = |id: &str| flagged.iter().find(|s| s.row.txn_id == id).unwrap();
    assert!(get("d15").matched && get("d18").matched && !get("meal16").matched);
    assert_eq!((get("fare15").spread_covered, get("fare18").spread_covered), (30_000, 30_000));
    // The current period's figure is the month's own.
    assert_eq!(plan(&i).spending.spent_paise - i.cards.iter().filter_map(|c| c.spent_this_period).sum::<i64>(), 20_000);
}

/// S7-T1: a top-up into the Rail wallet the owner filed Office travel by hand is a move of her own
/// money, in the week as in the month: never spending, and taken as the top-up (matched).
#[test]
fn a_wallet_top_up_is_never_the_weeks_spending() {
    // A ₹100 budget: the ₹300 top-up pays it and goes past it, and none of it is spending.
    use crate::rules::money::input::{AccountIn, Kind};
    let office = CommitmentIn { id: "office".into(), category: "office_travel".into(), spread: true, ..commitment("Office travel", 100, 1, Some(HDFC), Bucket::Needs) };
    let top = bank("top", date!(2026 - 12 - 18), 30_000, "office_travel");
    let credit = BankRow { txn_id: "credit".into(), account_id: "rwallet".into(), role: Role::Other, debit: false, category: "transfer".into(), ..top.clone() };
    let mut i = input(date!(2026 - 12 - 20), &[top, credit], vec![office]);
    let wallet = crate::rules::money::test_fixtures::acct("rwallet", "Rail wallet", 30_000, false, Role::Other);
    i.accounts.push(AccountIn { kind: Kind::Wallet, default_category: Some("office_travel".into()), ..wallet });
    assert_eq!(out(&i).this.spent_paise, 0);
    assert!(flagged(&i, &Period::of(i.today, &i.incomes)).iter().find(|s| s.row.txn_id == "top").unwrap().matched);
}

/// A week is frozen once today is 14 days after its start; a frozen one is never frozen again; the
/// run reads frozen verdicts, then last week, then this week once it is good.
#[test]
fn weeks_are_due_to_freeze_two_weeks_after_they_start() {
    let mut i = input(date!(2026 - 12 - 16), &[], Vec::new());
    i.week.unfrozen_from = Some(date!(2026 - 11 - 23));
    i.week.gym_target = 1;
    i.week.healthy_target = 1;
    for d in [date!(2026 - 11 - 30), date!(2026 - 12 - 07), date!(2026 - 12 - 14)] {
        for habit in [Habit::Gym, Habit::Healthy] {
            i.week.ticks.push(TickIn { day: d, habit, done: true });
        }
    }
    let w = out(&i);
    let due: Vec<(Date, bool)> = w.to_freeze.iter().map(|r| (r.week_start, r.good)).collect();
    assert_eq!(due, vec![(date!(2026 - 11 - 23), false), (date!(2026 - 11 - 30), true)], "7 Dec is last week: it waits until the 21st");
    assert_eq!((w.run, w.best_run), (3, 3));
    assert_eq!(w.ended.as_deref(), Some("3 of 3 this week, your second good week in a row."));
    assert!(w.last.decided && !w.this.decided);

    // Once frozen, a week is not due again, and its frozen verdict stands for the run.
    i.week.results = w.to_freeze.iter().map(|r| WeekResultIn { good: true, ..*r }).collect();
    i.week.unfrozen_from = Some(date!(2026 - 12 - 07));
    let w = out(&i);
    assert!(w.to_freeze.is_empty());
    assert_eq!((w.run, w.best_run), (4, 4), "the frozen 23 Nov verdict (good) is read, not worked out again");
    // Last week never ticked: no end-of-week words.
    i.week.ticks.retain(|t| t.day != date!(2026 - 12 - 07));
    assert_eq!(out(&i).ended, None);
}

/// F-I2: a moved treat is left out of the week's spend and never changes the share.
#[test]
fn a_moved_treat_leaves_the_share_unchanged() {
    let rows = [bank("meal", date!(2026 - 12 - 15), 300_000, "food")];
    let before = out(&input(date!(2026 - 12 - 16), &rows, Vec::new()));
    let mut i = input(date!(2026 - 12 - 16), &rows, Vec::new());
    i.take_backs.push(TakeBackIn {
        id: "t".into(),
        goal_id: None,
        reason: TakeBackReason::Treat,
        amount: 100_000,
        on: date!(2026 - 12 - 15),
        to_spending: true,
        moved_on: Some(date!(2026 - 12 - 15)),
    });
    let after = out(&i);
    assert_eq!(after.this.share_paise, before.this.share_paise);
    assert_eq!((before.this.spent_paise, after.this.spent_paise), (300_000, 200_000));
}

/// Days: an answered tick, a day that can no longer change, a day with eating out.
#[test]
fn days_say_what_was_answered() {
    let rows = [bank("meal", date!(2026 - 12 - 15), 30_000, "food")];
    let mut i = input(date!(2026 - 12 - 16), &rows, Vec::new());
    i.week.ticks.push(TickIn { day: date!(2026 - 12 - 14), habit: Habit::Gym, done: false });
    let w = out(&i);
    let day = |d: Date| w.this.days.iter().find(|x| x.day == d).unwrap();
    assert_eq!((day(date!(2026 - 12 - 14)).gym, day(date!(2026 - 12 - 14)).healthy), (Some(false), None));
    assert!(day(date!(2026 - 12 - 15)).eating_out && !day(date!(2026 - 12 - 14)).eating_out);
    assert!(day(date!(2026 - 12 - 16)).can_change && !day(date!(2026 - 12 - 17)).can_change);
    assert_eq!(w.food.len(), 1);
    assert_eq!(w.this.end, date!(2026 - 12 - 14) + Duration::days(6));
}

/// S4-R13: a week across payday (14-20 Dec, paid on the 17th) takes 3 days at the 30-day period's
/// daily share (17 Nov to 16 Dec) and 4 at the 31-day one's, each as planned on the week's last day.
#[test]
fn a_week_across_payday_takes_each_days_share_from_its_own_period() {
    let i = input(date!(2026 - 12 - 20), &[], Vec::new());
    let old = Period::of(date!(2026 - 12 - 16), &i.incomes);
    let new = Period::of(date!(2026 - 12 - 17), &i.incomes);
    assert_eq!((old.days_total, new.days_total), (30, 31));
    let personal = |p: &Period| budget::budget(&i, budget::period_money_month(p, &i)).personal.paise;
    let want = personal(&old) * 3 / 30 + personal(&new) * 4 / 31;
    assert_eq!(out(&i).this.share_paise, want);
}

/// S4-R14: with no income and no spending account the week's money is not tracked: within means
/// is not met, so gym and healthy on every day still make no good week (and freeze as not good).
#[test]
fn with_no_money_tracked_a_week_is_never_good() {
    let mut i = input(date!(2026 - 12 - 28), &[], Vec::new());
    i.incomes.clear();
    i.accounts.retain(|a| a.role != Role::Spending);
    i.week.unfrozen_from = Some(date!(2026 - 12 - 14));
    for d in 0..21 {
        for habit in [Habit::Gym, Habit::Healthy] {
            i.week.ticks.push(TickIn { day: date!(2026 - 12 - 14) + Duration::days(d), habit, done: true });
        }
    }
    let w = out(&i);
    assert!(!w.last.money_tracked && !w.last.within_means && !w.last.good, "{:?}", w.last);
    assert_eq!(w.last.met, 2);
    assert_eq!((w.to_freeze.len(), w.to_freeze[0].good), (1, false));
    assert_eq!(w.run, 0);
    // With a spending account the same week is tracked again.
    let mut j = input(date!(2026 - 12 - 28), &[], Vec::new());
    j.incomes.clear();
    j.week = i.week.clone();
    assert!(out(&j).last.money_tracked);
}

#[test]
fn partial_treat_rewards_need_a_real_check_in_and_freeze_once() {
    let start = date!(2027-01-04);
    let mut i = input(start + Duration::days(14), &[], vec![]);
    i.treat.since = Some(date!(2026-12-17));
    i.week.unfrozen_from = Some(start);
    let units = |i: &PlanInput| decided(i)[0].1;
    assert_eq!(units(&i), 0);
    let tick = |day, habit| TickIn { day, habit, done: true };
    i.week.ticks.push(tick(start, Habit::Gym));
    assert_eq!(units(&i), 1);
    i.week.ticks.extend((1..3).map(|d| tick(start + Duration::days(d), Habit::Gym)));
    assert_eq!(units(&i), 3);
    let frozen = out(&i).to_freeze;
    i.week.ticks.extend((0..5).map(|d| tick(start + Duration::days(d), Habit::Healthy)));
    assert_eq!(units(&i), 5);
    i.week.results = frozen;
    assert_eq!(units(&i), 3);
    let unlock = crate::rules::money::treat_jar::unlocked_for;
    assert_eq!([1, 3, 5, 20, 25].map(|n| unlock(100_000, 100_000, n)), [5_000, 15_000, 25_000, 100_000, 100_000]);
    assert_eq!(unlock(100_000, 12_000, 3), 12_000);
}

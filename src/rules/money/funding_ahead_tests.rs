//! The funding forecast and gap recovery (ruling 2026-12-21-funded-money), on the fixture
//! household: completion dates from the month walk, never from one month's share.

use time::macros::date;
use time::Date;

use super::*;
use crate::rules::money::calendar::first_of_month;
use crate::rules::money::funding::GoalOutlook;
use crate::rules::money::input::{GoalIn, PlanInput};
use crate::rules::money::test_fixtures::{fixture, need, want, KOTAK};
use crate::rules::money::{plan, Plan};

/// The fixture with no goals: what a month saves after the SIP (no goal takes it).
fn base() -> (PlanInput, i64, i32) {
    let i = fixture();
    let p = plan(&i);
    let month0 = period_money_month(&Period::of(i.today, &i.incomes), &i);
    (i, p.budget.rest_savings_paise, month0)
}

fn month(m: i32) -> Option<Date> {
    Some(first_of_month(m))
}

fn goal<'a>(p: &'a Plan, id: &str) -> &'a crate::rules::money::funding::GoalFunding {
    p.funding.goal(id).unwrap_or_else(|| panic!("no goal {id}"))
}

/// Kotak made to hold `gap` less than it promises.
fn short_by(i: &mut PlanInput, gap: i64) {
    let free = plan(i).accounts.iter().find(|a| a.account_id == KOTAK).expect("kotak").free.paise;
    i.accounts.iter_mut().find(|a| a.id == KOTAK).expect("kotak").balance -= free + gap;
}

#[test]
fn the_fixture_has_no_savings_gap_and_its_spending_shortfall_is_paydays() {
    let (i, r, _) = base();
    let p = plan(&i);
    assert!(r > 0);
    let at = |id: &str| p.funding.accounts.iter().find(|a| a.account_id == id).expect("account");
    assert_eq!(at(KOTAK).awaiting_paise, 0);
    // HDFC holds ₹15,025.01 less than card money and the SIP before payday: card money is paid
    // first, so the SIP's part awaits. That is this period's shortfall (in hand, the daily check),
    // which payday refills: no second recovery for it here.
    let hdfc = at("hdfc");
    assert_eq!((hdfc.awaiting_paise, hdfc.lines[0].tier, hdfc.lines[0].awaiting_paise), (1_502_501, crate::rules::money::funding::FundingTier::Cards, 0));
    assert_eq!(p.in_hand.short_paise, 1_502_501, "the same shortfall Today already says");
    assert!(p.funding.recovery.is_empty());
    assert_eq!(p.funding.horizon_months, FORECAST_MONTHS as i64);
}

#[test]
fn behind_this_month_is_not_missing_the_date() {
    // The emergency fund takes nearly all of each month's savings for six months; the backup gets
    // crumbs now (behind this month) and all of it after. Its date is 18 months away.
    let (mut i, r, month0) = base();
    let by = |months: i32| {
        let (y, m) = crate::rules::money::calendar::add_months(2026, time::Month::October, months);
        crate::rules::money::calendar::clamped(y, m, 28)
    };
    i.goals = vec![
        GoalIn { to_buy: false, target: 6 * r - 600, saved: 0, saved_before: 0, by: Some(by(5)), ..need("emergency", 0, 0, None, 1) },
        GoalIn { safety_net: true, target: 3 * r, saved: 0, saved_before: 0, by: Some(by(18)), ..need("backup", 0, 0, None, 2) },
    ];
    let p = plan(&i);
    let backup = p.budget.goals.iter().find(|g| g.id == "backup").expect("backup");
    assert_eq!(backup.status, GoalStatus::Behind);
    assert!(backup.this_month_paise <= 100, "crumbs this month: {}", backup.this_month_paise);
    let f = &goal(&p, "backup").forecast;
    // Emergency whole after its 6th share (month0 + 5), the backup three shares later.
    assert_eq!(goal(&p, "emergency").forecast.funded_by, month(month0 + 5));
    assert_eq!((f.outlook, f.funded_by, f.behind_this_month), (GoalOutlook::OnTime, month(month0 + 8), true));
    assert!(f.text.starts_with("Behind this month while the goals above it fill"), "{}", f.text);
    // On course for its date: no pace fixes and no "Move the date", never a date from one month's crumbs.
    assert!(backup.fixes.is_empty() && backup.reached_by.is_none(), "{:?}", backup.fixes);
}

#[test]
fn projected_late_moves_the_date_to_the_projected_month() {
    let (mut i, r, month0) = base();
    i.goals = vec![GoalIn { target: 10 * r, saved: 0, saved_before: 0, by: Some(date!(2026 - 12 - 15)), ..need("trip", 0, 0, None, 1) }];
    let p = plan(&i);
    let f = &goal(&p, "trip").forecast;
    assert_eq!((f.outlook, f.funded_by), (GoalOutlook::Late, month(month0 + 9)));
    let g = &p.budget.goals[0];
    assert_eq!(g.reached_by, f.funded_by);
    assert_eq!(g.fixes[0], format!("Move the date to {}", short_month(f.funded_by.expect("a month"))));
    assert!(f.text.contains("after its date (Dec 2026)"), "{}", f.text);
}

#[test]
fn a_gap_closes_from_the_savings_goals_dont_take() {
    // The backup is full on paper but Kotak holds 2½ months of savings less than it promises.
    let (mut i, r, month0) = base();
    i.goals = vec![GoalIn { safety_net: true, ..need("backup", 0, 0, None, 1) }];
    i.goals[0].target = 4 * r;
    (i.goals[0].saved, i.goals[0].saved_before) = (4 * r, 4 * r);
    let gap = 2 * r + r / 2;
    short_by(&mut i, gap);
    let p = plan(&i);
    let b = goal(&p, "backup");
    assert_eq!((b.allocated_paise, b.funded_paise, b.awaiting_paise), (4 * r, 4 * r - gap, gap));
    assert_eq!(b.forecast.outlook, GoalOutlook::Open, "full on paper is not done");
    assert_eq!(b.forecast.funded_by, month(month0 + 2), "this month's, next month's and the one after's savings");
    let rec = &p.funding.recovery;
    assert_eq!(rec.len(), 1);
    let k = &rec[0];
    assert_eq!((k.account_id.as_str(), k.awaiting_paise, k.transfer_paise, k.from_savings_by), (KOTAK, gap, gap, month(month0 + 2)));
    assert_eq!(k.reduce, [GapReduce { goal_id: "backup".into(), name: "backup".into(), paise: gap }]);
    // Moving the gap in makes it whole now. Lowering it refills from next month: a contribution
    // never re-paces the month it is made in (F-C1), so this month's savings stay plain savings.
    let im = k.impact.iter().find(|x| x.goal_id == "backup").expect("backup's impact");
    assert_eq!((im.as_is, im.after_transfer, im.after_reduce), (month(month0 + 2), month(month0), month(month0 + 3)));
    assert!(k.text.contains("close it by"), "{}", k.text);
    assert_eq!(p.pots.savings.gap_closed_by, month(month0 + 2));
    // Nothing was recorded or moved: the plan's own figures are as they were.
    assert_eq!(p.budget.goals[0].saved_paise, 4 * r);
}

#[test]
fn a_skipped_month_ahead_delays_a_goal_that_takes_all_savings() {
    let (mut i, r, month0) = base();
    i.goals = vec![GoalIn { target: 5 * r, saved: 0, saved_before: 0, ..need("house", 0, 0, None, 1) }];
    assert_eq!(goal(&plan(&i), "house").forecast.funded_by, month(month0 + 4));
    i.future_goal_skips.push(("house".into(), month0 + 1));
    assert_eq!(goal(&plan(&i), "house").forecast.funded_by, month(month0 + 5));
}

#[test]
fn a_repeating_envelope_is_seen_full_before_it_starts_over() {
    let (mut i, _, month0) = base();
    i.goals = vec![GoalIn { monthly: Some(100_000), repeat_months: Some(12), ..want("gift", 3_000, 0, Some(date!(2026 - 12 - 20))) }];
    let p = plan(&i);
    let f = &goal(&p, "gift").forecast;
    assert_eq!((f.outlook, f.funded_by), (GoalOutlook::OnTime, month(month0 + 2)));
}

#[test]
fn done_now_and_no_date_or_income_said_honestly() {
    let (mut i, _, _) = base();
    i.goals = vec![need("done", 1_000, 1_000, None, 1), want("someday", 5_000, 0, None)];
    let p = plan(&i);
    assert_eq!((goal(&p, "done").forecast.outlook, goal(&p, "done").forecast.funded_by), (GoalOutlook::Done, None));
    let someday = &goal(&p, "someday").forecast;
    assert_eq!((someday.outlook, someday.text.as_str()), (GoalOutlook::Unknown, "No date yet: nothing goes in until it has one."));
    i.incomes.clear();
    i.goals = vec![need("house", 50_000, 0, None, 1)];
    let p = plan(&i);
    let f = &goal(&p, "house").forecast;
    assert_eq!((f.outlook, f.funded_by, f.text.as_str()), (GoalOutlook::Unknown, None, "Not all saved within 5 years on the current plan."));
}

#[test]
fn a_gap_where_savings_never_go_does_not_close_by_itself() {
    // A goal kept in a locked deposit that holds less than it: no monthly move reaches it.
    let (mut i, _, _) = base();
    let fd = i.accounts.iter().find(|a| a.locked).expect("an FD").clone();
    i.goals = vec![GoalIn { account_id: Some(fd.id.clone()), ..need("fd goal", 0, 0, None, 1) }];
    i.goals[0].target = fd.balance + 100_000;
    (i.goals[0].saved, i.goals[0].saved_before) = (fd.balance + 100_000, fd.balance + 100_000);
    let p = plan(&i);
    let k = p.funding.recovery.iter().find(|k| k.account_id == fd.id).expect("its recovery");
    assert_eq!((k.awaiting_paise, k.from_savings_by), (100_000, None));
    assert!(k.text.ends_with("and monthly savings don't go to it."), "{}", k.text);
    assert_eq!(goal(&p, "fd goal").forecast.outlook, GoalOutlook::Unknown);
}

#[test]
fn spending_gap_uses_only_disposable_income_and_carries_forward() {
    // HDFC is ₹15,025.01 short of card money and the SIP this period; a goal kept there ranks
    // below both. The ₹25,025.01 total gap takes two months at ₹18,756 disposable per month.
    let (mut i, _, month0) = base();
    i.goals = vec![GoalIn { keep: true, ..need("kept", 10_000, 10_000, None, 1) }];
    let p = plan(&i);
    let g = goal(&p, "kept");
    assert_eq!((g.account_id.as_deref(), g.funded_paise), (Some("hdfc"), 0));
    assert_eq!((g.forecast.outlook, g.forecast.funded_by), (GoalOutlook::Open, month(month0 + 2)));
    i.accounts[0].balance += 1_000_000;
    assert_eq!(goal(&plan(&i), "kept").forecast.funded_by, month(month0 + 1));
    assert!(p.funding.recovery.is_empty(), "this period's shortfall is said once, by in hand");
}

#[test]
fn no_spending_refill_without_disposable_pay_into_that_account() {
    let (mut i, _, _) = base();
    i.accounts[0].balance = 0;
    i.goals = vec![GoalIn { keep: true, ..need("kept", 10_000, 10_000, None, 1) }];
    for incomes in [
        vec![],
        vec![crate::rules::money::input::IncomeIn { amount: 1_000_000, ..i.incomes[0].clone() }],
        vec![crate::rules::money::input::IncomeIn { account_id: Some(KOTAK.into()), ..i.incomes[0].clone() }],
    ] {
        i.incomes = incomes;
        let p = plan(&i);
        let g = goal(&p, "kept");
        assert_eq!((g.funded_paise, g.forecast.outlook, g.forecast.funded_by), (0, GoalOutlook::Unknown, None));
    }
}

#[test]
fn a_monthly_instruction_cannot_fund_an_envelope_without_income() {
    let (mut i, _, _) = base();
    i.incomes.clear();
    for a in &mut i.accounts { a.balance = 0; }
    i.settings.spending = Some(1_000_000);
    i.goals = vec![GoalIn { monthly: Some(200_000), ..want("trip", 6_000, 0, Some(date!(2026 - 12 - 20))) }];
    let p = plan(&i);
    assert_eq!(goal(&p, "trip").forecast.funded_by, None);
    let e = &p.wants.envelopes[0];
    assert_eq!(e.ready_by, None);
    assert!(!e.line.contains("ready in"));
}

#[test]
fn envelopes_share_the_same_finite_monthly_allowance_in_priority_order() {
    let (mut i, _, month0) = base();
    // After Spotify, only ₹1,000 of the ₹1,119 allowance is available.
    i.settings.spending = Some(111_900);
    i.goals = vec![
        GoalIn { monthly: Some(100_000), priority: 2, ..want("second", 1_000, 0, None) },
        GoalIn { monthly: Some(100_000), priority: 1, ..want("first", 1_000, 0, None) },
    ];
    let p = plan(&i);
    assert_eq!(goal(&p, "first").forecast.funded_by, month(month0));
    assert_eq!(goal(&p, "second").forecast.funded_by, month(month0 + 1));
    assert_eq!(p.wants.envelopes.iter().find(|e| e.id == "second").unwrap().ready_by, month(month0 + 1));
}

#[test]
fn two_paydays_in_the_same_money_month_cannot_fund_two_monthly_moves() {
    let (mut i, _, month0) = base();
    let second = crate::rules::money::input::IncomeIn { day: 28, amount: 100_000, ..i.incomes[0].clone() };
    i.incomes[0].amount -= second.amount;
    i.incomes.push(second);
    i.goals = vec![GoalIn { monthly: Some(100_000), ..want("trip", 3_000, 0, None) }];
    let p = plan(&i);
    assert_eq!(goal(&p, "trip").forecast.funded_by, month(month0 + 2));
}

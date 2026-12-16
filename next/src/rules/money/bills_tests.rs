//! The old `planner/bills.rs` tests, values unchanged.

use super::*;
use crate::rules::money::budget::budget;
use crate::rules::money::input::{AllocationState, Bucket, CardIn, CommitmentIn, PartnerIn, PlannedDateIn, SettingsIn};
use time::macros::date;

fn commitment(label: &str, rupees: i64, day: u8, freq: Freq, due_month: Option<u8>) -> CommitmentIn {
    CommitmentIn {
        id: String::new(),
        waiting_from: None,
        label: label.into(),
        amount: rupees * 100,
        day,
        account_id: Some("kotak".into()),
        active: true,
        bucket: Bucket::Needs,
        freq,
        due_month,
        to_account_id: None,
        start_month: None,
        end_month: None,
        category: "other".into(),
        spread: false,
        card_id: None,
        paused_until: None,
    }
}

fn input(today: Date, commitments: Vec<CommitmentIn>, cards: Vec<CardIn>) -> PlanInput {
    PlanInput {
        bill_set_asides: Vec::new(),
        today,
        accounts: vec![],
        incomes: vec![],
        commitments,
        cards,
        settings: SettingsIn { spending: None, spending_bps: None, allocation_day: 10, savings_floor: None, recovery_months: 3, household: Default::default() },
        allocation: AllocationState::default(),
        goals: vec![],
        planned_dates: vec![],
        bank_rows: vec![],
        answered_bills: vec![],
        partner: PartnerIn::default(),
        dates: None,
        questions: vec![],
        answers: vec![],
        before_answers: vec![],
        balance_checks: Vec::new(),
        archived_goals: Vec::new(),
        dated: Default::default(),
        tapped: Vec::new(),
        take_backs: Vec::new(),
        emis: Vec::new(),
        week: Default::default(),
        treat: Default::default(),
    }
}

fn funds(i: &PlanInput) -> Vec<SinkingFund> {
    sinking_funds(i, &budget(i, month_index(i.today)))
}

fn card(due: Date, due_now: i64, covered: i64) -> CardIn {
    CardIn {
        card_id: "c".into(),
        name: "Millennia".into(),
        due_now,
        due_date: Some(due),
        next_bill_est: 0,
        next_due_date: None,
        last_updated: None,
        pay_from: Some("kotak".into()),
        due_covered: covered,
        next_covered: 0,
        spent_this_period: None,
        tracked_since: None,
        statement_date: None,
        emi_held_due: 0,
        emi_from_savings_due: 0,
        payments_held_due: 0,
        held_next: 0,
        bought: Vec::new(),
        planned_paid: 0,
        paid_payments: Vec::new(),
    }
}

#[test]
fn calendar_lists_fixed_and_card_bills_in_order() {
    let today = date!(2026 - 11 - 08);
    let i = input(
        today,
        vec![commitment("Rent", 15_000, 1, Freq::Monthly, None), commitment("Phone (yearly)", 12_000, 12, Freq::Yearly, Some(11))],
        vec![card(date!(2026 - 11 - 20), 2_400_000, 1_000_000)],
    );
    let c = calendar(&i, today, date!(2026 - 12 - 08));
    let labels: Vec<&str> = c.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels, ["Phone (yearly)", "Millennia bill", "Rent"]);
    assert_eq!(c[1].covered_paise, 1_000_000);
    assert_eq!(c[0].kind, BillKind::Yearly);
}

#[test]
fn sinking_fund_grows_a_twelfth_a_month() {
    let i = input(date!(2026 - 11 - 08), vec![commitment("Gym", 12_000, 5, Freq::Yearly, Some(3))], vec![]);
    let f = funds(&i);
    assert_eq!((f[0].due, f[0].saved_paise), (date!(2027 - 03 - 05), 800_000));
}

#[test]
fn sinking_fund_counts_only_from_the_month_saving_starts() {
    let mut gym = commitment("Gym", 12_000, 5, Freq::Yearly, Some(3));
    gym.start_month = Some(month_index(date!(2027 - 01 - 01)));
    let f = funds(&input(date!(2027 - 02 - 10), vec![gym.clone()], vec![]));
    assert_eq!((f[0].due, f[0].saved_paise), (date!(2027 - 03 - 05), 100_000));
    let f = funds(&input(date!(2026 - 12 - 10), vec![gym], vec![]));
    assert_eq!(f[0].saved_paise, 0);
}

#[test]
fn planned_dates_sit_in_the_same_calendar_as_bills() {
    let today = date!(2026 - 10 - 05);
    let mut i = input(today, vec![commitment("Rent", 10_000, 8, Freq::Monthly, None)], vec![]);
    i.planned_dates = vec![
        PlannedDateIn { date: date!(2026 - 10 - 07), label: "Dinner".into(), amount: 240_000 },
        PlannedDateIn { date: date!(2027 - 03 - 01), label: "Too far".into(), amount: 100 },
    ];
    let bills = calendar(&i, today, date!(2026 - 11 - 05));
    let kinds: Vec<_> = bills.iter().map(|b| (b.label.as_str(), b.kind.clone())).collect();
    assert_eq!(kinds, [("Dinner", BillKind::Date), ("Rent", BillKind::Monthly)]);
}

#[test]
fn a_bill_every_few_months_is_periodic_on_the_calendar_with_a_fund_that_fills_up() {
    let mut perfume = commitment("Perfume", 6_000, 5, Freq::Every { months: 4, first: month_index(date!(2027 - 03 - 01)) }, None);
    perfume.account_id = None;
    perfume.bucket = Bucket::Wants;
    let i = input(date!(2026 - 12 - 08), vec![perfume], vec![]);
    let bills = calendar(&i, date!(2027 - 03 - 01), date!(2027 - 04 - 01));
    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].kind, BillKind::Periodic);
    let funds = funds(&i);
    assert_eq!(funds.len(), 1);
    assert_eq!((funds[0].due, funds[0].saved_paise), (date!(2027 - 03 - 05), 150_000));
}

#[test]
fn money_put_toward_the_due_date_counts_and_never_past_the_bill() {
    let mut gym = commitment("Gym", 12_000, 5, Freq::Yearly, Some(3));
    gym.id = "gym".into();
    let mut i = input(date!(2026 - 11 - 08), vec![gym], vec![]);
    i.bill_set_asides = vec![crate::rules::money::input::BillSetAside { commitment_id: "gym".into(), due: date!(2027 - 03 - 05), amount: 300_000 }];
    assert_eq!(funds(&i)[0].saved_paise, 1_100_000);
    i.bill_set_asides[0].amount = 900_000;
    assert_eq!(funds(&i)[0].saved_paise, 1_200_000);
}

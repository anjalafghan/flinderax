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
        pay_waiting: None,
        planning: Default::default(),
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
        future_goal_skips: Vec::new(),
        archived_goals: Vec::new(),
        dated: Default::default(),
        tapped: Vec::new(),
        take_backs: Vec::new(),
        emis: Vec::new(),
        week: Default::default(),
        treat: Default::default(),
        groceries: Default::default(),
        rollover: Default::default(),
        money_in: Vec::new(),
        card_payments: Vec::new(),
    }
}

fn funds(i: &PlanInput) -> Vec<SinkingFund> {
    sinking_funds(i, &budget(i, month_index(i.today)))
}

fn card(due: Date, due_now: i64, covered: i64) -> CardIn {
    CardIn {
        loan_not_due: 0,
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
        evidence: None,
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

// ---------- the Bills page's figures (`overview`) ----------

fn overview_of(i: &PlanInput) -> BillsOverview {
    overview(i, &budget(i, month_index(i.today)))
}

#[test]
fn overview_groups_the_next_thirty_days_by_week_with_totals_from_what_is_left() {
    let today = date!(2026 - 11 - 08);
    let mut rent = commitment("Rent", 15_000, 10, Freq::Monthly, None);
    rent.id = "rent".into();
    let mut phone = commitment("Phone", 1_000, 20, Freq::Monthly, None);
    phone.id = "phone".into();
    // A card bill of ₹24,000 with ₹10,000 already moved: ₹14,000 left.
    let i = input(today, vec![rent, phone], vec![card(date!(2026 - 11 - 15), 2_400_000, 1_000_000)]);
    let o = overview_of(&i);
    let weeks: Vec<(&str, i64, usize)> = o.weeks.iter().map(|w| (w.label.as_str(), w.left_paise, w.bills.len())).collect();
    // 10 Nov is this week (2 days away); 15 Nov (7 days) and 20 Nov (12 days) next week; 10 Dec is
    // past the 30 days.
    assert_eq!(weeks, [("This week", 1_500_000, 1), ("Next week", 1_400_000 + 100_000, 2)]);
    assert_eq!(o.due_paise, 1_500_000 + 1_400_000 + 100_000);
    assert_eq!(o.due_note, "3 bills across 2 weeks");
    assert_eq!((o.week_paise, o.week_note.as_str()), (1_500_000, "Rent on 10 Nov"));
    let card_line = &o.weeks[1].bills[0];
    assert_eq!((card_line.left_paise, card_line.covered_line.as_deref()), (1_400_000, Some("₹10,000 of ₹24,000 moved")));
    assert_eq!(o.weeks[0].bills[0].days_away, 2);
}

#[test]
fn overview_this_week_says_how_many_more_and_nothing_when_empty() {
    let today = date!(2026 - 11 - 08);
    let i = input(today, vec![commitment("Rent", 15_000, 9, Freq::Monthly, None), commitment("Gas", 800, 11, Freq::Monthly, None), commitment("Milk", 900, 12, Freq::Monthly, None)], vec![]);
    let o = overview_of(&i);
    assert_eq!((o.week_paise, o.week_note.as_str()), (1_670_000, "Rent on 9 Nov and 2 more"));
    let empty = overview_of(&input(today, vec![], vec![]));
    assert_eq!((empty.due_paise, empty.week_note.as_str(), empty.due_note.as_str()), (0, "Nothing due this week", "0 bills across 0 weeks"));
    assert!(empty.weeks.is_empty());
}

#[test]
fn overview_offers_put_off_only_for_a_payment_every_few_months() {
    let today = date!(2026 - 12 - 08);
    let mut perfume = commitment("Perfume", 6_000, 20, Freq::Every { months: 4, first: month_index(date!(2026 - 12 - 01)) }, None);
    perfume.id = "perfume".into();
    let mut rent = commitment("Rent", 15_000, 10, Freq::Monthly, None);
    rent.id = "rent".into();
    let o = overview_of(&input(today, vec![perfume, rent], vec![]));
    assert_eq!(o.weeks.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), ["This week", "Next week"]);
    let offers: Vec<(&str, Option<&str>)> = o.weeks.iter().flat_map(|w| &w.bills).map(|b| (b.bill.label.as_str(), b.put_off.as_deref())).collect();
    assert_eq!(offers, [("Rent", None), ("Perfume", Some("Not in December"))]);
}

#[test]
fn overview_saving_up_for_adds_the_funds_up_with_a_percent() {
    let i = input(date!(2026 - 11 - 08), vec![commitment("Gym", 12_000, 5, Freq::Yearly, Some(3)), commitment("Insurance", 24_000, 5, Freq::Yearly, Some(11))], vec![]);
    let o = overview_of(&i);
    let f = funds(&i);
    let (target, saved): (i64, i64) = (f.iter().map(|x| x.amount_paise).sum(), f.iter().map(|x| x.saved_paise).sum());
    assert_eq!((o.saving_paise, o.saved_paise), (target, saved));
    assert_eq!(o.saving_pct, ((saved * 100 + target / 2) / target).min(100));
    assert_eq!(o.funds.len(), 2);
    assert_eq!(o.funds[0].pct, ((f[0].saved_paise * 100 + f[0].amount_paise / 2) / f[0].amount_paise).min(100));
    assert!(o.saving_note.starts_with("2 irregular bills · "), "{}", o.saving_note);
}

#[test]
fn overview_names_a_later_week_by_its_first_day() {
    let o = overview_of(&input(date!(2026 - 11 - 08), vec![commitment("Water", 500, 30, Freq::Monthly, None)], vec![]));
    assert_eq!(o.weeks.iter().map(|w| w.label.as_str()).collect::<Vec<_>>(), ["Week of 29 Nov"]);
    assert_eq!(o.weeks[0].start, date!(2026 - 11 - 29));
}

#[test]
fn overview_counts_only_weeks_with_something_left_to_pay() {
    let today = date!(2026 - 11 - 08);
    // The card bill next week is all moved: listed, but nothing is left in its week.
    let i = input(today, vec![commitment("Rent", 15_000, 10, Freq::Monthly, None)], vec![card(date!(2026 - 11 - 15), 2_400_000, 2_400_000)]);
    let o = overview_of(&i);
    assert_eq!(o.weeks.len(), 2);
    assert_eq!(o.due_note, "1 bill across 1 week");
}

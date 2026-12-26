//! Calendar tests, ported from the old `planner/tests.rs` and `planner/cycle.rs` (values unchanged).

use super::*;
use crate::rules::money::input::Bucket;
use crate::rules::money::test_fixtures::{commitment, KOTAK};
use time::macros::date;

fn income(day: u8) -> Vec<IncomeIn> {
    vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 7_549_900, day, account_id: None }]
}

// ---------- the pay period ----------

#[test]
fn pay_period_runs_from_last_payday_to_the_next() {
    let p = pay_period(date!(2026 - 10 - 05), &income(30));
    assert_eq!((p.start, p.payday1, p.payday2), (date!(2026 - 09 - 30), date!(2026 - 10 - 30), date!(2026 - 11 - 30)));
}

#[test]
fn payday_on_the_31st_clamps_in_february() {
    let p = pay_period(date!(2027 - 02 - 10), &income(31));
    assert_eq!((p.start, p.payday1), (date!(2027 - 01 - 31), date!(2027 - 02 - 28)));
}

#[test]
fn today_is_payday_starts_a_new_period() {
    let p = pay_period(date!(2026 - 10 - 30), &income(30));
    assert_eq!((p.start, p.payday1), (date!(2026 - 10 - 30), date!(2026 - 11 - 30)));
}

#[test]
fn no_income_falls_back_to_a_thirty_day_period() {
    let p = pay_period(date!(2026 - 10 - 05), &[]);
    assert_eq!((p.start, p.payday1, p.payday2), (date!(2026 - 10 - 05), date!(2026 - 11 - 04), date!(2026 - 12 - 04)));
}

#[test]
fn time_travel_paydays_roll_forward() {
    for (today, until, label, period) in [
        (date!(2026 - 11 - 02), date!(2026 - 11 - 30), "December money", "November money"),
        (date!(2026 - 12 - 31), date!(2027 - 01 - 30), "February money", "January money"),
        (date!(2027 - 02 - 05), date!(2027 - 02 - 28), "March money", "February money"),
    ] {
        let p = pay_period(today, &income(30));
        assert_eq!(p.payday1, until, "{today}");
        assert_eq!(money_label(p.payday1, 20), label, "{today}");
        assert_eq!(money_label(p.start, 20), period, "{today}");
    }
}

#[test]
fn the_household_can_set_its_own_month_turn() {
    assert_eq!(money_label(date!(2026 - 10 - 30), 20), "November money");
    assert_eq!(money_label(date!(2026 - 10 - 30), 31), "October money");
    assert_eq!(short_date(date!(2026 - 12 - 09)), "9 Dec");
    assert_eq!(short_month(date!(2027 - 03 - 01)), "Mar 2027");
}

/// F-I6: the full month name; the year only for a month 12 or more months ahead, or one already
/// gone (so last January never reads like next January).
#[test]
fn month_word_names_the_month_and_the_year_only_when_needed() {
    let today = date!(2026 - 12 - 10);
    assert_eq!(month_word(date!(2026 - 12 - 01), today), "December");
    assert_eq!(month_word(date!(2027 - 02 - 01), today), "February");
    assert_eq!(month_word(date!(2027 - 11 - 30), today), "November");
    assert_eq!(month_word(date!(2027 - 12 - 01), today), "December 2027");
    assert_eq!(month_word(date!(2028 - 03 - 01), today), "March 2028");
    assert_eq!(month_word(date!(2026 - 11 - 15), today), "November 2026");
    assert_eq!(month_word(date!(2026 - 01 - 15), today), "January 2026");
}

// ---------- frequencies ----------

#[test]
fn yearly_bills_are_set_aside_monthly_and_due_once() {
    let mut yearly = commitment("Phone", 12_000, 12, Some(KOTAK), Bucket::Needs);
    yearly.freq = Freq::Yearly;
    yearly.due_month = Some(12);
    assert_eq!(monthly_equivalent(&yearly, month_index(date!(2026 - 10 - 05))), 100_000);
    assert_eq!(commitment_dates(&yearly, date!(2026 - 10 - 01), date!(2027 - 01 - 01)), vec![date!(2026 - 12 - 12)]);
    yearly.due_month = None; // month not known: still set aside, but nothing scheduled
    assert!(commitment_dates(&yearly, date!(2026 - 10 - 01), date!(2027 - 01 - 01)).is_empty());
    assert_eq!(monthly_equivalent(&yearly, month_index(date!(2026 - 10 - 05))), 100_000);
}

fn every(months: u8, first: Date) -> CommitmentIn {
    let mut c = commitment("Perfume", 6_000, 5, Some(KOTAK), Bucket::Wants);
    c.freq = Freq::Every { months, first: month_index(first) };
    c
}

#[test]
fn every_four_months_from_october() {
    let f = Freq::from_columns("monthly", 4, Some("2026-10"));
    for d in [date!(2026 - 10 - 15), date!(2027 - 02 - 01), date!(2027 - 06 - 30)] {
        assert!(f.due_in(d, None), "{d}");
    }
    assert!(!f.due_in(date!(2026 - 11 - 15), None));
    assert!(!f.due_in(date!(2026 - 06 - 15), None), "never before its first month");
}

#[test]
fn a_bill_every_four_months_falls_due_in_every_fourth_month_from_its_first() {
    let c = every(4, date!(2026 - 11 - 01));
    let got = commitment_dates(&c, date!(2026 - 11 - 01), date!(2027 - 12 - 01));
    assert_eq!(got, vec![date!(2026 - 11 - 05), date!(2027 - 03 - 05), date!(2027 - 07 - 05), date!(2027 - 11 - 05)]);
}

#[test]
fn a_bill_every_few_months_is_never_due_before_its_first_month() {
    let c = every(4, date!(2027 - 03 - 01));
    assert!(commitment_dates(&c, date!(2026 - 07 - 01), date!(2027 - 03 - 01)).is_empty());
    assert_eq!(commitment_dates(&c, date!(2026 - 07 - 01), date!(2027 - 04 - 01)), vec![date!(2027 - 03 - 05)]);
}

#[test]
fn a_bill_every_few_months_counts_across_a_year_boundary() {
    let c = every(5, date!(2026 - 10 - 01));
    let months: Vec<u32> =
        commitment_dates(&c, date!(2026 - 10 - 01), date!(2027 - 09 - 01)).iter().map(|d| d.month() as u32).collect();
    assert_eq!(months, vec![10, 3, 8]);
}

#[test]
fn a_bill_every_few_months_honours_its_first_and_last_month_and_pause() {
    let mut c = every(2, date!(2026 - 01 - 01));
    c.start_month = Some(month_index(date!(2026 - 07 - 01)));
    c.end_month = Some(month_index(date!(2026 - 11 - 01)));
    let months: Vec<u32> =
        commitment_dates(&c, date!(2026 - 01 - 01), date!(2027 - 01 - 01)).iter().map(|d| d.month() as u32).collect();
    assert_eq!(months, vec![7, 9, 11]);
    c.active = false;
    assert!(commitment_dates(&c, date!(2026 - 01 - 01), date!(2027 - 01 - 01)).is_empty());
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 08 - 01))), 0);
}

#[test]
fn a_bill_every_few_months_on_the_31st_lands_on_the_last_day_of_short_months() {
    let mut c = every(3, date!(2026 - 11 - 01));
    c.day = 31;
    let got = commitment_dates(&c, date!(2026 - 11 - 01), date!(2027 - 09 - 01));
    assert_eq!(got, vec![date!(2026 - 11 - 30), date!(2027 - 02 - 28), date!(2027 - 05 - 31), date!(2027 - 08 - 31)]);
}

#[test]
fn a_bill_every_few_months_is_set_aside_a_share_a_month() {
    let c = every(4, date!(2026 - 11 - 01));
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 10 - 05))), 150_000);
}

#[test]
fn amounts_that_do_not_divide_evenly_round_down_by_less_than_a_paise_a_month_per_month() {
    let mut c = every(3, date!(2026 - 11 - 01));
    c.amount = 10_000;
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 11 - 01))), 3_333);
}

#[test]
fn freq_from_columns_reads_the_stored_cadence_and_falls_back_to_the_safe_side() {
    use Freq as F;
    assert_eq!(F::from_columns("monthly", 1, None), F::Monthly);
    assert_eq!(F::from_columns("yearly", 1, None), F::Yearly);
    assert_eq!(F::from_columns("monthly", 4, Some("2026-11")), F::Every { months: 4, first: 2026 * 12 + 10 });
    assert_eq!(F::from_columns("monthly", 4, None), F::Monthly);
    assert_eq!(F::from_columns("monthly", 4, Some("soon")), F::Monthly);
    assert_eq!(F::from_columns("monthly", 12, Some("2026-11")), F::Monthly);
    assert_eq!(F::from_columns("monthly", 0, Some("2026-11")), F::Monthly);
    assert_eq!(F::from_columns("monthly", -3, Some("2026-11")), F::Monthly);
    assert_eq!(F::from_columns("yearly", 4, Some("2026-11")), F::Yearly);
    assert_eq!((F::Monthly.period_months(), F::Yearly.period_months()), (1, 12));
}

// ---------- "not this month" ----------

/// A perfume every four months, first due 10 Dec 2026, seen on 25 Nov.
fn perfume() -> CommitmentIn {
    let mut c = every(4, date!(2026 - 12 - 01));
    c.day = 10;
    c.amount = 400_000;
    c
}

#[test]
fn putting_off_moves_the_next_one_a_month_and_the_schedule_counts_on_from_there() {
    let mut c = perfume();
    let today = date!(2026 - 11 - 25);
    let (first, waiting) = put_off(&c, today).unwrap();
    assert_eq!((year_month_of(first), year_month_of(waiting)), ("2027-01".to_string(), "2026-12".to_string()));
    c.freq = Freq::Every { months: 4, first };
    c.waiting_from = Some(waiting);
    assert_eq!(
        commitment_dates(&c, today, date!(2027 - 10 - 01)),
        vec![date!(2027 - 01 - 10), date!(2027 - 05 - 10), date!(2027 - 09 - 10)]
    );
    let (first, waiting) = put_off(&c, today).unwrap();
    assert_eq!((year_month_of(first), year_month_of(waiting)), ("2027-02".to_string(), "2026-12".to_string()));
}

#[test]
fn nothing_more_is_set_aside_while_a_put_off_one_waits() {
    let mut c = perfume();
    c.freq = Freq::Every { months: 4, first: month_index(date!(2027 - 02 - 01)) };
    c.waiting_from = Some(month_index(date!(2026 - 12 - 01)));
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 11 - 01))), 100_000, "saving for it");
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 12 - 01))), 0, "waiting");
    assert_eq!(monthly_equivalent(&c, month_index(date!(2027 - 01 - 01))), 0, "still waiting");
    assert_eq!(monthly_equivalent(&c, month_index(date!(2027 - 02 - 01))), 100_000, "bought: saving for the next");
}

#[test]
fn undo_brings_it_back_a_month_and_stops_waiting_when_it_is_back_where_it_was() {
    let mut c = perfume();
    c.freq = Freq::Every { months: 4, first: month_index(date!(2027 - 02 - 01)) };
    c.waiting_from = Some(month_index(date!(2026 - 12 - 01)));
    let (first, waiting) = undo_put_off(&c).unwrap();
    assert_eq!((year_month_of(first), waiting.map(year_month_of)), ("2027-01".to_string(), Some("2026-12".to_string())));
    c.freq = Freq::Every { months: 4, first };
    c.waiting_from = waiting;
    let (first, waiting) = undo_put_off(&c).unwrap();
    assert_eq!((year_month_of(first), waiting), ("2026-12".to_string(), None));
    c.freq = Freq::Every { months: 4, first };
    c.waiting_from = waiting;
    assert_eq!(undo_put_off(&c), None);
}

#[test]
fn only_a_payment_every_few_months_with_one_to_come_can_be_put_off() {
    let today = date!(2026 - 11 - 25);
    let monthly = commitment("SIP", 25_000, 10, Some(KOTAK), Bucket::Savings);
    assert_eq!(put_off(&monthly, today), Err(PutOffRefusal::NotEveryFewMonths));
    let mut c = perfume();
    c.end_month = Some(month_index(date!(2026 - 12 - 01)));
    assert_eq!(put_off(&c, today), Err(PutOffRefusal::PastEnd));
    c.end_month = None;
    c.active = false;
    assert_eq!(put_off(&c, today), Err(PutOffRefusal::NothingDue));
}

#[test]
fn a_new_cycle_put_off_later_starts_waiting_afresh() {
    let mut c = perfume();
    c.freq = Freq::Every { months: 4, first: month_index(date!(2027 - 01 - 01)) };
    c.waiting_from = Some(month_index(date!(2026 - 12 - 01)));
    let (first, waiting) = put_off(&c, date!(2027 - 04 - 20)).unwrap();
    assert_eq!((year_month_of(first), year_month_of(waiting)), ("2027-06".to_string(), "2027-05".to_string()));
}

#[test]
fn putting_off_ahead_of_time_keeps_the_month_saving() {
    let mut c = perfume();
    c.amount = 220_000;
    c.freq = Freq::Every { months: 3, first: month_index(date!(2026 - 12 - 01)) };
    let (first, waiting) = put_off(&c, date!(2026 - 11 - 25)).unwrap();
    c.freq = Freq::Every { months: 3, first };
    c.waiting_from = Some(waiting);
    assert_eq!(monthly_equivalent(&c, month_index(date!(2026 - 11 - 01))), 73_333, "November still saves for it");
}

// ---------- card statements (old `planner/cycle.rs`) ----------

#[test]
fn statement_day_already_passed_rolls_to_next_month() {
    assert_eq!(next_statement_date(date!(2026 - 10 - 25), 23), date!(2026 - 11 - 23));
    assert_eq!(next_statement_date(date!(2026 - 10 - 23), 23), date!(2026 - 11 - 23));
    assert_eq!(next_statement_date(date!(2026 - 10 - 05), 23), date!(2026 - 10 - 23));
}

#[test]
fn year_rollover() {
    assert_eq!(next_statement_date(date!(2026 - 12 - 30), 23), date!(2027 - 01 - 23));
    assert_eq!(last_statement_date(date!(2027 - 01 - 05), 23), date!(2026 - 12 - 23));
}

#[test]
fn day_31_is_clamped_in_short_months() {
    assert_eq!(next_statement_date(date!(2026 - 02 - 10), 31), date!(2026 - 02 - 28));
    assert_eq!(next_statement_date(date!(2028 - 02 - 10), 31), date!(2028 - 02 - 29));
    assert_eq!(next_statement_date(date!(2026 - 04 - 30), 31), date!(2026 - 05 - 31));
}

#[test]
fn due_day_31_in_february() {
    assert_eq!(due_date_for(date!(2026 - 01 - 20), 31), date!(2026 - 01 - 31));
    assert_eq!(due_date_for(date!(2026 - 02 - 05), 31), date!(2026 - 02 - 28));
    assert_eq!(due_date_for(date!(2026 - 02 - 28), 31), date!(2026 - 03 - 31));
}

#[test]
fn due_date_after_statement_for_7420() {
    assert_eq!(due_date_for(date!(2026 - 10 - 23), 13), date!(2026 - 11 - 13));
    assert_eq!(due_date_for(date!(2026 - 09 - 23), 13), date!(2026 - 10 - 13));
}

#[test]
fn due_day_equal_to_statement_day_goes_next_month() {
    assert_eq!(due_date_for(date!(2026 - 10 - 15), 15), date!(2026 - 11 - 15));
}

#[test]
fn huge_offsets_never_panic() {
    assert_eq!(day_in_month_offset(date!(2026 - 10 - 05), 1_000_000_000, 15).year(), 9999);
    assert_eq!(day_in_month_offset(date!(2026 - 10 - 05), -1_000_000_000, 15).year(), -9999);
    assert_eq!(add_months(i32::MAX, Month::December, i32::MAX).0, 9999);
    assert_eq!(clamped(i32::MAX, Month::February, 31).year(), 9999);
    assert_eq!(clamped(i32::MIN, Month::December, 1).year(), -9999);
    assert_eq!(first_of_month(month_index(date!(2027 - 03 - 17))), date!(2027 - 03 - 01));
}

// ---------- paused payments and card EMIs (payments model) ----------

#[test]
fn a_paused_payment_costs_nothing_and_is_not_due_until_after() {
    let mut c = commitment("House", 4_000, 1, Some(KOTAK), Bucket::Needs);
    c.paused_until = Some(month_index(date!(2027 - 01 - 01)));
    assert!(c.is_paused(month_index(date!(2027 - 01 - 01))));
    assert!(!c.is_paused(month_index(date!(2027 - 02 - 01))));
    assert_eq!(monthly_equivalent(&c, month_index(date!(2027 - 01 - 01))), 0);
    assert_eq!(monthly_equivalent(&c, month_index(date!(2027 - 02 - 01))), 400_000);
    assert_eq!(commitment_dates(&c, date!(2026 - 12 - 15), date!(2027 - 03 - 01)), vec![date!(2027 - 02 - 01)]);
}

#[test]
fn a_card_paid_payment_is_never_a_dated_bank_payment() {
    let mut c = commitment("AC EMI", 3_815, 13, Some(KOTAK), Bucket::Savings);
    c.card_id = Some("c1".into());
    assert!(c.is_card_emi());
    assert_eq!(monthly_equivalent(&c, month_index(date!(2027 - 01 - 01))), 381_500, "it still costs its month");
    assert!(commitment_dates(&c, date!(2026 - 12 - 01), date!(2027 - 03 - 01)).is_empty(), "the card bill pays it");
    c.bucket = Bucket::Needs;
    assert!(!c.is_card_emi(), "a card-paid need is not an EMI");
}

#[test]
fn calendar_cutover_preserves_the_last_key_then_resets_only_on_firsts() {
    let mut sources = income(30);
    let old = pay_period(date!(2026 - 11 - 29), &sources);
    sources[0].cutover = Some(Cutover { bridge_start: date!(2026 - 11 - 30), first_month: date!(2027 - 01 - 01) });
    assert_eq!(pay_period(date!(2026 - 11 - 29), &sources), old);
    for day in [date!(2026 - 11 - 30), date!(2026 - 12 - 01), date!(2026 - 12 - 30), date!(2026 - 12 - 31)] {
        let p = pay_period(day, &sources);
        assert_eq!((p.start, p.payday1), (date!(2026 - 11 - 30), date!(2027 - 01 - 01)));
    }
    for day in [date!(2027 - 01 - 01), date!(2027 - 01 - 30), date!(2027 - 01 - 31)] {
        let p = pay_period(day, &sources);
        assert_eq!((p.start, p.payday1, p.payday2), (date!(2027 - 01 - 01), date!(2027 - 02 - 01), date!(2027 - 03 - 01)));
    }
}

//! Budget tests: the old `planner/tests.rs` budget tests (values unchanged), then the savings split
//! and the personal figure.

use super::*;
use crate::rules::money::calendar::{month_index, Freq};
use crate::rules::money::input::{CommitmentIn, GoalIn, IncomeIn, PartnerIn};
use crate::rules::money::test_fixtures::{commitment, fixture, need, owner_shape, want, HDFC, KOTAK};
use time::macros::date;

fn b(input: &PlanInput) -> Budget {
    budget(input, month_index(input.today))
}

#[test]
fn budget_is_needs_plus_spending_plus_savings() {
    let b = b(&fixture());
    assert_eq!(b.income_paise, 7_549_900);
    assert_eq!(b.needs_paise, 700_000);
    assert_eq!(b.spending_paise, 1_887_500);
    assert_eq!(b.savings_paise, 4_962_400);
    assert_eq!(b.sip_paise, 3_000_000);
    assert_eq!(b.rest_savings_paise, 1_962_400);
    assert_eq!(b.allocation_paise, 2_662_400);
    assert_eq!(b.needs_paise + b.spending_paise + b.savings_paise, b.income_paise);
}

#[test]
fn spending_allowance_defaults_to_twenty_percent() {
    let mut i = fixture();
    i.settings.spending = None;
    assert_eq!(b(&i).spending_paise, 1_509_980);
}

#[test]
fn spending_allowance_can_be_a_percentage_of_income() {
    let mut i = fixture();
    i.settings.spending = None;
    i.settings.spending_bps = Some(2_500);
    let got = b(&i);
    assert_eq!(got.spending_paise, 7_549_900 * 25 / 100);
    assert_eq!(got.savings_paise, got.income_paise - got.needs_paise - got.spending_paise);
    i.incomes[0].amount = 10_000_000;
    assert_eq!(b(&i).spending_paise, 2_500_000);
}

#[test]
fn a_fixed_amount_wins_over_a_percentage() {
    let mut i = fixture();
    i.settings.spending_bps = Some(5_000);
    assert_eq!(b(&i).spending_paise, 1_887_500);
}

#[test]
fn a_yearly_need_counts_a_twelfth() {
    let mut i = fixture();
    let mut phone = commitment("Phone", 12_000, 12, Some(KOTAK), Bucket::Needs);
    phone.freq = Freq::Yearly;
    phone.due_month = Some(12);
    i.commitments.push(phone);
    assert_eq!(b(&i).needs_paise, 800_000);
}

#[test]
fn a_bill_every_few_months_is_inside_the_wants_budget() {
    let mut c = commitment("Perfume", 6_000, 5, Some(KOTAK), Bucket::Wants);
    c.freq = Freq::Every { months: 4, first: month_index(date!(2026 - 11 - 01)) };
    let mut i = fixture();
    let before = b(&i);
    i.commitments.push(c);
    let after = b(&i);
    assert_eq!(after.needs_paise, before.needs_paise, "a want is not a need");
    assert_eq!(after.spending_paise, before.spending_paise);
    assert_eq!(after.wants_listed_paise, before.wants_listed_paise + 150_000);
}

#[test]
fn the_month_index_picks_the_month() {
    let mut i = fixture();
    let mut c = commitment("Insurance", 12_000, 5, Some(KOTAK), Bucket::Needs);
    c.start_month = Some(month_index(date!(2026 - 12 - 01)));
    i.commitments.push(c);
    assert_eq!(b(&i).needs_paise, 700_000, "not started in October");
    assert_eq!(budget(&i, month_index(date!(2026 - 12 - 01))).needs_paise, 1_900_000);
}

/// The payday move carries what the reserve pays: savings, the monthly share of its yearly needs
/// and of its yearly wants. Needs paid from the spending account stay there.
#[test]
fn payday_move_is_savings_plus_what_the_reserve_pays() {
    let mut i = fixture();
    i.commitments = vec![
        commitment("House", 4_000, 1, Some(HDFC), Bucket::Needs),
        commitment("Office travel", 2_000, 1, Some(HDFC), Bucket::Needs),
        commitment("Donation", 1_000, 1, Some(HDFC), Bucket::Wants),
        CommitmentIn { freq: Freq::Yearly, due_month: Some(12), ..commitment("Mobile", 3_600, 1, Some(KOTAK), Bucket::Needs) },
        CommitmentIn { freq: Freq::Yearly, due_month: Some(8), ..commitment("Claude", 24_000, 1, Some(KOTAK), Bucket::Wants) },
        commitment("SIP", 25_000, 10, Some(HDFC), Bucket::Savings),
    ];
    let got = b(&i);
    assert_eq!(got.reserve_needs_paise, 30_000, "only the mobile bill's share: house and office stay in HDFC");
    assert_eq!(got.wants_set_aside_paise, 200_000);
    assert_eq!(got.wants_listed_paise, 300_000, "the donation's share is still held back from the allowance");
    assert_eq!(got.allocation_paise, got.rest_savings_paise + 30_000 + 200_000);
}

/// A partner's monthly money joins the income and the spending allowance; a trips RD kept for Dates
/// is a payment out of the Dates pot, not out of savings.
#[test]
fn a_partners_share_joins_the_allowance_and_a_dates_rd_comes_out_of_dates() {
    let base = b(&fixture());
    let mut i = fixture();
    i.incomes.push(IncomeIn { cutover: None, label: "Partner".into(), amount: 600_000, day: 30, account_id: Some(HDFC.into()) });
    i.partner = PartnerIn { contribution: Default::default(), amount: 600_000 };
    let got = b(&i);
    assert_eq!(got.partner_paise, 600_000);
    assert_eq!(got.income_paise, base.income_paise + 600_000);
    assert_eq!(got.spending_paise, base.spending_paise + 600_000);
    i.commitments.push(CommitmentIn { to_account_id: Some("rd".into()), ..commitment("RD for trips", 2_000, 1, Some(HDFC), Bucket::Dates) });
    let with_rd = b(&i);
    assert_eq!((with_rd.savings_paise, with_rd.sip_paise, with_rd.needs_paise), (got.savings_paise, got.sip_paise, got.needs_paise));
    assert_eq!(i.dates_saving_now(), 200_000);
}

#[test]
fn goals_split_the_savings_in_order() {
    let mut i = fixture();
    i.goals = vec![need("Emergency", 100_000, 0, None, 1), want("Shoes", 5_000, 0, Some(date!(2027 - 02 - 28)))];
    let got = b(&i);
    assert_eq!(got.needs_goals_paise, got.rest_savings_paise, "an open need takes all the rest");
    assert_eq!(got.wants_goals_paise, 100_000);
    let keys: Vec<&str> = got.savings_split.iter().map(|l| l.key).collect();
    assert_eq!(keys, ["card_emis", "sip", "need_goals", "treat_jar", "plain_savings"]);
    let paise: Vec<i64> = got.savings_split.iter().map(|l| l.paise).collect();
    assert_eq!(paise, [0, 3_000_000, 1_962_400, 0, 0]);
    assert_eq!(paise.iter().sum::<i64>(), got.savings_paise);
    assert_eq!(got.allocation_paise, 2_662_400 + 100_000, "the want goal's money moves with savings");
}

#[test]
fn personal_split_matches_the_owner_shape() {
    let got = b(&owner_shape());
    assert_eq!(got.spending_paise, 2_846_000);
    assert_eq!(got.wants_goals_paise, 506_400);
    assert_eq!(got.wants_listed_paise, 199_900);
    assert_eq!(got.personal.paise, 539_700);
    assert!(got.personal.how.sums());
    assert_eq!(got.personal.how.result_paise, got.personal.paise);
    assert_eq!(
        got.personal.how.text(),
        "₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals − ₹1,999 Wants paid as fixed payments = ₹5,397 Personal"
    );
}

#[test]
fn personal_without_dates_keeps_the_partners_money_and_adds_back_skipped_needs() {
    let mut i = fixture();
    i.goals = vec![GoalIn { skipped: true, ..need("Insurance", 30_000, 0, Some(date!(2027 - 03 - 01)), 1) }];
    let got = b(&i);
    assert!(got.skipped_paise > 0);
    assert_eq!(got.personal.paise, 1_887_500 + got.skipped_paise - 11_900);
    assert!(got.personal.how.sums());
    assert!(got.personal.how.terms.iter().any(|t| t.label == "Skipped goals" && t.paise == got.skipped_paise));
}

#[test]
fn personal_never_counts_the_allowance_below_nothing_before_fixed_wants() {
    let mut i = owner_shape();
    i.settings.spending = Some(0);
    i.partner = PartnerIn { contribution: Default::default(), amount: 0 };
    // Allowance 0, Dates ₹10,000, want goals ₹5,064: the old personal allowance floors at 0.
    let got = b(&i);
    assert_eq!(got.personal.paise, -199_900, "0 less the wants paid as fixed payments (D8)");
    assert!(got.personal.how.sums());
}

#[test]
fn extreme_amounts_saturate_instead_of_wrapping() {
    let mut i = fixture();
    i.incomes[0].amount = i64::MAX;
    i.partner = PartnerIn { contribution: Default::default(), amount: i64::MIN };
    i.settings.spending = None;
    i.settings.spending_bps = Some(i64::MAX);
    let got = b(&i);
    assert_eq!(got.spending_paise, i64::MAX);
    assert_eq!(got.savings_paise, 0);
    assert!(got.allocation_paise >= 0);
    i.settings.spending_bps = None;
    i.commitments.push(commitment("Huge", i64::MAX / 100, 1, Some(KOTAK), Bucket::Needs));
    let got = b(&i);
    assert!(got.savings_paise >= 0 && got.rest_savings_paise >= 0);
}

/// G1 (S3 carry-over, F-I5): the days from a payday on to the 1st are budgeted as the money month
/// that pay is for, not the calendar month; a person with no income keeps the calendar month.
#[test]
fn days_after_payday_are_the_money_month() {
    let mut i = fixture();
    i.settings.household.pays_next_month_from_day = 25;
    let jan = month_index(date!(2027 - 01 - 01));
    let mut c = commitment("Water", 3_000, 5, Some(KOTAK), Bucket::Needs);
    c.freq = Freq::Every { months: 3, first: jan };
    c.start_month = Some(jan);
    c.end_month = Some(jan);
    i.commitments.push(c);
    i.today = date!(2026 - 12 - 30);
    let p = crate::rules::money::plan(&i);
    assert_eq!(p.budget.needs_paise, budget(&i, jan).needs_paise, "paid on the 30th: January money");
    assert_eq!(p.budget.needs_paise, budget(&i, month_index(i.today)).needs_paise + 100_000);
    i.today = date!(2026 - 12 - 29);
    let p = crate::rules::money::plan(&i);
    assert_eq!(p.budget.needs_paise, budget(&i, month_index(i.today)).needs_paise, "before payday: December");
    // No income: the period starts today, and the calendar month stands.
    i.incomes.clear();
    i.today = date!(2026 - 12 - 30);
    let p = crate::rules::money::plan(&i);
    assert_eq!(p.budget.needs_paise, budget(&i, month_index(i.today)).needs_paise, "no income: December");
}

/// S4-R3: every engine path takes the plan's money month. With no income it is the calendar month
/// (even from the 20th); with pay on the 30th, from payday it is next month's.
#[test]
fn every_path_takes_the_plans_money_month() {
    use crate::rules::dates::month_key_of_index;
    use crate::rules::money::{ahead, plan};
    for (incomes, today, month) in [(false, date!(2026 - 12 - 25), date!(2026 - 12 - 01)), (true, date!(2026 - 12 - 30), date!(2027 - 01 - 01))] {
        let mut i = fixture();
        if !incomes {
            i.incomes.clear();
        }
        i.today = today;
        let p = plan(&i);
        let m = month_index(month);
        assert_eq!(super::period_money_month(&crate::rules::money::period::Period::of(today, &i.incomes), &i), m, "{today}");
        assert_eq!(ahead::now(&i, &p).month, m, "{today}: month 0");
        assert_eq!(p.wants.months.first().map(|c| c.value.clone()), Some(month_key_of_index(m + 1)), "{today}: the months afford offers start after it");
    }
}

// ---------- card EMIs and paused payments (payments model, S6-R1) ----------

/// The AC EMI: ₹3,815 a month on card `c1`, paid from Kotak, on the savings side.
fn ac_emi(end: Option<time::Date>) -> CommitmentIn {
    let mut c = commitment("AC EMI", 3_815, 13, Some(KOTAK), Bucket::Savings);
    c.id = "ac-emi".into();
    c.category = "emi".into();
    c.card_id = Some("c1".into());
    c.end_month = end.map(month_index);
    c
}

#[test]
fn card_emi_is_the_first_savings_line() {
    let mut i = fixture();
    i.incomes[0].amount = 8_086_700;
    for c in &mut i.commitments {
        if c.label == "SIP" {
            c.amount = 2_500_000;
        }
    }
    i.commitments.push(ac_emi(None));
    let got = b(&i);
    assert_eq!((got.savings_split[0].key, got.savings_split[0].paise), ("card_emis", 381_500));
    assert_eq!(got.savings_split[0].label, "Card EMIs");
    assert_eq!(got.card_emis_paise, 381_500);
    assert_eq!(got.sip_paise, 2_500_000, "the SIP leaves card EMIs out");
    assert_eq!(got.rest_savings_paise, got.savings_paise - 381_500 - 2_500_000);
    assert_eq!(got.savings_split.iter().map(|l| l.paise).sum::<i64>(), got.savings_paise);
}

#[test]
fn card_emi_moves_with_the_savings_to_the_cards_pay_from_account() {
    let mut i = fixture();
    let before = b(&i);
    i.commitments.push(ac_emi(None));
    let got = b(&i);
    assert_eq!(got.rest_savings_paise, before.rest_savings_paise - 381_500);
    assert_eq!(got.allocation_paise, before.allocation_paise, "the EMI still moves to Kotak, as card money");
    assert_eq!(got.personal.paise, before.personal.paise, "Myself never pays a card EMI");
}

#[test]
fn card_emi_ends_after_its_end_month() {
    let mut i = fixture();
    i.commitments.push(ac_emi(Some(date!(2027 - 01 - 01))));
    assert_eq!(budget(&i, month_index(date!(2027 - 01 - 01))).card_emis_paise, 381_500);
    assert_eq!(budget(&i, month_index(date!(2027 - 02 - 01))).card_emis_paise, 0);
}

#[test]
fn paused_need_counts_nothing_until_after() {
    let mut i = fixture();
    let (jan, feb) = (month_index(date!(2027 - 01 - 01)), month_index(date!(2027 - 02 - 01)));
    let (before_jan, before_feb) = (budget(&i, jan), budget(&i, feb));
    for c in &mut i.commitments {
        if c.label == "House" {
            c.paused_until = Some(jan);
        }
    }
    let (got_jan, got_feb) = (budget(&i, jan), budget(&i, feb));
    assert_eq!(got_jan.needs_paise, before_jan.needs_paise - 400_000);
    assert_eq!(got_jan.savings_paise, before_jan.savings_paise + 400_000, "savings go up by the same amount");
    assert_eq!(got_jan.personal.paise, before_jan.personal.paise, "Myself unchanged");
    assert_eq!(got_feb.needs_paise, before_feb.needs_paise, "back after the pause");
}

#[test]
fn income_below_needs_and_emis_floors_savings_at_zero() {
    let mut i = fixture();
    i.incomes[0].amount = 500_000;
    i.commitments.push(ac_emi(None));
    let got = b(&i);
    assert_eq!(got.savings_paise, 0);
    assert!(got.rest_savings_paise >= 0 && got.card_emis_paise >= 0 && got.sip_paise >= 0 && got.allocation_paise >= 0);
}

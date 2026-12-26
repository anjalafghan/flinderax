use super::*;
use crate::rules::money::{afford::*, calendar::month_index, input::*, input_dated::DatedContribution, plan, test_fixtures::*};
use time::macros::date;

fn household() -> PlanInput {
    let mut i = fixture();
    i.accounts.truncate(2);
    i.accounts[0].balance = 5_000_000;
    i.accounts[1].balance = 12_000_000;
    i.settings.spending = Some(2_000_000);
    i.settings.savings_floor = None;
    i.incomes[0].amount = 5_000_000;
    i.incomes[0].day = 1;
    i.commitments = vec![commitment("Home", 10_000, 10, Some(HDFC), Bucket::Needs)];
    i.cards.truncate(1);
    i.cards[0].tracked_since = None;
    i.cards[0].next_bill_est = 6_000_000;
    i.cards[0].next_covered = 6_000_000;
    i.goals = vec![
        GoalIn {
            to_buy: false,
            safety_net: true,
            ..need("Emergency", 30_000, 30_000, None, 1)
        },
        want("Wedding", 30_000, 30_000, None),
    ];
    i
}

#[test]
fn cover_excludes_other_claims_and_unconfirmed_deposits() {
    let mut i = household();
    i.accounts.push(acct("fd", "FD", 1_000_000, true, Role::Other));
    let r = runway(&i, &plan(&i));
    assert_eq!(
        (r.emergency_paise, r.months, r.lifestyle_months, r.gap_paise),
        (3_000_000, Some(30), Some(10), 3_000_000)
    );
    // The reserve ₹5,000 short: the gap falls on the Wedding envelope before the emergency fund
    // (ruling 2026-12-21-funded-money), so the emergency money is still all backed.
    i.accounts[1].balance -= 500_000;
    i.planning.liquid_deposits.push("fd".into());
    i.planning.essentials = 1_400_000;
    let r = runway(&i, &plan(&i));
    assert_eq!((r.emergency_paise, r.months), (4_000_000, Some(28)));
    i.accounts[2].dates_purpose = true;
    assert!(i.planning.check(&i).is_err());
    assert_eq!(runway(&i, &plan(&i)).emergency_paise, 3_000_000);
    // Short beyond the Wedding money, the rest falls on the emergency fund.
    i.accounts[1].balance -= 3_000_000;
    assert_eq!(runway(&i, &plan(&i)).emergency_paise, 2_500_000);
}

#[test]
fn only_later_real_contributions_refill_a_draw() {
    let mut i = household();
    i.goals[0].target = 10_000_000;
    i.goals[0].draws.push(GoalDraw {
        amount: 1_000_000,
        on: date!(2026 - 08 - 02),
        at: None,
        refill_monthly: 500_000,
    });
    i.accounts[1].balance -= 1_000_000;
    for (day, amount, expected) in [
        (date!(2026 - 08 - 01), 100_000, 1_000_000),
        (date!(2026 - 09 - 11), 400_000, 600_000),
        (date!(2026 - 10 - 01), 600_000, 0),
    ] {
        i.dated.contributions.push(DatedContribution {
            goal_id: "Emergency".into(),
            on: day,
            at: None,
            amount,
            swept: false,
            taken_back: false,
        });
        i.goals[0].saved += amount;
        i.accounts[1].balance += amount;
        let p = plan(&i);
        let g = &p.budget.goals[0];
        assert_eq!((g.drawn_paise, g.refill_left_paise), (1_000_000, expected));
        assert_eq!(p.pots.savings.short_paise, expected);
        assert_eq!(g.back_on_track_by.is_some(), expected > 0);
    }
}

#[test]
fn every_health_debit_counts_until_explicitly_funded() {
    for rupees in [9999, 10000, 10001] {
        let mut i = household();
        let amount = rupees * 100;
        i.accounts[0].balance -= amount;
        i.bank_rows.push(BankRow {
            personal_extra: false,
            txn_id: "health".into(),
            on: i.today,
            amount,
            debit: true,
            account_id: HDFC.into(),
            role: Role::Spending,
            spends: true,
            category: "health".into(),
            pass_through: false,
            moved: false,
        });
        let p = plan(&i);
        assert_eq!(p.spending.spent_paise, amount);
        assert_eq!(p.budget.goals[0].saved_paise, 3_000_000);
    }
}

fn check_emi(i: &PlanInput) -> AffordAnswer {
    afford(
        i,
        &plan(i),
        &AffordAsk {
            price_paise: 4_800_000,
            when: When::Now,
            envelope_id: None,
            pay: Pay::Emi {
                months: 24,
                rate_bps: 0,
                fee_paise: 0,
            },
        },
    )
}

#[test]
fn emi_checks_every_instalment_and_existing_deficits() {
    let mut i = household();
    assert_eq!(check_emi(&i).verdict, Verdict::EmiRisky);
    let mut late = commitment("New expense", 19000, 11, Some(HDFC), Bucket::Wants);
    late.start_month = Some(month_index(date!(2027 - 11 - 01)));
    late.id = "late".into();
    i.commitments.push(late);
    let v = check_emi(&i);
    assert_eq!(v.verdict, Verdict::EmiTooMuch);
    assert!(v.headline.contains("November"), "{}", v.headline);
    i.commitments.pop();
    i.commitments[0].amount = 3_600_000;
    assert_eq!(check_emi(&i).verdict, Verdict::EmiTooMuch);
    i.commitments[0].amount = 1_000_000;
    i.planning.revolving = 100;
    assert_eq!(check_emi(&i).verdict, Verdict::EmiTooMuch);
}

#[test]
fn at_zero_rates_retirement_and_what_ifs_balance_exactly() {
    let f = Profile {
        age: 59,
        retire: 60,
        through: 61,
        retirement_spend: 120_000,
        pension: 20_000,
        investing: 40_000,
        retirement_assets: 120_000,
        extra_income: 50_000,
        purchase: 70_000,
        inflation_bps: 0,
        return_bps: 0,
        pension_bps: 0,
        ..Profile::default()
    };
    let t = forecasts::retirement(&f, 0).unwrap();
    assert_eq!(
        (t.required_paise, t.projected_paise, t.required_monthly_paise, t.gap_paise),
        (1_200_000, 600_000, 90_000, 50_000)
    );
    assert_eq!((t.raised_paise, t.purchase_cost_paise), (1_200_000, 70_000));
}

#[test]
fn stress_uses_essential_costs_and_independent_cover_after_job_loss() {
    let mut i = household();
    i.planning.health_target = 10_000_000;
    i.planning.policies = vec![
        Policy {
            name: "Work".into(),
            kind: "health".into(),
            employer: true,
            cover: 10_000_000,
            ..Policy::default()
        },
        Policy {
            name: "Lapsed".into(),
            kind: "health".into(),
            renewal: "2026-10-04".into(),
            cover: 2_000_000,
            ..Policy::default()
        },
    ];
    i.cards[0].loan_not_due = 100_000;
    let r = review(&i, &plan(&i));
    assert_eq!(r.wealth.cards_paise, 6_100_000);
    assert_eq!(r.wealth.net_paise, 10_900_000);
    assert_eq!(r.policies[0].gap_paise, 0);
    assert_eq!(r.scenarios.len(), 9);
    let scenario = |name: &str| r.scenarios.iter().find(|s| s.name == name).unwrap();
    assert_eq!(scenario("No income for 3 months").gap_paise, 0);
    assert_eq!(scenario("No income for 6 months").gap_paise, 3_000_000);
    assert_eq!(scenario("Employer health cover ends").gap_paise, 10_000_000);
    assert!(r.actions.iter().any(|a| a.text.contains("Lapsed")));
}

#[test]
fn investment_change_excludes_contributions_and_withdrawals_and_ignores_same_month_edits() {
    let mut i = household();
    i.planning.other_investments = 500_000;
    let last = wealth(&i);
    i.today = date!(2026 - 11 - 03);
    i.planning.other_investments = 550_000;
    let this = wealth(&i);
    i.planning.other_investments = 590_000;
    let flows = Flows {
        invested: 100_000,
        withdrawn: 30_000,
        interest: 4000,
        principal: 8000,
    };
    let s = snapshot(&i, Some(flows), &[this, last]);
    assert_eq!(s.investment_change_paise, Some(20_000));
    assert_eq!(s.net_paise, wealth(&i).net_paise);
}

#[test]
fn missed_pay_includes_the_next_card_allocation_and_regular_bills_once() {
    let mut i = household();
    i.planning.essentials = 1_300_000;
    let mut emi = commitment("Card instalment", 2000, 28, None, Bucket::Savings);
    emi.id = "emi".into();
    emi.card_id = Some("c1".into());
    i.commitments.push(emi);
    let r = review(&i, &plan(&i));
    // The ₹10k bill, ₹2k instalment and half of ₹3k variable costs.
    assert_eq!(r.scenarios[0].impact_paise, 1_350_000);
    assert!(!r.scenarios[0].needs_inputs);
    assert_eq!(r.runway.essential_paise, 1_500_000);
}

#[test]
fn a_well_backed_budget_can_still_afford_a_small_emi() {
    let mut i = household();
    i.planning.essentials = 1_000_000;
    i.accounts.push(acct("liquid", "Liquid FD", 10_000_000, true, Role::Other));
    i.planning.liquid_deposits.push("liquid".into());
    let v = check_emi(&i);
    assert_eq!(v.verdict, Verdict::EmiFits, "{v:?}");
    assert_eq!(v.emi.unwrap().assessment, "Comfortable");
}

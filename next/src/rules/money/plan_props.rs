//! Property tests: whatever the accounts, goals, set-asides, card bills, questions and draws, every
//! account's earmarks plus free are exactly its balance, no earmark is below zero, and the plan
//! neither creates nor destroys a paisa across accounts.

use proptest::prelude::*;
use time::macros::date;
use time::Duration;

use super::calendar::Freq;
use super::input::*;
use super::plan;
use super::test_fixtures::{acct, card, commitment, fixture};

const ROLES: [Role; 3] = [Role::Spending, Role::Reserve, Role::Other];

fn money() -> impl Strategy<Value = i64> {
    -2_000_000_000i64..20_000_000_000
}

fn amount() -> impl Strategy<Value = i64> {
    0i64..5_000_000_000
}

prop_compose! {
    fn account_in(n: usize)(i in Just(n), role in 0usize..3, locked in any::<bool>(), dates in prop::bool::weighted(0.15), balance in money()) -> AccountIn {
        AccountIn { dates_purpose: dates, ..acct(&format!("a{i}"), &format!("Account {i}"), balance, locked, ROLES[role]) }
    }
}

prop_compose! {
    fn goal_in(i: usize)(target in amount(), saved in amount(), place in 0usize..8, keep in any::<bool>(), want in any::<bool>(), priority in 1i64..5,
        draws in prop::collection::vec((amount(), 0i64..40, 0i64..1_000_000), 0..3)) -> GoalIn {
        GoalIn {
            id: format!("g{i}"),
            name: format!("Goal {i}"),
            target,
            saved,
            saved_before: saved,
            by: None,
            priority,
            bucket: if want { GoalBucket::Wants } else { GoalBucket::Needs },
            to_buy: false,
            skipped: false,
            keep,
            account_id: (place < 5).then(|| format!("a{place}")),
            draws: draws.into_iter().map(|(amount, back, refill)| GoalDraw { amount, on: date!(2026 - 10 - 05) - Duration::days(back), refill_monthly: refill }).collect(),
        }
    }
}

prop_compose! {
    fn card_in(i: usize)(due in amount(), due_cov in 0u32..=100, next in amount(), next_cov in 0u32..=100, pay in 0usize..6) -> CardIn {
        CardIn {
            card_id: format!("c{i}"),
            due_now: due,
            due_covered: due * i64::from(due_cov) / 100,
            next_bill_est: next,
            next_covered: next * i64::from(next_cov) / 100,
            pay_from: (pay < 5).then(|| format!("a{pay}")),
            ..card(&format!("c{i}"), "Card", 0)
        }
    }
}

prop_compose! {
    fn input()(
        accounts in (1usize..6).prop_flat_map(|n| (0..n).map(account_in).collect::<Vec<_>>()),
        goals in (0usize..5).prop_flat_map(|n| (0..n).map(goal_in).collect::<Vec<_>>()),
        cards in (0usize..3).prop_flat_map(|n| (0..n).map(card_in).collect::<Vec<_>>()),
        bills in prop::collection::vec((amount(), 1u8..29, 1u8..13, 0usize..5, amount()), 0..4),
        questions in prop::collection::vec((amount(), 0u32..=100, 0i64..30, 0usize..5), 0..4),
        moved in amount(),
        floor in prop::option::of(amount()),
    ) -> PlanInput {
        let mut i = fixture();
        i.accounts = accounts;
        i.goals = goals;
        i.cards = cards;
        i.allocation = AllocationState { moved, skipped: 0 };
        i.settings.savings_floor = floor;
        for (n, (paise, day, month, account, ahead)) in bills.into_iter().enumerate() {
            let id = format!("b{n}");
            let mut c = CommitmentIn { id: id.clone(), amount: paise, ..commitment(&id, 0, day, Some(&format!("a{account}")), Bucket::Needs) };
            if n % 2 == 0 {
                c.freq = Freq::Yearly;
                c.due_month = Some(month);
            }
            i.commitments.push(c);
            i.bill_set_asides.push(BillSetAside { commitment_id: id, due: date!(2027 - 01 - 01) + Duration::days(i64::from(day)), amount: ahead });
        }
        for (n, (amount, answered, back, account)) in questions.into_iter().enumerate() {
            i.questions.push(QuestionIn {
                txn_id: format!("q{n}"),
                account_id: format!("a{account}"),
                merchant: None,
                on: date!(2026 - 10 - 05) - Duration::days(back),
                amount,
                answered: amount * i64::from(answered) / 100,
            });
        }
        i
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_earmarks_sum_to_balance(i in input()) {
        let p = plan(&i);
        prop_assert_eq!(p.accounts.len(), i.accounts.len());
        for a in &p.accounts {
            let marked: i128 = a.earmarks.iter().map(|m| i128::from(m.paise)).sum();
            prop_assert_eq!(marked + i128::from(a.free.paise), i128::from(a.balance_paise), "{}", &a.name);
            prop_assert!(a.earmarks.iter().all(|m| m.paise >= 0), "{:?}", &a.earmarks);
            prop_assert!(a.free.how.sums());
        }
        prop_assert!(p.safe_to_spend.how.sums() && p.safe_to_spend.how.result_paise == p.safe_to_spend.paise);
        prop_assert!(p.safe_to_spend.paise >= 0);
    }

    #[test]
    fn prop_total_is_conserved(i in input()) {
        let p = plan(&i);
        let balances: i128 = i.accounts.iter().map(|a| i128::from(a.balance)).sum();
        let held: i128 = p.accounts.iter().map(|a| a.earmarks.iter().map(|m| i128::from(m.paise)).sum::<i128>() + i128::from(a.free.paise)).sum();
        prop_assert_eq!(balances, held);
    }
}

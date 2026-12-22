//! Property tests: envelope actions move no paise (only "I moved it", which keeps Σ balances), every
//! account's earmarks still sum to its balance, no envelope goes below ₹0, no need goal changes
//! (F-I11: not even under "Bought" from the reserve), and a refused action changes nothing.

use proptest::prelude::*;
use time::macros::date;
use time::Duration;

use super::*;
use crate::rules::money::input::{GoalIn, PlanInput, QuestionIn};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{need, owner_shape, want, KOTAK};

/// One envelope: target, saved before this period, moved this period, months to its date, monthly
/// amount, paused, repeat months.
type Env = (i64, i64, i64, Option<i64>, Option<i64>, bool, Option<i64>);

/// The owner's shape with up to four envelopes in random states, two need goals in the reserve, a
/// reserve balance and a withdrawal from it to answer.
fn owner_like(envelopes: &[Env], kotak: i64, withdrawal: i64) -> PlanInput {
    let mut i = owner_shape();
    i.goals = envelopes
        .iter()
        .enumerate()
        .map(|(n, &(target, before, moved, by, monthly, skipped, repeat))| GoalIn {
            saved: before + moved,
            saved_before: before,
            by: by.map(|m| date!(2026 - 10 - 05) + Duration::days(m * 30)),
            monthly,
            skipped,
            repeat_months: repeat,
            priority: n as i64 + 1,
            ..want(&format!("w{n}"), target, 0, None)
        })
        .collect();
    i.goals.push(GoalIn { name: "Emergency".into(), ..need("emergency", 100_000, 20_000, None, 1) });
    i.goals.push(GoalIn { name: "Backup".into(), ..need("backup", 50_000, 6_000, Some(date!(2027 - 06 - 01)), 2) });
    i.accounts[1].balance = kotak;
    if withdrawal > 0 {
        i.questions.push(QuestionIn { txn_id: "t".into(), account_id: KOTAK.into(), merchant: None, on: i.today, amount: withdrawal, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 });
    }
    i
}

prop_compose! {
    fn envelope()(target in 1i64..40_000, before in 0i64..30_000, moved in 0i64..3_000, by in prop::option::of(0i64..12),
        monthly in prop::option::of(0i64..5_000), skipped in prop::bool::weighted(0.2), repeat in prop::option::of(1i64..12))
        -> Env {
        (target * 100, before * 100, moved * 100, by, monthly.map(|m| m * 100), skipped, repeat)
    }
}

prop_compose! {
    fn input()(envelopes in prop::collection::vec(envelope(), 1..5), kotak in 0i64..20_000_000, withdrawal in prop::option::weighted(0.9, 1i64..2_000_000)) -> PlanInput {
        owner_like(&envelopes, kotak, withdrawal.unwrap_or(0))
    }
}

/// An action, picked against the input as it stands: (kind, which envelope / take back, an amount
/// as a share in ‰, a flag).
type Pick = (u8, usize, u16, bool);

fn action(i: &PlanInput, p: &Plan, (kind, which, share, flag): Pick) -> WantAction {
    let envs: Vec<&GoalIn> = i.goals.iter().filter(|g| g.bucket == GoalBucket::Wants).collect();
    // Now and then a need, an unknown id or nothing at all: those are refused.
    let goal_id = match envs.len() {
        0 => "emergency".to_string(),
        _ if which % 7 == 6 => if flag { "emergency".to_string() } else { "nobody".to_string() },
        n => envs[which % n].id.clone(),
    };
    let saved = p.budget.goals.iter().find(|g| g.id == goal_id).map_or(0, |g| g.saved_paise);
    let of = |whole: i64| whole.saturating_mul(i64::from(share)) / 1000;
    let take_back_id = i.take_backs.get(which % i.take_backs.len().max(1)).map_or("none".to_string(), |t| t.id.clone());
    match kind % 10 {
        0 => {
            let mut ids: Vec<String> = envs.iter().map(|g| g.id.clone()).collect();
            let k = which % ids.len().max(1);
            ids.rotate_left(k);
            if !flag {
                ids.pop();
            }
            WantAction::Reorder { goal_ids: ids }
        }
        1 => WantAction::Monthly { goal_id, monthly_paise: flag.then(|| of(200_000)) },
        2 => WantAction::Pause { goal_id },
        3 => WantAction::Resume { goal_id },
        4 => WantAction::TakeBack { goal_id, amount_paise: of(saved).max(1) + i64::from(share > 990), to_spending: flag, expect_saved_paise: saved },
        5 => WantAction::CancelTakeBack { take_back_id },
        6 | 7 => {
            let paid_from = if flag {
                let q = p.questions.iter().find(|q| q.txn_id == "t");
                let price = q.map_or(1, |q| q.amount_paise - q.answered_paise);
                return WantAction::Bought { goal_id, price_paise: price.max(1), paid_from: PaidFrom::Reserve { txn_id: "t".into() } };
            } else {
                PaidFrom::Spending
            };
            WantAction::Bought { goal_id, price_paise: of(2 * saved.max(1)).max(1), paid_from }
        }
        _ => WantAction::MovedBack { take_back_id },
    }
}

fn picks() -> impl Strategy<Value = Vec<Pick>> {
    prop::collection::vec((any::<u8>(), any::<usize>(), 0u16..=1000, any::<bool>()), 1..=8)
}

fn needs(p: &Plan) -> Vec<(String, i64, i64)> {
    p.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs).map(|g| (g.id.clone(), g.saved_paise, g.this_month_paise)).collect()
}

fn balances(i: &PlanInput) -> Vec<i64> {
    i.accounts.iter().map(|a| a.balance).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_actions_move_no_paise(start in input(), picks in picks()) {
        let mut i = start;
        let mut n = 0;
        for pick in picks {
            let p = plan(&i);
            let a = action(&i, &p, pick);
            let Ok(d) = decide(&i, &p, &a, &mut || { n += 1; format!("tb{n}") }) else { continue };
            for write in &d.writes {
                if let WantWrite::AddTakeBack { take_back: t } = write
                    && t.to_spending
                {
                    let funding = p.funding.goal(t.goal_id.as_deref().unwrap()).unwrap();
                    prop_assert!(t.amount > 0 && t.amount <= funding.funded_paise, "{:?}", a);
                }
            }
            let before = balances(&i);
            apply(&mut i, &d.writes);
            let after = plan(&i);
            let now = balances(&i);
            if matches!(a, WantAction::MovedBack { .. }) {
                prop_assert_eq!(now.iter().sum::<i64>(), before.iter().sum::<i64>(), "{:?}", a);
            } else {
                prop_assert_eq!(&now, &before, "{:?}", a);
            }
            for acct in &after.accounts {
                let earmarked: i64 = acct.earmarks.iter().map(|m| m.paise).sum();
                prop_assert_eq!(earmarked + acct.free.paise, acct.balance_paise, "{} after {:?}", acct.name, a);
            }
            for g in after.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Wants) {
                prop_assert!(g.saved_paise >= 0, "{} holds {} after {:?}", g.id, g.saved_paise, a);
            }
            prop_assert_eq!(needs(&after), needs(&p), "{:?}", a);
        }
    }

    /// F-I11: whatever the reserve holds and the withdrawal was, a "Bought" from the reserve that is
    /// accepted takes nothing from a need goal.
    #[test]
    fn prop_bought_from_the_reserve_never_dips_a_need(start in input(), which in any::<usize>()) {
        let p = plan(&start);
        let envs: Vec<&GoalIn> = start.goals.iter().filter(|g| g.bucket == GoalBucket::Wants).collect();
        let Some(q) = p.questions.iter().find(|q| q.txn_id == "t") else { return Ok(()) };
        let a = WantAction::Bought { goal_id: envs[which % envs.len()].id.clone(), price_paise: q.amount_paise, paid_from: PaidFrom::Reserve { txn_id: "t".into() } };
        if let Ok(d) = decide(&start, &p, &a, &mut || "tb".to_string()) {
            let mut i = start.clone();
            apply(&mut i, &d.writes);
            let after = plan(&i);
            prop_assert_eq!(needs(&after), needs(&p));
            // S3-R16 (repeating or not): nor is need money left short instead, as a gap. The rest
            // came out of what was free without the withdrawal, so the reserve is no shorter than it
            // was without it.
            let free = |p: &Plan| p.accounts.iter().find(|a| a.account_id == KOTAK).map_or(0, |a| a.free.paise);
            let mut without = start.clone();
            without.questions.clear();
            without.accounts[1].balance += q.amount_paise;
            let floor = free(&plan(&without)).min(0);
            prop_assert!(free(&after) >= floor, "free {} after, {} without it; repeats {:?}", free(&after), floor, envs[which % envs.len()].repeat_months);
            prop_assert_eq!(after.questions.iter().find(|q| q.txn_id == "t").map(|q| q.answered_paise), Some(q.amount_paise));
        }
    }

    #[test]
    fn prop_refusals_write_nothing(start in input(), picks in picks()) {
        let mut i = start;
        let mut n = 0;
        for pick in picks {
            let p = plan(&i);
            let a = action(&i, &p, pick);
            let was = format!("{i:?}");
            match decide(&i, &p, &a, &mut || { n += 1; format!("tb{n}") }) {
                Ok(d) => apply(&mut i, &d.writes),
                Err(r) => {
                    prop_assert_eq!(format!("{i:?}"), was, "{:?} refused as {:?}", a, r);
                    prop_assert!(matches!(r.status(), 404 | 409 | 422));
                    prop_assert_eq!(r.field().is_some(), r.status() == 422);
                }
            }
        }
    }
}

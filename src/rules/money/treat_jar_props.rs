//! Property tests for the jar (Stage 4 Task 4): random jars, weeks and sequences of enjoy, cancel,
//! "I moved it" and due sweeps, through `decide` + `apply` / `apply_sweep`.

use proptest::prelude::*;
use time::macros::date;
use time::{Date, Duration};

use super::*;
use crate::rules::money::goals::GoalStatus;
use crate::rules::money::input::{GoalBucket, GoalIn, PlanInput};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{gold, need};
use crate::rules::money::treats::{decide, TreatAction, TreatWrite};
use crate::rules::money::treats_apply::{apply, apply_sweep};

const KEYS: [Date; 3] = [date!(2026 - 09 - 30), date!(2026 - 10 - 30), date!(2026 - 11 - 30)];

#[derive(Debug, Clone)]
enum Step {
    Enjoy(usize),
    Cancel(usize),
    Moved(usize),
    Sweep,
    /// A decided week turns (Review Focus 1: last week stays editable).
    Flip(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0usize..4).prop_map(Step::Enjoy),
        (0usize..4).prop_map(Step::Cancel),
        (0usize..4).prop_map(Step::Moved),
        Just(Step::Sweep),
        (0usize..12).prop_map(Step::Flip),
    ]
}

prop_compose! {
    fn jar_in()(
        fills in prop::collection::vec((0usize..3, 1i64..200_000), 0..5),
        goods in prop::collection::vec(any::<bool>(), 12),
        costs in prop::collection::vec(1i64..150_000, 4),
        income in 9_000_000i64..12_000_000,
        saved in prop::collection::vec(0i64..5_000_000, 2),
        budget in prop::sample::select(vec![0i64, 100_000, 250_000, 500_000]),
        months in prop::collection::vec(prop::option::of(0i64..500_000), 3),
    ) -> PlanInput {
        let mut i = gold();
        i.questions.clear();
        // Exercise funded claims as well as short reserves.
        if income > 10_500_000 {
            i.accounts.iter_mut().find(|a| a.role == crate::rules::money::input::Role::Reserve).unwrap().balance = 20_000_000;
        }
        i.incomes[0].amount = income;
        let by = Some(date!(2027 - 01 - 31));
        i.goals = vec![
            GoalIn { safety_net: true, by, saved: saved[0], saved_before: saved[0], ..need("emergency", 40_000, 0, None, 1) },
            GoalIn { safety_net: true, by, saved: saved[1], saved_before: saved[1], ..need("backup", 19_000, 0, None, 2) },
            need("later", 50_000, 0, None, 3),
        ];
        i.treat = TreatIn {
            since: Some(KEYS[0]),
            setting_paise: budget,
            months: KEYS.iter().zip(&months).filter_map(|(k, m)| m.map(|b| JarMonthIn { period_key: *k, budget: b, on: *k, at: format!("{k}T05:00:00Z") })).collect(),
            fills: fills.iter().enumerate().map(|(n, (k, a))| JarEntryIn { period_key: KEYS[*k], move_ref: format!("tap:{n}"), amount: *a, on: KEYS[*k], at: format!("{}T05:00:00Z", KEYS[*k]), goal_id: None }).collect(),
            treats: costs.iter().enumerate().map(|(n, c)| TreatListIn {
                id: format!("t{n}"),
                name: format!("Treat {n}"),
                kind: if n == 3 { TreatKind::Free } else { TreatKind::Money },
                cost: (n != 3).then_some(*c),
                unlock_weeks: (n == 3).then_some(1),
                unlock_jar: None,
                created_on: date!(2026 - 09 - 01),
                archived: false,
            }).collect(),
            ..Default::default()
        };
        i.week.results = goods.iter().enumerate().map(|(n, g)| crate::rules::week::WeekResultIn {
            reward_units: if *g { 5 } else { 0 }, week_start: date!(2026 - 09 - 21) + Duration::weeks(n as i64), gym: 3, healthy: 5, spent: 0, share: 1, good: *g,
        }).collect();
        i
    }
}

fn ids(n: &mut usize) -> impl FnMut() -> String + '_ {
    move || {
        *n += 1;
        format!("id{n}")
    }
}

fn needs_saved(i: &PlanInput) -> Vec<(String, i64)> {
    i.goals.iter().filter(|g| g.bucket == GoalBucket::Needs).map(|g| (g.id.clone(), g.saved)).collect()
}

/// Runs `steps` on `i`, checking after each that the jar moved no paise, never took from a need,
/// and balance = unlocked + locked with nothing below 0.
fn run(mut i: PlanInput, steps: &[Step]) -> Result<(), TestCaseError> {
    let mut n = 0usize;
    for s in steps {
        let p = plan(&i);
        let before = i.clone();
        let mut writes: Vec<TreatWrite> = Vec::new();
        match s {
            Step::Enjoy(k) => {
                let action = TreatAction::Enjoy { treat_id: format!("t{k}"), expect_unlocked_paise: p.treat_jar.unlocked_paise };
                if let Ok(w) = decide(&i, &p, &action, &mut ids(&mut n)) {
                    writes = w;
                }
            }
            Step::Cancel(k) => {
                if let Some(c) = i.treat.claims.get(*k).cloned()
                    && let Ok(w) = decide(&i, &p, &TreatAction::Cancel { claim_id: c.id }, &mut ids(&mut n))
                {
                    writes = w;
                }
            }
            Step::Moved(k) => {
                if let Some(tb) = i.treat.claims.get(*k).and_then(|c| c.take_back_id.clone())
                    && let Ok(w) = decide(&i, &p, &TreatAction::Moved { take_back_id: tb }, &mut ids(&mut n))
                {
                    writes = w;
                }
            }
            Step::Sweep => {
                for due in &p.treat_jar.sweeps_due {
                    prop_assert!(due.amount_paise >= 0);
                    let parts: i64 = due.parts.iter().map(|x| x.amount_paise).sum();
                    prop_assert!(parts <= due.amount_paise, "Σ parts ≤ due");
                    let was = needs_saved(&i);
                    apply_sweep(&mut i, due);
                    for (id, saved) in needs_saved(&i) {
                        let old = was.iter().find(|w| w.0 == id).unwrap().1;
                        let part: i64 = due.parts.iter().filter(|x| x.goal_id == id).map(|x| x.amount_paise).sum();
                        prop_assert_eq!(saved, old + part, "each part raises its goal by exactly its amount");
                    }
                }
            }
            Step::Flip(k) => {
                if let Some(r) = i.week.results.get_mut(*k) {
                    r.good = !r.good;
                    r.reward_units = if r.good { 5 } else { 0 };
                }
            }
        }
        let tapped = writes.iter().any(|w| matches!(w, TreatWrite::RecordTap { .. }));
        apply(&mut i, &writes);
        // The jar moves no paise: balances change only under "I moved it", and Σ is unchanged.
        let total = |x: &PlanInput| x.accounts.iter().map(|a| a.balance).sum::<i64>();
        prop_assert_eq!(total(&i), total(&before));
        if !tapped {
            for (a, b) in i.accounts.iter().zip(&before.accounts) {
                prop_assert_eq!(a.balance, b.balance);
            }
        }
        // Never takes from a need.
        for (id, saved) in needs_saved(&i) {
            let old = needs_saved(&before).iter().find(|w| w.0 == id).unwrap().1;
            prop_assert!(saved >= old, "{id} fell");
        }
        let p = plan(&i);
        let j = &p.treat_jar;
        prop_assert_eq!(j.balance_paise, j.unlocked_paise + j.locked_paise);
        prop_assert!(j.balance_paise >= 0 && j.unlocked_paise >= 0 && j.locked_paise >= 0, "{j:?}");
        let fills: i64 = i.treat.fills.iter().map(|f| f.amount).sum();
        let sweeps: i64 = i.treat.sweeps.iter().map(|f| f.amount).sum();
        prop_assert!(sweeps <= fills);
        for a in &p.accounts {
            let sum: i64 = a.earmarks.iter().map(|m| m.paise).sum();
            prop_assert_eq!(sum + a.free.paise, a.balance_paise);
            prop_assert!(a.earmarks.iter().all(|m| m.paise >= 0));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_jar_moves_no_paise(i in jar_in(), steps in prop::collection::vec(step(), 0..8)) {
        run(i, &steps)?;
    }

    #[test]
    fn prop_jar_balance_is_unlocked_plus_locked(i in jar_in(), steps in prop::collection::vec(prop_oneof![Just(Step::Sweep), (0usize..12).prop_map(Step::Flip), (0usize..4).prop_map(Step::Enjoy)], 0..10)) {
        run(i, &steps)?;
    }

    /// With savings after the SIP at least the safety paces, every safety-net goal gets its pace.
    #[test]
    fn prop_jar_never_takes_from_a_need(i in jar_in()) {
        let p = plan(&i);
        let b = &p.budget;
        let paces: i64 = b.goals.iter().filter(|g| g.bucket == GoalBucket::Needs && g.id != "later").map(|g| g.needs_monthly_paise).sum();
        if b.rest_savings_paise >= paces {
            for g in b.goals.iter().filter(|g| g.id != "later" && g.status != GoalStatus::Done) {
                prop_assert!(g.this_month_paise >= g.needs_monthly_paise, "{} got {} of {}", g.id, g.this_month_paise, g.needs_monthly_paise);
            }
        }
        prop_assert_eq!(b.savings_split.iter().map(|l| l.paise).sum::<i64>(), b.savings_paise);
        prop_assert!(b.treat_paise >= 0 && b.treat_paise <= budget_for(&i, KEYS[2]));
    }
}

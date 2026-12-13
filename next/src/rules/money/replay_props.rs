//! S2-R45 as a property: an answered withdrawal's draws depend only on the account as it stood at
//! the withdrawal, so changing anything dated after it (a lower real figure, a contribution, a tap,
//! a new set-aside, card money moved, money taken back out of an envelope, F-C2) never changes them.

use proptest::prelude::*;
use time::macros::date;

use super::super::input::*;
use super::super::input_dated::*;
use super::super::plan;
use super::super::questions::{AnswerKind, AnswerPart};
use super::super::test_fixtures::{card, gold, want, KOTAK};

/// The gold reserve with its dated rows, as the loader gives them: Kotak's balance just before each
/// withdrawal, the goals' contributions (1 Aug) and the Insurance set-aside (1 Nov).
fn dated_gold() -> PlanInput {
    let mut i = gold();
    i.goals.push(GoalIn { id: "shoes".into(), name: "Shoes".into(), account_id: Some(KOTAK.into()), ..want("shoes", 10_000, 1_500, Some(date!(2027 - 06 - 01))) });
    i.accounts[1].balance += 150_000;
    let on = date!(2026 - 08 - 01);
    i.dated = DatedIn {
        balances: vec![
            BalanceBefore { txn_id: "t-gift".into(), paise: 2_046_400 + 150_000 + 3_187_000 + 238_000 },
            BalanceBefore { txn_id: "t-gold".into(), paise: 2_046_400 + 150_000 + 3_187_000 },
        ],
        contributions: i.goals.iter().map(|g| DatedContribution { goal_id: g.id.clone(), on, at: None, amount: g.saved, taken_back: false, swept: false }).collect(),
        set_asides: vec![DatedSetAside { commitment_id: "insurance".into(), due: date!(2027 - 01 - 12), made_on: date!(2026 - 11 - 01), at: None, amount: 95_800 }],
        card_moves: vec![],
        ..DatedIn::default()
    };
    i
}

fn answer(txn: &str, kind: usize, amount: i64, wfs: i64) -> AnswerIn {
    let wfs = wfs.min(amount - 1).max(0);
    let parts = match kind {
        0 => vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: amount, goal_id: None, commitment_id: None }],
        1 if wfs > 0 => vec![
            AnswerPart { kind: AnswerKind::WantFromSavings, amount_paise: wfs, goal_id: None, commitment_id: None },
            AnswerPart { kind: AnswerKind::Invested, amount_paise: amount - wfs, goal_id: None, commitment_id: None },
        ],
        2 => vec![AnswerPart { kind: AnswerKind::Need, amount_paise: amount, goal_id: Some("emergency".into()), commitment_id: None }],
        _ => vec![AnswerPart { kind: AnswerKind::MovedToSpending, amount_paise: amount, goal_id: None, commitment_id: None }],
    };
    AnswerIn { txn_id: txn.into(), parts }
}

/// Something dated after both withdrawals (today, 10 Dec).
#[derive(Debug, Clone)]
enum Later {
    /// A real figure lower (or higher) than joy expected.
    Figure(i64),
    /// Money recorded toward a goal (0 Emergency, 1 Backup, 2 Shoes).
    Contribution(usize, i64),
    /// The period's move tapped: Kotak up, the goals credited with it.
    Tap(i64),
    /// Money put toward the Insurance due date.
    SetAside(i64),
    /// A card paid from Kotak, its bill's money moved there.
    CardMoney(i64),
    /// Money taken back out of the Shoes envelope (F-C2), back to HDFC or left in savings, and
    /// perhaps moved already.
    TakeBack(i64, bool, bool),
}

fn later() -> impl Strategy<Value = Later> {
    prop_oneof![
        (-3_000_000i64..3_000_000).prop_map(Later::Figure),
        (0usize..3, 1i64..2_000_000).prop_map(|(g, a)| Later::Contribution(g, a)),
        (1i64..4_000_000).prop_map(Later::Tap),
        (1i64..500_000).prop_map(Later::SetAside),
        (1i64..1_000_000).prop_map(Later::CardMoney),
        (1i64..=150_000, any::<bool>(), any::<bool>()).prop_map(|(a, back, moved)| Later::TakeBack(a, back, moved)),
    ]
}

fn credit(i: &mut PlanInput, g: usize, a: i64) {
    let today = i.today;
    let goal = &mut i.goals[g];
    goal.saved += a;
    // A negative one is a take back's (the only kind this property makes).
    i.dated.contributions.push(DatedContribution { goal_id: goal.id.clone(), on: today, at: None, amount: a, taken_back: a < 0, swept: false });
}

fn apply(i: &mut PlanInput, change: &Later) {
    let today = i.today;
    match *change {
        Later::Figure(d) => i.accounts[1].balance += d,
        Later::Contribution(g, a) => credit(i, g, a),
        Later::Tap(a) => {
            i.accounts[1].balance += a;
            i.allocation.moved += a;
            credit(i, 0, a);
        }
        Later::SetAside(a) => {
            i.bill_set_asides[0].amount += a;
            i.dated.set_asides.push(DatedSetAside { commitment_id: "insurance".into(), due: date!(2027 - 01 - 12), made_on: today, at: None, amount: a });
        }
        Later::CardMoney(a) => {
            let mut c = card("visa", "Visa", 0);
            c.due_now = 2_000_000;
            c.due_date = Some(date!(2026 - 12 - 20));
            c.next_due_date = Some(date!(2027 - 01 - 20));
            c.due_covered = a;
            i.cards.push(c);
            i.dated.card_moves.push(DatedCardMove { card_id: "visa".into(), due: Some(date!(2026 - 12 - 20)), on: today, at: None, amount: a });
        }
        Later::TakeBack(a, back, moved) => {
            let shoes = i.goals.iter().position(|g| g.id == "shoes").expect("shoes");
            let a = a.min(i.goals[shoes].saved);
            if a <= 0 {
                return;
            }
            credit(i, shoes, -a);
            // Not in saved before: it is this period's (F-C1).
            i.goals[shoes].taken_back += a;
            // One left in savings is never read; one going back is, moved or not.
            if back {
                let n = i.take_backs.len();
                let moved_on = moved.then_some(today);
                if moved {
                    i.accounts[1].balance -= a;
                    i.accounts[0].balance += a;
                }
                i.take_backs.push(TakeBackIn { id: format!("tb{n}"), goal_id: Some("shoes".into()), reason: TakeBackReason::TakeBack, amount: a, on: today, to_spending: true, moved_on });
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn nothing_dated_after_a_withdrawal_changes_its_draws(
        kinds in (0usize..4, 0usize..4),
        wfs in (0i64..3_000_000, 0i64..3_000_000),
        answer_gift in any::<bool>(),
        changes in prop::collection::vec(later(), 1..5),
    ) {
        let mut base = dated_gold();
        base.answers.push(answer("t-gold", kinds.1, 3_187_000, wfs.1));
        if answer_gift {
            base.answers.push(answer("t-gift", kinds.0, 238_000, wfs.0));
        }
        let before = plan(&base);
        let mut changed = base.clone();
        for c in &changes {
            apply(&mut changed, c);
        }
        let after = plan(&changed);
        // Only answered withdrawals are fixed: an open one's "free before" is today's replay.
        let answered: Vec<&str> = base.answers.iter().map(|a| a.txn_id.as_str()).collect();
        for txn in answered {
            let q = |p: &super::super::Plan| p.questions.iter().find(|q| q.txn_id == txn).map(|q| (q.draws.clone(), q.free_before_paise, q.answered_paise));
            prop_assert_eq!(q(&before), q(&after), "{} changed after {:?}", txn, changes);
        }
    }
}

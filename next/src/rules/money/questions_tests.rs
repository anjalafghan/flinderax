use proptest::prelude::*;
use time::macros::date;

use super::*;
use crate::rules::money::earmarks::{AccountEarmarks, EarmarkKind};
use crate::rules::money::input::{Bucket, GoalIn};
use crate::rules::money::test_fixtures::{commitment, gold, need, want, HDFC, KOTAK};
use crate::rules::money::{plan, Plan};

const TODAY: Date = date!(2026 - 12 - 10);

fn row(id: &str, account: &str, role: Role, on: Date, amount: i64, debit: bool, merchant: &str) -> LedgerRow {
    LedgerRow {
        txn_id: id.into(),
        account_id: account.into(),
        role,
        on,
        amount,
        debit,
        category: "uncategorized".into(),
        merchant: Some(merchant.into()),
        raw: None,
    }
}

fn kotak_debit(id: &str, on: Date, amount: i64) -> LedgerRow {
    row(id, KOTAK, Role::Reserve, on, amount, true, "Merchant A")
}

fn account<'a>(p: &'a Plan, id: &str) -> &'a AccountEarmarks {
    p.accounts.iter().find(|a| a.account_id == id).unwrap()
}

fn question<'a>(p: &'a Plan, txn: &str) -> &'a QuestionOut {
    p.questions.iter().find(|q| q.txn_id == txn).unwrap()
}

fn part(kind: AnswerKind, amount: i64) -> AnswerPart {
    AnswerPart { kind, amount_paise: amount, goal_id: None, commitment_id: None }
}

fn goal_draw(id: &str, amount: i64, refill: i64) -> DrawOut {
    DrawOut { goal_id: Some(id.into()), commitment_id: None, due_on: None, amount_paise: amount, refill_monthly_paise: refill }
}

/// Answers `txn` in `input` with `parts` the way the handler does: plan, allocate, store, apply.
fn answer(input: &PlanInput, txn: &str, parts: Vec<AnswerPart>) -> (Vec<DrawOut>, PlanInput) {
    let p = plan(input);
    let q = question(&p, txn);
    let draws = allocate(q, &parts, account(&p, &q.account_id), &p.budget.goals, &held_set_asides(input, &p, &q.account_id)).unwrap();
    let mut next = input.clone();
    apply_answers(&mut next, &[StoredAnswer { txn_id: txn.into(), on: q.on, parts, draws: draws.clone() }]);
    (draws, next)
}

// ---------- classify ----------

#[test]
fn cred_pass_through_is_not_a_question() {
    let credit = row("c", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 123_400, false, "UPI-ACME-1-PAID VIA CRE");
    let rows = [credit.clone(), kotak_debit("d", date!(2026 - 12 - 03), 123_400)];
    assert_eq!(cred_pairs(&rows), [("c".to_string(), "d".to_string())]);
    assert!(classify(&rows, &Known::default(), TODAY).is_empty());
    // S2-R4: the pair is within ±3 days, so the 6th still pairs; four days apart it is a question.
    let rows = [credit.clone(), kotak_debit("d", date!(2026 - 12 - 06), 123_400)];
    assert!(classify(&rows, &Known::default(), TODAY).is_empty());
    let rows = [credit, kotak_debit("d", date!(2026 - 12 - 07), 123_400)];
    assert_eq!(classify(&rows, &Known::default(), TODAY), ["d"]);
}

#[test]
fn cred_pairs_are_one_to_one_and_nearest_first() {
    let rows = [
        row("c", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 50_000, false, "X PAID VIA CRED"),
        kotak_debit("far", date!(2026 - 12 - 01), 50_000),
        kotak_debit("near", date!(2026 - 12 - 04), 50_000),
        // A plain credit of the same amount never pairs.
        row("other", KOTAK, Role::Reserve, date!(2026 - 12 - 03), 50_000, false, "SALARY"),
    ];
    assert_eq!(cred_pairs(&rows), [("c".to_string(), "near".to_string())]);
    // The far one is left: a question.
    assert_eq!(classify(&rows, &Known::default(), TODAY), ["far"]);
}

#[test]
fn classify_leaves_out_what_the_ledger_explains() {
    let mut rent = commitment("Rent", 22_000, 3, Some(KOTAK), Bucket::Needs);
    rent.id = "rent".into();
    let known = Known {
        move_txns: ["moved".to_string()].into(),
        card_dues: vec![(1_800_000, date!(2026 - 11 - 13))],
        reserve_commitments: vec![rent],
        autoposts: vec![(KOTAK.into(), date!(2026 - 12 - 01), 100_000)],
    };
    let rows = [
        kotak_debit("old", date!(2026 - 10 - 20), 10_000),
        kotak_debit("moved", date!(2026 - 12 - 02), 500_000),
        kotak_debit("own", date!(2026 - 12 - 05), 600_000),
        row("own-in", HDFC, Role::Spending, date!(2026 - 12 - 06), 600_000, false, "FROM SELF"),
        row("card-text", KOTAK, Role::Reserve, date!(2026 - 12 - 04), 700_000, true, "CREDIT CARD PAYMENT"),
        row("card-kind", KOTAK, Role::Reserve, date!(2026 - 12 - 04), 710_000, true, "Payment towards your credit card"),
        kotak_debit("card-due", date!(2026 - 11 - 20), 1_800_000),
        kotak_debit("rent", date!(2026 - 12 - 04), 2_200_000),
        kotak_debit("auto", date!(2026 - 12 - 02), 100_000),
        row("hdfc", HDFC, Role::Spending, date!(2026 - 12 - 08), 245_000, true, "Merchant A"),
        row("refund", KOTAK, Role::Reserve, date!(2026 - 12 - 08), 245_000, false, "Merchant A"),
        kotak_debit("gold", date!(2026 - 12 - 09), 3_291_000),
        kotak_debit("gift", date!(2026 - 12 - 08), 245_000),
        // A transfer's credit pairs once: a second equal debit is a question.
        kotak_debit("own-2", date!(2026 - 12 - 05), 600_000),
    ];
    assert_eq!(classify(&rows, &known, TODAY), ["own-2", "gift", "gold"]);
}

// ---------- allocate ----------

#[test]
fn the_gold_answered_as_invested() {
    let (draws, next) = answer(&gold(), "t-gold", vec![part(AnswerKind::Invested, 3_291_000)]);
    assert_eq!(draws, [goal_draw("backup", 634_500, 0), goal_draw("emergency", 153_400, 2_400_000)]);
    let p = plan(&next);
    let kotak = account(&p, KOTAK);
    assert_eq!((kotak.free.paise, kotak.gap.is_none()), (0, true), "{kotak:?}");
    let saved: Vec<(&str, i64)> = p.budget.goals.iter().map(|g| (g.id.as_str(), g.saved_paise)).collect();
    assert_eq!(saved, [("emergency", 1_846_600), ("backup", 0)]);
    assert_eq!(p.budget.goals[0].back_on_track_by, Some(date!(2027 - 01 - 01)), "₹1,534 refills at ₹24,000 a month");
}

fn with_office(mut i: PlanInput) -> PlanInput {
    let mut office = commitment("Office travel", 2_000, 1, Some(HDFC), Bucket::Needs);
    office.id = "office".into();
    office.category = "transport".into();
    office.spread = true;
    i.commitments.push(office);
    i
}

#[test]
fn the_8_dec_split() {
    let i = with_office(gold());
    assert_eq!(question(&plan(&i), "t-gift").free_before_paise, 2_748_100);
    let parts = vec![
        part(AnswerKind::WantFromSavings, 200_000),
        AnswerPart { commitment_id: Some("office".into()), ..part(AnswerKind::Need, 45_000) },
    ];
    let (draws, next) = answer(&i, "t-gift", parts);
    assert!(draws.is_empty(), "free before was ₹27,481: {draws:?}");
    assert_eq!(next.answered_bills, [AnsweredBill { txn_id: "t-gift".into(), commitment_id: "office".into(), on: date!(2026 - 12 - 08), amount: 45_000 }]);
    let p = plan(&next);
    let office = p.spending.spread_paid.iter().find(|s| s.commitment_id == "office").expect("office is spread");
    assert_eq!(office.paid_paise, 45_000);
    assert_eq!(question(&p, "t-gift").answered_paise, 245_000);
    // The gap is still the 9 Dec one's, untouched.
    assert_eq!(account(&p, KOTAK).free.paise, -787_900);
}

#[test]
fn a_need_draws_its_set_aside_first() {
    let i = gold();
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 100_000, free_before_paise: -10_000, ..question(&p, "t-gold").clone() };
    let parts = [AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 100_000) }];
    let held = held_set_asides(&i, &p, KOTAK);
    assert_eq!(held, [BillSetAside { commitment_id: "insurance".into(), due: date!(2027 - 01 - 12), amount: 95_800 }]);
    let draws = allocate(&q, &parts, account(&p, KOTAK), &p.budget.goals, &held).unwrap();
    let insurance = DrawOut { goal_id: None, commitment_id: Some("insurance".into()), due_on: Some(date!(2027 - 01 - 12)), amount_paise: 95_800, refill_monthly_paise: 0 };
    assert_eq!(draws, [insurance, goal_draw("backup", 4_200, 0)]);
}

#[test]
fn a_set_aside_draw_lowers_its_earmark_and_moves_no_paise() {
    let i = gold();
    let p = plan(&i);
    let parts = vec![AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, 3_291_000) }];
    let (draws, next) = answer(&i, "t-gold", parts);
    assert_eq!(draws.iter().map(|d| d.amount_paise).sum::<i64>(), 787_900);
    let after = plan(&next);
    let (k0, k1) = (account(&p, KOTAK), account(&after, KOTAK));
    assert_eq!(k1.balance_paise, k0.balance_paise);
    assert!(k1.earmarks.iter().all(|m| m.kind != EarmarkKind::BillSetAside), "{:?}", k1.earmarks);
    assert_eq!(k1.free.paise, 0);
}

#[test]
fn wants_are_never_dipped_unless_picked() {
    let mut i = gold();
    i.bill_set_asides.clear();
    i.goals = vec![
        GoalIn { id: "shoes".into(), ..want("shoes", 10_000, 5_000, Some(date!(2027 - 06 - 30))) },
        GoalIn { id: "n".into(), ..need("n", 1_000, 100, None, 1) },
    ];
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 100_000, free_before_paise: 0, ..question(&p, "t-gold").clone() };
    let draws = allocate(&q, &[part(AnswerKind::Invested, 100_000)], account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    let n = p.budget.goals.iter().find(|g| g.id == "n").unwrap();
    assert_eq!(draws, [goal_draw("n", 10_000, refill_of(n))], "₹900 stays a gap");
    // Picked, the want gives what it holds first.
    let picked = [AnswerPart { goal_id: Some("shoes".into()), ..part(AnswerKind::Want, 100_000) }];
    let draws = allocate(&q, &picked, account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    let shoes = p.budget.goals.iter().find(|g| g.id == "shoes").unwrap();
    assert_eq!(draws, [goal_draw("shoes", 100_000, refill_of(shoes))]);
}

#[test]
fn free_before_is_shared_in_part_order() {
    let i = gold();
    let p = plan(&i);
    let q = QuestionOut { amount_paise: 300_000, free_before_paise: 150_000, ..question(&p, "t-gold").clone() };
    let parts = [part(AnswerKind::Invested, 100_000), part(AnswerKind::MovedToSpending, 200_000)];
    let draws = allocate(&q, &parts, account(&p, KOTAK), &p.budget.goals, &[]).unwrap();
    // ₹1,500 free covers the first part and half the second; ₹1,500 is a dip on Backup.
    assert_eq!(draws, [goal_draw("backup", 150_000, 0)]);
}

#[test]
fn answers_that_cannot_be_taken() {
    let i = gold();
    let p = plan(&i);
    let q = question(&p, "t-gold");
    let k = account(&p, KOTAK);
    let go = |parts: &[AnswerPart]| allocate(q, parts, k, &p.budget.goals, &[]).err();
    assert_eq!(go(&[part(AnswerKind::Invested, 3_290_000)]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[part(AnswerKind::Invested, 3_291_000), part(AnswerKind::Invested, 0)]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[]), Some(AnswerRefusal::PartsDontAddUp));
    assert_eq!(go(&[part(AnswerKind::Want, 3_291_000)]), Some(AnswerRefusal::WantNeedsAGoal));
    assert_eq!(go(&[part(AnswerKind::Need, 3_291_000)]), Some(AnswerRefusal::NeedNeedsABill));
    let want_of = |g: &str| AnswerPart { goal_id: Some(g.into()), ..part(AnswerKind::Want, 3_291_000) };
    assert_eq!(go(&[want_of("emergency")]), Some(AnswerRefusal::NotAWantGoal));
    assert_eq!(go(&[want_of("nope")]), Some(AnswerRefusal::NotAWantGoal));
    let need_of = |g: &str| AnswerPart { goal_id: Some(g.into()), ..part(AnswerKind::Need, 3_291_000) };
    assert_eq!(go(&[need_of("nope")]), Some(AnswerRefusal::NotANeed));
    assert_eq!(go(&[need_of("emergency")]), None);
}

#[test]
fn an_untaken_draw_dips_the_next_need() {
    // A stored draw asks Backup for more than it now holds (its money was taken back since): the
    // rest continues the dip order (S2-R5/R8) instead of leaving a gap.
    let mut i = gold();
    i.questions[1].answered = 3_291_000;
    i.questions[0].answered = 245_000;
    i.goals[1].draws = vec![GoalDraw { amount: 787_900, on: date!(2026 - 12 - 09), refill_monthly: 0 }];
    let p = plan(&i);
    let kotak = account(&p, KOTAK);
    assert_eq!((kotak.free.paise, kotak.gap.is_none()), (0, true), "{kotak:?}");
    let saved: Vec<(&str, i64, i64)> = p.budget.goals.iter().map(|g| (g.id.as_str(), g.saved_paise, g.untaken_paise)).collect();
    assert_eq!(saved, [("emergency", 1_846_600, 0), ("backup", 0, 153_400)]);
}

#[test]
fn an_unanswered_shortfall_is_never_dipped() {
    // S2-R6: the gold gap is unanswered money, so no goal is trimmed to hide it.
    let p = plan(&gold());
    assert_eq!(account(&p, KOTAK).free.paise, -787_900);
    assert!(p.budget.goals.iter().all(|g| g.drawn_paise == 0));
}

// ---------- property ----------

const KINDS: [AnswerKind; 5] = AnswerKind::ALL;

prop_compose! {
    fn a_part()(kind in 0usize..5, pick in 0usize..3, weight in 1i64..100) -> (AnswerKind, usize, i64) {
        (KINDS[kind], pick, weight)
    }
}

/// Splits `total` into parts by weight (each at least 1 paisa), naming goals and the bill.
fn parts_of(total: i64, raw: &[(AnswerKind, usize, i64)]) -> Vec<AnswerPart> {
    let n = raw.len().min(usize::try_from(total).unwrap_or(1)).max(1);
    let raw = &raw[..n];
    let weights: i64 = raw.iter().map(|r| r.2).sum();
    let mut left = total;
    raw.iter()
        .enumerate()
        .map(|(i, &(kind, pick, w))| {
            let amount = if i + 1 == n { left } else { (total * w / weights).clamp(1, left - (n - i - 1) as i64) };
            left -= amount;
            let (goal_id, commitment_id) = match kind {
                AnswerKind::Want => (Some("shoes".to_string()), None),
                AnswerKind::Need if pick == 0 => (None, Some("insurance".to_string())),
                AnswerKind::Need => (Some(["emergency", "backup", "emergency"][pick].to_string()), None),
                _ => (None, None),
            };
            AnswerPart { kind, amount_paise: amount, goal_id, commitment_id }
        })
        .collect()
}

fn total(a: &AccountEarmarks) -> i64 {
    a.earmarks.iter().map(|m| m.paise).sum()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Answering moves no paise: every balance stays, the reserve's earmarks fall by exactly the
    /// draws and its free rises by the same, each draw takes at most what its earmark held, no goal
    /// is left below zero, and money is left a gap only when no need goal has any left.
    #[test]
    fn prop_draws_move_no_paise(
        balance in 0i64..10_000_000,
        emergency in 0i64..5_000_000,
        backup in 0i64..2_000_000,
        shoes in 0i64..1_000_000,
        set_aside in 0i64..2_000_000,
        amount in 1i64..6_000_000,
        first in any::<bool>(),
        raw in prop::collection::vec(a_part(), 1..4),
    ) {
        let mut i = gold();
        i.accounts[1].balance = balance;
        i.goals[0].saved = emergency;
        i.goals[0].saved_before = emergency;
        i.goals[1].saved = backup;
        i.goals[1].saved_before = backup;
        i.goals.push(GoalIn { id: "shoes".into(), ..want("shoes", 20_000, 0, Some(date!(2027 - 06 - 30))) });
        i.goals[2].saved = shoes;
        i.goals[2].saved_before = shoes;
        i.bill_set_asides[0].amount = set_aside;
        let txn = if first { "t-gift" } else { "t-gold" };
        let q = i.questions.iter_mut().find(|q| q.txn_id == txn).unwrap();
        q.amount = amount;
        let parts = parts_of(amount, &raw);

        let p = plan(&i);
        let k0 = account(&p, KOTAK);
        let q = question(&p, txn).clone();
        let held = held_set_asides(&i, &p, KOTAK);
        let draws = allocate(&q, &parts, k0, &p.budget.goals, &held).unwrap();
        let drawn: i64 = draws.iter().map(|d| d.amount_paise).sum();
        prop_assert!(drawn <= amount);
        for d in &draws {
            prop_assert!(d.amount_paise > 0);
            let held_by = match (&d.goal_id, &d.commitment_id) {
                (Some(g), None) => k0.earmarks.iter().filter(|m| m.ref_id.as_deref() == Some(g.as_str())).map(|m| m.paise).sum::<i64>(),
                (None, Some(c)) => held.iter().filter(|s| &s.commitment_id == c && Some(s.due) == d.due_on).map(|s| s.amount).sum(),
                _ => -1,
            };
            prop_assert!(d.amount_paise <= held_by, "{d:?} holds {held_by}");
        }
        let mut next = i.clone();
        apply_answers(&mut next, &[StoredAnswer { txn_id: txn.into(), on: q.on, parts, draws }]);
        let after = plan(&next);
        for (a, b) in p.accounts.iter().zip(&after.accounts) {
            prop_assert_eq!(a.balance_paise, b.balance_paise);
            prop_assert_eq!(total(b) + b.free.paise, b.balance_paise);
        }
        let k1 = account(&after, KOTAK);
        prop_assert_eq!(total(k0) - total(k1), drawn, "{:?} -> {:?}", k0.earmarks, k1.earmarks);
        prop_assert_eq!(k1.free.paise - k0.free.paise, drawn);
        prop_assert!(after.budget.goals.iter().all(|g| g.saved_paise >= 0));
        // Left as a gap only when the need goals here are empty.
        if drawn < amount - q.free_before_paise.max(0) {
            for g in after.budget.goals.iter().filter(|g| g.bucket == GoalBucket::Needs) {
                prop_assert_eq!(g.saved_paise, 0, "{} still holds money", g.id);
            }
        }
    }
}

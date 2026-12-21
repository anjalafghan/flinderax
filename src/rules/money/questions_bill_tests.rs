//! A bill answered as paid from the reserve before its due date (S2-R16): paid in full, it is held
//! nowhere again; paid in part, it still needs the rest.

use time::macros::date;

use super::*;
use crate::rules::money::input::AllocationState;

/// Gold with Insurance due 12 Mar 2027, saved since last March (₹8,622 by now), and 9 Dec answered
/// as `bill` of Insurance and the rest invested.
fn insurance_in_march(bill: i64) -> PlanInput {
    let mut i = gold();
    i.questions.retain(|q| q.txn_id == "t-gold");
    i.bill_set_asides.clear();
    let ins = i.commitments.iter_mut().find(|c| c.id == "insurance").unwrap();
    ins.due_month = Some(3);
    ins.start_month = None;
    let parts = vec![AnswerPart { commitment_id: Some("insurance".into()), ..part(AnswerKind::Need, bill) }, part(AnswerKind::Invested, 3_187_000 - bill)];
    with_answer(i, "t-gold", parts)
}

fn insurance_held(p: &Plan) -> i64 {
    account(p, KOTAK).earmarks.iter().filter(|m| m.ref_id.as_deref() == Some("insurance") || m.kind == EarmarkKind::FixedPayments).map(|m| m.paise).sum()
}

#[test]
fn a_bill_paid_early_is_not_saved_for_again() {
    // Was probe_paid_early_bill_set_aside_refills. All ₹11,496 paid on 9 Dec: ₹8,622 from its
    // set-aside, the rest like the invested part.
    let mut i = insurance_in_march(1_149_600);
    // ₹2,000 less in Kotak, so the invested part still reaches Emergency (₹1,536 of it).
    i.accounts[1].balance -= 200_000;
    let p = plan(&i);
    assert_eq!(question(&p, "t-gold").draws[0], DrawOut { goal_id: None, commitment_id: Some("insurance".into()), due_on: Some(date!(2027 - 03 - 12)), amount_paise: 862_200, refill_monthly_paise: 0 });
    let emergency = |p: &Plan| outcome(p).1[0].1;
    assert_eq!(emergency(&p), 1_846_400);
    for (today, moved) in [(date!(2027 - 01 - 15), 0), (date!(2027 - 01 - 15), 100_000_000), (date!(2027 - 02 - 15), 100_000_000), (date!(2027 - 03 - 05), 100_000_000)] {
        let p = plan(&PlanInput { today, allocation: AllocationState { moved, ..i.allocation.clone() }, ..i.clone() });
        let fund = crate::rules::money::bills::sinking_funds(&replay_input(&PlanInput { today, ..i.clone() }), &p.budget).into_iter().find(|f| f.commitment_id == "insurance").unwrap();
        assert_eq!(fund.due, date!(2028 - 03 - 12), "{today}: the 12 Mar 2027 bill is paid");
        // Only next year's bill is saved for, from March (the move carried March's share).
        let next_year = if today.month() == time::Month::March { 95_800 } else { 0 };
        assert_eq!(insurance_held(&p), next_year, "{today}: nothing is held again for the paid bill");
        assert_eq!(emergency(&p), 1_846_400, "{today}");
        assert!(p.upcoming.iter().all(|u| u.label != "Insurance"), "{today}: {:?}", p.upcoming);
    }
}

#[test]
fn a_bill_paid_in_part_still_needs_the_rest() {
    let i = insurance_in_march(95_800);
    let fund = |i: &PlanInput| {
        let p = plan(i);
        crate::rules::money::bills::sinking_funds(&replay_input(i), &p.budget).into_iter().find(|f| f.commitment_id == "insurance").unwrap()
    };
    let f = fund(&i);
    assert_eq!((f.due, f.amount_paise), (date!(2027 - 03 - 12), 1_053_800), "₹10,538 still needed, not paid");
    assert_eq!(f.saved_paise, 862_200 - 95_800);
    // In the pay period it is due in, what is left is held as a fixed payment.
    let p = plan(&PlanInput { today: date!(2027 - 03 - 05), ..i.clone() });
    assert_eq!(insurance_held(&p), 1_053_800);
}

/// `input` with its answered bills as the replay records them (for reading the funds directly).
fn replay_input(i: &PlanInput) -> PlanInput {
    let mut out = i.clone();
    for a in &i.answers {
        for p in a.parts.iter().filter(|p| p.commitment_id.is_some()) {
            out.answered_bills.push(crate::rules::money::input::AnsweredBill {
                txn_id: a.txn_id.clone(),
                commitment_id: p.commitment_id.clone().unwrap(),
                on: date!(2026 - 12 - 09),
                amount: p.amount_paise,
                due: Some(date!(2027 - 03 - 12)),
            });
        }
    }
    out
}

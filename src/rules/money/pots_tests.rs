use time::macros::date;

use super::*;
use crate::rules::money::input::{AnswerIn, GoalBucket, GoalDraw, GoalIn, PlanInput};
use crate::rules::money::questions::{AnswerKind, AnswerPart};
use crate::rules::money::test_fixtures::{fixture, gold, owner_shape, HDFC, KOTAK};
use crate::rules::money::{plan, Plan};

/// `gold()` with its ₹31,870 withdrawal answered "Invested": it took ₹6,345 out of Backup (no
/// refill pace) and ₹494 out of Emergency (refilling at ₹24,000 a month).
fn gold_dipped() -> Plan {
    let mut i = gold();
    i.answers.push(AnswerIn {
        txn_id: "t-gold".into(),
        parts: vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: 3_187_000, goal_id: None, commitment_id: None }],
    });
    plan(&i)
}

/// The fixture with no reserve: everything is paid from HDFC.
fn no_reserve() -> PlanInput {
    let mut i = fixture();
    i.accounts.retain(|a| a.id != KOTAK);
    for c in &mut i.commitments {
        c.account_id = Some(HDFC.into());
    }
    for c in &mut i.cards {
        c.pay_from = Some(HDFC.into());
    }
    i
}

#[test]
fn myself_is_safe_to_spend_of_personal_allowance() {
    for p in [plan(&fixture()), plan(&owner_shape()), plan(&gold())] {
        let m = p.pots.myself;
        assert_eq!(m.left_paise, p.safe_to_spend.paise);
        assert_eq!(m.of_paise, p.spending.personal_allowance_paise);
        assert_eq!(m.held_back_paise, (p.spending.personal_left_paise - p.safe_to_spend.paise).max(0));
        assert_eq!(m.days_left, p.period.days_left);
    }
}

#[test]
fn dates_is_for_dates_of_dates_allowance() {
    let p = plan(&owner_shape());
    let d = p.pots.dates.expect("owner_shape has a Dates budget");
    let spending = p.spending.dates.unwrap();
    assert_eq!(d.left_paise, p.cash.for_dates);
    assert_eq!(d.of_paise, spending.allowance_paise);
    assert_eq!(d.held_back_paise, (spending.left_paise - p.cash.for_dates).max(0));
}

#[test]
fn per_day_floors_and_zero_days_is_left() {
    assert_eq!(per_day(100_000, 7), 14_285);
    assert_eq!(per_day(100_000, 0), 100_000);
    assert_eq!(per_day(-7, 2), -4, "rounded down");
    let p = pot(100_000, 200_000, 150_000, 0);
    assert_eq!((p.per_day_paise, p.held_back_paise), (100_000, 50_000));
    assert_eq!(pot(100_000, 200_000, 90_000, 3).held_back_paise, 0, "never below 0 (M-1)");
}

#[test]
fn needs_sums_plan_fixed() {
    for p in [plan(&fixture()), plan(&gold())] {
        assert!(!p.fixed.is_empty());
        let counted = |f: &&super::super::cash::FixedOut| f.bucket != "savings" && f.bucket != "dates";
        assert_eq!(p.pots.needs.left_paise, p.fixed.iter().filter(counted).map(|f| f.left_paise).sum::<i64>());
        assert_eq!(p.pots.needs.of_paise, p.fixed.iter().filter(counted).map(|f| f.amount_paise).sum::<i64>());
    }
}

#[test]
fn needs_leaves_out_invest_and_dates_and_names_them() {
    let mut p = plan(&fixture());
    let mut sip = fixed("sip", 2_500_000, 2_500_000);
    sip.bucket = "savings".into();
    sip.label = "SIP".into();
    let mut rd = fixed("rd", 200_000, 0);
    rd.bucket = "dates".into();
    rd.label = "RD for trips".into();
    let mut travel = fixed("office_travel", 90_200, 90_000);
    travel.label = "Office travel".into();
    let mut gift = fixed("donation", 100_000, 0);
    gift.bucket = "wants".into();
    gift.label = "Donation".into();
    p.fixed = vec![sip, rd, travel, gift];
    let n = pots(&p, &[]).needs;
    assert_eq!((n.of_paise, n.left_paise), (190_200, 100_200));
    assert_eq!(n.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["Office travel", "Donation"]);
    assert_eq!(
        n.also_paid,
        vec![
            AlsoPaid { label: "SIP".into(), kind: "invest".into(), amount_paise: 2_500_000, paid: true },
            AlsoPaid { label: "RD for trips".into(), kind: "dates".into(), amount_paise: 200_000, paid: false },
        ]
    );
}

/// A need goal holding ₹50,000 that gave ₹5,000 in November, refilling at ₹2,000 a month.
fn november_dip() -> GoalIn {
    let mut g = GoalIn::new("g", "G", 10_000_000, 1, GoalBucket::Needs);
    g.saved = 5_000_000;
    g.draws = vec![GoalDraw { at: None, amount: 500_000, on: date!(2026 - 11 - 20), refill_monthly: 200_000 }];
    g
}

#[test]
fn savings_refill_matches_back_on_track_by() {
    let p = gold_dipped();
    let s = &p.pots.savings;
    let paced: Vec<_> = p.budget.goals.iter().filter(|g| g.back_on_track_by.is_some()).collect();
    assert_eq!(paced.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["emergency"], "Backup's draw has no pace");
    // C2: Backup's ₹6,345 has no refill pace but still counts as dipped.
    assert_eq!((s.dipped_paise, s.no_refill_paise, s.no_refill_goal.as_deref()), (49_400 + 634_500, 634_500, Some("Backup")));
    assert_eq!(s.back_on_track_by, Some(date!(2027 - 01 - 01)));
    assert_eq!(s.back_on_track_by, paced.iter().filter_map(|g| g.back_on_track_by).max());
    assert_eq!(s.refill.last().map(|r| r.month.as_str()), Some("2026-12"), "the month before January");
    let lack: i64 = paced.iter().map(|g| (g.target_paise - g.saved_paise).max(0)).sum();
    assert_eq!(s.refill.iter().map(|r| r.paise).sum::<i64>(), (s.dipped_paise - s.no_refill_paise).min(lack));
    assert_eq!(s.account_id.as_deref(), Some(KOTAK));
    assert_eq!(s.gap_paise, 0);
}

#[test]
fn refill_spreads_over_months_at_the_pace() {
    // ₹5,000 taken in November, refilling at ₹2,000 a month.
    // No November contribution. Start the remaining schedule in December.
    let g = november_dip();
    let rows = goals::refills(&g, date!(2026 - 12 - 10));
    let m = crate::rules::dates::month_index;
    assert_eq!(rows, [(m(date!(2026 - 12 - 01)), 200_000), (m(date!(2027 - 01 - 01)), 200_000), (m(date!(2027 - 02 - 01)), 100_000)]);
    let mut i = gold();
    i.goals.push(g);
    let p = plan(&i);
    let s = &p.pots.savings;
    assert_eq!(s.back_on_track_by, Some(date!(2027 - 03 - 01)));
    assert_eq!(s.refill, [RefillMonth { month: "2026-12".into(), paise: 200_000 }, RefillMonth { month: "2027-01".into(), paise: 200_000 }, RefillMonth { month: "2027-02".into(), paise: 100_000 }]);
}

/// C4: the refill plan adds up to what it says it refills: every draw it took, month by month,
/// with all outstanding draws projected from today.
#[test]
fn refill_plan_adds_up_to_what_it_refills() {
    // ₹5,000 at ₹2,000 from December, then ₹3,000 at ₹1,000 from March.
    let mut g = november_dip();
    g.draws = vec![
        GoalDraw { at: None, amount: 500_000, on: date!(2026 - 10 - 05), refill_monthly: 200_000 },
        GoalDraw { at: None, amount: 300_000, on: date!(2026 - 11 - 02), refill_monthly: 100_000 },
    ];
    let rows = goals::refills(&g, date!(2026 - 12 - 10));
    assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), [200_000, 200_000, 100_000, 100_000, 100_000, 100_000]);
    let gp = &goals::goal_plan(std::slice::from_ref(&g), 0, date!(2026 - 12 - 10))[0];
    assert_eq!(rows.iter().map(|r| r.1).sum::<i64>(), gp.drawn_paise, "every rupee taken is refilled");
    assert_eq!(gp.back_on_track_by, Some(date!(2027 - 06 - 01)));
    assert_eq!(rows.last().map(|r| r.0 + 1), gp.back_on_track_by.map(crate::rules::dates::month_index), "the rows end the month before");

    let mut i = gold();
    i.goals.push(g);
    let p = plan(&i);
    let s = &p.pots.savings;
    let months: Vec<&str> = s.refill.iter().map(|r| r.month.as_str()).collect();
    assert_eq!(months, ["2026-12", "2027-01", "2027-02", "2027-03", "2027-04", "2027-05"]);
    assert_eq!(s.refill.iter().map(|r| r.paise).sum::<i64>(), s.dipped_paise - s.no_refill_paise);
}

#[test]
fn pots_without_dates_or_reserve() {
    let p = plan(&no_reserve());
    assert!(p.pots.dates.is_none());
    assert_eq!(p.pots.savings, SavingsOut::default());
    assert!(p.pots.savings.refill.is_empty());
    assert!(!p.month_line.is_empty());
}

#[test]
fn month_line_leads_with_good_then_first_fix() {
    let mut rich = owner_shape();
    rich.accounts[0].balance += 5_000_000;
    // Savings still short of cash: nothing is left to spend, and it says what the money is for.
    let short = plan(&rich);
    assert!(short.cash.alloc_unfunded > 0 && short.safe_to_spend.paise == 0);
    assert!(short.month_line.starts_with("₹0 left for you"), "{}", short.month_line);
    rich.accounts[0].balance += 1_000_000;
    let fine = plan(&rich);
    let d = fine.pots.dates.unwrap();
    assert_eq!((fine.spending.overspend_paise, fine.pots.savings.gap_paise, fine.pots.savings.dipped_paise), (0, 0, 0));
    assert_eq!(fine.month_line, format!("On track: {} left for you and {} for Dates until 30 Oct.", format_inr(fine.pots.myself.left_paise), format_inr(d.left_paise)));
    assert_eq!(fine.month_line, "On track: ₹4,164.34 left for you and ₹16,000 for Dates until 30 Oct.");

    // C1: Myself is ₹0 (HDFC holds less than the allowance): never "On track"; it names the
    // largest thing held instead.
    let alone = plan(&fixture());
    assert_eq!(alone.pots.myself.left_paise, 0);
    assert_eq!(alone.month_line, "₹0 left for you until 30 Oct · ₹30,000 is held for SIP.");

    let short = plan(&gold());
    assert_eq!(
        short.month_line,
        "Spending is on track; savings are ₹6,839 short of what they hold for goals and bills; the savings your goals don't take cover it by July."
    );

    let mut i = gold();
    i.goals.push(november_dip());
    let paced = plan(&i);
    // The new goal's ₹45,000 left after its draw is promised in Kotak too, so the gap grows with it.
    assert_eq!((paced.pots.savings.gap_paise, paced.pots.savings.dipped_paise, paced.pots.savings.no_refill_paise), (5_183_900, 500_000, 0));
    assert_eq!(paced.month_line, "Spending is on track; savings are ₹56,839 short. The ₹5,000 goal refill is projected by March. Review the separate cash gap.");

    // C3: a dip with no refill pace says so and where to set one; never "On track" over it.
    let dipped = gold_dipped();
    assert_eq!(dipped.month_line, "Spending is on track; savings are ₹6,839 short — no refill set yet (give Backup a date in Goals to set one).");
}

#[test]
fn a_date_in_goals_sets_the_refill_pace_the_line_points_at() {
    // T1-c6: the pointer leads somewhere that really sets a pace. Draws are replayed on every plan
    // at the goal's monthly amount, so giving Backup a date (Goals, `POST /api/goals/update`
    // `target_date`) paces its dip and the line drops "no refill set yet".
    let mut i = gold();
    i.answers.push(AnswerIn {
        txn_id: "t-gold".into(),
        parts: vec![AnswerPart { kind: AnswerKind::Invested, amount_paise: 3_187_000, goal_id: None, commitment_id: None }],
    });
    i.goals.iter_mut().find(|g| g.id == "backup").unwrap().by = Some(date!(2027 - 06 - 30));
    let p = plan(&i);
    let s = &p.pots.savings;
    assert_eq!((s.no_refill_paise, s.no_refill_goal.as_deref()), (0, None));
    assert!(s.back_on_track_by.is_some());
    assert!(!p.month_line.contains("no refill"), "{}", p.month_line);
}

#[test]
fn month_line_overspent_says_when_the_allowance_starts_again() {
    let mut rich = owner_shape();
    rich.accounts[0].balance += 6_000_000;
    let mut p = plan(&rich);
    p.spending.overspend_paise = 123_400;
    p.month_line = month_line(&p);
    assert_eq!(p.month_line, "Savings are on track; spending is ₹1,234 over, and your allowance starts again on 30 Oct.");
    p.pots.savings.dipped_paise = 50_000;
    p.pots.savings.short_paise = 50_000;
    assert_eq!(month_line(&p), "Spending is ₹1,234 over, and your allowance starts again on 30 Oct.");
    p.spending.overspend_paise = 0;
    p.pots.savings.dipped_paise = 0;
    p.pots.savings.gap_paise = 70_000;
    p.pots.savings.short_paise = 70_000;
    assert_eq!(month_line(&p), "Spending is on track; savings are ₹700 short of what they hold for goals and bills.");
}


#[test]
fn month_line_with_myself_empty_and_savings_short() {
    let mut p = plan(&fixture());
    p.pots.savings.gap_paise = 70_000;
    p.pots.savings.short_paise = 70_000;
    assert_eq!(month_line(&p), "₹0 left for you until 30 Oct · ₹30,000 is held for SIP; savings are ₹700 short of what they hold for goals and bills.");
    p.in_hand.held.clear();
    p.pots.savings.gap_paise = 0;
    p.pots.savings.short_paise = 0;
    assert_eq!(month_line(&p), "₹0 left for you until 30 Oct.", "nothing held: no held clause");
}

proptest::proptest! {
    /// C4: whatever the draws, the refill rows add up to what the goal gave (while within the
    /// month cap) and end the month before it is back on track.
    #[test]
    fn prop_refills_add_up(draws in proptest::collection::vec((1i64..2_000_000, 0i32..18, 10_000i64..500_000), 1..4), saved in 0i64..5_000_000) {
        let today = date!(2026 - 12 - 10);
        let mut g = GoalIn::new("g", "G", 10_000_000, 1, GoalBucket::Needs);
        g.saved = saved;
        g.draws = draws.iter().map(|&(amount, back, pace)| GoalDraw { at: None,
            amount,
            on: crate::rules::money::calendar::first_of_month(crate::rules::dates::month_index(today) - back),
            refill_monthly: pace,
        }).collect();
        let gp = &goals::goal_plan(std::slice::from_ref(&g), 0, today)[0];
        let rows = goals::refills(&g, date!(2026 - 12 - 10));
        proptest::prop_assert_eq!(rows.iter().map(|r| r.1).sum::<i64>(), gp.drawn_paise);
        proptest::prop_assert!(rows.windows(2).all(|w| w[1].0 == w[0].0 + 1), "one row a month: {:?}", rows);
        if let Some(by) = gp.back_on_track_by {
            proptest::prop_assert_eq!(rows.last().map(|r| r.0 + 1), Some(crate::rules::dates::month_index(by)));
        }
    }
}

#[test]
fn short_and_back_with_move_add_up_to_the_gap_and_the_dip() {
    use crate::rules::money::input::QuestionIn;
    // Unanswered, a dip, and a gap that is partly this period's Just spending.
    let mut mine = gold();
    mine.answers.push(AnswerIn { txn_id: "t-gift".into(), parts: vec![AnswerPart { kind: AnswerKind::Myself, amount_paise: 238_000, goal_id: None, commitment_id: None }] });
    let mut only_mine = gold();
    only_mine.questions.retain(|q| q.txn_id == "t-gift");
    only_mine.accounts[1].balance -= 3_000_000;
    let q: &QuestionIn = &only_mine.questions[0];
    let parts = vec![AnswerPart { kind: AnswerKind::Myself, amount_paise: q.amount, goal_id: None, commitment_id: None }];
    only_mine.answers.push(AnswerIn { txn_id: "t-gift".into(), parts });
    for p in [plan(&gold()), gold_dipped(), plan(&mine), plan(&only_mine)] {
        let s = &p.pots.savings;
        assert!(s.short_paise >= 0 && s.back_with_move_paise >= 0);
        assert!(s.back_with_move_paise <= s.gap_paise, "{s:?}");
        assert_eq!(s.short_paise + s.back_with_move_paise, s.gap_paise + s.dipped_paise, "{s:?}");
    }
    let s = plan(&only_mine).pots.savings;
    assert!(s.back_with_move_paise > 0, "{s:?}");
}

fn fixed(category: &str, amount: i64, paid: i64) -> super::super::cash::FixedOut {
    super::super::cash::FixedOut {
        commitment_id: category.into(),
        label: category.into(),
        spread: true,
        category: category.into(),
        bucket: "needs".into(),
        amount_paise: amount,
        paid_paise: paid,
        left_paise: amount - paid,
        day_passed: false,
    }
}

fn by(rows: &[(&str, i64)]) -> Vec<(String, i64, i64)> {
    rows.iter().map(|(c, p)| (c.to_string(), *p, 1)).collect()
}

#[test]
fn segments_read_the_plans_own_figures() {
    let p = plan(&gold());
    let s = segments(&p, &[]);
    let g = s.goals.expect("gold has goals");
    assert_eq!(g.this_month_paise, p.budget.goals.iter().map(|g| g.this_month_paise).sum::<i64>());
    assert_eq!(g.needs_monthly_paise, p.budget.goals.iter().map(|g| g.needs_monthly_paise).sum::<i64>());
    assert_eq!(g.count, p.budget.goals.len() as i64);
    let reserve = p.accounts.iter().find(|a| a.role == Role::Reserve).unwrap();
    assert_eq!(s.reserve_balance_paise, Some(reserve.balance_paise));
}

#[test]
fn fixed_boxes_sum_commitments_by_category() {
    let mut p = plan(&fixture());
    p.fixed = vec![fixed("office_travel", 200_000, 95_000), fixed("office_travel", 10_000, 0), fixed("donation", 100_000, 15_000), fixed("rent", 5, 0)];
    let s = segments(&p, &[]);
    assert_eq!(s.office_travel, Some(FixedBox { amount_paise: 210_000, paid_paise: 95_000, left_paise: 115_000 }));
    assert_eq!(s.donation, Some(FixedBox { amount_paise: 100_000, paid_paise: 15_000, left_paise: 85_000 }));
}

#[test]
fn boxes_absent_without_data() {
    let mut p = plan(&no_reserve());
    p.fixed.clear();
    p.budget.goals.clear();
    let s = segments(&p, &[]);
    assert_eq!((s.goals, s.office_travel, s.donation, s.reserve_balance_paise), (None, None, None, None));
}

#[test]
fn travel_excludes_office_and_date_travel() {
    let p = plan(&fixture());
    let s = segments(&p, &by(&[("travel", 30_000), ("date_travel", 12_000), ("office_travel", 5_000), ("food", 9_000)]));
    assert_eq!((s.travel_paise, s.date_travel_paise), (30_000, 12_000));
}

#[test]
fn travel_never_negative() {
    let p = plan(&fixture());
    assert_eq!(segments(&p, &by(&[("travel", -500)])).travel_paise, 0);
}

#[test]
fn only_net_opposing_card_and_date_moves_on_the_same_accounts() {
    use super::super::{
        actions::{Action, LedgerAction, date_transfer},
        cash::{HeldKind, HeldPart},
    };
    let mut p = plan(&owner_shape());
    p.cash.free = 177517;
    p.cash.alloc_unfunded = 0;
    p.in_hand.short_paise = 0;
    p.in_hand.held = vec![HeldPart {
        kind: HeldKind::Cards,
        label: String::new(),
        paise: 16800,
        ref_id: None,
    }];
    p.pots.dates.as_mut().unwrap().held_back_paise = 217657;
    let reserve = p
        .accounts
        .iter_mut()
        .find(|a| a.account_id == KOTAK)
        .unwrap();
    reserve.free.paise = 217657;
    p.spare.kept_paise = 217657;
    reserve.gap = None;
    p.actions = vec![Action {
        fixed_top_up: None,
        text: String::new(),
        severity: "warn",
        ledger: Some(LedgerAction {
            kind: "card_bill",
            key: "card".into(),
            amount_paise: 16800,
            from_account_id: Some(HDFC.into()),
            to_account_id: Some(KOTAK.into()),
            skippable_paise: 0,
            parts: vec![],
        }),
    }];
    assert_eq!(date_transfer(&p).unwrap().net_paise, 200857);
    p.pots.dates.as_mut().unwrap().held_back_paise = 16800;
    assert_eq!(date_transfer(&p).unwrap().net_paise, 0);
    p.pots.dates.as_mut().unwrap().held_back_paise = 10000;
    let n = date_transfer(&p).unwrap();
    assert_eq!((n.net_paise, n.keep_for_cards_paise), (-6800, 10000));
    p.in_hand.short_paise = 638829;
    p.cash.free = -638829;
    p.in_hand.held[0].paise = 823146;
    p.actions[0].ledger.as_mut().unwrap().amount_paise = 823146;
    p.pots.dates.as_mut().unwrap().held_back_paise = 390674;
    assert!(date_transfer(&p).is_none(), "reserve cannot cover both");
    p.accounts.iter_mut().find(|a| a.account_id == KOTAK).unwrap().free.paise = 1029503;
    assert!(date_transfer(&p).is_none(), "cash below the savings floor is unavailable");
    p.spare.kept_paise = 1029503;
    let n = date_transfer(&p).unwrap();
    assert_eq!((n.net_paise, n.keep_for_cards_paise), (206357, 823146));
    p.actions[0].ledger.as_mut().unwrap().to_account_id = None;
    assert!(date_transfer(&p).is_none());
}

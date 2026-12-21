//! Goal plan tests: the old `planner/goals.rs` tests (values unchanged; money words now use
//! `format_inr`), then draws and refill.

use super::*;
use crate::rules::money::input::GoalDraw;
use crate::rules::money::test_fixtures::{need as g, want};
use time::macros::date;

fn by_id<'a>(p: &'a [GoalPlan], id: &str) -> &'a GoalPlan {
    p.iter().find(|x| x.id == id).unwrap()
}

#[test]
fn months_count_the_current_month() {
    assert_eq!(months_until(date!(2026 - 11 - 08), date!(2026 - 11 - 30)), 1);
    assert_eq!(months_until(date!(2026 - 11 - 08), date!(2027 - 04 - 01)), 6);
}

#[test]
fn needs_fill_strictly_by_priority_the_first_takes_all_it_still_needs() {
    let goals = [g("insurance", 30_000, 0, None, 2), g("emergency", 100_000, 90_000, None, 1), g("backup", 50_000, 0, None, 3)];
    let p = goal_plan(&goals, 20_000 * 100, date!(2026 - 12 - 06));
    assert_eq!(by_id(&p, "emergency").this_month_paise, 1_000_000);
    assert_eq!((by_id(&p, "insurance").this_month_paise, by_id(&p, "insurance").status), (1_000_000, GoalStatus::Open));
    assert_eq!((by_id(&p, "backup").this_month_paise, by_id(&p, "backup").status), (0, GoalStatus::Waiting));
    assert_eq!(p.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["emergency", "insurance", "backup"]);
}

#[test]
fn a_dated_need_lower_down_still_gets_its_monthly_share_first() {
    let goals = [g("emergency", 100_000, 0, Some(date!(2027 - 09 - 01)), 1), g("backup", 100_000, 0, Some(date!(2027 - 07 - 30)), 2)];
    let p = goal_plan(&goals, 15_867 * 100, date!(2026 - 12 - 07));
    assert_eq!(by_id(&p, "emergency").this_month_paise, by_id(&p, "emergency").needs_monthly_paise);
    assert_eq!(by_id(&p, "backup").this_month_paise, 15_867 * 100 - by_id(&p, "emergency").needs_monthly_paise);
    assert_eq!(by_id(&p, "emergency").status, GoalStatus::OnTrack);
}

#[test]
fn a_want_is_spread_over_the_months_to_its_date_and_takes_no_savings() {
    let goals = [want("shoes", 5_000, 0, Some(date!(2027 - 04 - 30))), g("emergency", 100_000, 0, None, 1)];
    let p = goal_plan(&goals, 20_000 * 100, date!(2026 - 12 - 06));
    let shoes = by_id(&p, "shoes");
    assert_eq!((shoes.this_month_paise, shoes.status, shoes.bucket), (100_000, GoalStatus::OnTrack, GoalBucket::Wants));
    assert_eq!(by_id(&p, "emergency").this_month_paise, 2_000_000, "the want took none of the savings");
    assert_eq!(p.last().unwrap().id, "shoes", "wants come after the needs");
}

#[test]
fn this_months_share_comes_from_before_the_move_so_moving_never_changes_it() {
    let mut shoes = want("shoes", 5_000, 0, Some(date!(2027 - 04 - 30)));
    shoes.saved = 100_000;
    let p = goal_plan(&[shoes], 0, date!(2026 - 12 - 06));
    assert_eq!((p[0].this_month_paise, p[0].saved_paise), (100_000, 100_000));
}

#[test]
fn a_saved_up_want_is_ready_to_buy_and_an_emergency_fund_never_is() {
    let p = goal_plan(&[want("shoes", 5_000, 5_000, Some(date!(2027 - 04 - 30)))], 0, date!(2026 - 12 - 06));
    assert_eq!((p[0].status, p[0].ready, p[0].this_month_paise), (GoalStatus::Done, true, 0));
    let fund = GoalIn { to_buy: false, ..g("emergency", 100, 100, None, 1) };
    assert!(!goal_plan(&[fund], 0, date!(2026 - 12 - 06))[0].ready);
}

#[test]
fn a_dated_need_that_cant_make_it_says_what_would() {
    let goals = [g("trip", 60_000, 0, Some(date!(2027 - 04 - 01)), 1)];
    let p = goal_plan(&goals, 6_000 * 100, date!(2026 - 11 - 08));
    assert_eq!(p[0].status, GoalStatus::Behind);
    // When it is reached comes from the funding forecast's walk (funding_ahead), never from this
    // month's pace alone (ruling 2026-12-21-funded-money: ₹106.57 a month said 2103).
    // What to do about it is the forecast's too (`funding_ahead::say_fixes`): this month alone
    // can't tell behind from late.
    assert_eq!(p[0].reached_by, None);
    assert!(p[0].fixes.is_empty());
    assert_eq!(p[0].needs_monthly_paise - p[0].this_month_paise, 400_000, "₹4,000 a month short this month");
    assert_eq!(p[0].ready_by, Some(date!(2027 - 04 - 01)), "no draws: its own date");
}

#[test]
fn behind_goal_with_tiny_give_does_not_panic() {
    let goals = [GoalIn { target: i64::MAX, ..g("x", 0, 0, Some(date!(2027 - 04 - 01)), 1) }];
    let p = goal_plan(&goals, 1, date!(2026 - 11 - 08));
    assert_eq!(p[0].status, GoalStatus::Behind);
    assert_eq!(p[0].reached_by, None);
    assert_eq!(p[0].this_month_paise, 1);
    assert!(!p[0].fixes.iter().any(|f| f.starts_with("Move the date")));
}

#[test]
fn i64_max_target_does_not_overflow_or_hand_out_phantom_money() {
    let goals = [
        GoalIn { target: i64::MAX, ..g("huge", 0, 0, Some(date!(2027 - 01 - 01)), 1) },
        g("phone", 30_000, 0, Some(date!(2027 - 01 - 31)), 2),
        GoalIn { target: i64::MAX, saved: -5, saved_before: -5, ..g("undated", 0, 0, None, 3) },
        GoalIn { target: i64::MAX, ..want("big want", 0, 0, None) },
    ];
    let available = 2_500_000;
    let p = goal_plan(&goals, available, date!(2026 - 11 - 08));
    let needs: i64 = p.iter().filter(|x| x.bucket == GoalBucket::Needs).map(|x| x.this_month_paise).sum();
    assert!(p.iter().all(|x| x.this_month_paise >= 0 && x.needs_monthly_paise >= 0));
    assert!(needs <= available, "handed out {needs} from {available}");
    assert_eq!(p[0].this_month_paise, available);
    assert_eq!(p[1].this_month_paise, 0);
    assert_eq!(p[2].this_month_paise, 0);
    assert_eq!((p[3].this_month_paise, p[3].status), (0, GoalStatus::Waiting));
}

#[test]
fn money_put_in_by_hand_lowers_what_the_month_asks() {
    let p = goal_plan(&[want("shoes", 5_000, 2_000, Some(date!(2027 - 02 - 28)))], 0, date!(2026 - 12 - 06));
    assert_eq!(p[0].this_month_paise, 100_000);
}

#[test]
fn done_goals_take_nothing() {
    let p = goal_plan(&[g("x", 100, 100, Some(date!(2027 - 01 - 01)), 1)], 50_000, date!(2026 - 11 - 08));
    assert_eq!((p[0].status, p[0].this_month_paise), (GoalStatus::Done, 0));
}

#[test]
fn emergency_cover() {
    assert_eq!(months_covered_tenths(210_000, 50_000), Some(42));
    assert_eq!(months_covered_tenths(1, 0), None);
}

#[test]
fn a_skipped_goal_puts_nothing_in_and_the_next_goal_gets_no_more() {
    let by = Some(date!(2027 - 06 - 01));
    let goals = [g("first", 60_000, 0, by, 1), g("second", 60_000, 0, by, 2)];
    let plain = goal_plan(&goals, 30_000 * 100, date!(2026 - 12 - 08));
    let skipped = goal_plan(&[GoalIn { skipped: true, ..goals[0].clone() }, goals[1].clone()], 30_000 * 100, date!(2026 - 12 - 08));
    assert_eq!((skipped[0].this_month_paise, skipped[0].status), (0, GoalStatus::Skipped));
    assert_eq!(skipped[0].skipped_paise, plain[0].this_month_paise);
    assert_eq!(skipped[1].this_month_paise, plain[1].this_month_paise);
    let w = goal_plan(&[GoalIn { skipped: true, ..want("perfume", 4_000, 0, by) }], 0, date!(2026 - 12 - 08));
    assert_eq!((w[0].this_month_paise, w[0].skipped_paise > 0), (0, true));
}

#[test]
fn account_and_keep_pass_through() {
    let goal = GoalIn { account_id: Some("kotak".into()), keep: true, ..g("x", 100, 0, None, 1) };
    let p = goal_plan(&[goal], 0, date!(2026 - 12 - 08));
    assert_eq!((p[0].account_id.as_deref(), p[0].keep, p[0].drawn_paise, p[0].ready_by), (Some("kotak"), true, 0, None));
}

// ---------- draws and refill ----------

fn draw(rupees: i64, on: Date, refill_rupees: i64) -> GoalDraw {
    GoalDraw { at: None, amount: rupees * 100, on, refill_monthly: refill_rupees * 100 }
}

#[test]
fn a_draw_moves_a_dated_goal_later() {
    let goal = GoalIn { draws: vec![draw(2_000, date!(2026 - 12 - 09), 1_000)], ..g("trip", 12_000, 6_000, Some(date!(2027 - 06 - 01)), 1) };
    // Savings of exactly its monthly share: a dated need would take all it still needs otherwise.
    let p = goal_plan(&[goal], 88_889, date!(2026 - 12 - 10));
    assert_eq!(p[0].saved_paise, 400_000);
    assert_eq!(p[0].drawn_paise, 200_000);
    assert_eq!(p[0].ready_by, Some(date!(2027 - 08 - 01)));
    assert_eq!(p[0].back_on_track_by, Some(date!(2027 - 02 - 01)));
    assert_eq!((p[0].months_left, p[0].needs_monthly_paise), (9, 88_889), "₹8,000 over 9 months, rounded up");
    assert_eq!(p[0].this_month_paise, 88_889);
    assert_eq!(p[0].status, GoalStatus::OnTrack);
}

#[test]
fn a_draw_on_an_open_need_says_when_it_is_whole() {
    let goal = GoalIn {
        draws: vec![GoalDraw { at: None, amount: 683_900, on: date!(2026 - 12 - 09), refill_monthly: 300_000 }],
        ..g("Emergency", 100_000, 20_000, None, 1)
    };
    let p = goal_plan(&[goal], 3_000 * 100, date!(2026 - 12 - 10));
    assert_eq!(p[0].this_month_paise, 300_000);
    assert_eq!(p[0].back_on_track_by, Some(date!(2027 - 03 - 01)));
    assert_ne!(p[0].status, GoalStatus::Behind);
    assert_eq!(p[0].status, GoalStatus::Open);
    assert_eq!(p[0].saved_paise, 2_000_000 - 683_900);
}

#[test]
fn a_draw_with_no_refill_has_no_date() {
    let goal = GoalIn { draws: vec![draw(2_000, date!(2026 - 12 - 09), 0)], ..g("Backup", 100_000, 6_345, None, 2) };
    let p = goal_plan(&[goal], 0, date!(2026 - 12 - 10));
    assert_eq!(p[0].back_on_track_by, None);
    assert!(p[0].fixes.iter().any(|f| f == "Refills once the goals above it are full"), "{:?}", p[0].fixes);
}

#[test]
fn an_unpaid_draw_does_not_expire() {
    let goal = GoalIn { draws: vec![draw(2_000, date!(2026 - 12 - 09), 1_000)], ..g("Backup", 100_000, 6_000, None, 2) };
    let on = |today| goal_plan(std::slice::from_ref(&goal), 0, today)[0].back_on_track_by;
    assert_eq!(on(date!(2027 - 01 - 31)), Some(date!(2027 - 03 - 01)));
    assert_eq!(on(date!(2027 - 02 - 01)), Some(date!(2027 - 04 - 01)));
}

#[test]
fn draws_add_up_their_refill_months_from_the_earliest() {
    let goal = GoalIn {
        draws: vec![draw(1_500, date!(2026 - 12 - 20), 1_000), draw(500, date!(2026 - 11 - 03), 1_000)],
        ..g("trip", 12_000, 6_000, Some(date!(2027 - 06 - 15)), 1)
    };
    let p = goal_plan(&[goal], 100_000 * 100, date!(2026 - 12 - 21));
    // ceil(1,500 / 1,000) + ceil(500 / 1,000) = 3 months.
    assert_eq!(p[0].ready_by, Some(date!(2027 - 09 - 15)));
    assert_eq!(p[0].back_on_track_by, Some(date!(2027 - 03 - 01)), "three months after December");
}

#[test]
fn a_draw_larger_than_the_goal_takes_only_what_it_holds() {
    // Backup holds ₹6,345; a ₹31,870 withdrawal is drawn on it with a ₹3,000 refill.
    let goal = GoalIn { draws: vec![draw(31_870, date!(2026 - 12 - 09), 3_000)], ..g("Backup", 100_000, 6_345, Some(date!(2027 - 06 - 01)), 2) };
    let p = goal_plan(&[goal], 0, date!(2026 - 12 - 10));
    assert_eq!((p[0].saved_paise, p[0].drawn_paise, p[0].untaken_paise), (0, 634_500, 3_187_000 - 634_500));
    // Refill months come from the ₹6,345 taken: ceil(6,345 / 3,000) = 3.
    assert_eq!(p[0].ready_by, Some(date!(2027 - 09 - 01)));
    assert_eq!(p[0].back_on_track_by, Some(date!(2027 - 03 - 01)));
    // Nothing is still owed beyond the target.
    assert_eq!(p[0].months_left, 10);
    assert_eq!(p[0].needs_monthly_paise, 1_000_000);
}

#[test]
fn draws_take_oldest_first_until_the_goal_is_empty() {
    let goal = GoalIn {
        draws: vec![draw(500, date!(2026 - 12 - 20), 0), draw(800, date!(2026 - 11 - 03), 100)],
        ..g("x", 10_000, 1_000, None, 1)
    };
    let p = goal_plan(&[goal], 0, date!(2026 - 12 - 21));
    // November's ₹800 is taken whole, then ₹200 of December's ₹500.
    assert_eq!((p[0].saved_paise, p[0].drawn_paise, p[0].untaken_paise), (0, 100_000, 30_000));
    // December's draw has no refill pace: no date.
    assert_eq!(p[0].back_on_track_by, None);
    let only_paced = GoalIn { draws: vec![draw(800, date!(2026 - 11 - 03), 100), draw(500, date!(2026 - 12 - 20), 0)], ..g("y", 10_000, 800, None, 1) };
    let p = goal_plan(&[only_paced], 0, date!(2026 - 12 - 21));
    assert_eq!((p[0].drawn_paise, p[0].untaken_paise), (80_000, 50_000));
    assert_eq!(p[0].back_on_track_by, Some(date!(2027 - 08 - 01)), "8 months after December; the untaken draw takes nothing");
}

#[test]
fn a_huge_draw_takes_only_what_the_goal_holds_and_never_panics() {
    let goal = GoalIn {
        draws: vec![
            GoalDraw { at: None, amount: i64::MAX, on: date!(2026 - 12 - 09), refill_monthly: 1 },
            GoalDraw { at: None, amount: i64::MAX, on: date!(2026 - 12 - 09), refill_monthly: 1 },
        ],
        ..g("x", 100, 50, Some(date!(2027 - 06 - 01)), 1)
    };
    let p = goal_plan(&[goal], 1_000, date!(2026 - 12 - 10));
    assert_eq!((p[0].saved_paise, p[0].drawn_paise, p[0].untaken_paise), (0, 5_000, i64::MAX - 5_000));
    assert!(p[0].this_month_paise >= 0);
    // 5,000 paise at 1 paisa a month is capped at the planner's horizon.
    assert_eq!(p[0].ready_by.map(|d| d.year()), Some(2127));
}

/// S2-R29: the skip moved its date a month later; this period its share is worked out at the date
/// before, so the next goal gets no more and `skipped_paise` is the share it would have had.
#[test]
fn a_skipped_need_is_planned_at_its_date_before_the_skip() {
    let today = date!(2026 - 10 - 05);
    let by = Some(date!(2027 - 03 - 01));
    let goals = [g("a", 50_000, 0, by, 1), g("b", 500_000, 0, by, 2)];
    let plain = goal_plan(&goals, 80_000 * 100, today);
    let moved = GoalIn { skipped: true, by: Some(date!(2027 - 04 - 01)), ..goals[0].clone() };
    let skipped = goal_plan(&[moved, goals[1].clone()], 80_000 * 100, today);
    assert_eq!(plain[0].this_month_paise, 833_334);
    assert_eq!((skipped[0].this_month_paise, skipped[0].skipped_paise), (0, 833_334));
    assert_eq!(skipped[1].this_month_paise, plain[1].this_month_paise);
    assert_eq!(skipped[0].ready_by, Some(date!(2027 - 04 - 01)), "its date is the moved one");
}

/// S2-R28: bought this period, a goal takes what was already moved for it and nothing more; it is
/// not done, and the goals after it get what they had.
#[test]
fn a_goal_bought_this_period_keeps_only_what_was_moved() {
    let today = date!(2026 - 10 - 05);
    let by = Some(date!(2027 - 06 - 01));
    // ₹2,000 moved this period (saved − saved_before), ₹4,000 spent by the "Bought".
    let bought = GoalIn { saved: 0, saved_before: -200_000, bought: true, ..g("perfume", 4_000, 0, by, 1) };
    let p = goal_plan(&[bought, g("backup", 500_000, 0, by, 2)], 80_000 * 100, today);
    assert_eq!((p[0].this_month_paise, p[0].saved_paise, p[0].status), (200_000, 0, GoalStatus::OnTrack));
    assert_eq!(p[1].this_month_paise, 80_000 * 100 - 200_000, "the rest goes on down the list");
}

proptest::proptest! {
    /// Skipping a goal (its date moved a month later, as `POST /api/goals/skip` does) never changes
    /// another goal's share this period.
    #[test]
    fn skipping_never_changes_another_goals_share(
        goals in proptest::collection::vec((1i64..2_000_000, 0i64..1_000_000, proptest::option::of(0i64..30), 1i64..4, proptest::bool::ANY), 1..5),
        savings in 0i64..200_000_000,
        pick in 0usize..5,
    ) {
        let today = date!(2026 - 10 - 05);
        let goals: Vec<GoalIn> = goals
            .into_iter()
            .enumerate()
            .map(|(i, (target, saved, months, priority, want))| {
                let by = months.map(|m| add(today, m));
                let goal = g(&format!("g{i}"), target, saved.min(target), by, priority);
                if want && by.is_some() { GoalIn { bucket: GoalBucket::Wants, ..goal } } else { goal }
            })
            .collect();
        let pick = pick % goals.len();
        let plain = goal_plan(&goals, savings, today);
        let mut skipped = goals.clone();
        skipped[pick].skipped = true;
        skipped[pick].by = skipped[pick].by.map(|b| add(b, 1));
        let after = goal_plan(&skipped, savings, today);
        for (a, b) in plain.iter().zip(&after) {
            if a.id != goals[pick].id {
                proptest::prop_assert_eq!(a.this_month_paise, b.this_month_paise, "{}", a.id);
            }
        }
    }
}

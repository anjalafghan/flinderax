//! Envelopes in the engine: the wants lines, a stored monthly amount, the ready month and what
//! makes a wished-for date, pause before and after the month's move, and money taken back.

use time::macros::date;
use time::Date;

use super::*;
use crate::rules::money::goals::{goal_plan, GoalStatus};
use crate::rules::money::input::{GoalIn, PlanInput, TakeBackIn, TakeBackReason};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{gold, owner_shape, want};

/// The owner's shape with Want B second in the list.
fn owner() -> PlanInput {
    let mut i = owner_shape();
    i.goals[1].priority = 2;
    i
}

fn goal_mut<'a>(i: &'a mut PlanInput, id: &str) -> &'a mut GoalIn {
    i.goals.iter_mut().find(|g| g.id == id).expect("the goal")
}

/// Shoes: ₹6,000, nothing saved, wished for by `by`, on 10 Dec 2026.
fn shoes(by: Date, monthly: Option<i64>) -> PlanInput {
    let mut i = gold();
    // Cover the fixture's ₹6,839 reserve gap to isolate the scheduled pace.
    i.accounts[1].balance += 683_900;
    i.goals.push(GoalIn { monthly, ..want("shoes", 6_000, 0, Some(by)) });
    i
}

fn envelope<'a>(w: &'a WantsOut, id: &str) -> &'a EnvelopeOut {
    w.envelopes.iter().find(|e| e.id == id).expect("the envelope")
}

#[test]
fn the_wants_lines_add_up() {
    let p = plan(&owner());
    let w = &p.wants;
    assert_eq!(
        (w.allowance_paise, w.dates_paise, w.envelopes_paise, w.wants_listed_paise, w.back_paise),
        (2_846_000, 1_600_000, 506_400, 199_900, 0)
    );
    assert_eq!(w.personal.paise, 539_700);
    assert_eq!(w.personal, p.budget.personal, "one personal figure (M15)");
    assert_eq!(w.allowance_paise + w.back_paise, w.dates_paise + w.envelopes_paise + w.wants_listed_paise + w.personal.paise);
    let rows: Vec<(&str, i64, i64, EnvelopeStatus)> = w.envelopes.iter().map(|e| (e.name.as_str(), e.position, e.this_month_paise, e.status)).collect();
    assert_eq!(rows, [("Want A", 1, 253_200, EnvelopeStatus::Filling), ("Want B", 2, 253_200, EnvelopeStatus::Filling)]);
}

#[test]
fn reserve_shortfall_delays_the_envelope_even_before_its_first_contribution() {
    let mut i = shoes(date!(2027 - 06 - 01), Some(200_000));
    i.accounts[1].balance -= 683_900;
    let p = plan(&i);
    let e = envelope(&p.wants, "shoes");
    assert_eq!(e.ready_by, Some(date!(2027 - 07 - 01)));
    assert_eq!(e.ready_by, p.funding.goal("shoes").unwrap().forecast.funded_by);
    assert!(!e.line.contains("February"));
}

#[test]
fn stored_monthly_overrides_the_pace() {
    let today = date!(2026 - 12 - 10);
    let set = shoes(date!(2027 - 06 - 01), Some(200_000));
    let g = goal_plan(&set.goals, 0, today);
    let s = g.iter().find(|g| g.id == "shoes").unwrap();
    assert_eq!((s.this_month_paise, s.ready_by), (200_000, Some(date!(2027 - 02 - 01))));
    let e = envelope(&plan(&set).wants, "shoes").clone();
    assert_eq!((e.monthly_paise, e.monthly_set, e.ready_by, e.wish_by, e.late), (200_000, true, Some(date!(2027 - 02 - 01)), Some(date!(2027 - 06 - 01)), None));
    // With no monthly amount it follows its date, as in Stage 2: ₹6,000 over 7 months, rounded up.
    let follow = shoes(date!(2027 - 06 - 01), None);
    let g = goal_plan(&follow.goals, 0, today);
    let s = g.iter().find(|g| g.id == "shoes").unwrap();
    assert_eq!((s.this_month_paise, s.ready_by), (85_715, Some(date!(2027 - 06 - 01))));
    assert!(!envelope(&plan(&follow).wants, "shoes").monthly_set);
}

#[test]
fn late_envelope_says_what_makes_its_date() {
    let e = envelope(&plan(&shoes(date!(2027 - 01 - 01), Some(200_000))).wants, "shoes").clone();
    assert_eq!(e.late.as_deref(), Some("Ready in February; ₹3,000 a month makes January"));
}

#[test]
fn ready_month_counts_this_month_and_a_pause() {
    let today = date!(2026 - 12 - 10);
    assert_eq!(ready_month(600_000, 0, 200_000, today, false), Some(date!(2027 - 02 - 01)));
    assert_eq!(ready_month(600_000, 400_000, 200_000, today, false), Some(date!(2026 - 12 - 01)));
    assert_eq!(ready_month(600_000, 400_000, 200_000, today, true), Some(date!(2027 - 01 - 01)));
    assert_eq!(ready_month(600_000, 0, 0, today, false), None, "nothing a month: never");
    assert_eq!(ready_month(600_000, 600_000, 0, today, false), Some(date!(2026 - 12 - 01)), "already full");
}

#[test]
fn an_envelope_says_waiting_ready_and_paused() {
    let mut i = gold();
    i.goals.push(GoalIn { monthly: Some(0), ..want("zero", 6_000, 0, None) });
    i.goals.push(want("undated", 6_000, 0, None));
    i.accounts[1].balance += 2_000_000; // This case has cash for the entire envelope.
    i.goals.push(want("full", 6_000, 6_000, None));
    i.goals.push(GoalIn { skipped: true, ..want("paused", 6_000, 0, Some(date!(2027 - 06 - 01))) });
    let w = plan(&i).wants;
    let status: Vec<(&str, EnvelopeStatus)> = w.envelopes.iter().map(|e| (e.id.as_str(), e.status)).collect();
    for (id, want) in [("zero", EnvelopeStatus::Waiting), ("undated", EnvelopeStatus::Waiting), ("full", EnvelopeStatus::Ready), ("paused", EnvelopeStatus::Paused)] {
        assert!(status.contains(&(id, want)), "{id}: {status:?}");
    }
}

#[test]
fn paused_after_the_move_keeps_the_budget() {
    let mut moved = owner();
    let b = goal_mut(&mut moved, "Want B");
    (b.saved_before, b.saved) = (0, 253_200);
    let plain = plan(&moved);
    goal_mut(&mut moved, "Want B").skipped = true;
    let p = plan(&moved);
    let g = p.budget.goals.iter().find(|g| g.id == "Want B").unwrap();
    assert_eq!((g.this_month_paise, g.status, g.skipped_paise), (253_200, GoalStatus::Skipped, 0));
    assert_eq!(p.budget.personal.paise, plain.budget.personal.paise);
    assert_eq!(p.budget.allocation_paise, plain.budget.allocation_paise);
    let e = envelope(&p.wants, "Want B");
    assert_eq!((e.status, e.moved_this_period_paise), (EnvelopeStatus::Paused, 253_200));
}

#[test]
fn paused_before_the_move_frees_personal() {
    let plain = plan(&owner());
    let mut paused = owner();
    let b = goal_mut(&mut paused, "Want B");
    b.skipped = true;
    // The pause moved its date a month later, as the skip does.
    b.by = Some(date!(2027 - 04 - 30));
    let p = plan(&paused);
    assert_eq!(p.budget.personal.paise, plain.budget.personal.paise + 253_200);
    let g = p.budget.goals.iter().find(|g| g.id == "Want B").unwrap();
    assert_eq!((g.this_month_paise, g.status, g.skipped_paise), (0, GoalStatus::Skipped, 253_200));
}

fn moved_back(on: Date) -> TakeBackIn {
    TakeBackIn {
        id: "tb".into(),
        goal_id: Some("Want A".into()),
        reason: TakeBackReason::TakeBack,
        amount: 200_000,
        on,
        to_spending: true,
        moved_on: Some(on),
    }
}

#[test]
fn moved_take_back_raises_personal_once() {
    let plain = plan(&owner());
    let mut i = owner();
    i.take_backs.push(moved_back(i.today));
    let p = plan(&i);
    assert_eq!(p.budget.personal.paise, plain.budget.personal.paise + 200_000);
    assert!(p.budget.personal.how.terms.iter().any(|t| t.label == "Back from envelopes" && t.paise == 200_000), "{:?}", p.budget.personal.how);
    assert_eq!(p.wants.back_paise, 200_000);
    let labels: Vec<&str> = p.budget.personal.how.terms.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(labels, ["Wants", "Dates", "Want goals", "Back from envelopes", "Wants paid as fixed payments"]);
    // Moved before this pay period (it began 30 Sep): it was last period's money.
    let mut before = owner();
    before.take_backs.push(moved_back(date!(2026 - 09 - 29)));
    let p = plan(&before);
    assert_eq!((p.budget.personal.paise, p.wants.back_paise), (plain.budget.personal.paise, 0));
    // Not moved yet: nothing back.
    let mut open = owner();
    open.take_backs.push(TakeBackIn { moved_on: None, ..moved_back(open.today) });
    assert_eq!(plan(&open).budget.personal.paise, plain.budget.personal.paise);
}

#[test]
fn take_backs_say_the_move_to_make() {
    let mut i = owner();
    i.take_backs.push(TakeBackIn { moved_on: None, ..moved_back(i.today) });
    i.take_backs.push(TakeBackIn { id: "done".into(), ..moved_back(i.today) });
    i.take_backs.push(TakeBackIn { id: "old".into(), ..moved_back(date!(2026 - 09 - 01)) });
    let w = plan(&i).wants;
    let rows: Vec<(&str, &str, &str)> = w.take_backs.iter().map(|t| (t.id.as_str(), t.name.as_str(), t.text.as_str())).collect();
    assert_eq!(rows, [("tb", "Want A", "Move ₹2,000 from Kotak to HDFC"), ("done", "Want A", "Moved ₹2,000 from Kotak to HDFC on 5 Oct")]);
}

/// F-C2: the reserve as it stood at a withdrawal holds only the take backs made by then, each moved
/// only if its move was made by then; with no dated goal money, none.
#[test]
fn as_at_sees_only_the_take_backs_made_by_then() {
    use crate::rules::money::input_dated::{BalanceBefore, DatedContribution};
    use crate::rules::money::test_fixtures::KOTAK;
    let mut i = gold();
    i.dated.balances = vec![BalanceBefore { txn_id: "t".into(), paise: 1_000_000 }];
    i.dated.contributions = vec![DatedContribution { goal_id: "emergency".into(), on: date!(2026 - 08 - 01), at: None, amount: 2_000_000, taken_back: false, swept: false }];
    let tb = |id: &str, on: Date, moved_on: Option<Date>| TakeBackIn { id: id.into(), on, moved_on, ..moved_back(on) };
    i.take_backs = vec![
        tb("open", date!(2026 - 12 - 05), None),
        tb("moved-later", date!(2026 - 12 - 05), Some(date!(2026 - 12 - 09))),
        tb("moved-then", date!(2026 - 12 - 05), Some(date!(2026 - 12 - 08))),
        tb("made-later", date!(2026 - 12 - 09), None),
    ];
    let at = i.as_at("t", KOTAK, date!(2026 - 12 - 08)).unwrap();
    let seen: Vec<(&str, Option<Date>)> = at.take_backs.iter().map(|t| (t.id.as_str(), t.moved_on)).collect();
    assert_eq!(seen, [("open", None), ("moved-later", None), ("moved-then", Some(date!(2026 - 12 - 08)))]);
    i.dated.contributions.clear();
    assert!(i.as_at("t", KOTAK, date!(2026 - 12 - 08)).unwrap().take_backs.is_empty());
}

/// S3-R14: Want A held ₹6,000 before the period and ₹2,000 of it is taken back, HDFC holding `hdfc`.
/// (confirmed, not moved; moved today: Kotak −₹2,000, HDFC +₹2,000).
fn taken_back_from_a(hdfc: i64) -> (PlanInput, PlanInput, PlanInput) {
    let mut plain = owner();
    plain.accounts[0].balance = hdfc;
    let a = goal_mut(&mut plain, "Want A");
    (a.saved_before, a.saved) = (600_000, 600_000);
    let mut confirmed = plain.clone();
    let a = goal_mut(&mut confirmed, "Want A");
    (a.saved, a.taken_back) = (400_000, 200_000);
    confirmed.take_backs.push(TakeBackIn { moved_on: None, ..moved_back(confirmed.today) });
    let mut moved = confirmed.clone();
    moved.take_backs[0].moved_on = Some(moved.today);
    moved.accounts[0].balance += 200_000;
    moved.accounts[1].balance -= 200_000;
    (plain, confirmed, moved)
}

#[test]
fn money_moved_back_is_spendable_once_it_is_in_hdfc() {
    let (plain, confirmed, moved) = taken_back_from_a(20_000_000);
    let (p, c, m) = (plan(&plain), plan(&confirmed), plan(&moved));
    // At confirm nothing a spender sees changes.
    assert_eq!((c.spending.personal_left_paise, c.safe_to_spend.paise, c.budget.personal.paise), (p.spending.personal_left_paise, p.safe_to_spend.paise, p.budget.personal.paise));
    // Once moved: personal left and Safe to Spend rise by exactly the ₹2,000.
    assert_eq!(m.spending.personal_left_paise, p.spending.personal_left_paise + 200_000);
    assert_eq!(m.spending.personal_allowance_paise, p.spending.personal_allowance_paise + 200_000);
    assert_eq!(m.safe_to_spend.paise, p.safe_to_spend.paise + 200_000);
    assert!(m.safe_to_spend.how.sums());
}

#[test]
fn money_moved_back_is_still_capped_by_cash() {
    // HDFC holds less than its fixed payments: even with the ₹2,000 there is nothing safe to spend.
    let (plain, _, moved) = taken_back_from_a(0);
    let (p, m) = (plan(&plain), plan(&moved));
    assert_eq!(m.spending.personal_left_paise, p.spending.personal_left_paise + 200_000);
    assert_eq!((p.safe_to_spend.paise, m.safe_to_spend.paise), (0, 0));
}

/// S3-R14 (Minor 1): as at an earlier day, an envelope holds only what was dated by then, and its
/// take backs made later are not "taken back this period" either: a paused or bought envelope
/// shows no move that had not happened.
#[test]
fn as_at_shows_no_phantom_move() {
    use crate::rules::money::input_dated::{BalanceBefore, DatedContribution};
    use crate::rules::money::test_fixtures::KOTAK;
    for (skipped, bought) in [(true, false), (false, true)] {
        let mut i = gold();
        // ₹1,500 put in on 1 Aug; ₹500 taken back today (10 Dec), after the 9 Dec withdrawal.
        i.goals.push(GoalIn { saved: 100_000, saved_before: 150_000, taken_back: 50_000, skipped, bought, ..want("shoes", 6_000, 0, Some(date!(2027 - 06 - 01))) });
        i.dated.balances = vec![BalanceBefore { txn_id: "t".into(), paise: 1_000_000 }];
        i.dated.contributions = vec![
            DatedContribution { goal_id: "shoes".into(), on: date!(2026 - 08 - 01), at: None, amount: 150_000, taken_back: false, swept: false },
            DatedContribution { goal_id: "shoes".into(), on: i.today, at: None, amount: -50_000, taken_back: true, swept: false },
        ];
        let at = i.as_at("t", KOTAK, date!(2026 - 12 - 09)).unwrap();
        let s = at.goals.iter().find(|g| g.id == "shoes").unwrap();
        assert_eq!((s.saved, s.taken_back, s.moved_this_period()), (150_000, 0, 0), "skipped {skipped}, bought {bought}");
        // Nothing was moved by then, so it keeps nothing of a move.
        let g = plan(&at).budget.goals.into_iter().find(|g| g.id == "shoes").unwrap();
        assert_eq!(g.this_month_paise, 0, "skipped {skipped}, bought {bought}");
    }
}

#[test]
fn an_envelope_names_its_ready_month() {
    // F-I6: the web never formats months, so the ready month comes as the server's word.
    let e = envelope(&plan(&shoes(date!(2027 - 06 - 01), Some(200_000))).wants, "shoes").clone();
    assert_eq!(e.ready_word.as_deref(), Some("February"));
    let far = envelope(&plan(&shoes(date!(2028 - 06 - 01), Some(10_000))).wants, "shoes").clone();
    assert_eq!(far.ready_word.as_deref(), Some("November 2031"), "{:?}", far.ready_by);
    let mut undated = gold();
    undated.goals.push(want("undated", 6_000, 0, None));
    let never = envelope(&plan(&undated).wants, "undated").clone();
    assert_eq!((never.ready_by, never.ready_word), (None, None));
}

#[test]
fn the_months_ahead_are_the_money_months_afford_takes() {
    // 10 Dec 2026, paid on the 30th: this is December money, so "when" offers January to December
    // 2027, as `YYYY-MM` money months with the server's words.
    let w = plan(&gold()).wants;
    assert_eq!(w.months.len(), 12);
    assert_eq!((w.months[0].value.as_str(), w.months[0].word.as_str()), ("2027-01", "January"));
    assert_eq!((w.months[10].value.as_str(), w.months[10].word.as_str()), ("2027-11", "November"));
    assert_eq!((w.months[11].value.as_str(), w.months[11].word.as_str()), ("2027-12", "December 2027"));
}

#[test]
fn an_envelope_says_its_line() {
    // S3-R30 (M2): the line under an envelope is the server's, a paused one's included.
    let filling = envelope(&plan(&shoes(date!(2027 - 06 - 01), Some(200_000))).wants, "shoes").clone();
    assert_eq!(filling.line, "₹2,000 a month · ready in February");
    let mut i = shoes(date!(2027 - 06 - 01), Some(200_000));
    goal_mut(&mut i, "shoes").skipped = true;
    let paused = envelope(&plan(&i).wants, "shoes").clone();
    assert_eq!(paused.status, EnvelopeStatus::Paused);
    assert_eq!(paused.line, "Paused this month · ₹2,000 a month from January · ready in March");
    let late = envelope(&plan(&shoes(date!(2027 - 01 - 01), Some(200_000))).wants, "shoes").clone();
    assert_eq!(late.line, "Ready in February; ₹3,000 a month makes January");
    let mut j = gold();
    j.accounts[1].balance += 2_000_000;
    j.goals.push(want("full", 6_000, 6_000, None));
    j.goals.push(want("undated", 6_000, 0, None));
    let w = plan(&j).wants;
    assert_eq!(envelope(&w, "full").line, "Holds all it is for");
    assert_eq!(envelope(&w, "undated").line, "Nothing goes in a month yet");
}

//! `plan()`: every fixture sums exactly, the how lines close on their figures, spread payments
//! (D3), and the old `planner/tests.rs` tests of `compute()` with unchanged values (the walk-through
//! is now the how line, D6; the reserve's figures are its earmarks, D1).

use time::macros::date;

use super::calendar::{month_index, Freq};
use super::earmarks::{AccountEarmarks, EarmarkKind};
use super::golden::scenarios;
use super::input::*;
use super::period::Status;
use super::test_fixtures::{commitment, fixture, gold, owner_shape, HDFC, KOTAK};
use super::{plan, Plan};

/// Both bills already in Kotak and this month's savings top-up skipped.
fn settled() -> PlanInput {
    let mut i = fixture();
    i.cards[0].next_covered = 2_306_700;
    i.cards[1].next_covered = 497_500;
    i.allocation = AllocationState { moved: 0, skipped: 2_662_400, moves: Vec::new() };
    i
}

fn account<'a>(p: &'a Plan, id: &str) -> &'a AccountEarmarks {
    p.accounts.iter().find(|a| a.account_id == id).expect("the account")
}

fn mark(p: &Plan, id: &str, kind: EarmarkKind) -> i64 {
    account(p, id).earmarks.iter().filter(|m| m.kind == kind).map(|m| m.paise).sum()
}

/// Every account sums exactly, every earmark is above zero, every how line closes on its figure.
pub(super) fn check_sums(name: &str, input: &PlanInput, p: &Plan) {
    assert_eq!(p.accounts.len(), input.accounts.len(), "{name}");
    for (a, i) in p.accounts.iter().zip(&input.accounts) {
        assert_eq!(a.balance_paise, i.balance, "{name}: {}", a.name);
        let marked = a.earmarks.iter().map(|m| i128::from(m.paise)).sum::<i128>();
        assert_eq!(marked + i128::from(a.free.paise), i128::from(a.balance_paise), "{name}: {} sums to its balance", a.name);
        assert!(a.earmarks.iter().all(|m| m.paise > 0), "{name}: {:?}", a.earmarks);
        assert!(a.free.how.sums() && a.free.how.result_paise == a.free.paise, "{name}: {} free how", a.name);
        assert_eq!(a.gap.as_ref().map(|g| g.paise), (a.free.paise < 0).then(|| -a.free.paise), "{name}: {}", a.name);
    }
    for (what, f) in [("safe", &p.safe_to_spend), ("per week", &p.per_week), ("personal", &p.budget.personal)] {
        assert!(f.how.sums() && f.how.result_paise == f.paise, "{name}: the {what} how line: {}", f.how.text());
    }
}

#[test]
fn every_fixture_sums_exactly() {
    let mut all = scenarios();
    all.extend([("fixture", fixture()), ("settled", settled()), ("owner", owner_shape()), ("gold", gold())]);
    for (name, input) in all {
        check_sums(name, &input, &plan(&input));
    }
}

#[test]
fn safe_to_spend_how_ends_on_the_figure() {
    let (_, busy) = scenarios().into_iter().find(|(n, _)| *n == "busy_mid_period").unwrap();
    let p = plan(&busy);
    assert_eq!(p.safe_to_spend.how.result_paise, p.safe_to_spend.paise);
    assert_eq!(p.safe_to_spend.how.terms[0].label, "HDFC balance");
    assert_eq!(p.safe_to_spend.how.terms[0].paise, 4_301_699);
    let p = plan(&settled());
    assert_eq!(
        p.safe_to_spend.how.text(),
        "₹43,016.99 HDFC balance − ₹30,000 Fixed payments before 30 Oct = ₹13,016.99 Safe to spend"
    );
}

fn office_input() -> PlanInput {
    let mut i = fixture();
    i.cards.clear();
    i.commitments = vec![CommitmentIn { id: "office".into(), spread: true, category: "transport".into(), ..commitment("Office travel", 2_000, 1, Some(HDFC), Bucket::Needs) }];
    let row = |txn: &str, account: &str, role, amount, category: &str| BankRow {
        txn_id: txn.into(),
        on: date!(2026 - 10 - 02),
        amount,
        debit: true,
        account_id: account.into(),
        role,
        spends: role == Role::Spending,
        category: category.into(),
        personal_extra: false, pass_through: false,
        moved: false,
    };
    i.bank_rows = vec![
        row("h300", HDFC, Role::Spending, 30_000, "transport"),
        row("k450", KOTAK, Role::Reserve, 45_000, "transport"),
        row("k200", KOTAK, Role::Reserve, 20_000, "other"),
    ];
    i.answered_bills = vec![AnsweredBill { txn_id: "k200".into(), commitment_id: "office".into(), on: date!(2026 - 10 - 02), amount: 20_000, due: None }];
    i
}

#[test]
fn spread_counts_reserve_and_answered_debits() {
    let i = office_input();
    let seen = super::spending::spend_seen(&i, date!(2026 - 09 - 30), i.today);
    assert_eq!(seen.spread_paid, vec![("office".to_string(), 95_000)]);
    let p = plan(&i);
    assert_eq!(mark(&p, HDFC, EarmarkKind::FixedPayments), 105_000, "₹1,050 of office travel still to go");
    assert_eq!(p.spending.spread_paid[0].paid_paise, 95_000);
}

#[test]
fn fixed_payments_list_amount_paid_and_left_o2() {
    let p = plan(&office_input());
    let f: Vec<_> = p.fixed.iter().map(|f| (f.label.as_str(), f.spread, f.amount_paise, f.paid_paise, f.left_paise, f.day_passed)).collect();
    assert_eq!(f, [("Office travel", true, 200_000, 95_000, 105_000, false)]);
    // What they still hold, added up on the server (the page only shows it).
    assert_eq!(p.fixed_left_paise, 105_000);
    // The held part names it, at what is left.
    let held: Vec<_> = p.in_hand.held.iter().filter(|h| h.kind == super::cash::HeldKind::Fixed).map(|h| (h.label.as_str(), h.paise, h.ref_id.as_deref())).collect();
    assert_eq!(held, [("Office travel", 105_000, Some("office"))]);
}

#[test]
fn in_hand_is_the_safe_to_spend_sum_said_another_way_o1() {
    for i in [fixture(), settled(), office_input()] {
        let p = plan(&i);
        let h = &p.in_hand;
        let held: i64 = h.held.iter().map(|x| x.paise).sum();
        assert_eq!(h.in_hand_paise + h.short_paise, held + h.free_paise, "{h:?}");
        assert_eq!(h.free_paise, p.safe_to_spend.paise);
        assert!(h.held.windows(2).all(|w| w[0].paise >= w[1].paise), "largest first");
        let fixed: i64 = p.fixed.iter().map(|f| f.left_paise).sum();
        assert_eq!(p.fixed_left_paise, fixed);
        assert_eq!(fixed, h.held.iter().filter(|x| x.kind == super::cash::HeldKind::Fixed).map(|x| x.paise).sum::<i64>());
    }
    // The untouched period is short: what is held is more than what is in hand.
    let p = plan(&fixture());
    assert_eq!((p.in_hand.short_paise, p.in_hand.free_paise), (1_502_501, 0));
}

#[test]
fn office_travel_rows_pay_only_an_office_travel_spread_o5() {
    // Filed as office travel, a row no longer pays a transport spread: it is everyday spending.
    let mut i = office_input();
    i.bank_rows[0].category = "office_travel".into();
    let p = plan(&i);
    assert_eq!(p.spending.spread_paid[0].paid_paise, 65_000, "only Kotak's ₹450 and the answered ₹200");
    // With the fixed payment moved to office travel, only office travel rows pay it.
    i.commitments[0].category = "office_travel".into();
    let p = plan(&i);
    assert_eq!(p.spending.spread_paid[0].paid_paise, 50_000, "HDFC's ₹300 and the answered ₹200; Kotak's transport ₹450 no longer");
    // A new category with no rows moves nothing.
    let mut j = office_input();
    j.commitments.push(CommitmentIn { id: "commute".into(), spread: true, category: "office_travel".into(), active: false, ..commitment("Commute", 1_000, 1, Some(HDFC), Bucket::Needs) });
    assert_eq!(plan(&j).safe_to_spend, plan(&office_input()).safe_to_spend);
}

#[test]
fn pass_through_debits_pay_nothing() {
    let mut i = office_input();
    i.bank_rows[1].pass_through = true;
    let seen = super::spending::spend_seen(&i, date!(2026 - 09 - 30), i.today);
    assert_eq!(seen.spread_paid, vec![("office".to_string(), 50_000)]);
}

#[test]
fn pay_period_runs_from_last_payday_to_the_next() {
    let p = plan(&fixture());
    assert_eq!((p.period.until, p.period.days_left, p.period.start), (date!(2026 - 10 - 30), 25, date!(2026 - 09 - 30)));
}

#[test]
fn untouched_period_is_red_and_short() {
    let p = plan(&fixture());
    let how: Vec<(&str, i64)> = p.safe_to_spend.how.terms.iter().map(|t| (t.label.as_str(), t.paise)).collect();
    assert_eq!(how[..3], [("HDFC balance", 4_301_699), ("Fixed payments before 30 Oct", -3_000_000), ("Card money to move", -2_804_200)]);
    assert_eq!(p.cash.free, -1_502_501);
    assert_eq!(p.cash.alloc_unfunded, 2_662_400);
    assert_eq!((p.safe_to_spend.paise, p.status), (0, Status::Red));
    assert_eq!(p.recovery.as_ref().unwrap().owed_paise, 1_502_501 + 2_662_400);
    assert_eq!(account(&p, HDFC).gap.as_ref().unwrap().paise, 1_502_501, "the old short_by");
}

#[test]
fn card_bills_become_move_buttons() {
    let p = plan(&fixture());
    let moves: Vec<_> = p.actions.iter().filter_map(|a| a.ledger.as_ref()).filter(|l| l.kind == "card_bill").collect();
    assert_eq!(moves.len(), 2);
    assert_eq!((moves[0].amount_paise, moves[0].key.as_str()), (2_306_700, "c1:2026-11-13"));
    assert_eq!((moves[0].from_account_id.as_deref(), moves[0].to_account_id.as_deref()), (Some(HDFC), Some(KOTAK)));
    assert!(p.actions.iter().any(|a| a.text == "Review ₹23,067 in Kotak for Main HDFC's spends so far, pay by 13 Nov. HDFC is short after holds."));
    assert!(plan(&settled()).actions.iter().filter_map(|a| a.ledger.as_ref()).all(|l| l.kind != "card_bill"));
}

#[test]
fn savings_top_up_you_cannot_afford_can_be_skipped() {
    let p = plan(&fixture());
    let a = p.actions.iter().find(|a| a.ledger.as_ref().is_some_and(|l| l.kind == "allocation")).unwrap();
    let l = a.ledger.as_ref().unwrap();
    assert_eq!((l.amount_paise, l.skippable_paise, l.key.as_str()), (0, 2_662_400, "2026-09-30"));
    assert!(a.text.contains("Skip it this month"));
}

#[test]
fn settled_period_leaves_the_hdfc_pot() {
    let p = plan(&settled());
    assert_eq!(p.cash.free, 1_301_699);
    assert_eq!(p.safe_to_spend.paise, 1_301_699);
    assert_eq!(p.per_week.paise, 1_301_699 / 4);
    assert_eq!(p.status, Status::Green);
    let r = p.recovery.unwrap();
    assert_eq!((r.owed_paise, r.months, r.per_month_paise), (2_662_400, 3, 887_467));
}

#[test]
fn moving_money_lowers_what_is_free_in_hdfc_and_raises_the_reserve() {
    let mut i = settled();
    i.accounts[0].balance -= 2_804_200;
    i.accounts[1].balance += 2_804_200;
    let p = plan(&i);
    assert_eq!(p.cash.free, 1_301_699 - 2_804_200);
    assert_eq!(account(&p, KOTAK).free.paise, 3_910_200 + 2_804_200);
}

#[test]
fn spending_so_far_caps_safe_to_spend() {
    let mut i = settled();
    i.cards[0].spent_this_period = Some(1_500_000);
    let p = plan(&i);
    let pace = 1_887_500 * 5 / 30;
    assert_eq!(p.spending.before_tracking_paise, pace);
    assert_eq!(p.spending.left_paise, 1_887_500 - 11_900 - pace - 1_500_000);
    assert_eq!(p.safe_to_spend.paise, p.spending.left_paise);
    assert!(p.safe_to_spend.how.terms.iter().any(|t| t.label == "Held back to fit your allowance" && t.paise < 0));
}

#[test]
fn overspending_is_reported_and_leaves_nothing_to_spend() {
    let mut i = settled();
    i.cards[0].spent_this_period = Some(2_000_000);
    let p = plan(&i);
    assert_eq!(p.spending.overspend_paise, 2_000_000 + 11_900 + 1_887_500 * 5 / 30 - 1_887_500);
    assert_eq!((p.spending.left_paise, p.safe_to_spend.paise), (0, 0));
}

#[test]
fn over_your_own_allowance_is_never_green_even_with_dates_money_left() {
    let mut i = settled();
    i.dates = Some(DatesIn { own_paid: 0, carry: 0, budget: 1_600_000, partner_covers: 400_000, spent: 0 });
    i.cards[0].spent_this_period = Some(5_000_000);
    let p = plan(&i);
    assert!(p.spending.overspend_paise > 0);
    assert_eq!(p.safe_to_spend.paise, 0);
    assert!(p.spending.dates.unwrap().left_paise > 0);
    assert!(p.safe_to_spend.how.terms.iter().any(|t| t.label == "Kept for Dates"));
    assert!(mark(&p, HDFC, EarmarkKind::Dates) > 0);
    assert_ne!(p.status, Status::Green);
}

#[test]
fn untracked_spending_falls_back_to_a_pro_rated_allowance() {
    let mut i = settled();
    i.cards[0].spent_this_period = None;
    let p = plan(&i);
    assert!(!p.spending.tracked);
    assert_eq!(p.spending.left_paise, 1_887_500 * 25 / 30);
}

#[test]
fn ten_thousand_spent_takes_ten_thousand_off_the_remaining_allowance() {
    let mut i = fixture();
    i.accounts = vec![super::test_fixtures::acct("hdfc", "HDFC savings", 10_000_000, false, Role::Spending)];
    i.incomes = vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 10_000_000, day: 1, account_id: Some("hdfc".into()) }];
    i.commitments.clear();
    i.settings.spending = None;
    i.settings.savings_floor = None;
    i.cards = vec![CardIn { due_date: None, next_due_date: None, pay_from: None, spent_this_period: None, tracked_since: None, ..super::test_fixtures::card("c1", "My Card", 0) }];
    let before = plan(&i);
    assert_eq!(before.safe_to_spend.paise, 2_000_000 * 27 / 31);
    i.cards[0].due_now = 1_000_000;
    i.cards[0].spent_this_period = Some(1_000_000);
    i.cards[0].tracked_since = Some(date!(2026 - 10 - 05));
    let after = plan(&i);
    assert_eq!(after.spending.before_tracking_paise, 2_000_000 * 4 / 31);
    assert_eq!(after.safe_to_spend.paise, 741_936);
}

#[test]
fn the_savings_top_up_never_eats_the_spending_pot() {
    let mut i = settled();
    i.allocation = AllocationState::default();
    i.accounts[0].balance = 10_000_000;
    let p = plan(&i);
    let l = p.actions.iter().filter_map(|a| a.ledger.as_ref()).find(|l| l.kind == "allocation").unwrap();
    assert_eq!(l.amount_paise, (7_000_000 - p.spending.left_paise).min(2_662_400));
    assert_eq!(p.safe_to_spend.paise, p.spending.left_paise);
    assert_eq!(mark(&p, HDFC, EarmarkKind::SavingsToMove), l.amount_paise);
}

#[test]
fn the_reserve_keeps_card_money_and_bills_and_says_its_floor() {
    let p = plan(&fixture());
    // D1: the cards' money is still in HDFC, so Kotak holds only office travel before payday.
    assert_eq!(mark(&p, KOTAK, EarmarkKind::FixedPayments), 200_000);
    assert_eq!(mark(&p, KOTAK, EarmarkKind::CardMoney), 0);
    assert_eq!(account(&p, KOTAK).free.paise, 6_714_400);
    let p = plan(&settled());
    assert_eq!(mark(&p, KOTAK, EarmarkKind::CardMoney), 2_804_200);
    assert_eq!(account(&p, KOTAK).free.paise, 3_910_200);
    assert!(p.actions.iter().any(|a| a.text == "Kotak free savings are ₹39,102, below your ₹41,102 floor"));
}

#[test]
fn a_reserve_that_holds_less_than_it_promised_is_short() {
    let mut i = settled();
    i.accounts[1].balance = 1_000_000;
    let p = plan(&i);
    let gap = account(&p, KOTAK).gap.clone().unwrap();
    assert_eq!(gap.paise, 200_000 + 2_804_200 - 1_000_000);
    assert_eq!(gap.text, "₹20,042 short");
    assert!(p.actions.iter().any(|a| a.text.starts_with("Kotak promises ₹20,042 more than it holds")), "{:?}", p.actions);
}

#[test]
fn accounts_without_roles_are_one_pool_with_no_ledger() {
    let mut i = fixture();
    i.accounts[0].role = Role::Other;
    i.accounts[1].role = Role::Other;
    let p = plan(&i);
    assert_eq!(p.cash.free, 11_216_099 - 3_200_000 - 2_804_200);
    assert!(p.actions.is_empty());
    check_sums("no roles", &i, &p);
}

#[test]
fn next_period_heads_up_and_labels() {
    let p = plan(&fixture());
    let n = p.next_period.unwrap();
    assert_eq!((n.label.as_str(), n.income_paise), ("November money", 7_549_900));
    assert_eq!(n.committed_paise, 100_000 + 400_000 + 11_900 + 3_000_000 + 200_000);
    assert_eq!(p.period.label.as_deref(), Some("October money"));
    let mut i = fixture();
    i.settings.household.pays_next_month_from_day = 31;
    assert_eq!(plan(&i).period.next_income.unwrap().label, "October money");
    let mut i = settled();
    i.settings.household.green_per_week = plan(&i).per_week.paise + 1;
    assert_ne!(plan(&i).status, Status::Green);
}

#[test]
fn no_income_falls_back_to_a_thirty_day_period() {
    let mut i = fixture();
    i.incomes.clear();
    let p = plan(&i);
    assert_eq!(p.period.until, date!(2026 - 11 - 04));
    assert!(p.period.next_income.is_none() && p.next_period.is_none());
}

#[test]
fn a_planned_date_is_said_and_listed_but_never_taken_off() {
    let before = plan(&settled());
    let mut i = settled();
    i.planned_dates = vec![
        PlannedDateIn { date: date!(2026 - 10 - 10), label: "Dinner".into(), amount: 240_000 },
        PlannedDateIn { date: date!(2026 - 12 - 20), label: "Trip".into(), amount: 900_000 },
    ];
    let p = plan(&i);
    assert_eq!(p.safe_to_spend.paise, before.safe_to_spend.paise);
    assert_eq!(p.planned.total_paise, 1_140_000);
    assert!(p.upcoming.iter().any(|u| u.kind == "planned_date" && u.label == "Dinner"));
}

#[test]
fn a_lump_sum_from_the_reserve_leaves_safe_to_spend_alone() {
    let mut i = fixture();
    let claude = |due: u8| CommitmentIn { freq: Freq::Yearly, due_month: Some(due), ..commitment("Claude", 24_000, 20, Some(KOTAK), Bucket::Wants) };
    i.commitments.push(claude(10));
    let due_now = plan(&i).safe_to_spend.paise;
    i.commitments.pop();
    i.commitments.push(claude(8));
    assert_eq!(plan(&i).safe_to_spend.paise, due_now);
}

#[test]
fn a_set_aside_waits_in_the_reserve_until_its_bill_is_near() {
    let mut i = fixture();
    let c = CommitmentIn { id: "internet".into(), freq: Freq::Yearly, due_month: Some(12), ..commitment("internet", 12_000, 16, Some(KOTAK), Bucket::Needs) };
    i.commitments.push(c);
    i.commitments.last_mut().unwrap().start_month = Some(month_index(date!(2026 - 03 - 01)));
    let p = plan(&i);
    // March to September: seven of the nine deposits before December.
    assert_eq!(mark(&p, KOTAK, EarmarkKind::BillSetAside), 933_333);
    check_sums("set-aside", &i, &p);
}

#[test]
fn spare_money_in_the_reserve_beyond_the_floor_is_given_a_job() {
    let mut i = settled();
    i.settings.savings_floor = Some(1_000_000);
    let p = plan(&i);
    assert_eq!(p.spare.spare_paise, 3_910_200 - 1_000_000);
    assert_eq!(p.spare.account_name, "Kotak");
    assert_eq!(p.spare.kept_paise, p.spare.spare_paise, "no bill near and no goal behind");
    i.settings.savings_floor = Some(50_000_000);
    assert_eq!(plan(&i).spare.spare_paise, 0);
}

#[test]
fn without_cards_bank_debits_alone_are_tracked() {
    let mut i = fixture();
    i.cards.clear();
    assert!(!plan(&i).spending.tracked);
    i.bank_rows = vec![BankRow {
        txn_id: "t".into(),
        on: date!(2026 - 10 - 02),
        amount: 500_000,
        debit: true,
        account_id: HDFC.into(),
        role: Role::Spending, spends: true,
        category: "food".into(),
        personal_extra: false, pass_through: false,
        moved: false,
    }];
    let s = plan(&i).spending;
    assert!(s.tracked);
    assert_eq!(s.spent_paise, 500_000);
}

/// M11: envelopes stay out of spare money. Their money is not spare (it is earmarked), and spare
/// money never tops one up: envelopes are dipped or filled only when picked.
#[test]
fn envelopes_stay_out_of_spare_money() {
    use super::test_fixtures::{need, want};
    let mut i = gold();
    i.questions.clear();
    i.bill_set_asides.clear();
    i.accounts[1].balance = 10_000_000;
    // A need that is behind and an envelope far from full, both first in their lists.
    i.goals = vec![
        need("roof", 500_000, 0, Some(date!(2027 - 01 - 31)), 1),
        GoalIn { priority: 1, ..want("shoes", 50_000, 10_000, Some(date!(2027 - 01 - 31))) },
    ];
    let p = plan(&i);
    let kotak = account(&p, KOTAK);
    assert_eq!(mark(&p, KOTAK, EarmarkKind::Envelope), 1_000_000);
    assert_eq!(p.spare.spare_paise, kotak.free.paise);
    assert!(p.spare.steps.iter().any(|s| s.id == "roof"), "{:?}", p.spare.steps);
    assert!(!p.spare.steps.iter().any(|s| s.id == "shoes"), "{:?}", p.spare.steps);
    assert_eq!(super::spare_goal_ids(&i, &p.budget), ["roof"]);
}

/// Review minor 5 (G1): pay on the 5th, so 1–4 January are still December money and January's
/// budget doesn't count a bill that starts in January yet. A bill first due on 2 January, paid from
/// HDFC, is still held back from Safe to Spend by the period's own outflows.
#[test]
fn a_new_bill_due_before_an_early_payday_is_held_back() {
    let mut i = fixture();
    i.incomes[0].day = 5;
    i.today = date!(2027 - 01 - 01);
    // This month's savings are already moved: the cash alone limits what is left.
    i.allocation.moved = 1_000_000_000;
    let without = plan(&i);
    let mut bill = commitment("New rent", 5_000, 2, Some(HDFC), Bucket::Needs);
    bill.start_month = Some(month_index(date!(2027 - 01 - 01)));
    i.commitments.push(bill);
    let with = plan(&i);
    assert_eq!(with.budget.needs_paise, without.budget.needs_paise, "December money: the bill is not in its needs");
    assert_eq!(without.safe_to_spend.paise - with.safe_to_spend.paise, 500_000, "but its ₹5,000 is held back");
}

/// C13-R2: a wallet (role Other, counted as spending) made before the spending account, or named
/// ahead of it, never becomes the account "Do this" moves from or back to; a card paid from the
/// wallet is paid from the reserve.
#[test]
fn a_wallet_never_stands_in_for_the_spending_account() {
    let wallet = AccountIn { kind: Kind::Wallet, ..super::test_fixtures::acct("aaa-wallet", "Amazon Pay", 50_000, false, Role::Other) };
    let mut i = fixture();
    i.accounts.insert(0, wallet.clone());
    let p = plan(&i);
    let ledgers: Vec<_> = p.actions.iter().filter_map(|a| a.ledger.as_ref()).filter(|l| matches!(l.kind, "card_bill" | "allocation")).collect();
    assert!(ledgers.iter().any(|l| l.kind == "card_bill") && ledgers.iter().any(|l| l.kind == "allocation"));
    for l in &ledgers {
        assert_eq!((l.kind, l.from_account_id.as_deref(), l.to_account_id.as_deref()), (l.kind, Some(HDFC), Some(KOTAK)));
    }
    assert!(p.actions.iter().any(|a| a.text == "Review ₹23,067 in Kotak for Main HDFC's spends so far, pay by 13 Nov. HDFC is short after holds."), "named after the spending account");

    // A card paid from the wallet: still moved to the reserve.
    let mut j = fixture();
    j.accounts.push(wallet);
    j.cards[0].pay_from = Some("aaa-wallet".into());
    let p = plan(&j);
    let bills: Vec<_> = p.actions.iter().filter_map(|a| a.ledger.as_ref()).filter(|l| l.kind == "card_bill").collect();
    assert!(!bills.is_empty());
    assert!(bills.iter().all(|l| (l.from_account_id.as_deref(), l.to_account_id.as_deref()) == (Some(HDFC), Some(KOTAK))));
}

/// Batch A fix round 1: Money > Spending's categories are the plan's own spending: they add up to
/// `spending.spent_paise`, cards included, and a row the plan does not count (a transfer) is not in them.
#[test]
fn spent_by_category_adds_up_to_the_plans_spent() {
    let mut i = fixture();
    let row = |id: &str, amount: i64, category: &str| BankRow {
        txn_id: id.into(),
        on: i.today,
        amount,
        debit: true,
        account_id: HDFC.into(),
        role: Role::Spending,
        spends: true,
        category: category.into(),
        personal_extra: false, pass_through: false,
        moved: false,
    };
    i.bank_rows = vec![row("a", 40_000, "food"), row("b", 25_000, "shopping"), row("c", 1_000_000, "transfer")];
    assert!(!i.cards.is_empty());
    for c in &mut i.cards {
        c.spent_this_period = Some(30_000);
    }
    let p = plan(&i);
    assert!(p.spending.tracked);
    let by = super::spending::spent_by_category(&i, &p.spending, p.period.start, i.today);
    assert_eq!(by.iter().map(|c| c.1).sum::<i64>(), p.spending.spent_paise, "{by:?}");
    assert!(by.iter().any(|c| c.0 == "cards"), "{by:?}");
    assert!(by.iter().any(|c| c == &("food".to_string(), 40_000, 1)), "{by:?}");
    assert!(!by.iter().any(|c| c.0 == "transfer"), "{by:?}");

    // A refund takes money off Spent: the categories still add up to it exactly, so no share is
    // over 100%. It comes off the largest category first (S6-T12).
    let mut refund = row("r", 50_000, "refund");
    refund.debit = false;
    i.bank_rows.push(refund);
    let p = plan(&i);
    let by = super::spending::spent_by_category(&i, &p.spending, p.period.start, i.today);
    assert_eq!(by.iter().map(|c| c.1).sum::<i64>(), p.spending.spent_paise, "{by:?}");
    assert!(by.iter().all(|c| c.1 > 0 && c.1 <= p.spending.spent_paise), "{by:?}");
    assert!(!by.iter().any(|c| c.0 == "refund"), "{by:?}");
    assert!(by.iter().any(|c| c == &("shopping".to_string(), 25_000, 1)), "the smaller category is untouched: {by:?}");
}

/// S6-T12: refunds come off the largest categories first, each down to nothing at most; ties by name.
#[test]
fn refunds_come_off_the_largest_categories_first() {
    use super::spending::net_refunds;
    let by = |v: &[(&str, i64, i64)]| v.iter().map(|(c, p, n)| (c.to_string(), *p, *n)).collect::<Vec<_>>();
    assert_eq!(net_refunds(by(&[("food", 40_000, 2), ("refund", -50_000, 0), ("shopping", 25_000, 1)])), by(&[("food", 0, 2), ("shopping", 15_000, 1)]));
    assert_eq!(net_refunds(by(&[("b", 10_000, 1), ("a", 10_000, 1), ("refund", -5_000, 0)])), by(&[("b", 10_000, 1), ("a", 5_000, 1)]));
    assert_eq!(net_refunds(by(&[("food", 1_000, 1), ("refund", -3_000, 0)])), by(&[("food", 0, 1)]), "more back than spent: nothing left, never below nothing");
    assert_eq!(net_refunds(by(&[("food", 1_000, 1)])), by(&[("food", 1_000, 1)]));
}

//! Earmarks through `plan()`: the gold gap, card money split by where it is (D1), goals kept in
//! the spending account (D2), the Dates RD and locked accounts, and gaps outside the reserve.

use crate::rules::money::input::{AccountIn, BankRow, CardIn, GoalIn, Kind, QuestionIn, Role};
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::{acct, card, fixture, gold, need, HDFC, KOTAK};
use time::macros::date;

use super::*;

fn account<'a>(p: &'a crate::rules::money::Plan, id: &str) -> &'a AccountEarmarks {
    p.accounts.iter().find(|a| a.account_id == id).expect("the account")
}

fn mark(a: &AccountEarmarks, kind: EarmarkKind) -> i64 {
    a.earmarks.iter().filter(|m| m.kind == kind).map(|m| m.paise).sum()
}

fn sums(a: &AccountEarmarks) {
    let total: i64 = a.earmarks.iter().map(|m| m.paise).sum::<i64>() + a.free.paise;
    assert_eq!(total, a.balance_paise, "{}: earmarks plus free are the balance", a.name);
    assert!(a.earmarks.iter().all(|m| m.paise > 0), "{}: {:?}", a.name, a.earmarks);
    assert_eq!(a.promised_paise, a.earmarks.iter().map(|m| m.paise).sum::<i64>(), "{}: promised is every earmark added up", a.name);
    assert!(a.free.how.sums() && a.free.how.result_paise == a.free.paise);
}

#[test]
fn the_gold_gap() {
    let p = plan(&gold());
    let kotak = account(&p, KOTAK);
    sums(kotak);
    let kinds: Vec<(EarmarkKind, &str, i64)> = kotak.earmarks.iter().map(|m| (m.kind, m.label.as_str(), m.paise)).collect();
    assert_eq!(
        kinds,
        [(EarmarkKind::NeedGoal, "Emergency", 2_000_000), (EarmarkKind::NeedGoal, "Backup", 634_500), (EarmarkKind::BillSetAside, "Insurance", 95_800)]
    );
    assert_eq!(kotak.free.paise, -683_900);
    assert_eq!(kotak.promised_paise, 2_730_300, "Emergency, Backup and Insurance");
    let gap = kotak.gap.as_ref().expect("a gap");
    assert_eq!(gap.paise, 683_900);
    assert_eq!(
        gap.causes,
        [GapCause { txn_id: "t-gold".into(), on: date!(2026 - 12 - 09), amount_paise: 3_187_000, took_paise: 683_900, tapped: false, myself_paise: 0, not_moved_back: false }]
    );
    assert_eq!(gap.text, "₹31,870 on 9 Dec took ₹6,839 of goal money");
    let before: Vec<(&str, i64, i64)> = p.questions.iter().map(|q| (q.txn_id.as_str(), q.free_before_paise, q.took_goal_money_paise)).collect();
    assert_eq!(before, [("t-gift", 2_741_100, 0), ("t-gold", 2_503_100, 683_900)]);
    assert_eq!(p.questions[0].merchant.as_deref(), Some("Merchant A"));
    assert!(p.actions.iter().any(|a| a.text.starts_with("Kotak promises ₹6,839 more than it holds")), "{:?}", p.actions);
}

#[test]
fn an_answered_withdrawal_counts_as_before_all_the_rest() {
    let mut i = gold();
    i.questions[1].answered = 3_187_000;
    let p = plan(&i);
    // Answering moves no paise by itself (the draws do, Task 5): the gap stays, now on the 8 Dec one.
    assert_eq!(account(&p, KOTAK).free.paise, -683_900);
    let qs: Vec<(i64, i64)> = p.questions.iter().map(|q| (q.free_before_paise, q.took_goal_money_paise)).collect();
    // The ₹4,459 the 8 Dec one does not explain is asked as money from before (S2-R12).
    assert_eq!(qs, [(-445_900, 238_000), (-445_900, 0), (0, 445_900)]);
    let gap = account(&p, KOTAK).gap.clone().unwrap();
    assert_eq!(gap.text, "₹2,380 on 8 Dec took ₹2,380 of goal money; ₹4,459 more is short from before");
}

fn one_card(due: i64, covered: i64) -> CardIn {
    CardIn { due_now: due, due_covered: covered, next_bill_est: 0, ..card("visa", "VISA", 0) }
}

#[test]
fn uncovered_card_money_is_earmarked_in_spending() {
    let mut i = fixture();
    i.cards = vec![one_card(1_800_000, 600_000)];
    let p = plan(&i);
    let (hdfc, kotak) = (account(&p, HDFC), account(&p, KOTAK));
    sums(hdfc);
    sums(kotak);
    assert_eq!(mark(kotak, EarmarkKind::CardMoney), 600_000);
    assert_eq!(mark(hdfc, EarmarkKind::CardMoneyToMove), 1_200_000);
    assert_eq!(p.cards[0].to_move_paise, 1_200_000);
}

#[test]
fn a_move_bigger_than_the_bill_earmarks_only_the_bill() {
    let mut i = fixture();
    i.cards = vec![one_card(300_000, 500_000)];
    let p = plan(&i);
    assert_eq!(mark(account(&p, KOTAK), EarmarkKind::CardMoney), 300_000);
    assert_eq!(mark(account(&p, HDFC), EarmarkKind::CardMoneyToMove), 0);
}

#[test]
fn the_spending_account_reads_down_to_left_to_spend() {
    let mut i = fixture();
    i.cards = vec![];
    let p = plan(&i);
    let hdfc = account(&p, HDFC);
    sums(hdfc);
    assert_eq!(mark(hdfc, EarmarkKind::FixedPayments), 3_000_000, "the SIP on the 10th");
    assert_eq!(mark(hdfc, EarmarkKind::LeftToSpend), p.safe_to_spend.paise);
    assert_eq!(hdfc.free.paise, p.cash.free - p.cash.for_dates - p.safe_to_spend.paise);
    assert!(hdfc.gap.is_none());
}

#[test]
fn a_kept_goal_is_earmarked_in_the_spending_account_and_lowers_safe_to_spend() {
    let mut i = fixture();
    i.cards = vec![];
    // The month's savings are already moved: what is left is limited by the cash alone.
    i.allocation.moved = plan(&i).budget.allocation_paise;
    let before = plan(&i).safe_to_spend.paise;
    i.goals = vec![GoalIn { keep: true, ..need("Shoes", 10_000, 9_000, None, 1) }];
    let p = plan(&i);
    let hdfc = account(&p, HDFC);
    sums(hdfc);
    assert_eq!(mark(hdfc, EarmarkKind::NeedGoal), 900_000);
    assert_eq!(mark(account(&p, KOTAK), EarmarkKind::NeedGoal), 0);
    assert!(p.safe_to_spend.paise < before, "D2: {} vs {before}", p.safe_to_spend.paise);
    assert_eq!(p.safe_to_spend.how.result_paise, p.safe_to_spend.paise);
}

#[test]
fn a_goal_with_its_own_account_sits_there_and_locked_money_is_the_rest() {
    let mut i = fixture();
    i.goals = vec![GoalIn { account_id: Some("fd1".into()), ..need("Emergency", 200_000, 100_000, None, 1) }];
    let p = plan(&i);
    let fd = account(&p, "fd1");
    sums(fd);
    assert_eq!(mark(fd, EarmarkKind::NeedGoal), 10_000_000);
    assert_eq!(mark(fd, EarmarkKind::Locked), 12_165_900 - 10_000_000);
    assert_eq!(fd.free.paise, 0);
    let fd2 = account(&p, "fd2");
    assert_eq!((mark(fd2, EarmarkKind::Locked), fd2.free.paise), (8_738_500, 0));
}

#[test]
fn a_goal_bigger_than_its_locked_account_shows_a_gap() {
    let mut i = fixture();
    i.goals = vec![GoalIn { account_id: Some("fd2".into()), ..need("Big", 200_000, 100_000, None, 1) }];
    let p = plan(&i);
    let fd = account(&p, "fd2");
    sums(fd);
    assert_eq!(fd.free.paise, 8_738_500 - 10_000_000);
    assert_eq!(fd.gap.as_ref().unwrap().text, "₹12,615 short");
}

#[test]
fn the_dates_rd_is_kept_for_dates() {
    let mut i = fixture();
    i.accounts.push(AccountIn { dates_purpose: true, kind: Kind::Rd, ..acct("trips", "Trips RD", 1_200_000, true, Role::Other) });
    let p = plan(&i);
    let rd = account(&p, "trips");
    sums(rd);
    assert_eq!((mark(rd, EarmarkKind::Dates), rd.free.paise), (1_200_000, 0));
}

#[test]
fn a_spending_account_gap_names_its_newest_debits() {
    let mut i = fixture();
    i.cards = vec![];
    let row = |txn: &str, on, amount| BankRow {
        txn_id: txn.into(),
        on,
        amount,
        debit: true,
        account_id: HDFC.into(),
        role: Role::Spending, spends: true,
        category: "shopping".into(),
        personal_extra: false, pass_through: false,
        moved: false,
    };
    i.bank_rows = vec![row("old", date!(2026 - 10 - 01), 1_000_000), row("new", date!(2026 - 10 - 04), 1_500_000)];
    i.accounts[0].balance = 2_000_000;
    let p = plan(&i);
    let hdfc = account(&p, HDFC);
    sums(hdfc);
    let gap = hdfc.gap.as_ref().expect("₹30,000 of SIP with ₹20,000 there");
    assert_eq!(gap.paise, 1_000_000);
    assert_eq!(gap.causes.iter().map(|c| (c.txn_id.as_str(), c.took_paise)).collect::<Vec<_>>(), [("new", 1_000_000)]);
    assert_eq!(gap.text, "₹15,000 on 4 Oct took ₹10,000 of fixed payments");
    // A question that is answered took nothing: the debits still explain the gap.
    i.questions.push(QuestionIn { txn_id: "q".into(), account_id: HDFC.into(), merchant: None, on: date!(2026 - 10 - 03), amount: 50_000, answered: 50_000, uncovered: 0, myself: 0, myself_gap: 0 });
    let p = plan(&i);
    assert_eq!(account(&p, HDFC).gap.as_ref().unwrap().text, "₹15,000 on 4 Oct took ₹10,000 of fixed payments");
}

#[test]
fn a_gap_names_every_kind_of_money_it_leaves_short() {
    let mut i = gold();
    i.accounts[1].balance = 0;
    let p = plan(&i);
    let text = &account(&p, KOTAK).gap.as_ref().unwrap().text;
    assert!(text.ends_with("of goal money and bill set-asides"), "{text}");
}

#[test]
fn questions_in_another_account_do_not_explain_the_reserve() {
    let mut i = gold();
    i.questions.push(QuestionIn { txn_id: "h".into(), account_id: HDFC.into(), merchant: None, on: date!(2026 - 12 - 09), amount: 100, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 });
    let p = plan(&i);
    assert_eq!(account(&p, KOTAK).gap.as_ref().unwrap().causes.len(), 1);
    assert_eq!(p.questions.len(), 3);
}

fn left_to_spend(p: &crate::rules::money::Plan) -> i64 {
    p.accounts.iter().map(|a| mark(a, EarmarkKind::LeftToSpend)).sum()
}

#[test]
fn accounts_without_roles_are_earmarked_as_one_pool() {
    let mut i = fixture();
    i.accounts[0].role = Role::Other;
    i.accounts[1].role = Role::Other;
    let p = plan(&i);
    let (hdfc, kotak) = (account(&p, HDFC), account(&p, KOTAK));
    sums(hdfc);
    sums(kotak);
    assert_eq!(left_to_spend(&p), p.safe_to_spend.paise);
    assert_eq!(hdfc.free.paise + kotak.free.paise, p.cash.free - p.cash.for_dates - p.safe_to_spend.paise);
    assert!(hdfc.gap.is_none() && kotak.gap.is_none(), "the pool holds every promise: {:?}", hdfc.gap);
    assert_eq!(mark(hdfc, EarmarkKind::FixedPayments) + mark(kotak, EarmarkKind::FixedPayments), 3_200_000);
    assert_eq!(mark(hdfc, EarmarkKind::CardMoney) + mark(kotak, EarmarkKind::CardMoney), 2_804_200);
    assert_eq!(p.safe_to_spend.how.terms[0].label, "in HDFC + Kotak");
    assert_eq!(p.safe_to_spend.how.terms[0].paise, 4_301_699 + 6_914_400);
}

#[test]
fn a_second_spending_account_shares_the_earmarks() {
    let mut i = fixture();
    i.cards[0].next_covered = 2_306_700;
    i.cards[1].next_covered = 497_500;
    i.allocation = crate::rules::money::input::AllocationState { moved: 0, skipped: 2_662_400, moves: Vec::new() };
    i.accounts.push(acct("icici", "ICICI", 5_000_000, false, Role::Spending));
    let p = plan(&i);
    let (hdfc, icici) = (account(&p, HDFC), account(&p, "icici"));
    sums(hdfc);
    sums(icici);
    assert_eq!(left_to_spend(&p), p.safe_to_spend.paise);
    assert_eq!(hdfc.free.paise + icici.free.paise, p.cash.free - p.cash.for_dates - p.safe_to_spend.paise);
    assert!(icici.free.paise < 5_000_000, "ICICI's money funds the pool, it is not free twice");
    assert_eq!(p.safe_to_spend.how.terms[0].label, "in HDFC + ICICI");
}

// ---------- envelopes (Stage 3) ----------

/// 10 Dec 2026: Kotak holds ₹50,000 and nothing else is promised there; envelope A (₹15,000 by
/// June) holds ₹8,000 after ₹2,000 was taken back from it today, not moved to HDFC yet.
fn taken_back() -> crate::rules::money::input::PlanInput {
    use crate::rules::money::input::{TakeBackIn, TakeBackReason};
    use crate::rules::money::test_fixtures::want;
    let mut i = gold();
    i.questions.clear();
    i.bill_set_asides.clear();
    i.accounts[1].balance = 5_000_000;
    // The take back's −₹2,000 is in saved, not in saved before (F-C1).
    i.goals = vec![GoalIn { saved: 800_000, saved_before: 1_000_000, taken_back: 200_000, ..want("A", 15_000, 0, Some(date!(2027 - 06 - 01))) }];
    i.take_backs = vec![TakeBackIn {
        id: "tb1".into(),
        goal_id: Some("A".into()),
        reason: TakeBackReason::TakeBack,
        amount: 200_000,
        on: i.today,
        to_spending: true,
        moved_on: None,
    }];
    i
}

#[test]
fn to_move_back_is_not_spare() {
    let i = taken_back();
    let p = plan(&i);
    let kotak = account(&p, KOTAK);
    sums(kotak);
    let kinds: Vec<(EarmarkKind, &str, i64)> = kotak.earmarks.iter().map(|m| (m.kind, m.label.as_str(), m.paise)).collect();
    assert_eq!(kinds, [(EarmarkKind::Envelope, "A", 800_000), (EarmarkKind::ToMoveBack, "Taken back from A", 200_000)]);
    assert_eq!(kotak.earmarks[1].ref_id.as_deref(), Some("tb1"));
    assert_eq!(kotak.free.paise, 5_000_000 - 800_000 - 200_000);
    let mut without = i.clone();
    without.take_backs.clear();
    assert_eq!(plan(&without).spare.spare_paise - p.spare.spare_paise, 200_000);
    // Moved: the money is in HDFC now, nothing waits in Kotak.
    let mut moved = i.clone();
    moved.take_backs[0].moved_on = Some(moved.today);
    assert_eq!(mark(account(&plan(&moved), KOTAK), EarmarkKind::ToMoveBack), 0);
}

/// Deviation E1 (F-I1): an envelope's money is in the reserve, whatever its hold or account, and
/// every figure agrees: no Safe to Spend held for it, no "kept" in the budget.
#[test]
fn envelopes_always_sit_in_the_reserve() {
    let mut i = taken_back();
    i.take_backs.clear();
    i.goals[0].keep = true;
    i.goals[0].account_id = Some(HDFC.into());
    let p = plan(&i);
    assert_eq!(mark(account(&p, KOTAK), EarmarkKind::Envelope), 800_000);
    assert_eq!(mark(account(&p, HDFC), EarmarkKind::Envelope), 0);
    let g = &p.budget.goals[0];
    assert_eq!((g.keep, g.account_id.as_deref(), p.budget.kept_paise), (false, None, 0));
    let mut plain = i.clone();
    (plain.goals[0].keep, plain.goals[0].account_id) = (false, None);
    assert_eq!(plan(&plain).safe_to_spend, p.safe_to_spend);
}

/// M10: the state "pause after the move" leaves (this period's row +m, "Paused" −m, its take back
/// of m not moved yet): the envelope holds nothing, the m waits to move back, and personal money
/// is what it was before the pause.
#[test]
fn a_pause_after_the_move_waits_in_the_reserve() {
    use crate::rules::money::input::{TakeBackIn, TakeBackReason};
    use crate::rules::money::test_fixtures::owner_shape;
    let m = 253_200;
    let mut before = owner_shape();
    let b = before.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.saved_before, b.saved) = (0, m);
    let plain = plan(&before);
    let mut after = before.clone();
    let b = after.goals.iter_mut().find(|g| g.id == "Want B").unwrap();
    (b.saved, b.taken_back, b.skipped) = (0, m, true);
    b.by = Some(date!(2027 - 04 - 30));
    after.take_backs.push(TakeBackIn { id: "p1".into(), goal_id: Some("Want B".into()), reason: TakeBackReason::Pause, amount: m, on: after.today, to_spending: true, moved_on: None });
    let p = plan(&after);
    let kotak = account(&p, KOTAK);
    sums(kotak);
    assert!(!kotak.earmarks.iter().any(|e| e.kind == EarmarkKind::Envelope && e.ref_id.as_deref() == Some("Want B")), "{:?}", kotak.earmarks);
    assert_eq!(mark(kotak, EarmarkKind::ToMoveBack), m);
    assert_eq!(p.budget.personal.paise, plain.budget.personal.paise);
    assert_eq!(account(&p, HDFC).free, account(&plain, HDFC).free);
}

/// S3-R14 (Minor 4): a gap that reaches money taken back and waiting to move says so, not "goal
/// money".
#[test]
fn a_gap_names_money_to_move_back() {
    let withdrawal = |amount| QuestionIn { txn_id: "w".into(), account_id: KOTAK.into(), merchant: None, on: date!(2026 - 12 - 09), amount, answered: 0, uncovered: 0, myself: 0, myself_gap: 0 };
    let mut i = taken_back();
    // All of A taken back: Kotak promises only the ₹2,000 to move back; a ₹4,100 withdrawal left
    // it holding ₹1,000.
    (i.goals[0].saved, i.accounts[1].balance) = (0, 100_000);
    i.questions = vec![withdrawal(410_000)];
    let gap = account(&plan(&i), KOTAK).gap.clone().expect("a gap");
    assert_eq!(gap.text, "₹4,100 on 9 Dec took ₹1,000 of money to move back");
    // Short of both: goal money first (the order withdrawals dip into), then money to move back.
    let mut i = taken_back();
    i.accounts[1].balance = 50_000;
    i.questions = vec![withdrawal(1_000_000)];
    let text = account(&plan(&i), KOTAK).gap.clone().unwrap().text;
    assert_eq!(text, "₹10,000 on 9 Dec took ₹9,500 of goal money and money to move back");
}

/// Section 2: a wallet is spending money beside HDFC: its balance is its own, earmarked like a
/// spending account's, and it never becomes the reserve.
#[test]
fn a_wallet_is_earmarked_as_spending_money() {
    let mut i = fixture();
    let before = plan(&i).cash.free_before_top_up;
    i.accounts.push(AccountIn { kind: Kind::Wallet, ..acct("rwallet", "RWallet", 22_188, false, Role::Other) });
    let p = plan(&i);
    let w = account(&p, "rwallet");
    sums(w);
    assert_eq!(w.role, Role::Other);
    assert_eq!(p.cash.free_before_top_up, before + 22_188, "its money is spending money");
}

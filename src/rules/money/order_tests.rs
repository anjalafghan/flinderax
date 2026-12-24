//! The old `planner/order.rs` tests through `plan()`, values unchanged. What the bank has shown
//! paid now comes from bank rows instead of `paid_commitments` / `spread`.

use crate::rules::money::calendar::Freq;
use crate::rules::money::input::*;
use crate::rules::money::plan;
use crate::rules::money::test_fixtures::acct;
use time::macros::date;
use time::Date;

use super::Step;

fn bill(id: &str, label: &str, rupees: i64, day: u8, account: &str, bucket: Bucket) -> CommitmentIn {
    CommitmentIn {
        id: id.into(),
        waiting_from: None,
        label: label.into(),
        amount: rupees * 100,
        day,
        account_id: Some(account.into()),
        active: true,
        bucket,
        freq: Freq::Monthly,
        due_month: None,
        to_account_id: None,
        start_month: None,
        end_month: None,
        category: "other".into(),
        spread: false,
        card_id: None,
        paused_until: None,
    }
}

fn debit(txn: &str, on: Date, amount: i64, category: &str) -> BankRow {
    BankRow { txn_id: txn.into(), on, amount, debit: true, account_id: "hdfc".into(), role: Role::Spending, spends: true, category: category.into(), personal_extra: false, pass_through: false, moved: false }
}

fn input() -> PlanInput {
    PlanInput {
        pay_waiting: None,
        planning: Default::default(),
        bill_set_asides: Vec::new(),
        today: date!(2026 - 12 - 06),
        accounts: vec![acct("hdfc", "HDFC", 4_509_922, false, Role::Spending), acct("kotak", "Kotak", 5_478_409, false, Role::Reserve)],
        incomes: vec![IncomeIn { cutover: None, label: "Salary".into(), amount: 7_485_900, day: 30, account_id: Some("hdfc".into()) }],
        commitments: vec![
            bill("house", "house", 4_000, 1, "hdfc", Bucket::Needs),
            bill("sip", "SIP", 25_000, 10, "hdfc", Bucket::Savings),
            bill("don", "donation", 1_000, 1, "hdfc", Bucket::Wants),
        ],
        cards: vec![],
        settings: SettingsIn { spending: Some(2_220_000), spending_bps: None, allocation_day: 1, savings_floor: None, recovery_months: 3, household: Default::default() },
        allocation: AllocationState::default(),
        goals: vec![],
        planned_dates: vec![PlannedDateIn { date: date!(2026 - 12 - 12), label: "Weekend".into(), amount: 700_000 }],
        // The house money left HDFC on the 1st.
        bank_rows: vec![debit("house", date!(2026 - 12 - 01), 400_000, "bills")],
        answered_bills: vec![],
        partner: PartnerIn::default(),
        dates: Some(DatesIn { own_paid: 63_000, carry: 0, budget: 1_800_000, partner_covers: 600_000, spent: 63_000 }),
        questions: vec![],
        answers: vec![],
        before_answers: vec![],
        balance_checks: Vec::new(),
        future_goal_skips: Vec::new(),
        archived_goals: Vec::new(),
        dated: Default::default(),
        tapped: Vec::new(),
        take_backs: Vec::new(),
        emis: Vec::new(),
        week: Default::default(),
        treat: Default::default(),
        groceries: Default::default(),
        rollover: Default::default(),
        money_in: Vec::new(),
        card_payments: Vec::new(),
    }
}

fn step<'a>(s: &'a [Step], key: &str) -> &'a Step {
    s.iter().find(|st| st.key == key).unwrap_or_else(|| panic!("no {key} step"))
}

#[test]
fn the_month_reads_in_order_with_what_has_happened() {
    let p = plan(&input());
    let keys: Vec<&str> = p.order.iter().map(|st| st.key).collect();
    assert_eq!(keys, ["needs", "invest", "wants", "dates", "spend", "save"]);
    assert_eq!(step(&p.order, "needs").status, "done", "{}", step(&p.order, "needs").detail);
    assert_eq!(step(&p.order, "invest").status, "todo");
    assert_eq!(step(&p.order, "wants").status, "late", "the donation was due on the 1st and was not seen");
    assert_eq!(step(&p.order, "dates").status, "ok");
    assert!(step(&p.order, "dates").detail.starts_with("₹11,370 left of ₹12,000"), "{}", step(&p.order, "dates").detail);
    let pot = p.dates_pot.expect("a dates pot");
    assert_eq!((pot.your_budget_paise, pot.planned_paise, pot.left_paise), (1_200_000, 700_000, 1_137_000));
}

#[test]
fn a_donation_paid_in_bits_is_under_way_and_what_is_left_is_held_back() {
    let mut i = input();
    i.accounts[0].balance += 10_000_000;
    let before = plan(&i).cash.free;
    let don = i.commitments.iter_mut().find(|c| c.id == "don").unwrap();
    don.spread = true;
    don.category = "donation".into();
    // ₹375 of the ₹1,000 donation paid so far, by small autopays.
    i.bank_rows.push(debit("d1", date!(2026 - 12 - 02), 37_500, "donation"));
    let p = plan(&i);
    let wants = step(&p.order, "wants");
    assert_eq!(wants.status, "todo", "never late while it is being paid: {}", wants.detail);
    assert!(wants.detail.contains("donation ₹375 of ₹1,000 so far"), "{}", wants.detail);
    // The ₹625 still to go is kept in HDFC, though its day (the 1st) has passed; the ₹375 already
    // left the balance with the autopays.
    assert_eq!(p.cash.free, before - 62_500);
    i.bank_rows.push(debit("d2", date!(2026 - 12 - 03), 62_500, "donation"));
    let p = plan(&i);
    assert_eq!(step(&p.order, "wants").status, "done");
    assert_eq!(p.cash.free, before);
}

#[test]
fn dates_planned_beyond_what_is_left_are_said_plainly() {
    let mut i = input();
    i.planned_dates[0].amount = 3_090_000;
    let p = plan(&i);
    let dates = step(&p.order, "dates");
    assert!(dates.detail.contains("is planned:") && dates.detail.contains("more than is left"), "{}", dates.detail);
}

#[test]
fn personal_and_dates_are_kept_apart_and_plans_are_only_said() {
    let mut i = input();
    i.accounts[0].balance += 10_000_000;
    i.bank_rows.push(debit("food", date!(2026 - 12 - 02), 100_000, "food"));
    i.bank_rows.push(debit("date", date!(2026 - 12 - 03), 63_000, "dates"));
    let p = plan(&i);
    let sp = &p.spending;
    assert_eq!(sp.personal_allowance_paise, 1_020_000);
    assert_eq!(sp.personal_left_paise, 1_020_000 - 100_000 - 100_000);
    let d = sp.dates.expect("a dates part");
    assert_eq!((d.allowance_paise, d.spent_paise, d.left_paise), (1_200_000, 63_000, 1_137_000));
    assert_eq!(sp.left_paise, sp.personal_left_paise + d.left_paise);
    assert_eq!(p.safe_to_spend.paise, (p.cash.free.max(0) - d.left_paise).max(0).min(sp.personal_left_paise));
    assert_eq!(p.safe_to_spend.paise, sp.personal_left_paise);
    assert_eq!(p.planned.total_paise, 700_000);
    let mut none = i.clone();
    none.planned_dates.clear();
    assert_eq!(plan(&none).safe_to_spend.paise, p.safe_to_spend.paise);
}

#[test]
fn the_partners_spending_money_joins_dates_not_personal() {
    let mut i = input();
    i.partner = PartnerIn { contribution: Default::default(), amount: 600_000 };
    i.commitments.push(CommitmentIn { to_account_id: Some("rd".into()), account_id: None, ..bill("rd", "RD for trips", 2_000, 1, "x", Bucket::Dates) });
    assert_eq!(plan(&i).spending.personal_allowance_paise, 1_020_000);
    i.dates = Some(DatesIn { own_paid: 63_000, carry: 0, budget: 1_600_000, partner_covers: 400_000, spent: 63_000 });
    let p = plan(&i);
    assert_eq!(p.spending.personal_allowance_paise, 1_020_000);
    assert_eq!(p.spending.dates.unwrap().allowance_paise, 1_600_000, "₹12,000 + ₹6,000, less ₹2,000 to the RD");
}

#[test]
fn dates_going_over_never_eats_personal() {
    let mut i = input();
    i.bank_rows.push(debit("dates", date!(2026 - 12 - 03), 1_300_000, "dates"));
    i.dates = Some(DatesIn { own_paid: 1_300_000, carry: 0, budget: 1_800_000, partner_covers: 600_000, spent: 1_300_000 });
    let p = plan(&i);
    let d = p.spending.dates.unwrap();
    assert_eq!(d.left_paise, -100_000);
    assert_eq!(p.spending.personal_left_paise, 1_020_000 - 100_000);
    assert_eq!(p.spending.left_paise, p.spending.personal_left_paise);
    assert_eq!(p.spending.overspend_paise, 100_000);
    assert_eq!(step(&p.order, "dates").status, "over");
}

#[test]
fn a_skipped_move_is_not_called_moved() {
    let mut i = input();
    let planned = plan(&i).budget.allocation_paise;
    i.allocation = AllocationState { moved: 0, skipped: planned, moves: Vec::new() };
    let p = plan(&i);
    let save = step(&p.order, "save");
    assert_eq!(save.status, "late");
    assert!(save.detail.contains("skipped") && !save.detail.starts_with("Moved"), "{}", save.detail);
}

fn card(due_now: i64, due_covered: i64, next: i64, next_covered: i64) -> CardIn {
    CardIn {
        loan_not_due: 0,
        card_id: "c".into(),
        name: "7420".into(),
        due_now,
        due_date: Some(date!(2026 - 12 - 20)),
        next_bill_est: next,
        next_due_date: Some(date!(2027 - 01 - 20)),
        last_updated: Some(date!(2026 - 12 - 06)),
        pay_from: Some("kotak".into()),
        due_covered,
        next_covered,
        evidence: None,
        spent_this_period: Some(next),
        tracked_since: Some(date!(2026 - 11 - 30)),
        statement_date: None,
        emi_held_due: 0,
        emi_from_savings_due: 0,
        payments_held_due: 0,
        held_next: 0,
        bought: Vec::new(),
        planned_paid: 0,
        paid_payments: Vec::new(),
    }
}

#[test]
fn card_bills_say_what_is_owed_what_is_in_the_reserve_and_what_to_move() {
    let mut i = input();
    i.cards = vec![card(300_000, 300_000, 250_000, 100_000)];
    let p = plan(&i);
    let keys: Vec<&str> = p.order.iter().map(|st| st.key).collect();
    assert_eq!(keys, ["cards", "needs", "invest", "wants", "dates", "spend", "save"]);
    let c = step(&p.order, "cards");
    assert_eq!((c.amount_paise, c.status), (550_000, "todo"));
    assert!(c.detail.ends_with("₹4,000 already in Kotak, move ₹1,500 more"), "{}", c.detail);
    i.cards = vec![card(300_000, 300_000, 250_000, 400_000)];
    assert_eq!(step(&plan(&i).order, "cards").status, "done");
    i.cards = vec![card(300_000, 0, 0, 0)];
    i.today = date!(2026 - 12 - 21);
    assert_eq!(step(&plan(&i).order, "cards").status, "late");
}

#[test]
fn without_dates_or_a_reserve_those_steps_are_left_out() {
    let mut i = input();
    i.dates = None;
    i.accounts.retain(|a| a.role != Role::Reserve);
    let keys: Vec<&str> = plan(&i).order.iter().map(|st| st.key).collect();
    assert_eq!(keys, ["needs", "invest", "wants", "spend"]);
}

/// Final fix: a SIP taken as several debits on its day (₹9,000 + ₹8,000 + ₹8,000 for ₹25,000) is
/// paid, as Fixed payments already says; a bigger investment the same week is not part of it.
#[test]
fn a_sip_paid_in_several_debits_that_add_up_is_done() {
    let mut i = input();
    i.today = date!(2026 - 12 - 15);
    i.bank_rows.extend([
        debit("other-invest", date!(2026 - 12 - 09), 3_291_000, "investments"),
        debit("sip-a", date!(2026 - 12 - 10), 900_000, "investments"),
        debit("sip-b", date!(2026 - 12 - 10), 800_000, "investments"),
        debit("sip-c", date!(2026 - 12 - 10), 800_000, "investments"),
    ]);
    let p = plan(&i);
    let invest = step(&p.order, "invest");
    assert_eq!(invest.status, "done", "{}", invest.detail);
    assert_eq!(invest.detail, "SIP ₹25,000 paid");
    let sip = p.fixed.iter().find(|f| f.commitment_id == "sip").unwrap();
    assert_eq!((sip.paid_paise, sip.left_paise), (2_500_000, 0));
    // Two of the three are not enough: still late.
    i.bank_rows.retain(|r| r.txn_id != "sip-c");
    assert_eq!(step(&plan(&i).order, "invest").status, "late");
}

/// Everyday spending that happens to add up to a bill never pays it in parts.
#[test]
fn everyday_debits_adding_up_to_a_bill_do_not_pay_it() {
    let mut i = input();
    i.today = date!(2026 - 12 - 15);
    i.bank_rows.extend([debit("u1", date!(2026 - 12 - 10), 1_500_000, "uncategorized"), debit("u2", date!(2026 - 12 - 10), 1_000_000, "food")]);
    assert_eq!(step(&plan(&i).order, "invest").status, "late");
}

/// Re-review F-1: an EMI and a bill that add up to the SIP neither pay it nor lose their own
/// debits to it, whichever comes first in the list.
#[test]
fn other_bills_adding_up_to_the_sip_neither_pay_it_nor_lose_their_debits() {
    let mut i = input();
    i.today = date!(2026 - 12 - 15);
    let mut emi = bill("emi", "Loan EMI", 15_000, 10, "hdfc", Bucket::Needs);
    emi.category = "emi".into();
    let mut power = bill("power", "Electricity", 10_000, 9, "hdfc", Bucket::Needs);
    power.category = "bills".into();
    i.commitments.extend([emi, power]);
    i.bank_rows.extend([debit("emi-1", date!(2026 - 12 - 10), 1_500_000, "emi"), debit("power-1", date!(2026 - 12 - 09), 1_000_000, "bills")]);
    let p = plan(&i);
    assert_eq!(step(&p.order, "invest").status, "late", "{}", step(&p.order, "invest").detail);
    assert!(p.spending.paid_commitments.contains(&"emi".to_string()), "{:?}", p.spending.paid_commitments);
    assert!(p.spending.paid_commitments.contains(&"power".to_string()), "{:?}", p.spending.paid_commitments);
    assert!(!p.spending.paid_commitments.contains(&"sip".to_string()));
}

#[test]
fn shared_carry_adds_to_available_dates_without_charging_either_partner_again() {
    let mut i = input();
    i.partner.amount = 600_000;
    let base = plan(&i);
    i.dates.as_mut().unwrap().carry = 350_000;
    let next = plan(&i);
    let was = base.dates_pot.unwrap();
    let now = next.dates_pot.unwrap();
    assert_eq!(now.left_paise,was.left_paise+350_000);
    assert_eq!(now.partner_paise,was.partner_paise);
    assert_eq!(now.your_budget_paise,was.your_budget_paise);
    assert_eq!(next.spending.personal_left_paise,base.spending.personal_left_paise);
    assert_eq!(next.budget.allocation_paise,base.budget.allocation_paise);
}

#[test]
fn early_pay_is_in_the_bank_but_does_not_raise_available_cash_before_the_first() {
    let mut i = input();
    i.incomes[0].cutover = Some(crate::rules::money::calendar::Cutover { bridge_start: date!(2026 - 11 - 30), first_month: date!(2027 - 01 - 01) });
    i.today = date!(2026 - 12 - 30);
    let before = plan(&i);
    let pay = i.incomes[0].amount;
    i.bank_rows.push(BankRow { debit: false, ..debit("pay", date!(2026 - 12 - 29), pay, "income") });
    i.accounts[0].balance += pay;
    let early = plan(&i);
    assert_eq!(early.in_hand.in_hand_paise, before.in_hand.in_hand_paise + pay);
    assert_eq!(early.safe_to_spend.paise, before.safe_to_spend.paise);
    assert_eq!(early.cash.free_before_top_up, before.cash.free_before_top_up);
    assert_eq!(early.cash.alloc_to_move, before.cash.alloc_to_move);
    assert_eq!(early.period.start, date!(2026 - 11 - 30));
    i.today = date!(2027 - 01 - 01);
    assert_eq!(i.early_pay("hdfc"), 0);
    assert_eq!(plan(&i).period.start, i.today);
}

#[test]
fn a_short_month_funds_bills_and_savings_before_myself_without_touching_dates() {
    use crate::rules::money::calendar::month_index;
    let mut i = input();
    let start = month_index(i.today);
    let annual = |id, amount, due_month| CommitmentIn {
        freq: Freq::Yearly, due_month: Some(due_month), start_month: Some(start),
        ..bill(id, id, amount, 1, "kotak", Bucket::Needs)
    };
    i.commitments = vec![annual("gym", 7_000, 4), annual("ca", 15_000, 8), annual("internet", 7_500, 1)];
    i.bill_set_asides.push(BillSetAside { commitment_id: "internet".into(), due: date!(2027-01-01), amount: 687_500 });
    i.bank_rows.clear();
    i.accounts[0].balance = 1_700_000;
    let p = plan(&i);
    assert_eq!(p.budget.reserve_needs_paise, 175_000 + 187_500 + 62_500);
    // ₹17,000 in hand less ₹11,370 for Dates: all the rest goes to the month's move.
    assert_eq!(p.cash.alloc_to_move, 563_000);
    assert_eq!(p.cash.for_dates, 1_137_000);
    assert_eq!(p.safe_to_spend.paise, 0);
    i.allocation.moved = 563_000;
    i.accounts[0].balance -= 563_000;
    let q = plan(&i);
    assert_eq!(q.cash.alloc_to_move, 0);
    assert_eq!(q.safe_to_spend.paise, p.safe_to_spend.paise);
    let funds = crate::rules::money::bills::sinking_funds(&i, &q.budget);
    assert_eq!(funds.iter().map(|f| f.saved_paise).collect::<Vec<_>>(), [750_000, 175_000, 187_500]);
    let gym = &i.commitments[0];
    let share = |m| crate::rules::money::bills::monthly_provision(&i, gym, start + m);
    assert_eq!((0..4).map(share).sum::<i64>(), 700_000);
    assert_eq!(share(4), 700_000 / 12);
}

//! Characterisation of `plan()`: the old `compute_golden` scenarios on the new input, plus the
//! owner's wants split and the gold gap, pinned in `golden.json` (`UPDATE_GOLDEN=1` rewrites it).
//! `golden_old.json` is the old engine's output for the same 13 scenarios, frozen; every figure
//! the two share must agree unless the difference is listed in [`DEVIATIONS`] under one of the
//! plan's intended deviations (D1-D10).

use serde_json::Value;
use time::macros::date;
use time::Date;

use super::calendar::{month_index, Freq};
use super::input::*;
use super::plan;
use super::test_fixtures::{gold, owner_shape};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/rules/money/golden.json");
const OLD: &str = include_str!("golden_old.json");

/// Differences from the old output that are meant: (scenario, path, deviation code).
// D9. Missing card data no longer lets the paced estimate exceed the
// allowance actually left after the other card's known purchases.
const DEVIATIONS: &[(&str, &str, &str)] = &[
    ("untracked_cards_bps_allowance", "spending.left_paise", "D9"),
    ("untracked_cards_bps_allowance", "spending.personal_left_paise", "D9"),
    // D10 (ruling 2026-12-22-left-to-spend): the month's savings come before personal spending.
    ("busy_on_a_payday", "safe_to_spend_paise", "D10"),
    ("busy_on_a_payday", "per_week_paise", "D10"),
    ("busy_on_a_payday", "status", "D10"),
    ("busy_on_a_payday", "pots.spending.free_paise", "D10"),
    ("busy_on_a_payday", "recovery", "D10"),
    ("busy_on_a_payday", "order", "D10"),
    ("busy_day_before_payday", "safe_to_spend_paise", "D10"),
    ("busy_day_before_payday", "per_week_paise", "D10"),
    ("busy_day_before_payday", "status", "D10"),
    ("busy_day_before_payday", "pots.spending.free_paise", "D10"),
    ("busy_day_before_payday", "recovery", "D10"),
    ("busy_day_before_payday", "order", "D10"),
    ("busy_month_end_year_end", "safe_to_spend_paise", "D10"),
    ("busy_month_end_year_end", "per_week_paise", "D10"),
    ("busy_month_end_year_end", "status", "D10"),
    ("busy_month_end_year_end", "pots.spending.free_paise", "D10"),
    ("busy_month_end_year_end", "recovery", "D10"),
    ("busy_month_end_year_end", "order", "D10"),
    ("busy_after_late_stale", "safe_to_spend_paise", "D10"),
    ("busy_after_late_stale", "per_week_paise", "D10"),
    ("busy_after_late_stale", "status", "D10"),
    ("busy_after_late_stale", "pots.spending.free_paise", "D10"),
    ("busy_after_late_stale", "recovery", "D10"),
    ("busy_after_late_stale", "order", "D10"),
];

/// The codes a deviation may name (the plan's "Intended deviations").
const CODES: &[&str] = &["D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9", "D10"];

fn acct(id: &str, balance: i64, locked: bool, role: Role, updated: Option<Date>) -> AccountIn {
    AccountIn {
        id: id.into(),
        name: id.to_uppercase(),
        balance,
        locked,
        role,
        dates_purpose: false,
        kind: match id {
            "fd" => Kind::Fd,
            "rd" => Kind::Rd,
            _ => Kind::Bank,
        },
        balance_as_of: updated.map(|d| format!("{d}T04:30:00Z")),
        balance_source: None,
        bank_fed: false,
        default_category: None,
    }
}

fn commit(label: &str, rupees: i64, day: u8, account: Option<&str>, bucket: Bucket) -> CommitmentIn {
    CommitmentIn {
        id: String::new(),
        waiting_from: None,
        label: label.into(),
        amount: rupees * 100,
        day,
        account_id: account.map(str::to_string),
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

fn income(amount_rupees: i64, day: u8) -> IncomeIn {
    IncomeIn { cutover: None, label: "Salary".into(), amount: amount_rupees * 100, day, account_id: None }
}

#[allow(clippy::too_many_arguments)]
fn card(id: &str, due: i64, due_date: Option<Date>, next: i64, next_date: Option<Date>, covered: (i64, i64), spent: Option<i64>, updated: Option<Date>) -> CardIn {
    CardIn {
        loan_not_due: 0,
        card_id: id.into(),
        name: id.to_uppercase(),
        due_now: due * 100,
        due_date,
        next_bill_est: next * 100,
        next_due_date: next_date,
        last_updated: updated,
        pay_from: if id == "visa" { Some("kotak".into()) } else { None },
        due_covered: covered.0 * 100,
        next_covered: covered.1 * 100,
        evidence: None,
        spent_this_period: spent.map(|s| s * 100),
        tracked_since: Some(date!(2026 - 10 - 08)),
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

fn settings() -> SettingsIn {
    SettingsIn { spending: None, spending_bps: None, allocation_day: 2, savings_floor: None, recovery_months: 3, household: Default::default() }
}

fn busy_accounts(today: Date) -> Vec<AccountIn> {
    vec![
        acct("hdfc", 4_301_699, false, Role::Spending, Some(today)),
        acct("kotak", 9_500_000, false, Role::Reserve, Some(date!(2026 - 09 - 20))),
        acct("fd", 50_000_000, true, Role::Other, None),
        acct("rd", 12_000_000, true, Role::Other, None),
    ]
}

fn busy_commitments() -> Vec<CommitmentIn> {
    let mut yearly = commit("Insurance", 24_000, 12, Some("kotak"), Bucket::Needs);
    yearly.freq = Freq::Yearly;
    yearly.due_month = Some(10);
    let mut perfume = commit("Perfume", 4_000, 18, Some("hdfc"), Bucket::Wants);
    perfume.freq = Freq::Every { months: 4, first: month_index(date!(2026 - 10 - 01)) };
    let mut stopped = commit("Old gym", 1_500, 9, None, Bucket::Wants);
    stopped.active = false;
    let mut ranged = commit("Course", 3_000, 22, Some("hdfc"), Bucket::Needs);
    ranged.start_month = Some(month_index(date!(2026 - 11 - 01)));
    ranged.end_month = Some(month_index(date!(2027 - 02 - 01)));
    vec![
        commit("Rent", 22_000, 3, Some("kotak"), Bucket::Needs),
        commit("Maid", 3_000, 25, None, Bucket::Needs),
        commit("SIP", 30_000, 7, Some("hdfc"), Bucket::Savings),
        commit("Spotify", 119, 14, Some("hdfc"), Bucket::Wants),
        commit("Donation", 1_000, 28, Some("hdfc"), Bucket::Needs),
        yearly,
        perfume,
        stopped,
        ranged,
    ]
}

fn busy(today: Date) -> PlanInput {
    PlanInput {
        pay_waiting: None,
        planning: Default::default(),
        bill_set_asides: Vec::new(),
        today,
        accounts: busy_accounts(today),
        incomes: vec![income(95_000, 30), income(40_000, 5)],
        commitments: busy_commitments(),
        cards: vec![
            card("visa", 18_000, Some(date!(2026 - 10 - 13)), 23_067, Some(date!(2026 - 11 - 13)), (6_000, 0), Some(9_000), Some(date!(2026 - 10 - 01))),
            card("upi", 0, None, 4_975, Some(date!(2026 - 10 - 28)), (0, 4_975), Some(2_500), Some(today)),
        ],
        settings: SettingsIn { savings_floor: Some(8_000_000), ..settings() },
        allocation: AllocationState { moved: 3_000_000, skipped: 0, moves: Vec::new() },
        goals: vec![],
        planned_dates: vec![
            PlannedDateIn { date: date!(2026 - 10 - 18), label: "Dinner".into(), amount: 450_000 },
            PlannedDateIn { date: date!(2026 - 10 - 19), label: "Covered trip".into(), amount: 0 },
            PlannedDateIn { date: date!(2026 - 12 - 25), label: "Far away".into(), amount: 900_000 },
        ],
        bank_rows: Vec::new(),
        answered_bills: Vec::new(),
        partner: PartnerIn::default(),
        dates: None,
        questions: Vec::new(),
        answers: Vec::new(),
        before_answers: Vec::new(),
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

/// The old engine's 13 scenarios, on the new input.
fn old_scenarios() -> Vec<(&'static str, PlanInput)> {
    let oct5 = date!(2026 - 10 - 05);
    let mut no_reserve = busy(oct5);
    no_reserve.accounts = vec![acct("hdfc", 2_000_000, false, Role::Other, Some(oct5)), acct("fd", 9_000_000, true, Role::Other, None)];
    let mut overspend = busy(oct5);
    overspend.cards[0].spent_this_period = Some(95_000 * 100);
    overspend.accounts[0].balance = 150_000;
    overspend.allocation = AllocationState { moved: 0, skipped: 500_000, moves: Vec::new() };
    overspend.settings.savings_floor = Some(50_000_000);
    let mut untracked = busy(oct5);
    untracked.cards[1].spent_this_period = None;
    untracked.settings = SettingsIn { spending_bps: Some(2_500), recovery_months: 0, ..settings() };
    let mut fixed_allowance = busy(oct5);
    fixed_allowance.settings.spending = Some(3_000_000);
    fixed_allowance.settings.allocation_day = 31;
    let mut empty = busy(oct5);
    (empty.accounts, empty.incomes, empty.commitments, empty.cards, empty.planned_dates) = Default::default();
    let mut rich = busy(oct5);
    rich.accounts[0].balance = 90_000_000;
    rich.allocation = AllocationState { moved: 99_000_000, skipped: 0, moves: Vec::new() };
    let mut funded = busy(oct5);
    funded.accounts[0].balance = 90_000_000;
    funded.allocation = AllocationState { moved: 0, skipped: 0, moves: Vec::new() };
    let mut nothing_free = busy(oct5);
    nothing_free.accounts[0].balance = 10_000;
    nothing_free.allocation = AllocationState { moved: 0, skipped: 0, moves: Vec::new() };
    vec![
        ("busy_mid_period", busy(oct5)),
        ("busy_on_a_payday", busy(date!(2026 - 10 - 30))),
        ("busy_day_before_payday", busy(date!(2026 - 10 - 29))),
        ("busy_month_end_year_end", busy(date!(2026 - 12 - 31))),
        ("busy_after_late_stale", busy(date!(2027 - 02 - 28))),
        ("no_reserve_account", no_reserve),
        ("overspent_and_short", overspend),
        ("untracked_cards_bps_allowance", untracked),
        ("fixed_allowance_late_alloc_day", fixed_allowance),
        ("nothing_set_up", empty),
        ("plenty_of_cash", rich),
        ("top_up_fully_funded", funded),
        ("top_up_nothing_free", nothing_free),
    ]
}

/// Every pinned scenario: the old 13, the owner's wants split and the gold gap.
pub(super) fn scenarios() -> Vec<(&'static str, PlanInput)> {
    let mut all = old_scenarios();
    all.push(("wants_split", owner_shape()));
    all.push(("the_gold_gap", gold()));
    all
}

fn snapshot() -> String {
    let all: Vec<_> = scenarios().into_iter().map(|(name, input)| serde_json::json!({ "name": name, "plan": plan(&input) })).collect();
    serde_json::to_string_pretty(&all).unwrap() + "\n"
}

#[test]
fn plan_matches_the_pinned_output() {
    let now = snapshot();
    if std::env::var("UPDATE_GOLDEN").is_ok() {
        std::fs::write(FILE, &now).unwrap();
        return;
    }
    let pinned = std::fs::read_to_string(FILE).expect("run once with UPDATE_GOLDEN=1 to create the snapshot");
    assert!(now == pinned, "plan output changed; if on purpose, rerun with UPDATE_GOLDEN=1");
}

/// The value at a dotted path; a path that is not there fails the test (a misspelt path would
/// otherwise compare `null` with `null`).
fn at<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("no {k} in {path}")))
}

/// (old path, new path) pairs compared for one scenario.
fn shared_paths(old: &Value) -> Vec<(String, String)> {
    let same = |p: &str| (p.to_string(), p.to_string());
    let mut paths = vec![
        ("safe_to_spend_paise".to_string(), "safe_to_spend.paise".to_string()),
        ("per_week_paise".to_string(), "per_week.paise".to_string()),
        same("status"),
        ("until".to_string(), "period.until".to_string()),
        ("days_left".to_string(), "period.days_left".to_string()),
        ("pots.spending.free_paise".to_string(), "cash.free".to_string()),
    ];
    let budget = old["budget"].as_object().expect("an old budget");
    paths.extend(budget.keys().filter(|k| k.ends_with("_paise")).map(|k| same(&format!("budget.{k}"))));
    paths.extend(["left", "personal_left", "overspend", "spent"].map(|k| same(&format!("spending.{k}_paise"))));
    paths.extend(["recovery", "next_period", "upcoming", "order", "dates_pot"].map(same));
    paths
}

#[test]
fn golden_agrees_with_old_except_listed() {
    let mut old: Vec<Value> = serde_json::from_str(OLD).expect("the old golden");
    let scenarios = old_scenarios();
    assert_eq!(old.len(), scenarios.len());
    for (_, _, code) in DEVIATIONS {
        assert!(CODES.contains(code), "{code} is not an intended deviation");
    }
    let mut seen = Vec::new();
    let mut compared = 0;
    for (entry, (name, input)) in old.iter_mut().zip(scenarios) {
        assert_eq!(entry["name"], name);
        let was = &mut entry["summary"];
        let mut now = serde_json::to_value(plan(&input)).unwrap();
        // Compare every step by key. The new priority order is pinned independently in order_tests.
        for summary in [&mut *was, &mut now] {
            summary["order"].as_array_mut().unwrap().sort_by_key(|step| step["key"].as_str().unwrap().to_owned());
        }
        for (old_path, new_path) in shared_paths(was) {
            let (a, b) = (at(was, &old_path), at(&now, &new_path));
            compared += 1;
            if a == b {
                continue;
            }
            assert!(
                DEVIATIONS.iter().any(|(s, p, _)| *s == name && *p == old_path),
                "{name}: {old_path} was {a} and is now {b}, and no deviation lists it"
            );
            seen.push((name, old_path));
        }
    }
    assert_eq!(compared, 13 * 30, "every shared figure of every scenario is compared");
    for (s, p, code) in DEVIATIONS {
        assert!(seen.iter().any(|(n, q)| n == s && q == p), "{s}: {p} ({code}) no longer differs; drop it");
    }
}

//! The funding waterfall (ruling 2026-12-21-funded-money): the owner's 21 Dec Kotak snapshot to
//! the paisa, then the edges (no money, an overdraft, several accounts, part funding, the order
//! inside a tier) and properties over any claims.

use proptest::prelude::*;
use time::macros::date;

use super::*;
use crate::rules::money::earmarks::{AccountEarmarks, Earmark, EarmarkKind};
use crate::rules::money::goals::goal_plan;
use crate::rules::money::how::{Figure, How, Term};
use crate::rules::money::input::{GoalIn, Role};
use crate::rules::money::test_fixtures::{need, want};

fn account(id: &str, balance: i64, marks: &[(EarmarkKind, &str, i64, Option<&str>)]) -> AccountEarmarks {
    let earmarks: Vec<Earmark> = marks.iter().map(|(kind, label, paise, r)| Earmark { kind: *kind, label: (*label).into(), paise: *paise, ref_id: r.map(Into::into) }).collect();
    let promised = earmarks.iter().map(|m| m.paise).sum::<i64>();
    AccountEarmarks {
        account_id: id.into(),
        name: id.into(),
        role: Role::Reserve,
        balance_paise: balance,
        balance_as_of: None,
        balance_source: None,
        earmarks,
        promised_paise: promised,
        free: Figure::of(How::new(Term::new("balance", balance)).minus("promised", promised).equals("Free")),
        gap: None,
        bank_check: None,
    }
}

/// The owner's goals on 21 Dec 2026: the Emergency fund (a need that is not something to buy,
/// protected), savings backup (the opportunity fund: a protected need to buy) and Birthday (a want).
fn owner_goals() -> Vec<GoalPlan> {
    let emergency = GoalIn { name: "Emergency fund".into(), to_buy: false, safety_net: true, ..need("emergency", 100_000, 17_603, Some(date!(2027 - 09 - 01)), 2) };
    let backup = GoalIn { name: "savings backup".into(), safety_net: true, ..need("backup", 100_000, 23_844, Some(date!(2028 - 03 - 30)), 3) };
    let birthday = GoalIn { name: "Birthday".into(), ..want("birthday", 20_000, 6_116, Some(date!(2027 - 06 - 23))) };
    goal_plan(&[backup, emergency, birthday], 0, date!(2026 - 12 - 21))
}

/// Kotak savings as the engine earmarks it (goals first, as `earmarks()` lists them).
fn kotak_21_dec() -> AccountEarmarks {
    use EarmarkKind::*;
    account(
        "kotak",
        5_722_109,
        &[
            (NeedGoal, "Emergency fund", 1_760_345, Some("emergency")),
            (NeedGoal, "savings backup", 2_384_444, Some("backup")),
            (Envelope, "Birthday", 611_613, Some("birthday")),
            (ToMoveBack, "Taken back from Birthday", 12_714, None),
            (BillSetAside, "internet", 750_000, Some("internet")),
            (BillSetAside, "gym", 175_000, Some("gym")),
            (BillSetAside, "claude subscription", 300_000, Some("claude")),
            (BillSetAside, "CA", 187_500, Some("ca")),
            (BillSetAside, "Phone billl", 33_333, Some("phone")),
            (CardMoney, "Card money", 1_849_888, None),
        ],
    )
}

fn line<'a>(a: &'a AccountFunding, label: &str) -> &'a FundingLine {
    a.lines.iter().find(|l| l.label == label).unwrap_or_else(|| panic!("no {label}"))
}

#[test]
fn the_owners_kotak_snapshot_to_the_paisa() {
    let goals = owner_goals();
    let a = account_funding(&kotak_21_dec(), &goals);
    // The review's figures: balance ₹57,221.09; cards ₹18,498.88; bills ₹14,458.33; Birthday and
    // the pending take back ₹6,243.27; Emergency ₹17,603.45; savings backup ₹23,844.44.
    let tier = |t: FundingTier| a.lines.iter().filter(|l| l.tier == t).map(|l| l.allocated_paise).sum::<i64>();
    let bills = a.lines.iter().filter(|l| l.kind == EarmarkKind::BillSetAside).map(|l| l.allocated_paise).sum::<i64>();
    assert_eq!((tier(FundingTier::Cards), bills), (1_849_888, 1_445_833));
    assert_eq!(line(&a, "Birthday").allocated_paise + line(&a, "Taken back from Birthday").allocated_paise, 624_327);
    assert_eq!((a.allocated_paise, a.funded_paise, a.awaiting_paise, a.overdrawn_paise, a.available_paise), (8_064_837, 5_722_109, 2_342_728, 0, 0));
    // Everything above the opportunity fund is whole; it is backed by ₹417.16.
    let backup = line(&a, "savings backup");
    assert_eq!((backup.tier, backup.allocated_paise, backup.funded_paise, backup.awaiting_paise), (FundingTier::SafetyNet, 2_384_444, 41_716, 2_342_728));
    for l in a.lines.iter().filter(|l| l.label != "savings backup") {
        assert_eq!(l.funded_paise, l.allocated_paise, "{} is paid before the opportunity fund", l.label);
    }
    // In the order they are paid: cards, committed bills, the emergency fund, planned, safety net.
    let order: Vec<&str> = a.lines.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(
        order,
        ["Card money", "internet", "gym", "claude subscription", "CA", "Phone billl", "Taken back from Birthday", "Emergency fund", "Birthday", "savings backup"]
    );
    // Goal by goal: protected money is backed but not available without a named withdrawal.
    let f = funding(&[kotak_21_dec()], &goals);
    let g = |id: &str| f.goal(id).unwrap_or_else(|| panic!("{id}"));
    assert_eq!((g("emergency").funded_paise, g("emergency").awaiting_paise, g("emergency").available_paise), (1_760_345, 0, 0));
    assert_eq!((g("backup").funded_paise, g("backup").awaiting_paise, g("backup").available_paise, g("backup").tier), (41_716, 2_342_728, 0, FundingTier::SafetyNet));
    assert_eq!((g("birthday").funded_paise, g("birthday").available_paise, g("birthday").tier), (611_613, 611_613, FundingTier::Planned));
    assert_eq!(f.funded_of("backup", 2_384_444), 41_716);
}

#[test]
fn no_money_funds_nothing_and_an_overdraft_is_said_beside_it() {
    use EarmarkKind::*;
    let goals = owner_goals();
    let marks = [(CardMoney, "Card money", 100_000, None), (NeedGoal, "Emergency fund", 50_000, Some("emergency"))];
    let zero = account_funding(&account("a", 0, &marks), &goals);
    assert_eq!((zero.funded_paise, zero.awaiting_paise, zero.overdrawn_paise, zero.available_paise), (0, 150_000, 0, 0));
    let over = account_funding(&account("a", -30_000, &marks), &goals);
    assert_eq!((over.funded_paise, over.awaiting_paise, over.overdrawn_paise), (0, 150_000, 30_000));
    // Awaiting plus overdrawn is the account's gap: what it promises less what it holds.
    assert_eq!(over.awaiting_paise + over.overdrawn_paise, 150_000 - -30_000);
    let empty = account_funding(&account("a", -5, &[]), &goals);
    assert_eq!((empty.allocated_paise, empty.awaiting_paise, empty.overdrawn_paise), (0, 0, 5));
}

#[test]
fn part_funding_stops_at_the_line_that_runs_out() {
    use EarmarkKind::*;
    let goals = owner_goals();
    // ₹1,500: card money whole, the bill set-aside half, nothing for the goals.
    let a = account_funding(
        &account("a", 150_000, &[(NeedGoal, "Emergency fund", 40_000, Some("emergency")), (BillSetAside, "Rent", 100_000, None), (CardMoney, "Card", 100_000, None)]),
        &goals,
    );
    assert_eq!(
        a.lines.iter().map(|l| (l.label.as_str(), l.funded_paise, l.awaiting_paise)).collect::<Vec<_>>(),
        [("Card", 100_000, 0), ("Rent", 50_000, 50_000), ("Emergency fund", 0, 40_000)]
    );
}

#[test]
fn inside_a_tier_the_plans_own_order_holds() {
    use EarmarkKind::*;
    // Two safety nets: priority 1 before priority 4, whatever order the earmarks came in. Then
    // inside planned: needs to buy, envelopes, and the treat jar last.
    let first = GoalIn { safety_net: true, ..need("first", 1_000, 1_000, None, 1) };
    let fourth = GoalIn { safety_net: true, ..need("fourth", 1_000, 1_000, None, 4) };
    let fan = need("fan", 1_000, 1_000, None, 5);
    let shoes = want("shoes", 1_000, 1_000, None);
    let goals = goal_plan(&[fourth, shoes, first, fan], 0, date!(2026 - 12 - 21));
    let a = account_funding(
        &account(
            "a",
            250_000,
            &[
                (TreatJar, "Treat jar", 100_000, None),
                (NeedGoal, "fourth", 100_000, Some("fourth")),
                (Envelope, "shoes", 100_000, Some("shoes")),
                (NeedGoal, "first", 100_000, Some("first")),
                (NeedGoal, "fan", 100_000, Some("fan")),
            ],
        ),
        &goals,
    );
    assert_eq!(
        a.lines.iter().map(|l| (l.label.as_str(), l.funded_paise)).collect::<Vec<_>>(),
        [("fan", 100_000), ("shoes", 100_000), ("Treat jar", 50_000), ("first", 0), ("fourth", 0)]
    );
}

#[test]
fn each_account_funds_only_its_own_promises() {
    use EarmarkKind::*;
    let goals = owner_goals();
    let rich = account("rich", 10_000_000, &[(Envelope, "Birthday", 611_613, Some("birthday"))]);
    let poor = account("poor", 1_000_000, &[(NeedGoal, "savings backup", 2_384_444, Some("backup"))]);
    let f = funding(&[rich, poor], &goals);
    let backup = f.goal("backup").expect("backup");
    assert_eq!((backup.account_id.as_deref(), backup.funded_paise, backup.awaiting_paise), (Some("poor"), 1_000_000, 1_384_444));
    let rich = &f.accounts[0];
    assert_eq!((rich.available_paise, rich.awaiting_paise), (10_000_000 - 611_613, 0));
    // A goal that holds nothing sits nowhere and is funded nothing.
    assert_eq!(f.goal("emergency").map(|g| (g.account_id.clone(), g.allocated_paise, g.funded_paise)), Some((None, 0, 0)));
}

#[test]
fn shares_of_what_is_left_come_last_and_never_await() {
    use EarmarkKind::*;
    let a = account_funding(&account("hdfc", 500_000, &[(LeftToSpend, "Left to spend", 300_000, None), (FixedPayments, "Fixed payments", 200_000, None)]), &[]);
    assert_eq!(a.lines.iter().map(|l| (l.tier, l.funded_paise, l.awaiting_paise)).collect::<Vec<_>>(), [(FundingTier::Committed, 200_000, 0), (FundingTier::Other, 300_000, 0)]);
}

#[test]
fn the_gap_sentence_names_promises_in_the_funding_order() {
    // `earmarks_gap::what_is_short` lists what a gap leaves without money from the last tier up:
    // goal money, money to move back, set-asides, fixed payments, card money. Keep it in step.
    use EarmarkKind::*;
    let r = |k| rank(k, None, &[]);
    assert!(r(ToMoveBack) > r(BillSetAside) && r(BillSetAside) > r(FixedPayments) && r(FixedPayments) > r(CardMoney));
    assert!(owner_goals().iter().all(|g| goal_tier(g) > r(ToMoveBack).0), "every goal ranks below committed money");
}

const KINDS: [EarmarkKind; 14] = [
    EarmarkKind::NeedGoal,
    EarmarkKind::Envelope,
    EarmarkKind::ToMoveBack,
    EarmarkKind::TreatJar,
    EarmarkKind::BillSetAside,
    EarmarkKind::FixedPayments,
    EarmarkKind::CardMoney,
    EarmarkKind::CardMoneyToMove,
    EarmarkKind::TappedNotSeen,
    EarmarkKind::EarlyPay,
    EarmarkKind::SavingsToMove,
    EarmarkKind::Dates,
    EarmarkKind::LeftToSpend,
    EarmarkKind::Locked,
];

prop_compose! {
    fn goals_in()(flags in prop::collection::vec((any::<bool>(), any::<bool>(), any::<bool>(), 1i64..6), 0..6)) -> Vec<GoalPlan> {
        let goals: Vec<GoalIn> = flags.iter().enumerate().map(|(i, (wants, buy, net, priority))| {
            let id = format!("g{i}");
            if *wants { want(&id, 1_000, 10, None) } else { GoalIn { to_buy: *buy, safety_net: *net, ..need(&id, 1_000, 10, None, *priority) } }
        }).collect();
        goal_plan(&goals, 0, date!(2026 - 12 - 21))
    }
}

prop_compose! {
    fn accounts_in(goals: Vec<GoalPlan>)(
        accts in prop::collection::vec((-5_000_000_000i64..20_000_000_000, prop::collection::vec((0usize..14, 0i64..5_000_000_000, 0usize..8), 0..10)), 1..4),
        goals in Just(goals),
    ) -> (Vec<AccountEarmarks>, Vec<GoalPlan>) {
        // Each goal's earmark sits in one account at most, as `earmarks()` places them.
        let mut placed = std::collections::HashSet::new();
        let accounts = accts.iter().enumerate().map(|(i, (balance, marks))| {
            let marks: Vec<(EarmarkKind, String, i64, Option<String>)> = marks.iter().filter_map(|(k, paise, g)| {
                let kind = KINDS[*k];
                if matches!(kind, EarmarkKind::NeedGoal | EarmarkKind::Envelope) {
                    let goal = goals.get(*g)?;
                    if !placed.insert(goal.id.clone()) { return None; }
                    let kind = if goal.bucket == crate::rules::money::input::GoalBucket::Needs { EarmarkKind::NeedGoal } else { EarmarkKind::Envelope };
                    return Some((kind, goal.name.clone(), *paise, Some(goal.id.clone())));
                }
                Some((kind, format!("{kind:?}"), *paise, None))
            }).collect();
            let refs: Vec<(EarmarkKind, &str, i64, Option<&str>)> = marks.iter().map(|(k, l, p, r)| (*k, l.as_str(), *p, r.as_deref())).collect();
            account(&format!("a{i}"), *balance, &refs)
        }).collect();
        (accounts, goals)
    }
}

fn input() -> impl Strategy<Value = (Vec<AccountEarmarks>, Vec<GoalPlan>)> {
    goals_in().prop_flat_map(accounts_in)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Funded money never exceeds the cash an account holds; every earmark is counted once; a line
    /// below one still awaiting money gets nothing; awaiting plus overdrawn is the account's gap.
    #[test]
    fn prop_funded_money_exists_once_and_in_order((accounts, goals) in input()) {
        let f = funding(&accounts, &goals);
        for (a, out) in accounts.iter().zip(&f.accounts) {
            let allocated: i64 = a.earmarks.iter().map(|m| m.paise).sum();
            prop_assert_eq!(out.lines.len(), a.earmarks.len(), "each earmark exactly once");
            prop_assert_eq!(out.allocated_paise, allocated, "nothing counted twice");
            prop_assert_eq!(out.lines.iter().map(|l| l.funded_paise).sum::<i64>(), out.funded_paise);
            prop_assert!(out.funded_paise <= a.balance_paise.max(0), "funded beyond the cash");
            prop_assert_eq!(out.funded_paise, allocated.min(a.balance_paise.max(0)), "no cash idle while a promise waits");
            prop_assert_eq!(out.awaiting_paise + out.overdrawn_paise, (allocated - a.balance_paise).max(0), "the gap, said once");
            prop_assert_eq!(out.available_paise, (a.balance_paise - allocated).max(0));
            prop_assert!(out.lines.windows(2).all(|w| w[0].tier <= w[1].tier), "tiers in order");
            let mut short = false;
            for l in &out.lines {
                prop_assert!(l.funded_paise >= 0 && l.funded_paise <= l.allocated_paise && l.awaiting_paise == l.allocated_paise - l.funded_paise);
                if short { prop_assert_eq!(l.funded_paise, 0, "{} funded below a line still short", &l.label); }
                short |= l.awaiting_paise > 0;
            }
        }
        // Goal by goal: never more than its own line, and never available when protected.
        for g in &f.goals {
            prop_assert!(g.funded_paise <= g.allocated_paise && g.awaiting_paise == g.allocated_paise - g.funded_paise);
            let available = if g.protected { 0 } else { g.funded_paise };
            prop_assert_eq!(g.available_paise, available);
        }
        let goal_funded: i64 = f.goals.iter().map(|g| g.funded_paise).sum();
        let lines_funded: i64 = f.accounts.iter().flat_map(|a| &a.lines).filter(|l| matches!(l.kind, EarmarkKind::NeedGoal | EarmarkKind::Envelope)).map(|l| l.funded_paise).sum();
        prop_assert_eq!(goal_funded, lines_funded);
    }
}

//! Property tests: whatever the accounts, goals, set-asides, card bills, questions and draws, every
//! account's earmarks plus free are exactly its balance, no earmark is below zero, and the plan
//! neither creates nor destroys a paisa across accounts.

use proptest::prelude::*;
use time::macros::date;
use time::Duration;

use super::calendar::Freq;
use super::input::*;
use super::cash::Outflows;
use super::earmarks::EarmarkKind;
use super::period::Period;
use super::plan;
use super::questions::{AnswerKind, AnswerPart};
use super::spending::spend_seen;
use super::test_fixtures::{acct, card, commitment, fixture};

const ROLES: [Role; 3] = [Role::Spending, Role::Reserve, Role::Other];

fn money() -> impl Strategy<Value = i64> {
    -2_000_000_000i64..20_000_000_000
}

fn amount() -> impl Strategy<Value = i64> {
    0i64..5_000_000_000
}

prop_compose! {
    fn account_in(n: usize)(i in Just(n), role in 0usize..3, locked in any::<bool>(), dates in prop::bool::weighted(0.15), balance in money()) -> AccountIn {
        AccountIn { dates_purpose: dates, ..acct(&format!("a{i}"), &format!("Account {i}"), balance, locked, ROLES[role]) }
    }
}

prop_compose! {
    fn goal_in(i: usize)(target in amount(), saved in amount(), place in 0usize..8, keep in any::<bool>(), want in any::<bool>(), priority in 1i64..5,
        draws in prop::collection::vec((amount(), 0i64..40, 0i64..1_000_000), 0..3),
        // Envelopes (Stage 3): a stored monthly amount or the date's pace, paused, money moved this
        // period, money taken back this period.
        by in prop::option::of(0i64..40), monthly in prop::option::of(0i64..2_000_000), skipped in any::<bool>(),
        moved in 0i64..2_000_000, taken in 0i64..1_000_000) -> GoalIn {
        GoalIn {
            saved,
            saved_before: if want { saved - moved + taken } else { saved },
            taken_back: if want { taken } else { 0 },
            by: by.map(|m| date!(2026 - 10 - 05) + Duration::days(m * 30)),
            monthly: want.then_some(monthly).flatten(),
            skipped: want && skipped,
            to_buy: false,
            keep,
            account_id: (place < 5).then(|| format!("a{place}")),
            draws: draws.into_iter().map(|(amount, back, refill)| GoalDraw { at: None, amount, on: date!(2026 - 10 - 05) - Duration::days(back), refill_monthly: refill }).collect(),
            ..GoalIn::new(&format!("g{i}"), &format!("Goal {i}"), target, priority, if want { GoalBucket::Wants } else { GoalBucket::Needs })
        }
    }
}

prop_compose! {
    fn card_in(i: usize)(due in amount(), due_cov in 0u32..=100, next in amount(), next_cov in 0u32..=100, pay in 0usize..6) -> CardIn {
        CardIn {
            card_id: format!("c{i}"),
            due_now: due,
            due_covered: due * i64::from(due_cov) / 100,
            next_bill_est: next,
            next_covered: next * i64::from(next_cov) / 100,
            pay_from: (pay < 5).then(|| format!("a{pay}")),
            ..card(&format!("c{i}"), "Card", 0)
        }
    }
}

prop_compose! {
    pub(crate) fn input()(
        accounts in (1usize..6).prop_flat_map(|n| (0..n).map(account_in).collect::<Vec<_>>()),
        goals in (0usize..5).prop_flat_map(|n| (0..n).map(goal_in).collect::<Vec<_>>()),
        cards in (0usize..3).prop_flat_map(|n| (0..n).map(card_in).collect::<Vec<_>>()),
        bills in prop::collection::vec((amount(), 1u8..29, 1u8..13, 0usize..5, amount()), 0..4),
        questions in prop::collection::vec((amount(), 0u32..=100, 0i64..30, 0usize..5), 0..4),
        archived in (0usize..3).prop_flat_map(|n| (0..n).map(|k| goal_in(10 + k)).collect::<Vec<_>>()),
        answered in prop::collection::vec((0usize..4, 0usize..3, 1i64..=100), 0..4),
        moved in amount(),
        floor in prop::option::of(amount()),
        // Take backs: (goal, amount, 0 not moved / 1 moved today / 2 moved last period, left in savings).
        take_backs in prop::collection::vec((0usize..6, amount(), 0u8..3, prop::bool::weighted(0.2)), 0..4),
        shape in 0u8..3,
    ) -> PlanInput {
        let mut i = fixture();
        i.accounts = accounts;
        match shape {
            // No roles at all: every open account is one spending pool.
            1 => i.accounts.iter_mut().for_each(|a| a.role = Role::Other),
            // Two open spending accounts (and a reserve when there is room).
            2 => {
                for (n, a) in i.accounts.iter_mut().enumerate() {
                    if n < 2 {
                        (a.role, a.locked) = (Role::Spending, false);
                    } else if n == 2 {
                        (a.role, a.locked) = (Role::Reserve, false);
                    }
                }
            }
            _ => {}
        }
        i.goals = goals;
        i.cards = cards;
        i.allocation = AllocationState { moved, skipped: 0, moves: Vec::new() };
        i.settings.savings_floor = floor;
        for (n, (paise, day, month, account, ahead)) in bills.into_iter().enumerate() {
            let id = format!("b{n}");
            let mut c = CommitmentIn { id: id.clone(), amount: paise, ..commitment(&id, 0, day, Some(&format!("a{account}")), Bucket::Needs) };
            if n % 2 == 0 {
                c.freq = Freq::Yearly;
                c.due_month = Some(month);
            }
            i.commitments.push(c);
            i.bill_set_asides.push(BillSetAside { commitment_id: id, due: date!(2027 - 01 - 01) + Duration::days(i64::from(day)), amount: ahead });
        }
        for (n, (amount, answered, back, account)) in questions.into_iter().enumerate() {
            i.questions.push(QuestionIn {
                txn_id: format!("q{n}"),
                account_id: format!("a{account}"),
                merchant: None,
                on: date!(2026 - 10 - 05) - Duration::days(back),
                amount,
                answered: amount * i64::from(answered) / 100,
                uncovered: 0,
                myself: 0,
                myself_gap: 0,
            });
        }
        // Goals put away that answers given earlier still draw on (S2-R31): each answer is part a
        // need on one of them, the rest invested.
        for (n, (g, amount, moved, left)) in take_backs.into_iter().enumerate() {
            let on = date!(2026 - 10 - 05);
            i.take_backs.push(TakeBackIn {
                id: format!("tb{n}"),
                // g5 names no goal: an envelope since put away, or a treat.
                goal_id: (g < 5).then(|| format!("g{g}")),
                reason: if g == 5 { TakeBackReason::Treat } else { TakeBackReason::TakeBack },
                amount,
                on,
                to_spending: !left,
                moved_on: match moved {
                    0 => None,
                    1 => Some(on),
                    _ => Some(on - Duration::days(20)),
                },
            });
        }
        i.archived_goals = archived.into_iter().map(|g| GoalIn { bucket: GoalBucket::Needs, draws: Vec::new(), ..g }).collect();
        for (q, g, pct) in answered {
            let (Some(question), Some(goal)) = (i.questions.get_mut(q), i.archived_goals.get_mut(g)) else { continue };
            if question.amount <= 0 || i.answers.iter().any(|a| a.txn_id == question.txn_id) {
                continue;
            }
            question.answered = 0;
            // Kept where the money left, mostly, so the answer can draw on it.
            if pct % 4 != 0 {
                goal.account_id = Some(question.account_id.clone());
            }
            let need = (question.amount * pct / 100).max(1);
            let mut parts = vec![AnswerPart { kind: AnswerKind::Need, amount_paise: need, goal_id: Some(goal.id.clone()), commitment_id: None }];
            if question.amount > need {
                parts.push(AnswerPart { kind: AnswerKind::Invested, amount_paise: question.amount - need, goal_id: None, commitment_id: None });
            }
            i.answers.push(AnswerIn { txn_id: question.txn_id.clone(), parts });
        }
        i
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_earmarks_sum_to_balance(i in input()) {
        let p = plan(&i);
        prop_assert_eq!(p.accounts.len(), i.accounts.len());
        for a in &p.accounts {
            let marked: i128 = a.earmarks.iter().map(|m| i128::from(m.paise)).sum();
            prop_assert_eq!(marked + i128::from(a.free.paise), i128::from(a.balance_paise), "{}", &a.name);
            prop_assert!(a.earmarks.iter().all(|m| m.paise >= 0), "{:?}", &a.earmarks);
            prop_assert!(a.free.how.sums());
        }
        prop_assert!(p.safe_to_spend.how.sums() && p.safe_to_spend.how.result_paise == p.safe_to_spend.paise);
        prop_assert!(p.safe_to_spend.paise >= 0);
        // O-1: money in hand is what is free plus what is held, less how far it is short.
        let h = &p.in_hand;
        let held: i128 = h.held.iter().map(|x| i128::from(x.paise)).sum();
        prop_assert_eq!(i128::from(h.in_hand_paise) + i128::from(h.short_paise), held + i128::from(h.free_paise));
        prop_assert_eq!(h.free_paise, p.safe_to_spend.paise);
        prop_assert!(h.held.iter().all(|x| x.paise > 0) && h.short_paise >= 0, "{:?}", h);
        prop_assert!(p.fixed.iter().all(|f| f.left_paise >= 0 && f.paid_paise >= 0 && f.left_paise <= f.amount_paise));
    }

    /// The four pots (Stage 5): Myself is never below zero, nothing is held back below zero, and
    /// Needs never has more left than it was given.
    #[test]
    fn prop_pots_hold(i in input()) {
        let p = plan(&i);
        let pots = &p.pots;
        prop_assert!(pots.myself.left_paise >= 0 && pots.myself.left_paise == p.safe_to_spend.paise);
        prop_assert!(pots.myself.held_back_paise >= 0);
        prop_assert!(pots.dates.iter().all(|d| d.held_back_paise >= 0), "{:?}", pots.dates);
        prop_assert!(pots.needs.left_paise <= pots.needs.of_paise, "{:?}", pots.needs);
        let s = &pots.savings;
        prop_assert_eq!(s.refill.is_empty(), s.back_on_track_by.is_none());
        prop_assert!(s.refill.iter().all(|r| r.paise >= 0) && s.refill.iter().map(|r| r.paise).sum::<i64>() <= s.dipped_paise);
        prop_assert!(!p.month_line.is_empty());
        prop_assert!(s.no_refill_paise <= s.dipped_paise);
        // Never "On track" while Myself is ₹0 or over a dip (S5-T3).
        if pots.myself.left_paise <= 0 || s.dipped_paise > 0 {
            prop_assert!(!p.month_line.starts_with("On track"), "{}", p.month_line);
        }
    }

    /// Funding (ruling 2026-12-21-funded-money): every account's funded money exists and is not
    /// promised twice, its awaiting money is exactly the gap the earmarks show, Today's savings gap
    /// is the reserve's, and every forecast says what its outlook says.
    #[test]
    fn prop_funding_agrees_with_the_earmarks(i in input()) {
        use super::funding::GoalOutlook;
        let p = plan(&i);
        prop_assert_eq!(p.funding.accounts.len(), p.accounts.len());
        for (a, f) in p.accounts.iter().zip(&p.funding.accounts) {
            prop_assert_eq!(&a.account_id, &f.account_id);
            prop_assert_eq!(f.allocated_paise, a.promised_paise, "every earmark once");
            prop_assert!(f.funded_paise >= 0 && f.funded_paise <= a.balance_paise.max(0), "funded beyond the cash in {}", &a.name);
            prop_assert_eq!(f.awaiting_paise.saturating_add(f.overdrawn_paise), a.gap.as_ref().map_or(0, |g| g.paise), "{}", &a.name);
            prop_assert_eq!(f.available_paise, a.free.paise.max(0));
        }
        let reserve = p.pots.savings.account_id.as_deref().and_then(|id| p.funding.accounts.iter().find(|f| f.account_id == id));
        prop_assert_eq!(p.pots.savings.gap_paise, reserve.map_or(0, |f| f.awaiting_paise.saturating_add(f.overdrawn_paise)));
        for (g, f) in p.budget.goals.iter().zip(&p.funding.goals) {
            prop_assert_eq!(&g.id, &f.goal_id);
            prop_assert!(f.allocated_paise <= g.saved_paise.max(0) && f.funded_paise <= f.allocated_paise);
            let fc = &f.forecast;
            let done = g.target_paise > 0 && f.funded_paise >= g.target_paise;
            prop_assert_eq!(fc.outlook == GoalOutlook::Done, done);
            prop_assert!(!g.ready || done);
            if g.target_paise > 0 {
                prop_assert_eq!(g.status == super::goals::GoalStatus::Done, done);
            }
            if let Some(e) = p.wants.envelopes.iter().find(|e| e.id == g.id) {
                prop_assert_eq!(e.funded_paise, f.funded_paise);
                prop_assert_eq!(e.status == super::envelopes::EnvelopeStatus::Ready, done);
            }
            prop_assert_eq!(fc.funded_by.is_some(), matches!(fc.outlook, GoalOutlook::OnTime | GoalOutlook::Late | GoalOutlook::Open));
            if let (Some(by), Some(dl)) = (fc.funded_by, fc.deadline) {
                let (by, dl) = (super::calendar::month_index(by), super::calendar::month_index(dl));
                prop_assert_eq!(fc.outlook == GoalOutlook::Late, by > dl);
            }
            prop_assert!(!fc.text.is_empty());
        }
        for r in &p.funding.recovery {
            let f = p.funding.accounts.iter().find(|f| f.account_id == r.account_id).expect("its account");
            prop_assert_eq!(r.transfer_paise, f.awaiting_paise.saturating_add(f.overdrawn_paise));
            prop_assert!(r.transfer_paise > 0 && r.reduce.iter().map(|x| x.paise).sum::<i64>() <= f.awaiting_paise);
        }
    }

    /// "Where your money is" (ruling 2026-12-22-left-to-spend): every rupee in the accounts once,
    /// what is yours in it is Safe to spend itself, and the shortage is the accounts' gaps.
    #[test]
    fn prop_standing_counts_every_rupee_once(i in input()) {
        use super::standing::StandingKind;
        let p = plan(&i);
        let s = &p.standing;
        prop_assert_eq!(s.parts.iter().map(|x| i128::from(x.paise)).sum::<i128>(), i128::from(s.have_paise), "{:?}", s);
        prop_assert_eq!(i128::from(s.have_paise), i.accounts.iter().map(|a| i128::from(a.balance.max(0))).sum::<i128>());
        prop_assert!(s.parts.iter().all(|x| x.paise > 0 || x.kind == StandingKind::Spend));
        prop_assert_eq!(s.parts.iter().filter(|x| x.kind == StandingKind::Spend).map(|x| x.paise).collect::<Vec<_>>(), vec![p.safe_to_spend.paise]);
        prop_assert_eq!(i128::from(s.short_paise), p.accounts.iter().filter_map(|a| a.gap.as_ref()).map(|g| i128::from(g.paise)).sum::<i128>());
        prop_assert_eq!(s.short_text.is_empty(), s.short_paise == 0);
        // Never says bills are covered while one is not.
        if s.short_text.contains("are covered") {
            use super::funding::FundingTier;
            prop_assert!(p.funding.accounts.iter().all(|a| a.overdrawn_paise == 0 && a.lines.iter().all(|l| l.awaiting_paise == 0 || l.tier > FundingTier::Committed)));
        }
    }

    /// What the earmarks must add up to, worked out without looking at any free figure.
    #[test]
    fn prop_earmarks_hold_what_the_plan_promises(i in input()) {
        let p = plan(&i);
        let sum = |kinds: &[EarmarkKind]| -> i128 {
            p.accounts.iter().flat_map(|a| &a.earmarks).filter(|m| kinds.contains(&m.kind)).map(|m| i128::from(m.paise)).sum()
        };
        let open = |a: &&AccountIn| !a.locked;
        let spending: Vec<&AccountIn> = i.accounts.iter().filter(open).filter(|a| a.role == Role::Spending).collect();
        let pool: Vec<&AccountIn> = if spending.is_empty() { i.accounts.iter().filter(open).filter(|a| a.role == Role::Other).collect() } else { spending };
        let have_reserve = i.accounts.iter().any(|a| !a.locked && a.role == Role::Reserve);

        prop_assert_eq!(sum(&[EarmarkKind::LeftToSpend]), i128::from(p.safe_to_spend.paise));

        // An envelope sits in the reserve, else the spending pool (E1); a need where it is kept.
        let unlocked = i.accounts.iter().any(|a| !a.locked);
        let placed = |g: &GoalIn| unlocked || (g.bucket == GoalBucket::Needs && g.account_id.as_deref().is_some_and(|id| i.accounts.iter().any(|a| a.id == id)));
        let mut ids: Vec<&str> = i.goals.iter().map(|g| g.id.as_str()).collect();
        ids.sort();
        let mut planned: Vec<&str> = p.budget.goals.iter().map(|g| g.id.as_str()).collect();
        planned.sort();
        prop_assert_eq!(ids, planned);
        let saved_by_id: i128 = p.budget.goals.iter().filter(|g| i.goals.iter().any(|x| x.id == g.id && placed(x))).map(|g| i128::from(g.saved_paise.max(0))).sum();
        prop_assert_eq!(sum(&[EarmarkKind::NeedGoal, EarmarkKind::Envelope]), saved_by_id);
        // Every take back still to move back waits in the reserve, whole (a promise, never cut):
        // an envelope's, and a treat's (Stage 4).
        let to_move: i128 = i.take_backs.iter().filter(|t| (t.goal_id.is_some() || t.reason == TakeBackReason::Treat) && t.to_spending && t.moved_on.is_none()).map(|t| i128::from(t.amount.max(0))).sum();
        prop_assert_eq!(sum(&[EarmarkKind::ToMoveBack]), if have_reserve { to_move } else { 0 });
        // The wants lines add up (no skipped need, no floor at ₹0 in the way).
        let w = &p.wants;
        prop_assert!(w.personal.how.sums());
        if p.budget.skipped_paise == 0 && !w.personal.how.terms.iter().any(|t| t.label == "Not below ₹0") {
            prop_assert_eq!(
                i128::from(w.allowance_paise) + i128::from(w.back_paise) + i128::from(p.budget.treat_back_paise),
                i128::from(w.dates_paise) + i128::from(w.envelopes_paise) + i128::from(w.wants_listed_paise) + i128::from(w.personal.paise)
            );
        }

        if !pool.is_empty() {
            let period = Period::of(i.today, &i.incomes);
            let accts = Accounts::of(&i.accounts);
            let out = Outflows::of(&i, &accts, &period, &spend_seen(&i, period.start, i.today));
            prop_assert_eq!(sum(&[EarmarkKind::FixedPayments]), i128::from(out.from_spending) + i128::from(out.from_reserve));
            if have_reserve {
                let bills: i128 = i.cards.iter().map(|c| i128::from(c.due_now.max(0)) + i128::from(c.next_bill_est.max(0))).sum();
                prop_assert_eq!(sum(&[EarmarkKind::CardMoney, EarmarkKind::CardMoneyToMove]), bills);
            }
            let pool_free: i128 = p.accounts.iter().filter(|a| pool.iter().any(|x| x.id == a.account_id)).map(|a| i128::from(a.free.paise)).sum();
            prop_assert_eq!(pool_free, i128::from(p.cash.free) - i128::from(p.cash.for_dates) - i128::from(p.safe_to_spend.paise));
        }
        for a in &p.accounts {
            if let Some(gap) = &a.gap {
                prop_assert!(gap.causes.iter().map(|c| c.took_paise).sum::<i64>() <= gap.paise);
            }
        }
    }

    /// Ruling 2026-12-22-left-to-spend: spend every paisa of it and nothing promised is touched.
    #[test]
    fn prop_spending_all_that_is_left_breaks_nothing(i in input()) {
        let p = plan(&i);
        prop_assert!(p.safe_to_spend.paise >= 0);
        if p.safe_to_spend.paise > 0 {
            prop_assert_eq!((p.cash.alloc_unfunded, p.in_hand.short_paise), (0, 0), "savings and what is held come first");
        }
        let mut spent = i.clone();
        for a in &p.accounts {
            let mine: i64 = a.earmarks.iter().filter(|m| m.kind == EarmarkKind::LeftToSpend).map(|m| m.paise).sum();
            spent.accounts.iter_mut().find(|x| x.id == a.account_id).unwrap().balance -= mine;
        }
        let q = plan(&spent);
        prop_assert_eq!(q.in_hand.short_paise, p.in_hand.short_paise);
        prop_assert_eq!((q.cash.alloc_to_move, q.cash.for_dates), (p.cash.alloc_to_move, p.cash.for_dates));
        for (a, b) in p.funding.goals.iter().zip(&q.funding.goals) {
            prop_assert_eq!(a.funded_paise, b.funded_paise, "{}", a.name);
        }
        let awaiting = |p: &super::Plan| p.funding.accounts.iter().map(|a| i128::from(a.gap_paise())).sum::<i128>();
        prop_assert_eq!(awaiting(&q), awaiting(&p));
    }

    /// Making the month's move (or the part there is cash for) leaves what is left as it was.
    #[test]
    fn prop_the_months_move_leaves_what_is_left(i in input()) {
        let p = plan(&i);
        let accts = Accounts::of(&i.accounts);
        let (true, Some(to)) = (p.cash.alloc_to_move > 0, accts.reserve.first().map(|a| a.id.clone())) else { return Ok(()) };
        let mut after = i.clone();
        for a in &p.accounts {
            let out: i64 = a.earmarks.iter().filter(|m| m.kind == EarmarkKind::SavingsToMove).map(|m| m.paise).sum();
            after.accounts.iter_mut().find(|x| x.id == a.account_id).unwrap().balance -= out;
        }
        after.accounts.iter_mut().find(|x| x.id == to).unwrap().balance += p.cash.alloc_to_move;
        after.allocation.moved += p.cash.alloc_to_move;
        prop_assert_eq!(plan(&after).safe_to_spend.paise, p.safe_to_spend.paise);
    }

    #[test]
    fn prop_total_is_conserved(i in input()) {
        let p = plan(&i);
        let balances: i128 = i.accounts.iter().map(|a| i128::from(a.balance)).sum();
        let held: i128 = p.accounts.iter().map(|a| a.earmarks.iter().map(|m| i128::from(m.paise)).sum::<i128>() + i128::from(a.free.paise)).sum();
        prop_assert_eq!(balances, held);
    }
}

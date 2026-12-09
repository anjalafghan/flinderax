//! The month in order: where every rupee of the pay goes, step by step, and whether each step has
//! happened yet. Save (the move to the reserve), invest (SIP, RDs), needs, wants, dates, then what is
//! left to spend. Each step says its amount and its state, so the order is something you can check
//! off rather than remember.
//!
//! Pure: the planner's own figures in, the steps out.

use serde::Serialize;
use time::Date;

use super::{commitment_dates, format_inr, short_date, Accounts, Bucket, Budget, Cash, CommitmentIn, PlanInput, Period};

/// One step of the month.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Step {
    /// `save` | `invest` | `needs` | `wants` | `dates` | `cards` | `spend`
    pub key: &'static str,
    pub title: &'static str,
    pub amount_paise: i64,
    /// `done` (it has happened), `todo` (still to do, not late), `late` (its day has passed and the
    /// bank has not shown it), `ok` (a pot with money left), `over` (a pot spent past its budget).
    pub status: &'static str,
    pub detail: String,
}

/// The Dates part this month: your share of the Dates budget plus the partner's spending money,
/// what has gone on dates, and what is left. Planned dates are said, not taken off.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct DatesPot {
    pub budget_paise: i64,
    pub partner_paise: i64,
    pub your_budget_paise: i64,
    pub spent_paise: i64,
    pub planned_paise: i64,
    pub left_paise: i64,
}

pub(super) fn dates_pot(input: &PlanInput) -> Option<DatesPot> {
    let d = input.dates?;
    let (yours, all) = super::dates_allowance(input)?;
    let planned: i64 = input.planned_dates.iter().filter(|p| p.date >= input.today).map(|p| p.amount.max(0)).sum();
    Some(DatesPot {
        budget_paise: all,
        partner_paise: all - yours,
        your_budget_paise: yours,
        spent_paise: d.spent,
        planned_paise: planned,
        left_paise: all - d.spent,
    })
}

/// The fixed payments of one bucket that leave the spending account this period, with whether each
/// has been seen paid and, for one paid in bits through the month, what is paid so far.
fn from_spending<'a>(input: &'a PlanInput, accts: &Accounts, period: &Period, bucket: Bucket) -> Vec<(&'a CommitmentIn, Date, bool, Option<i64>)> {
    input
        .commitments
        .iter()
        .filter(|c| c.bucket == bucket && !accts.paid_from_reserve(c) && c.account_id.is_some())
        .flat_map(|c| {
            let paid = input.paid_commitments.contains(&c.id);
            let spread = input.spread_paid(c);
            commitment_dates(c, period.start, period.payday1).into_iter().map(move |d| (c, d, paid, spread))
        })
        .collect()
}

fn bills_step(key: &'static str, title: &'static str, rows: &[(&CommitmentIn, Date, bool, Option<i64>)], today: Date, extra: Option<String>) -> Option<Step> {
    if rows.is_empty() && extra.is_none() {
        return None;
    }
    let amount = rows.iter().map(|(c, ..)| c.amount).sum();
    // One paid in bits through the month is never late: it is under way until the period ends.
    let status = if rows.iter().all(|(_, _, paid, _)| *paid) {
        "done"
    } else if rows.iter().any(|(_, d, paid, spread)| !paid && spread.is_none() && *d < today) {
        "late"
    } else {
        "todo"
    };
    let mut parts: Vec<String> = rows
        .iter()
        .map(|(c, d, paid, spread)| match (paid, spread) {
            (true, _) => format!("{} {} paid", c.label, format_inr(c.amount)),
            (false, Some(so_far)) => format!("{} {} of {} so far", c.label, format_inr(*so_far), format_inr(c.amount)),
            (false, None) => format!("{} {} due {}", c.label, format_inr(c.amount), short_date(*d)),
        })
        .collect();
    parts.extend(extra);
    Some(Step { key, title, amount_paise: amount, status: if rows.is_empty() { "done" } else { status }, detail: parts.join(" · ") })
}

/// The card bills: what the cards owe (the bill due and the one building up), what is already in
/// the reserve for them, and what to move. Card spends lower Safe to Spend the day the bank's SMS
/// arrives; this step is the other half, moving that money to where the bill is paid from.
fn cards_step(input: &PlanInput, accts: &Accounts) -> Option<Step> {
    if !accts.have_reserve() || input.cards.is_empty() {
        return None;
    }
    let owed: i64 = input.cards.iter().map(|c| c.due_now.max(0) + c.next_bill_est.max(0)).sum();
    let covered: i64 = input
        .cards
        .iter()
        .map(|c| c.due_covered.clamp(0, c.due_now.max(0)) + c.next_covered.clamp(0, c.next_bill_est.max(0)))
        .sum();
    let to_move = (owed - covered).max(0);
    let late = input.cards.iter().any(|c| c.due_now > c.due_covered && c.due_date.is_some_and(|d| d <= input.today));
    let rn = accts.reserve.first().map_or("the reserve", |a| a.name.as_str());
    let spent: i64 = input.cards.iter().filter_map(|c| c.spent_this_period).sum();
    let spent_note = if spent > 0 { format!(" ({} spent on them this pay period)", format_inr(spent)) } else { String::new() };
    Some(Step {
        key: "cards",
        title: "Card bills",
        amount_paise: owed,
        status: if to_move == 0 { "done" } else if late { "late" } else { "todo" },
        detail: if to_move == 0 {
            format!("{} owed on the cards{spent_note}, all of it already in {rn}", format_inr(owed))
        } else {
            format!("{} owed on the cards{spent_note}; {} already in {rn}, move {} more", format_inr(owed), format_inr(covered), format_inr(to_move))
        },
    })
}

pub(super) fn steps(input: &PlanInput, period: &Period, accts: &Accounts, budget: &Budget, cash: &Cash, pot: Option<&DatesPot>) -> Vec<Step> {
    let today = input.today;
    let mut out = Vec::new();

    if accts.have_reserve() && budget.allocation_paise > 0 {
        let moved = input.allocation.moved + input.allocation.skipped;
        let left = (budget.allocation_paise - moved).max(0);
        let rn = accts.reserve.first().map_or("the reserve", |a| a.name.as_str());
        out.push(Step {
            key: "save",
            title: "Save",
            amount_paise: budget.allocation_paise,
            status: if left > 0 {
                "todo"
            } else if input.allocation.skipped > 0 {
                "late"
            } else {
                "done"
            },
            detail: if left == 0 && input.allocation.skipped > 0 {
                format!(
                    "{} moved to {rn}, {} skipped: Joy plans to make it up over the next months",
                    format_inr(input.allocation.moved),
                    format_inr(input.allocation.skipped)
                )
            } else if left == 0 {
                format!("Moved to {rn}: {}", super::allocation_parts(budget))
            } else {
                format!("{} still to move to {rn} ({})", format_inr(left), super::allocation_parts(budget))
            },
        });
    }
    out.extend(bills_step("invest", "Invest", &from_spending(input, accts, period, Bucket::Savings), today, None));
    out.extend(bills_step("dates_saved", "Saved for dates", &from_spending(input, accts, period, Bucket::Dates), today, None));
    out.extend(bills_step("needs", "Needs", &from_spending(input, accts, period, Bucket::Needs), today, None));
    let set_aside = (budget.wants_set_aside_paise > 0).then(|| format!("{} set aside for yearly wants with the move", format_inr(budget.wants_set_aside_paise)));
    out.extend(bills_step("wants", "Wants", &from_spending(input, accts, period, Bucket::Wants), today, set_aside));
    if let Some(p) = pot {
        out.push(Step {
            key: "dates",
            title: "Dates",
            amount_paise: p.budget_paise,
            status: if p.left_paise >= 0 { "ok" } else { "over" },
            detail: if p.planned_paise > p.left_paise && p.left_paise >= 0 {
                // Plans are said, never taken off: say plainly when they won't fit.
                format!(
                    "{} left of {}, but {} is planned: {} more than is left",
                    format_inr(p.left_paise),
                    format_inr(p.budget_paise),
                    format_inr(p.planned_paise),
                    format_inr(p.planned_paise - p.left_paise)
                )
            } else if p.left_paise >= 0 {
                format!("{} left of {} ({} spent, {} of it planned)", format_inr(p.left_paise), format_inr(p.budget_paise), format_inr(p.spent_paise), format_inr(p.planned_paise))
            } else {
                format!("{} over {} ({} spent, {} planned)", format_inr(-p.left_paise), format_inr(p.budget_paise), format_inr(p.spent_paise), format_inr(p.planned_paise))
            },
        });
    }
    out.extend(cards_step(input, accts));
    out.push(Step {
        key: "spend",
        title: "Spend",
        amount_paise: cash.safe,
        status: if cash.safe > 0 { "ok" } else { "over" },
        detail: format!("Safe to spend until {}", short_date(period.payday1)),
    });
    out
}

#[cfg(test)]
mod tests {
    use crate::planner::*;
    use crate::planner::goals;
    use time::macros::date;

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
        }
    }

    fn input() -> PlanInput {
        let today = date!(2026 - 12 - 06);
        PlanInput {
            bill_set_asides: Vec::new(),
            spread: Vec::new(),
            today,
            accounts: vec![
                AccountIn { id: "hdfc".into(), name: "HDFC".into(), balance: 4_509_922, locked: false, role: Role::Spending, updated: Some(today) },
                AccountIn { id: "kotak".into(), name: "Kotak".into(), balance: 5_478_409, locked: false, role: Role::Reserve, updated: Some(today) },
            ],
            incomes: vec![IncomeIn { label: "Salary".into(), amount: 7_485_900, day: 30, account_id: Some("hdfc".into()) }],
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
            bank_spent: 0,
            partner: PartnerIn::default(),
            paid_commitments: vec!["house".into()],
            dates: Some(DatesIn { budget: 1_800_000, partner_covers: 600_000, spent: 63_000 }),
        }
    }

    #[test]
    fn the_month_reads_in_order_with_what_has_happened() {
        let s = compute(&input());
        let keys: Vec<&str> = s.order.iter().map(|st| st.key).collect();
        assert_eq!(keys, ["save", "invest", "needs", "wants", "dates", "spend"]);
        let by = |k: &str| s.order.iter().find(|st| st.key == k).unwrap();
        assert_eq!(by("needs").status, "done", "{}", by("needs").detail);
        assert_eq!(by("invest").status, "todo", "the SIP is due on the 10th: {}", by("invest").detail);
        assert_eq!(by("wants").status, "late", "the donation was due on the 1st and was not seen: {}", by("wants").detail);
        assert_eq!(by("dates").status, "ok");
        assert!(by("dates").detail.starts_with("₹11,370 left of ₹12,000"), "{}", by("dates").detail);
        let pot = s.dates_pot.expect("a dates pot");
        assert_eq!((pot.your_budget_paise, pot.planned_paise, pot.left_paise), (1_200_000, 700_000, 1_137_000));
    }

    #[test]
    fn a_donation_paid_in_bits_is_under_way_and_what_is_left_is_held_back() {
        let mut i = input();
        let before = free(&compute(&i));
        // ₹375 of the ₹1,000 donation paid so far, by small autopays.
        i.spread = vec![SpreadPaid { commitment_id: "don".into(), paid: 37_500 }];
        let s = compute(&i);
        let wants = s.order.iter().find(|st| st.key == "wants").unwrap();
        assert_eq!(wants.status, "todo", "never late while it is being paid: {}", wants.detail);
        assert!(wants.detail.contains("donation ₹375 of ₹1,000 so far"), "{}", wants.detail);
        // The ₹625 still to go is kept in HDFC, though its day (the 1st) has passed.
        assert_eq!(free(&s), before - 62_500);
        i.spread[0].paid = 100_000;
        i.paid_commitments.push("don".into());
        let s = compute(&i);
        assert_eq!(s.order.iter().find(|st| st.key == "wants").unwrap().status, "done");
        assert_eq!(free(&s), before);
    }

    #[test]
    fn dates_planned_beyond_what_is_left_are_said_plainly() {
        let mut i = input();
        i.planned_dates[0].amount = 3_090_000; // Goa at what the jar says it costs
        let s = compute(&i);
        let dates = s.order.iter().find(|st| st.key == "dates").unwrap();
        assert!(dates.detail.contains("is planned:") && dates.detail.contains("more than is left"), "{}", dates.detail);
    }

    fn free(s: &Summary) -> i64 {
        s.breakdown.iter().find(|l| l.label.starts_with("Free in")).expect("a free line").amount_paise
    }

    #[test]
    fn personal_and_dates_are_kept_apart_and_plans_are_only_said() {
        let mut i = input();
        i.bank_spent = 163_000; // ₹630 of it on dates
        let s = compute(&i);
        let sp = &s.spending;
        // ₹22,200 allowance less your ₹12,000 share of Dates.
        assert_eq!(sp.personal_allowance_paise, 1_020_000);
        // Personal: less the ₹1,000 donation and the ₹1,000 not spent on dates; date spending counts only against Dates.
        assert_eq!(sp.personal_left_paise, 1_020_000 - 100_000 - 100_000);
        let d = sp.dates.expect("a dates part");
        assert_eq!((d.allowance_paise, d.spent_paise, d.left_paise), (1_200_000, 63_000, 1_137_000));
        assert_eq!(sp.left_paise, sp.personal_left_paise + d.left_paise);
        // Safe to spend is the personal part only; what is left for Dates is kept apart.
        assert_eq!(s.safe_to_spend_paise, (free(&s).max(0) - d.left_paise).max(0).min(sp.personal_left_paise));
        assert_eq!(s.safe_to_spend_paise, sp.personal_left_paise);
        // The planned weekend is said, never taken off.
        assert_eq!(s.planned.total_paise, 700_000);
        assert_eq!(s.planned.items[0].label, "Weekend");
        assert!(s.breakdown.iter().all(|l| l.label != "Kept for dates this month" && l.label != "Held back for planned dates"));
        let mut none = i.clone();
        none.planned_dates.clear();
        assert_eq!(compute(&none).safe_to_spend_paise, s.safe_to_spend_paise);
    }

    #[test]
    fn the_partners_spending_money_joins_dates_not_personal() {
        let mut i = input();
        i.partner = PartnerIn { amount: 600_000 };
        i.commitments.push(CommitmentIn {
            id: "rd".into(),
            label: "RD for trips".into(),
            amount: 200_000,
            day: 1,
            account_id: None,
            active: true,
            bucket: Bucket::Dates,
            freq: Freq::Monthly,
            due_month: None,
            to_account_id: Some("rd".into()),
            start_month: None,
            end_month: None,
            waiting_from: None,
        });
        let s = compute(&i);
        assert_eq!(s.spending.personal_allowance_paise, 1_020_000);
        i.dates = Some(DatesIn { budget: 1_600_000, partner_covers: 400_000, spent: 63_000 });
        let s = compute(&i);
        assert_eq!(s.spending.personal_allowance_paise, 1_020_000);
        assert_eq!(s.spending.dates.expect("dates").allowance_paise, 1_600_000, "₹12,000 + ₹6,000, less ₹2,000 to the RD");
    }

    #[test]
    fn dates_going_over_never_eats_personal() {
        let mut i = input();
        i.bank_spent = 1_300_000;
        i.dates = Some(DatesIn { budget: 1_800_000, partner_covers: 600_000, spent: 1_300_000 });
        let s = compute(&i);
        let d = s.spending.dates.unwrap();
        assert_eq!(d.left_paise, -100_000);
        assert_eq!(s.spending.personal_left_paise, 1_020_000 - 100_000);
        assert_eq!(s.spending.left_paise, s.spending.personal_left_paise);
        assert_eq!(s.spending.overspend_paise, 100_000);
        assert_eq!(s.order.iter().find(|st| st.key == "dates").unwrap().status, "over");
    }

    fn goal(id: &str, rupees: i64, by: Option<time::Date>, bucket: goals::GoalBucket) -> goals::GoalIn {
        goals::GoalIn { id: id.into(), name: id.into(), target: rupees * 100, saved: 0, saved_before: 0, by, priority: 1, bucket, to_buy: true, skipped: false, keep: false }
    }

    #[test]
    fn goals_ride_the_one_move_needs_from_savings_wants_from_personal() {
        let plain = compute(&input());
        let mut i = input();
        i.goals = vec![
            goal("Emergency fund", 100_000, None, goals::GoalBucket::Needs),
            goal("Shoes", 5_000, Some(date!(2027 - 04 - 30)), goals::GoalBucket::Wants),
        ];
        let s = compute(&i);
        let b = &s.budget;
        // The need takes all of the savings after the SIP; plain savings are nothing this month.
        assert_eq!(b.needs_goals_paise, plain.budget.rest_savings_paise);
        assert_eq!(b.plain_savings_paise, 0);
        // The want: ₹5,000 over five months, out of personal money and into the move.
        assert_eq!(b.wants_goals_paise, 100_000);
        assert_eq!(b.allocation_paise, plain.budget.allocation_paise + 100_000);
        assert_eq!(s.spending.personal_allowance_paise, plain.spending.personal_allowance_paise - 100_000);
        let save = s.order.iter().find(|st| st.key == "save").unwrap();
        assert!(save.detail.contains("Emergency fund ₹") && save.detail.ends_with("Shoes ₹1,000)"), "{}", save.detail);
        assert!(!save.detail.contains("savings ₹"), "no plain savings while the fund fills: {}", save.detail);
    }

    #[test]
    fn a_skipped_move_is_not_called_moved() {
        let mut i = input();
        let plan = compute(&i).budget.allocation_paise;
        i.allocation = AllocationState { moved: 0, skipped: plan };
        let s = compute(&i);
        let save = s.order.iter().find(|st| st.key == "save").unwrap();
        assert_eq!(save.status, "late");
        assert!(save.detail.contains("skipped") && !save.detail.starts_with("Moved"), "{}", save.detail);
    }

    fn card(due_now: i64, due_covered: i64, next: i64, next_covered: i64) -> CardIn {
        CardIn {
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
            spent_this_period: Some(next),
            tracked_since: Some(date!(2026 - 11 - 30)),
        }
    }

    #[test]
    fn card_bills_say_what_is_owed_what_is_in_the_reserve_and_what_to_move() {
        let mut i = input();
        i.cards = vec![card(300_000, 300_000, 250_000, 100_000)];
        let s = compute(&i);
        let keys: Vec<&str> = s.order.iter().map(|st| st.key).collect();
        assert_eq!(keys, ["save", "invest", "needs", "wants", "dates", "cards", "spend"]);
        let c = s.order.iter().find(|st| st.key == "cards").unwrap();
        assert_eq!((c.amount_paise, c.status), (550_000, "todo"));
        assert!(c.detail.ends_with("₹4,000 already in Kotak, move ₹1,500 more"), "{}", c.detail);

        i.cards = vec![card(300_000, 300_000, 250_000, 400_000)];
        let s = compute(&i);
        let c = s.order.iter().find(|st| st.key == "cards").unwrap();
        assert_eq!(c.status, "done", "a move bigger than the bill counts once: {}", c.detail);

        i.cards = vec![card(300_000, 0, 0, 0)];
        i.today = date!(2026 - 12 - 21);
        let s = compute(&i);
        assert_eq!(s.order.iter().find(|st| st.key == "cards").unwrap().status, "late");
    }

    #[test]
    fn without_dates_or_a_reserve_those_steps_are_left_out() {
        let mut i = input();
        i.dates = None;
        i.accounts.retain(|a| a.role != Role::Reserve);
        let keys: Vec<&str> = compute(&i).order.iter().map(|st| st.key).collect();
        assert_eq!(keys, ["invest", "needs", "wants", "spend"]);
    }
}

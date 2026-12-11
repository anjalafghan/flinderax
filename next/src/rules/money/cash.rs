//! Cash in the spending account: the fixed payments leaving it, card money still to move, the
//! savings top-up (only ever from cash beyond the spending pot), goals kept there (D2), Dates, and
//! what is safe to spend, with its how line. Ported from the old `planner/mod.rs` (`Outflows`,
//! `CardBills`, `Cash`); the walk-through (`breakdown`) is now `safe_to_spend.how` (D6).

use serde::Serialize;
use time::Date;

use super::calendar::{commitment_dates, short_date};
use super::how::{Figure, How, Term};
use super::input::{Accounts, Bucket, CardIn, PlanInput};
use super::period::Period;
use super::spending::{SpendSeen, Spending};

/// Fixed payments dated before payday, and who pays them.
pub struct Outflows {
    pub from_spending: i64,
    pub from_reserve: i64,
    pub wants_in_period: i64,
}

impl Outflows {
    pub fn of(input: &PlanInput, accts: &Accounts, period: &Period, seen: &SpendSeen) -> Self {
        let mut out = Outflows { from_spending: 0, from_reserve: 0, wants_in_period: 0 };
        for c in &input.commitments {
            // What answered reserve withdrawals paid toward a due date is not held again (S2-R14/R16).
            let times = |from: Date| commitment_dates(c, from, period.payday1).into_iter().map(|d| input.still_due(c, d)).fold(0i64, i64::saturating_add);
            // A spread payment is paid in bits all period: what has not paid it yet is still to go,
            // whatever its day.
            let due = match seen.spread_of(c) {
                Some(paid) => times(period.start).saturating_sub(paid).max(0),
                None => times(input.today),
            };
            if accts.paid_from_reserve(c) {
                out.from_reserve = out.from_reserve.saturating_add(due);
            } else {
                out.from_spending = out.from_spending.saturating_add(due);
            }
            if c.bucket == Bucket::Wants {
                out.wants_in_period = out.wants_in_period.saturating_add(due);
            }
        }
        out
    }
}

/// The covered and uncovered parts of one card's bills (the bill due and the one building up).
pub fn card_parts(c: &CardIn) -> (i64, i64) {
    let (due, next) = (c.due_now.max(0), c.next_bill_est.max(0));
    let covered = c.due_covered.clamp(0, due).saturating_add(c.next_covered.clamp(0, next));
    (covered, due.saturating_add(next).saturating_sub(covered))
}

/// Card bills, and the part the ledger does not yet cover.
pub struct CardBills {
    pub total: i64,
    pub covered: i64,
    pub uncovered: i64,
}

impl CardBills {
    pub fn of(cards: &[CardIn]) -> Self {
        let (mut total, mut covered, mut uncovered) = (0i64, 0i64, 0i64);
        for c in cards {
            let (cov, unc) = card_parts(c);
            total = total.saturating_add(c.due_now.max(0)).saturating_add(c.next_bill_est.max(0));
            covered = covered.saturating_add(cov);
            uncovered = uncovered.saturating_add(unc);
        }
        CardBills { total, covered, uncovered }
    }

    /// With no reserve account there is nothing to move to: every bill is a charge on the pool.
    pub fn charge(&self, have_reserve: bool) -> i64 {
        if have_reserve { self.uncovered } else { self.total }
    }
}

/// One card as the plan sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardOut {
    pub card_id: String,
    pub name: String,
    pub due_now_paise: i64,
    #[ts(type = "string | null")]
    pub due_date: Option<Date>,
    pub next_bill_est_paise: i64,
    #[ts(type = "string | null")]
    pub next_due_date: Option<Date>,
    pub pay_from_account_id: Option<String>,
    /// Already moved for the bill due / the next bill (never past the bill).
    pub due_covered_paise: i64,
    pub next_covered_paise: i64,
    /// Still to move to the account that pays it.
    pub to_move_paise: i64,
    pub spent_this_period_paise: Option<i64>,
    #[ts(type = "string | null")]
    pub last_updated: Option<Date>,
}

pub fn card_out(c: &CardIn) -> CardOut {
    let (_, to_move) = card_parts(c);
    CardOut {
        card_id: c.card_id.clone(),
        name: c.name.clone(),
        due_now_paise: c.due_now,
        due_date: c.due_date,
        next_bill_est_paise: c.next_bill_est,
        next_due_date: c.next_due_date,
        pay_from_account_id: c.pay_from.clone(),
        due_covered_paise: c.due_covered.clamp(0, c.due_now.max(0)),
        next_covered_paise: c.next_covered.clamp(0, c.next_bill_est.max(0)),
        to_move_paise: to_move,
        spent_this_period_paise: c.spent_this_period,
        last_updated: c.last_updated,
    }
}

/// Cash in the spending account. The savings top-up only ever comes from cash BEYOND the spending
/// pot you still have: it never eats it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Cash {
    /// Balance less fixed payments, card money still to move, taps not seen leaving yet and goals
    /// kept here.
    pub free_before_top_up: i64,
    pub alloc_remaining: i64,
    pub alloc_to_move: i64,
    pub alloc_unfunded: i64,
    /// What is left once the top-up has moved: below zero is how far the account is short.
    pub free: i64,
    /// Kept for what is left of the Dates budget: never part of Safe to Spend.
    pub for_dates: i64,
    #[serde(skip)]
    pub safe_cash: i64,
    #[serde(skip)]
    pub safe: i64,
    #[serde(skip)]
    pub kept_goals: i64,
    #[serde(skip)]
    pub tapped: i64,
}

impl Cash {
    /// `kept_goals` is what the goals kept in the spending account hold (D2).
    pub fn of(input: &PlanInput, accts: &Accounts, out: &Outflows, card_charge: i64, kept_goals: i64, spending: &Spending, allocation_plan: i64) -> Self {
        let spending_left = spending.left_paise;
        // What taps took out of the spending account that the bank has not shown leaving (S2-R47).
        let tapped = accts.spend.iter().map(|a| input.tapped_from(&a.id)).fold(0i64, i64::saturating_add);
        let free_before_top_up = accts
            .spend_balance()
            .saturating_sub(out.from_spending)
            .saturating_sub(card_charge)
            .saturating_sub(tapped)
            .saturating_sub(kept_goals);
        let alloc_remaining = if accts.have_reserve() {
            allocation_plan.saturating_sub(input.allocation.moved).saturating_sub(input.allocation.skipped).max(0)
        } else {
            0
        };
        let beyond_pot = free_before_top_up.saturating_sub(free_before_top_up.max(0).min(spending_left)).max(0);
        let alloc_to_move = alloc_remaining.min(beyond_pot);
        let free = free_before_top_up.saturating_sub(alloc_to_move);
        let safe_cash = free.max(0);
        let dates_left = spending.dates.map_or(0, |d| d.left_paise.max(0));
        let for_dates = dates_left.min(safe_cash);
        Cash {
            free_before_top_up,
            alloc_remaining,
            alloc_to_move,
            alloc_unfunded: alloc_remaining.saturating_sub(alloc_to_move),
            free,
            safe_cash,
            for_dates,
            safe: safe_cash.saturating_sub(for_dates).min(spending.personal_left_paise),
            kept_goals,
            tapped,
        }
    }
}

/// Safe to spend with its working: the spending account's balance less what is earmarked in it,
/// then held to what is left of your personal allowance.
pub fn safe_to_spend(accts: &Accounts, out: &Outflows, card_charge: i64, cash: &Cash, payday: Date) -> Figure {
    // The cash is the whole spending pool's: name every account in it.
    let first = match accts.spend.as_slice() {
        [] => "Spending account balance".to_string(),
        [one] => format!("{} balance", one.name),
        many => format!("in {}", many.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" + ")),
    };
    let mut how = How::new(Term::new(first, accts.spend_balance()));
    let card_label = if accts.have_reserve() { "Card money to move" } else { "Card bills" };
    for (label, paise) in [
        (format!("Fixed payments before {}", short_date(payday)), out.from_spending),
        (card_label.to_string(), card_charge),
        (super::input_dated::TAPPED_LABEL.to_string(), cash.tapped),
        ("Goals kept here".to_string(), cash.kept_goals),
        ("Savings to move".to_string(), cash.alloc_to_move),
    ] {
        if paise != 0 {
            how = how.minus(label, paise);
        }
    }
    if cash.free < 0 {
        how = how.plus("Not below ₹0", cash.free.saturating_neg());
    }
    if cash.for_dates != 0 {
        how = how.minus("Kept for Dates", cash.for_dates);
    }
    let held = cash.safe_cash.saturating_sub(cash.for_dates).saturating_sub(cash.safe);
    if held != 0 {
        how = how.minus("Held back to fit your allowance", held);
    }
    Figure::of(how.equals("Safe to spend"))
}

/// Per week: safe to spend over the weeks left (rounded down).
pub fn per_week(safe: i64, days_left: i64) -> Figure {
    let weeks = (days_left.saturating_add(6) / 7).max(1);
    let per = safe / weeks;
    let mut how = How::new(Term::new("Safe to spend", safe));
    if weeks > 1 {
        how = how.minus(format!("For the other {} weeks", weeks - 1), safe.saturating_sub(per));
    }
    Figure::of(how.equals("Per week"))
}

//! The four pots (Stage 5): Myself, Dates, Needs and Savings, each said as "₹X of ₹Y left", and
//! the month's status in one sentence. Built only from figures the plan already worked out, so no
//! figure changes (S5-R3 to S5-R6, S5-R10). Pure.

use serde::Serialize;
use time::Date;

use super::calendar::{first_of_month, month_index, month_word, short_date};
use super::goals;
use super::how::format_inr;
use super::input::{GoalIn, Role};
use super::Plan;

/// A pot to spend from: what is left of what it was given, and that per day until payday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PotOut {
    pub left_paise: i64,
    pub of_paise: i64,
    /// `left / days_left`, rounded down; with no days left, all of it (S5-R4).
    pub per_day_paise: i64,
    pub days_left: i64,
    /// What the account holds less than the allowance left (never below 0, S5-R3).
    pub held_back_paise: i64,
}

/// The fixed payments the spending account pays this pay period (S5-R5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NeedsOut {
    pub left_paise: i64,
    pub of_paise: i64,
}

/// One month of putting dipped goals back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct RefillMonth {
    /// `2027-01`.
    pub month: String,
    pub paise: i64,
}

/// The reserve: its gap, what withdrawals took out of goals, and when they are whole (S5-R6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SavingsOut {
    pub gap_paise: i64,
    /// Taken out of goals that say when they are back on track.
    pub dipped_paise: i64,
    /// The latest of those goals' dates.
    #[ts(type = "string | null")]
    pub back_on_track_by: Option<Date>,
    /// This month up to the month before `back_on_track_by`.
    pub refill: Vec<RefillMonth>,
    /// The reserve.
    pub account_id: Option<String>,
}

/// The four pots. `dates` is absent without a Dates budget.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Pots {
    pub myself: PotOut,
    pub dates: Option<PotOut>,
    pub needs: NeedsOut,
    pub savings: SavingsOut,
}

/// `left / days`, rounded down to whole paise; with no days left, `left` (S5-R4).
pub fn per_day(left: i64, days: i64) -> i64 {
    if days <= 0 { left } else { left.div_euclid(days) }
}

fn pot(left: i64, of: i64, allowance_left: i64, days: i64) -> PotOut {
    PotOut { left_paise: left, of_paise: of, per_day_paise: per_day(left, days), days_left: days, held_back_paise: allowance_left.saturating_sub(left).max(0) }
}

/// The pots of a built plan. `goals` are the plan's input goals with their draws (the refill pace
/// lives on each draw, PF-I1).
pub fn pots(p: &Plan, goals: &[GoalIn]) -> Pots {
    let days = p.period.days_left;
    let myself = pot(p.safe_to_spend.paise, p.spending.personal_allowance_paise, p.spending.personal_left_paise, days);
    let dates = p.spending.dates.as_ref().map(|d| pot(p.cash.for_dates, d.allowance_paise, d.left_paise, days));
    let needs = NeedsOut {
        left_paise: p.fixed.iter().map(|f| f.left_paise).fold(0, i64::saturating_add),
        of_paise: p.fixed.iter().map(|f| f.amount_paise).fold(0, i64::saturating_add),
    };
    Pots { myself, dates, needs, savings: savings(p, goals) }
}

fn savings(p: &Plan, goals: &[GoalIn]) -> SavingsOut {
    let reserve = p.accounts.iter().find(|a| a.role == Role::Reserve);
    let now = month_index(p.today);
    let mut dipped = 0i64;
    let mut back_on_track_by: Option<Date> = None;
    let mut by_month: Vec<(i32, i64)> = Vec::new();
    for g in p.budget.goals.iter().filter(|g| g.back_on_track_by.is_some()) {
        dipped = dipped.saturating_add(g.drawn_paise);
        back_on_track_by = back_on_track_by.max(g.back_on_track_by);
        let Some(input) = goals.iter().find(|i| i.id == g.id) else { continue };
        // Months before this one have refilled already; what is left is capped at what it lacks.
        let mut lack = g.target_paise.saturating_sub(g.saved_paise).max(0);
        for (month, paise) in goals::refills(input).into_iter().filter(|(m, _)| *m >= now) {
            let paise = paise.min(lack);
            lack -= paise;
            match by_month.iter_mut().find(|(m, _)| *m == month) {
                Some((_, sum)) => *sum = sum.saturating_add(paise),
                None => by_month.push((month, paise)),
            }
        }
    }
    let refill = match back_on_track_by {
        Some(by) => (now..month_index(by))
            .map(|m| {
                let d = first_of_month(m);
                RefillMonth {
                    month: format!("{:04}-{:02}", d.year(), d.month() as u8),
                    paise: by_month.iter().find(|(bm, _)| *bm == m).map_or(0, |(_, s)| *s),
                }
            })
            .collect(),
        None => Vec::new(),
    };
    SavingsOut {
        gap_paise: reserve.and_then(|a| a.gap.as_ref()).map_or(0, |g| g.paise),
        dipped_paise: dipped,
        back_on_track_by,
        refill,
        account_id: reserve.map(|a| a.account_id.clone()),
    }
}

/// The month in one sentence (S5-R10): what is fine first, then the first thing to fix and when
/// it is fixed. Reads `p.pots`, so the pots are worked out first.
pub fn month_line(p: &Plan) -> String {
    let pots = &p.pots;
    let until = short_date(p.period.until);
    let over = p.spending.overspend_paise;
    let s = &pots.savings;
    let short = s.gap_paise.saturating_add(s.dipped_paise);
    if over <= 0 && short <= 0 {
        return match &pots.dates {
            Some(d) => format!("On track: {} left for you and {} for Dates until {until}.", format_inr(pots.myself.left_paise), format_inr(d.left_paise)),
            None => format!("On track: {} left for you until {until}.", format_inr(pots.myself.left_paise)),
        };
    }
    let savings_fix = || match s.back_on_track_by {
        Some(by) => format!("savings are {} short, back on track by {}.", format_inr(short), month_word(by, p.today)),
        None => format!("savings are {} short of what they hold for goals and bills.", format_inr(short)),
    };
    let spending_fix = || format!("spending is {} over, and your allowance starts again on {until}.", format_inr(over));
    match (over > 0, short > 0) {
        (false, _) => format!("Spending is on track; {}", savings_fix()),
        (true, false) => format!("Savings are on track; {}", spending_fix()),
        (true, true) => capitalised(&spending_fix()),
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

#[cfg(test)]
#[path = "pots_tests.rs"]
mod tests;

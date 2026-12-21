//! Spare money in the reserve: what it holds beyond the card money, the bills' set-asides and what
//! the goals count as saved (a transfer bigger than the month's plan, say). It is given a job, in
//! order:
//!
//! 1. The next yearly bill the reserve pays, within `BILL_HORIZON_DAYS`: all of what it still needs,
//!    so it is covered when it comes.
//! 2. The goals that are behind, highest priority first, each up to what it still needs. A goal
//!    that is on track keeps its monthly share and gets nothing extra; a goal further down the list
//!    waits for its turn, so a small one is not topped up ahead of a bigger need.
//! 3. Whatever is left stays in the reserve as plain savings.
//!
//! Ported from the old `planner/spare.rs`; `plan()` gives it `max(0, reserve free − floor)`.
//! Pure: the figures in, the plan out. Applying it only records where the money is meant to go;
//! it is already in the reserve, so no balance moves.

use serde::Serialize;
use time::Date;

use super::calendar::short_date;
use super::how::format_inr;

/// How far ahead a yearly bill is worth covering from spare money.
pub const BILL_HORIZON_DAYS: i64 = 90;
/// Less spare money than this is not worth a plan (₹500).
pub const MIN_SURPLUS_PAISE: i64 = 50_000;

/// A yearly bill the reserve pays, at its next due date.
#[derive(Debug, Clone)]
pub struct SpareBill {
    pub commitment_id: String,
    pub label: String,
    pub due: Date,
    pub amount: i64,
    pub saved: i64,
}

/// A goal kept in the reserve, in priority order.
#[derive(Debug, Clone)]
pub struct SpareGoal {
    pub id: String,
    pub name: String,
    pub target: i64,
    pub saved: i64,
    pub by: Option<Date>,
    pub behind: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SpareIn {
    pub today: Option<Date>,
    /// What the reserve holds beyond its card money, set-asides and goals.
    pub spare: i64,
    pub reserve_account: String,
    pub bills: Vec<SpareBill>,
    /// Highest priority first.
    pub goals: Vec<SpareGoal>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct SpareStep {
    /// `bill` | `goal`
    pub kind: &'static str,
    /// The commitment (a bill) or the goal.
    pub id: String,
    /// For a bill: the due date the money is for.
    pub due_on: Option<String>,
    pub title: String,
    pub amount_paise: i64,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default, ts_rs::TS)]
pub struct SparePlan {
    pub account_name: String,
    pub spare_paise: i64,
    pub steps: Vec<SpareStep>,
    /// Left in the reserve as plain savings.
    pub kept_paise: i64,
}

pub fn plan(i: &SpareIn) -> SparePlan {
    let spare = i.spare.max(0);
    let rn = &i.reserve_account;
    let mut out = SparePlan { account_name: rn.clone(), spare_paise: spare, steps: Vec::new(), kept_paise: spare };
    if spare < MIN_SURPLUS_PAISE {
        return out;
    }
    let mut left = spare;

    let next = i.today.and_then(|t| {
        let mut bills: Vec<&SpareBill> =
            i.bills.iter().filter(|b| b.due >= t && (b.due - t).whole_days() <= BILL_HORIZON_DAYS && b.amount > b.saved).collect();
        bills.sort_by_key(|b| (b.due, std::cmp::Reverse(b.amount)));
        bills.into_iter().next()
    });
    if let Some(b) = next {
        let a = left.min(b.amount.saturating_sub(b.saved));
        out.steps.push(SpareStep {
            kind: "bill",
            id: b.commitment_id.clone(),
            due_on: Some(b.due.to_string()),
            title: format!("Put {} toward {}", format_inr(a), b.label),
            amount_paise: a,
            why: format!(
                "{} of {} is due {} and {} is set aside so far. Covering it now means it is paid when it comes.",
                b.label,
                format_inr(b.amount),
                short_date(b.due),
                format_inr(b.saved)
            ),
        });
        left -= a;
    }

    for g in i.goals.iter().filter(|g| g.behind && g.target > g.saved) {
        if left <= 0 {
            break;
        }
        let a = left.min(g.target.saturating_sub(g.saved));
        let to_go = format_inr(g.target.saturating_sub(g.saved));
        out.steps.push(SpareStep {
            kind: "goal",
            id: g.id.clone(),
            due_on: None,
            title: format!("Add {} to {}", format_inr(a), g.name),
            amount_paise: a,
            why: match g.by {
                Some(by) => format!("{} is behind: {to_go} still to go by {}. Goals on track keep their monthly share.", g.name, short_date(by)),
                None => format!("{} is behind: {to_go} still to go. Goals on track keep their monthly share.", g.name),
            },
        });
        left -= a;
    }

    out.kept_paise = left;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn goal(id: &str, target: i64, saved: i64, behind: bool) -> SpareGoal {
        SpareGoal { id: id.into(), name: id.into(), target, saved, by: Some(date!(2027 - 07 - 30)), behind }
    }

    /// The 7 Dec 2026 transfer: ₹30,900 more than the month's plan sat in Kotak.
    fn december() -> SpareIn {
        SpareIn {
            today: Some(date!(2026 - 12 - 07)),
            spare: 3_090_000,
            reserve_account: "Kotak savings".into(),
            bills: vec![
                SpareBill { commitment_id: "claude".into(), label: "claude subscription".into(), due: date!(2027 - 08 - 01), amount: 2_400_000, saved: 0 },
                SpareBill { commitment_id: "internet".into(), label: "internet".into(), due: date!(2027 - 01 - 16), amount: 750_000, saved: 0 },
            ],
            goals: vec![
                goal("emergency", 10_000_000, 1_000_000, false),
                goal("backup", 10_000_000, 586_734, true),
                goal("bag", 400_000, 0, true),
            ],
        }
    }

    #[test]
    fn the_next_bill_in_full_then_the_highest_goal_that_is_behind() {
        let p = plan(&december());
        let steps: Vec<(&str, &str, i64)> = p.steps.iter().map(|s| (s.kind, s.id.as_str(), s.amount_paise)).collect();
        // Internet (due in 40 days) in full; the rest to the backup. The emergency fund is on track
        // and the bag waits its turn behind the backup.
        assert_eq!(steps, [("bill", "internet", 750_000), ("goal", "backup", 2_340_000)]);
        assert_eq!(p.kept_paise, 0);
        assert_eq!(p.steps[0].due_on.as_deref(), Some("2027-01-16"));
        assert!(p.steps[0].why.contains("due 16 Jan"), "{}", p.steps[0].why);
    }

    #[test]
    fn a_goal_takes_only_what_it_still_needs_and_the_rest_is_kept() {
        let mut i = december();
        i.goals = vec![goal("emergency", 10_000_000, 1_000_000, false), goal("bag", 400_000, 0, true)];
        let p = plan(&i);
        let steps: Vec<(&str, i64)> = p.steps.iter().map(|s| (s.id.as_str(), s.amount_paise)).collect();
        assert_eq!(steps, [("internet", 750_000), ("bag", 400_000)]);
        assert_eq!(p.kept_paise, 3_090_000 - 750_000 - 400_000, "nothing for a goal on track");
    }

    #[test]
    fn a_bill_beyond_the_horizon_or_already_saved_is_left_to_its_calendar() {
        let mut i = december();
        i.bills[1].saved = 750_000;
        let p = plan(&i);
        assert_eq!(p.steps[0].kind, "goal", "August is too far, January is covered");
    }

    #[test]
    fn a_little_spare_is_not_worth_a_plan() {
        let mut i = december();
        i.spare = 40_000;
        let p = plan(&i);
        assert!(p.steps.is_empty());
        assert_eq!(p.kept_paise, 40_000);
        i.spare = -5;
        assert_eq!(plan(&i).spare_paise, 0);
    }

    #[test]
    fn never_more_than_is_there() {
        let mut i = december();
        i.spare = 500_000;
        let p = plan(&i);
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.steps[0].amount_paise, 500_000);
        assert_eq!(p.kept_paise, 0);
    }
}

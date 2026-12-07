//! Goals: an emergency fund, insurance, a pair of shoes. Needs are filled from the savings left
//! after the SIP strictly by priority; wants take a monthly amount out of the spending allowance.
//! Both reach the reserve in the one monthly move. A need that can't make its date says what would fix it.
//! Pure: amounts and dates in, a plan out.

use serde::Serialize;
use time::Date;

use super::cycle::add_months;
use crate::validate;

/// Where a goal's money comes from. A need (an emergency fund, insurance) is filled from savings
/// by priority; a want (shoes) takes a monthly amount out of the spending allowance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalBucket {
    Needs,
    Wants,
}

impl GoalBucket {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "needs" => Some(Self::Needs),
            "wants" => Some(Self::Wants),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GoalIn {
    pub id: String,
    pub name: String,
    pub target: i64,
    /// Everything put in so far, this pay period's move included.
    pub saved: i64,
    /// Put in before this pay period: this month's share is worked out from it, so moving the
    /// money never changes what the month asks for.
    pub saved_before: i64,
    /// `None` = no deadline. A need without one fills as savings allow; a want without one asks
    /// nothing and waits for a date (a want is only ever saved for month by month).
    pub by: Option<Date>,
    /// 1 = first.
    pub priority: i64,
    pub bucket: GoalBucket,
    /// Something to buy once it is saved (not an emergency fund): Today says when it is ready.
    pub to_buy: bool,
    /// Skipped this pay period: nothing goes in, and its share is yours to spend (a need's is not
    /// handed to the next goal). Its date has already been moved a month later.
    pub skipped: bool,
    /// Kept in the spending account rather than moved to the reserve with the payday move.
    pub keep: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    Done,
    OnTrack,
    Behind,
    /// No deadline: fills from what's left.
    Open,
    /// Skipped this month: nothing goes in, and its date moved a month later.
    Skipped,
    /// A need further down the list: its turn comes once the ones above it are full. A want with
    /// no date: it starts once it has one.
    Waiting,
}

#[derive(Debug, Clone, Serialize)]
pub struct GoalPlan {
    pub id: String,
    pub name: String,
    pub bucket: GoalBucket,
    pub target_paise: i64,
    pub saved_paise: i64,
    /// What this month's move puts towards it: from savings for a need, from the spending
    /// allowance for a want.
    pub this_month_paise: i64,
    /// What it needs each month from now to make its date.
    pub needs_monthly_paise: i64,
    pub months_left: i64,
    pub status: GoalStatus,
    /// Fully saved and something to buy: take it out of the reserve and buy it.
    pub ready: bool,
    /// For a goal that's behind: the month it would be reached at this month's pace.
    pub reached_by: Option<Date>,
    /// For a goal that's behind: what to do about it, plainly.
    pub fixes: Vec<String>,
    /// Skipped this month: what it would have taken, now yours to spend.
    pub skipped_paise: i64,
    /// Its money stays in the spending account (set aside there) instead of moving to the reserve.
    pub keep: bool,
}

/// What the reserve account (Kotak) actually holds for the goals kept in it, next to what those
/// goals count as saved. `savings` is the reserve's free savings: its balance less the card money,
/// the needs before payday and the bills' set-asides it also holds.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReserveHolds {
    pub account_name: String,
    pub savings_paise: i64,
    /// Saved towards goals kept in the reserve (or in no account in particular).
    pub goals_saved_paise: i64,
    /// How much less it holds than the goals count on; 0 when it is all there.
    pub short_paise: i64,
}

pub fn reserve_holds(account_name: String, savings: i64, goals_saved: i64) -> ReserveHolds {
    let savings = savings.max(0);
    ReserveHolds { account_name, savings_paise: savings, goals_saved_paise: goals_saved, short_paise: (goals_saved - savings).max(0) }
}

/// Whole months from `today` to `by`, counting the current month (so a goal due this month has 1).
pub fn months_until(today: Date, by: Date) -> i64 {
    let m = i64::from(by.year() - today.year()) * 12 + (i64::from(by.month() as u8) - i64::from(today.month() as u8));
    (m + 1).max(1)
}

/// `today` moved `months` forward. Callers keep `months` within `validate::MAX_MONTHS`.
fn add(today: Date, months: i64) -> Date {
    let (y, m) = add_months(today.year(), today.month(), months as i32);
    super::cycle::clamped(y, m, today.day())
}

/// Ceiling division that cannot overflow: ceil(r / m) = (r - 1) / m + 1, for r >= 1, m >= 1.
fn per_month(remaining: i64, months: i64) -> i64 {
    if remaining <= 0 { 0 } else { (remaining - 1) / months.max(1) + 1 }
}

/// This month for every goal. Needs share `savings` (this month's savings after the SIP) in two
/// passes: first each dated need gets its monthly share in priority order (so an early goal can't
/// starve a later one that has a date to keep), then what is left goes strictly by priority, the
/// first taking all it still needs before the next gets anything. Wants each take
/// what is left to save spread over the months to their date, out of the spending allowance.
/// All arithmetic saturates, so an absurd target can't wrap into negative money.
pub fn plan(goals: &[GoalIn], savings: i64, today: Date, money: impl Fn(i64) -> String) -> Vec<GoalPlan> {
    let mut order: Vec<&GoalIn> = goals.iter().collect();
    order.sort_by_key(|g| (g.bucket == GoalBucket::Wants, g.priority, g.by.is_none(), g.by));
    let mut left = savings.max(0);
    // What each goal still needs, and (dated ones) a month's share of it to stay on pace.
    let rows: Vec<(&GoalIn, i64, i64, i64)> = order
        .into_iter()
        .map(|g| {
            let remaining = g.target.saturating_sub(g.saved_before).max(0);
            let months_left = g.by.map_or(0, |by| months_until(today, by));
            let pace = if g.by.is_some() { per_month(remaining, months_left) } else { 0 };
            (g, remaining, months_left, pace)
        })
        .collect();
    // Pass one: each dated need its monthly share, by priority.
    let first: Vec<i64> = rows
        .iter()
        .map(|&(g, _, _, pace)| {
            let share = if g.bucket == GoalBucket::Needs { pace.min(left) } else { 0 };
            left -= share;
            share
        })
        .collect();
    let mut out = Vec::new();
    for ((g, remaining, months_left, pace), first) in rows.into_iter().zip(first) {
        let done = g.saved >= g.target;
        let (mut give, needs, mut status) = match g.bucket {
            // Never the whole price in one month: an undated want waits for a date.
            GoalBucket::Wants if g.by.is_none() => (0, 0, if done { GoalStatus::Done } else { GoalStatus::Waiting }),
            GoalBucket::Wants => (pace, pace, if done { GoalStatus::Done } else { GoalStatus::OnTrack }),
            GoalBucket::Needs => {
                let needs = pace;
                // Pass two: what is left, strictly by priority.
                let more = (remaining - first).min(left);
                left -= more;
                let give = first + more;
                let status = if done {
                    GoalStatus::Done
                } else if g.by.is_some() {
                    if give >= needs { GoalStatus::OnTrack } else { GoalStatus::Behind }
                } else if give > 0 {
                    GoalStatus::Open
                } else {
                    GoalStatus::Waiting
                };
                (give, needs, status)
            }
        };
        // Skipped: worked out as usual so the goals after it get no more than they would have,
        // then given back.
        let skipped_paise = if g.skipped && status != GoalStatus::Done {
            status = GoalStatus::Skipped;
            std::mem::take(&mut give)
        } else {
            0
        };
        let mut reached_by = None;
        let mut fixes = Vec::new();
        if status == GoalStatus::Behind {
            if give > 0 {
                // Months from now at this pace; `remaining >= 1` here, so this is at least 1.
                let months_away = (remaining - 1) / give;
                // Beyond the planner's horizon there is no meaningful date to name.
                if months_away <= validate::MAX_MONTHS {
                    let when = add(today, months_away);
                    reached_by = Some(when);
                    fixes.push(format!("Move the date to {}", short_month(when)));
                }
            }
            fixes.push(format!("Put in {} more a month", money(needs - give)));
            fixes.push("Move it higher in the list".to_string());
        }
        out.push(GoalPlan {
            id: g.id.clone(),
            name: g.name.clone(),
            bucket: g.bucket,
            target_paise: g.target,
            saved_paise: g.saved,
            this_month_paise: give,
            needs_monthly_paise: needs,
            months_left,
            status,
            ready: done && g.to_buy && g.target > 0,
            reached_by,
            fixes,
            skipped_paise,
            keep: g.keep,
        });
    }
    out
}

fn short_month(d: Date) -> String {
    const MON: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {}", MON[d.month() as usize - 1], d.year())
}

/// How many months of costs the savings cover (one decimal, in tenths: 42 = 4.2 months).
pub fn months_covered_tenths(savings: i64, monthly_costs: i64) -> Option<i64> {
    (monthly_costs > 0).then(|| savings.max(0) * 10 / monthly_costs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn g(id: &str, target: i64, saved: i64, by: Option<Date>, priority: i64) -> GoalIn {
        GoalIn { id: id.into(), name: id.into(), target: target * 100, saved: saved * 100, saved_before: saved * 100, by, priority, bucket: GoalBucket::Needs, to_buy: true, skipped: false, keep: false }
    }

    fn want(id: &str, target: i64, saved: i64, by: Option<Date>) -> GoalIn {
        GoalIn { bucket: GoalBucket::Wants, ..g(id, target, saved, by, 1) }
    }

    fn rupees(p: i64) -> String {
        format!("₹{}", p / 100)
    }

    #[test]
    fn months_count_the_current_month() {
        assert_eq!(months_until(date!(2026 - 11 - 08), date!(2026 - 11 - 30)), 1);
        assert_eq!(months_until(date!(2026 - 11 - 08), date!(2027 - 04 - 01)), 6);
    }

    #[test]
    fn needs_fill_strictly_by_priority_the_first_takes_all_it_still_needs() {
        let goals = [
            g("insurance", 30_000, 0, None, 2),
            g("emergency", 100_000, 90_000, None, 1), // needs ₹10,000 more
            g("backup", 50_000, 0, None, 3),
        ];
        let p = plan(&goals, 20_000 * 100, date!(2026 - 12 - 06), rupees);
        let by_id = |id: &str| p.iter().find(|x| x.id == id).unwrap();
        assert_eq!(by_id("emergency").this_month_paise, 1_000_000);
        assert_eq!((by_id("insurance").this_month_paise, by_id("insurance").status), (1_000_000, GoalStatus::Open));
        assert_eq!((by_id("backup").this_month_paise, by_id("backup").status), (0, GoalStatus::Waiting));
        assert_eq!(p.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["emergency", "insurance", "backup"]);
    }

    #[test]
    fn a_dated_need_lower_down_still_gets_its_monthly_share_first() {
        // Real case: ₹15,867 a month; the emergency fund (first) needs ₹10,000 a month to its date,
        // the backup (second) ₹12,500. The emergency fund used to take all of it.
        let goals = [
            g("emergency", 100_000, 0, Some(date!(2027 - 09 - 01)), 1),
            g("backup", 100_000, 0, Some(date!(2027 - 07 - 30)), 2),
        ];
        let p = plan(&goals, 15_867 * 100, date!(2026 - 12 - 07), rupees);
        let by_id = |id: &str| p.iter().find(|x| x.id == id).unwrap();
        assert_eq!(by_id("emergency").this_month_paise, by_id("emergency").needs_monthly_paise);
        assert_eq!(by_id("backup").this_month_paise, 15_867 * 100 - by_id("emergency").needs_monthly_paise);
        assert_eq!(by_id("emergency").status, GoalStatus::OnTrack);
    }

    #[test]
    fn a_want_is_spread_over_the_months_to_its_date_and_takes_no_savings() {
        // Shoes: ₹5,000 by April, five months counting December.
        let goals = [want("shoes", 5_000, 0, Some(date!(2027 - 04 - 30))), g("emergency", 100_000, 0, None, 1)];
        let p = plan(&goals, 20_000 * 100, date!(2026 - 12 - 06), rupees);
        let shoes = p.iter().find(|x| x.id == "shoes").unwrap();
        assert_eq!((shoes.this_month_paise, shoes.status, shoes.bucket), (100_000, GoalStatus::OnTrack, GoalBucket::Wants));
        assert_eq!(p.iter().find(|x| x.id == "emergency").unwrap().this_month_paise, 2_000_000, "the want took none of the savings");
        assert_eq!(p.last().unwrap().id, "shoes", "wants come after the needs");
    }

    #[test]
    fn this_months_share_comes_from_before_the_move_so_moving_never_changes_it() {
        let mut shoes = want("shoes", 5_000, 0, Some(date!(2027 - 04 - 30)));
        shoes.saved = 100_000; // this month's ₹1,000 already moved
        let p = plan(&[shoes], 0, date!(2026 - 12 - 06), rupees);
        assert_eq!((p[0].this_month_paise, p[0].saved_paise), (100_000, 100_000));
    }

    #[test]
    fn a_saved_up_want_is_ready_to_buy_and_an_emergency_fund_never_is() {
        let p = plan(&[want("shoes", 5_000, 5_000, Some(date!(2027 - 04 - 30)))], 0, date!(2026 - 12 - 06), rupees);
        assert_eq!((p[0].status, p[0].ready, p[0].this_month_paise), (GoalStatus::Done, true, 0));
        let fund = GoalIn { to_buy: false, ..g("emergency", 100, 100, None, 1) };
        assert!(!plan(&[fund], 0, date!(2026 - 12 - 06), rupees)[0].ready);
    }

    #[test]
    fn a_dated_need_that_cant_make_it_says_what_would() {
        let goals = [g("trip", 60_000, 0, Some(date!(2027 - 04 - 01)), 1)];
        let p = plan(&goals, 6_000 * 100, date!(2026 - 11 - 08), rupees);
        assert_eq!(p[0].status, GoalStatus::Behind);
        assert_eq!(p[0].reached_by, Some(date!(2027 - 08 - 08)));
        assert_eq!(p[0].fixes, ["Move the date to Aug 2027", "Put in ₹4000 more a month", "Move it higher in the list"]);
    }

    #[test]
    fn behind_goal_with_tiny_give_does_not_panic() {
        // 1 paisa a month towards a huge target: the date would be millennia away, so no date is named.
        let goals = [GoalIn { target: i64::MAX, ..g("x", 0, 0, Some(date!(2027 - 04 - 01)), 1) }];
        let p = plan(&goals, 1, date!(2026 - 11 - 08), rupees);
        assert_eq!(p[0].status, GoalStatus::Behind);
        assert_eq!(p[0].reached_by, None);
        assert_eq!(p[0].this_month_paise, 1);
        assert!(!p[0].fixes.iter().any(|f| f.starts_with("Move the date")));
    }

    #[test]
    fn i64_max_target_does_not_overflow_or_hand_out_phantom_money() {
        let goals = [
            GoalIn { target: i64::MAX, ..g("huge", 0, 0, Some(date!(2027 - 01 - 01)), 1) },
            g("phone", 30_000, 0, Some(date!(2027 - 01 - 31)), 2),
            GoalIn { target: i64::MAX, saved: -5, saved_before: -5, ..g("undated", 0, 0, None, 3) },
            GoalIn { target: i64::MAX, ..want("big want", 0, 0, None) },
        ];
        let available = 2_500_000;
        let p = plan(&goals, available, date!(2026 - 11 - 08), rupees);
        let needs: i64 = p.iter().filter(|x| x.bucket == GoalBucket::Needs).map(|x| x.this_month_paise).sum();
        assert!(p.iter().all(|x| x.this_month_paise >= 0 && x.needs_monthly_paise >= 0));
        assert!(needs <= available, "handed out {needs} from {available}");
        assert_eq!(p[0].this_month_paise, available);
        assert_eq!(p[1].this_month_paise, 0);
        assert_eq!(p[2].this_month_paise, 0);
        assert_eq!((p[3].this_month_paise, p[3].status), (0, GoalStatus::Waiting), "a want with no date waits for one");
    }

    #[test]
    fn money_put_in_by_hand_lowers_what_the_month_asks() {
        // ₹2,000 of the ₹5,000 shoes was logged by hand this month: it counts as saved before the move.
        let p = plan(&[want("shoes", 5_000, 2_000, Some(date!(2027 - 02 - 28)))], 0, date!(2026 - 12 - 06), rupees);
        assert_eq!(p[0].this_month_paise, 100_000);
    }

    #[test]
    fn done_goals_take_nothing() {
        let p = plan(&[g("x", 100, 100, Some(date!(2027 - 01 - 01)), 1)], 50_000, date!(2026 - 11 - 08), rupees);
        assert_eq!((p[0].status, p[0].this_month_paise), (GoalStatus::Done, 0));
    }

    #[test]
    fn emergency_cover() {
        assert_eq!(months_covered_tenths(210_000, 50_000), Some(42));
        assert_eq!(months_covered_tenths(1, 0), None);
    }

    #[test]
    fn the_reserve_shows_what_it_holds_against_what_the_goals_count() {
        let h = reserve_holds("Kotak".into(), 3_000_000, 4_500_000);
        assert_eq!((h.savings_paise, h.goals_saved_paise, h.short_paise), (3_000_000, 4_500_000, 1_500_000));
        assert_eq!(reserve_holds("Kotak".into(), -10, 0).short_paise, 0);
        assert_eq!(reserve_holds("Kotak".into(), 5_000_000, 4_500_000).short_paise, 0);
    }

    #[test]
    fn a_skipped_goal_puts_nothing_in_and_the_next_goal_gets_no_more() {
        let by = Some(date!(2027 - 06 - 01));
        let goals = [g("first", 60_000, 0, by, 1), g("second", 60_000, 0, by, 2)];
        let plain = plan(&goals, 30_000 * 100, date!(2026 - 12 - 08), rupees);
        let skipped = plan(&[GoalIn { skipped: true, ..goals[0].clone() }, goals[1].clone()], 30_000 * 100, date!(2026 - 12 - 08), rupees);
        assert_eq!((skipped[0].this_month_paise, skipped[0].status), (0, GoalStatus::Skipped));
        assert_eq!(skipped[0].skipped_paise, plain[0].this_month_paise);
        assert_eq!(skipped[1].this_month_paise, plain[1].this_month_paise, "its share is yours to spend, not the next goal's");
        let w = plan(&[GoalIn { skipped: true, ..want("perfume", 4_000, 0, by) }], 0, date!(2026 - 12 - 08), rupees);
        assert_eq!((w[0].this_month_paise, w[0].skipped_paise > 0), (0, true));
    }
}

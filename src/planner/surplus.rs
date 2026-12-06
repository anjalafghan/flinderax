//! The surplus helper: what to do with money the plan does not need. Spending under the allowance
//! leaves cash in the spending account beyond what this pay period still needs; this turns it into
//! suggestions, in order: savings you skipped, a short reserve, then the next big bill, then a goal or a trip, then a
//! reward. When there has been money left for three months running, it suggests saving more each
//! month instead. Suggestions only: nothing moves until the person says so.
//!
//! Pure: the figures in, the suggestions out.

use serde::Serialize;
use time::Date;

use super::{format_inr, short_date};

/// How far ahead a bill counts as "next" for the surplus.
pub const BILL_HORIZON_DAYS: i64 = 90;
/// Below this, money left over is not worth a suggestion.
pub const MIN_SURPLUS_PAISE: i64 = 50_000;
/// A reward out of the surplus never goes past this.
pub const MAX_REWARD_PAISE: i64 = 200_000;
/// Months of money left in a row before suggesting a bigger RD or SIP.
pub const STREAK_MONTHS: usize = 3;
/// A raise is rounded down to this.
const RAISE_STEP_PAISE: i64 = 50_000;

#[derive(Debug, Clone)]
pub struct BillAhead {
    pub label: String,
    pub due: Date,
    pub amount: i64,
    /// What its set-aside already holds.
    pub saved: i64,
}

#[derive(Debug, Clone)]
pub struct GoalAhead {
    pub name: String,
    pub target: i64,
    pub saved: i64,
    pub by: Option<Date>,
}

/// A reward on the wishlist not claimed yet, with what it costs.
#[derive(Debug, Clone)]
pub struct WishIn {
    pub name: String,
    pub cost: i64,
}

#[derive(Debug, Clone, Default)]
pub struct SurplusIn {
    pub today: Option<Date>,
    /// Cash in the spending account beyond what this pay period still needs.
    pub idle: i64,
    pub reserve_account: String,
    /// Savings skipped or not funded this period (the recovery plan's total): paid back first.
    pub owed: i64,
    /// How much less the reserve holds than it has promised.
    pub reserve_short: i64,
    pub bills: Vec<BillAhead>,
    pub goals: Vec<GoalAhead>,
    /// A trip or a date is already planned in Dates in the next two months.
    pub trip_planned: bool,
    /// Under the allowance in each of the last finished months, newest first.
    pub months_under: Vec<i64>,
    /// Rewards on the wishlist not claimed yet (Rewards page).
    pub wishlist: Vec<WishIn>,
    /// What the reward wallet holds (the reward fund's payouts, less treats bought from it).
    pub wallet: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Suggestion {
    /// `catch_up` | `reserve` | `bill` | `goal` | `trip` | `reward` | `save_more`
    pub kind: &'static str,
    pub title: String,
    pub amount_paise: i64,
    pub why: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Surplus {
    pub idle_paise: i64,
    /// Finished months in a row with money left under the allowance.
    pub streak_months: usize,
    pub suggestions: Vec<Suggestion>,
}

fn round_down(paise: i64, step: i64) -> i64 {
    paise / step * step
}

pub fn suggest(i: &SurplusIn) -> Surplus {
    let mut left = i.idle.max(0);
    let mut out = Vec::new();
    let rn = &i.reserve_account;
    let worth = |left: i64| left >= MIN_SURPLUS_PAISE;

    // Money you owe your own savings is not spare: it goes back before anything else.
    if left > 0 && i.owed > 0 {
        let a = left.min(i.owed);
        out.push(Suggestion {
            kind: "catch_up",
            title: format!("Move {} to {rn}", format_inr(a)),
            amount_paise: a,
            why: format!("{} of savings was skipped or not moved this month. Pay it back first.", format_inr(i.owed)),
        });
        left -= a;
    }

    if worth(left) && i.reserve_short > 0 {
        let a = left.min(i.reserve_short);
        out.push(Suggestion {
            kind: "reserve",
            title: format!("Move {} to {rn}", format_inr(a)),
            amount_paise: a,
            why: format!("{rn} holds {} less than its bills and set-asides need.", format_inr(i.reserve_short)),
        });
        left -= a;
    }

    if worth(left) {
        let next = i.today.and_then(|t| {
            let mut bills: Vec<&BillAhead> =
                i.bills.iter().filter(|b| b.due >= t && (b.due - t).whole_days() <= BILL_HORIZON_DAYS && b.amount > b.saved).collect();
            bills.sort_by_key(|b| (b.due, std::cmp::Reverse(b.amount)));
            bills.into_iter().next()
        });
        if let Some(b) = next {
            let a = left.min(b.amount - b.saved);
            out.push(Suggestion {
                kind: "bill",
                title: format!("Put {} toward {}", format_inr(a), b.label),
                amount_paise: a,
                why: format!(
                    "{} of {} is due {}; {} is set aside so far. Move it to {rn} so that month stays light.",
                    b.label,
                    format_inr(b.amount),
                    short_date(b.due),
                    format_inr(b.saved)
                ),
            });
            left -= a;
        }
    }

    if worth(left) {
        let mut goals: Vec<&GoalAhead> = i.goals.iter().filter(|g| g.target > g.saved).collect();
        goals.sort_by_key(|g| (g.by.is_none(), g.by, g.target - g.saved));
        if let Some(g) = goals.first() {
            let a = left.min(g.target - g.saved);
            out.push(Suggestion {
                kind: "goal",
                title: format!("Add {} to {}", format_inr(a), g.name),
                amount_paise: a,
                why: match g.by {
                    Some(by) => format!("{} still to go by {}.", format_inr(g.target - g.saved), short_date(by)),
                    None => format!("{} still to go.", format_inr(g.target - g.saved)),
                },
            });
            left -= a;
        } else if !i.trip_planned {
            out.push(Suggestion {
                kind: "trip",
                title: "Plan something together".into(),
                amount_paise: left,
                why: format!("Nothing is planned in Dates for the next two months, and {} is free for it.", format_inr(left)),
            });
            left = 0;
        }
    }

    if worth(left) {
        // The reward is one from the wishlist when there is one the wallet can't already pay for:
        // the cheapest, so it is reached soonest. Otherwise a reward of your choosing.
        let wallet = i.wallet.max(0);
        let mut wishes: Vec<&WishIn> = i.wishlist.iter().filter(|w| w.cost > wallet).collect();
        wishes.sort_by_key(|w| (w.cost, w.name.clone()));
        let have = if wallet > 0 { format!(" The reward wallet holds {}.", format_inr(wallet)) } else { String::new() };
        let s = match wishes.first() {
            Some(w) => {
                let a = left.min(w.cost - wallet).min(MAX_REWARD_PAISE);
                Suggestion {
                    kind: "reward",
                    title: format!("Put {} toward {}", format_inr(a), w.name),
                    amount_paise: a,
                    why: format!("You spent less than you planned. {} on your wishlist costs {}.{have}", w.name, format_inr(w.cost)),
                }
            }
            None => {
                let a = round_down(left.min(MAX_REWARD_PAISE), 10_000);
                Suggestion {
                    kind: "reward",
                    title: format!("Keep {} as a reward", format_inr(a)),
                    amount_paise: a,
                    why: format!("You spent less than you planned. Something you put off, on the house.{have}"),
                }
            }
        };
        out.push(s);
    }

    let streak = i.months_under.iter().take_while(|m| **m >= MIN_SURPLUS_PAISE).count();
    if streak >= STREAK_MONTHS {
        let low = i.months_under.iter().take(STREAK_MONTHS).copied().min().unwrap_or(0);
        let raise = round_down(low / 2, RAISE_STEP_PAISE);
        if raise > 0 {
            out.push(Suggestion {
                kind: "save_more",
                title: format!("Raise your RD or SIP by {} a month", format_inr(raise)),
                amount_paise: raise,
                why: format!(
                    "{streak} months in a row under the allowance, at least {} each. Saving half of that every month keeps the rest as slack.",
                    format_inr(low)
                ),
            });
        }
    }

    Surplus { idle_paise: i.idle.max(0), streak_months: streak, suggestions: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn base() -> SurplusIn {
        SurplusIn {
            today: Some(date!(2026 - 12 - 06)),
            idle: 600_000,
            reserve_account: "Kotak".into(),
            ..SurplusIn::default()
        }
    }

    fn kinds(s: &Surplus) -> Vec<&str> {
        s.suggestions.iter().map(|x| x.kind).collect()
    }

    #[test]
    fn the_surplus_goes_in_order_and_never_past_what_is_there() {
        let mut i = base();
        i.reserve_short = 100_000;
        i.bills = vec![
            BillAhead { label: "Claude".into(), due: date!(2027 - 08 - 01), amount: 2_400_000, saved: 0 },
            BillAhead { label: "Mobile".into(), due: date!(2027 - 01 - 15), amount: 400_000, saved: 300_000 },
        ];
        i.goals = vec![GoalAhead { name: "iPhone".into(), target: 8_000_000, saved: 7_900_000, by: None }];
        let s = suggest(&i);
        assert_eq!(kinds(&s), ["reserve", "bill", "goal", "reward"]);
        let amounts: Vec<i64> = s.suggestions.iter().map(|x| x.amount_paise).collect();
        // ₹1,000 short, the mobile bill's last ₹1,000, the iPhone's last ₹1,000, ₹2,000 reward from the ₹3,000 left.
        assert_eq!(amounts, [100_000, 100_000, 100_000, 200_000]);
        assert!(s.suggestions[1].why.contains("due 15 Jan"), "{}", s.suggestions[1].why);
    }

    #[test]
    fn skipped_savings_are_paid_back_before_anything_is_spare() {
        let mut i = base();
        i.owed = 500_000;
        i.trip_planned = true;
        let s = suggest(&i);
        assert_eq!(kinds(&s), ["catch_up", "reward"]);
        assert_eq!(s.suggestions[0].amount_paise, 500_000);
        assert_eq!(s.suggestions[1].amount_paise, 100_000, "only the ₹1,000 truly left");
        i.owed = 900_000;
        assert_eq!(kinds(&suggest(&i)), ["catch_up"], "owing more than is there: all of it goes back");
    }

    #[test]
    fn no_goal_and_no_plans_suggests_a_trip() {
        let s = suggest(&base());
        assert_eq!(kinds(&s), ["trip"]);
        let mut i = base();
        i.trip_planned = true;
        assert_eq!(kinds(&suggest(&i)), ["reward"]);
    }

    #[test]
    fn a_little_left_is_not_worth_a_suggestion() {
        let mut i = base();
        i.idle = 20_000;
        assert!(suggest(&i).suggestions.is_empty());
    }

    #[test]
    fn three_months_under_suggests_saving_more() {
        let mut i = base();
        i.idle = 0;
        i.months_under = vec![400_000, 250_000, 600_000, 0];
        let s = suggest(&i);
        assert_eq!(s.streak_months, 3);
        assert_eq!(kinds(&s), ["save_more"]);
        assert_eq!(s.suggestions[0].amount_paise, 100_000, "half the leanest month, in ₹500 steps");
        i.months_under = vec![400_000, 0, 600_000];
        assert!(suggest(&i).suggestions.is_empty());
    }

    #[test]
    fn the_reward_is_the_cheapest_wish_the_wallet_cannot_already_pay_for() {
        let mut i = base();
        i.idle = 5_000_000; // enough to reach the reward after a goal-less, trip-planned run
        i.goals.clear();
        i.bills.clear();
        i.owed = 0;
        i.reserve_short = 0;
        i.trip_planned = true;
        i.wallet = 100_000;
        i.wishlist = vec![
            WishIn { name: "Headphones".into(), cost: 900_000 },
            WishIn { name: "Book".into(), cost: 50_000 }, // the wallet already covers it
            WishIn { name: "Spa day".into(), cost: 250_000 },
        ];
        let s = suggest(&i);
        let r = s.suggestions.iter().find(|x| x.kind == "reward").expect("a reward");
        assert_eq!(r.title, "Put ₹1,500 toward Spa day");
        assert_eq!(r.amount_paise, 150_000, "₹2,500 less the ₹1,000 in the wallet");
        assert!(r.why.contains("wallet holds ₹1,000"), "{}", r.why);
        // No wish left to save for: the plain reward, capped.
        i.wishlist.clear();
        let r = suggest(&i).suggestions.into_iter().find(|x| x.kind == "reward").expect("a reward");
        assert_eq!(r.amount_paise, MAX_REWARD_PAISE);
    }
}

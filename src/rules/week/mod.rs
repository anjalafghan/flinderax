//! The weekly check: three ticks (the gym, ate healthy, spent within means) decide a good week.
//! Pure: rows, ticks and `today` in; verdicts and words out. No money engine inside it.
//!
//! Ported from the old `planner/discipline.rs` (`check_refusal`, `run`, `best_run`) and
//! `planner/dates.rs` (`week_start_of`, here [`crate::rules::dates::week_start_of`]). Weeks start on
//! `user_settings.week_start` (0 = Sunday).

pub mod cards;
pub mod food;
pub mod message;
pub mod out;

use serde::{Deserialize, Serialize};
use time::{Date, Duration};

use crate::rules::dates::week_start_of;
use crate::rules::money::input::BankRow;
use crate::rules::money::spending::spend_amount;

/// The two habits ticked by hand (the third tick, spending within means, is worked out).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Habit {
    Gym,
    Healthy,
}

/// One stored tick (`week_ticks`): a day a habit was answered, done or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickIn {
    pub day: Date,
    pub habit: Habit,
    pub done: bool,
}

/// One frozen week (`week_results`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeekResultIn {
    pub reward_units: i64,
    pub week_start: Date,
    pub gym: i64,
    pub healthy: i64,
    pub spent: i64,
    pub share: i64,
    pub good: bool,
}

/// A spending-account or card row the week reads (F-M8: one classification, the money engine's).
/// The rows run from the earliest of the pay period's start and the oldest week not yet frozen
/// (F-C5) to today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpendRowIn {
    pub row: BankRow,
    /// The merchant as the categorizer read it (lowercase not required).
    pub merchant: String,
    /// A card's row (its spending counts like the spending account's).
    pub from_card: bool,
    /// Linked to a kept date: Dates money, never the week's.
    pub dates_linked: bool,
    /// What of this debit pays a spread fixed payment (`SpendSeen::covered`, worked out over the
    /// pay period by the money engine): never the week's spending (S4-R7).
    pub spread_covered: i64,
    /// The money engine matched this debit to a fixed payment (`SpendSeen::matched`, worked out per
    /// pay period): never the week's spending. The week never matches payments itself (S4-R9).
    pub matched: bool,
}

/// Everything the weekly check reads (`PlanInput.week`, built by `db::week::load`). Its default is
/// a person with no settings row: weeks from Monday, gym 3 days, healthy 5, nothing ticked.
#[derive(Debug, Clone)]
pub struct WeekIn {
    /// `user_settings.week_start`, 0 = Sunday.
    pub week_start_day: i64,
    pub gym_target: i64,
    pub healthy_target: i64,
    /// From the earliest of last week's start and [`Self::unfrozen_from`].
    pub ticks: Vec<TickIn>,
    /// Every frozen week, oldest first.
    pub results: Vec<WeekResultIn>,
    /// Spending-account rows and card rows from the earliest of the pay period's start, last week's
    /// start and [`Self::unfrozen_from`] (F-C5), to today. Their `matched` / `spread_covered` are
    /// filled by [`out::week_out`] from the month's own `spend_seen`, per pay period (S4-R9).
    pub rows: Vec<SpendRowIn>,
    /// Every own-account row of the same window before the pay period's start: the earlier pay
    /// periods' `spend_seen` reads them (a spread payment is paid down from any own account).
    pub ledger: Vec<BankRow>,
    /// The change in the card spend of each day's own pay period, by day ([`cards::card_days`],
    /// S4-R10): the week's card spending.
    pub card_days: Vec<(Date, i64)>,
    /// The first week still to be frozen: the week after the newest frozen one, else the week of
    /// the first tick (or of `treat_since`); `None` with neither.
    pub unfrozen_from: Option<Date>,
    /// A monthly eating-out cap in paise; `None` when not set.
    pub eating_out_cap: Option<i64>,
    /// The share of every ended week not yet frozen (last week and the weeks due to freeze), by
    /// its start, as planned on its last day (S4-R13, [`out::week_share`] of that day's plan).
    pub shares: Vec<(Date, i64)>,
}

impl Default for WeekIn {
    fn default() -> Self {
        WeekIn {
            week_start_day: 1,
            gym_target: 3,
            healthy_target: 5,
            ticks: Vec::new(),
            results: Vec::new(),
            rows: Vec::new(),
            ledger: Vec::new(),
            card_days: Vec::new(),
            unfrozen_from: None,
            eating_out_cap: None,
            shares: Vec::new(),
        }
    }
}

/// Why a day can't be ticked or unticked, or `None` when it can: this week or last, never the
/// future. (The old app's "before you started" refusal has no counterpart: the week has no start.)
pub fn check_refusal(day: Date, today: Date, week_start: i64) -> Option<&'static str> {
    if day > today {
        return Some("That day hasn't happened yet.");
    }
    if day < week_start_of(today, week_start) - Duration::days(7) {
        return Some("Only this week and last week can be changed.");
    }
    None
}

/// The week's share of the personal allowance: `personal × 7 / period_days`, floored; 0 when the
/// period has no days. `personal_paise` must leave out the "Treat from the jar" term, because a
/// moved treat is already left out of the week's spend (F-I2).
pub fn share(personal_paise: i64, period_days: i64) -> i64 {
    if period_days <= 0 {
        return 0;
    }
    i64::try_from(i128::from(personal_paise.max(0)) * 7 / i128::from(period_days)).unwrap_or(i64::MAX)
}

/// Personal spending in `[from, to]`: each spending-account row as `spending::spend_amount` counts
/// it for the month (never an emergency or a plan-held category; what paid a spread payment left
/// out; refunds take off, S4-R7), plus the cards' spending as the month counts it (`card_days`,
/// S4-R10: card rows themselves never count, the card's own figure does), less treat take backs
/// moved in the window; never below 0. Pass-through rows, Dates-linked rows and rows the money
/// engine matched to a fixed payment are left out: the week never matches payments itself (S4-R9),
/// so it counts exactly what the month counts.
pub fn week_spent(rows: &[SpendRowIn], card_days: &[(Date, i64)], treats_moved: &[(Date, i64)], from: Date, to: Date) -> i64 {
    let bank = rows
        .iter()
        .filter(|s| {
            let r = &s.row;
            !r.pass_through
                && !s.dates_linked
                && !s.matched
                && !s.from_card
                && r.on >= from
                && r.on <= to
                && r.spends
                && (r.debit || r.category == "refund")
        })
        .map(|s| spend_amount(&s.row, s.spread_covered.max(0)))
        .fold(0i64, i64::saturating_add);
    let spent = bank.saturating_add(cards::card_spent(card_days, from, to));
    let treats = treats_moved.iter().filter(|(on, _)| *on >= from && *on <= to).map(|(_, a)| (*a).max(0)).fold(0i64, i64::saturating_add);
    spent.saturating_sub(treats).max(0)
}

/// A week's three ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Verdict {
    /// Ticks met, 0-3.
    pub met: i64,
    pub good: bool,
    pub gym_met: bool,
    pub healthy_met: bool,
    pub within_means: bool,
}

/// The verdict on a week: each habit's days against its target, and the spend against the share.
pub fn verdict(gym: i64, healthy: i64, spent: i64, share: i64, gym_target: i64, healthy_target: i64) -> Verdict {
    let gym_met = gym >= gym_target;
    let healthy_met = healthy >= healthy_target;
    let within_means = spent <= share;
    let met = [gym_met, healthy_met, within_means].iter().filter(|m| **m).count() as i64;
    Verdict { met, good: met == 3, gym_met, healthy_met, within_means }
}

/// Good weeks in a row, ending with the latest good week. `weeks` is `(start, good, decided)`,
/// oldest first. This week (not decided) counts once it is good; until then it neither counts nor
/// breaks the run.
pub fn run(weeks: &[(Date, bool, bool)]) -> i64 {
    let mut ws = weeks;
    if let Some(((_, good, decided), rest)) = ws.split_last()
        && !good
        && !decided
    {
        ws = rest;
    }
    ws.iter().rev().take_while(|(_, good, _)| *good).count() as i64
}

/// The longest run of good weeks; an undecided week that is not good yet breaks nothing.
pub fn best_run(weeks: &[(Date, bool, bool)]) -> i64 {
    let (mut best, mut cur) = (0, 0);
    for (_, good, decided) in weeks {
        if *good {
            cur += 1;
            best = best.max(cur);
        } else if *decided {
            cur = 0;
        }
    }
    best
}

/// "second", "third"… "tenth", then "11th", "12th", "13th", "21st", "22nd", "23rd".
pub fn ordinal(n: i64) -> String {
    const WORDS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
    if (1..=10).contains(&n) {
        return WORDS[(n - 1) as usize].to_string();
    }
    let suffix = match (n.rem_euclid(100), n.rem_euclid(10)) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod week_tests;
#[cfg(test)]
mod food_tests;

//! The treat jar in the money engine (Stage 4). Pure.
//!
//! The jar is real money in the reserve. Each month a treat line (₹1,000 until the safety net is
//! full) comes out of savings after the safety-net goals' monthly minimums (F-C4) and moves to the
//! reserve with the month's move, filling the jar (its ledger: `treat_jar` fill rows). A good week
//! unlocks a quarter of its pay period's line (never more than was filled); what stays locked when
//! the period is closed and its last week frozen is swept to the next need goal as a real
//! contribution (F-C3: only goals held in the jar's reserve, each up to what it still needs; the
//! rest stays free savings). Unlocked money carries for up to three months' budget; beyond that it
//! is swept too, except at the close of a period with no line (treats off, S4-R26). A money treat leaves as a `treat` take back.
//!
//! The jar moves no paise by itself: fills, unlocks and sweeps only relabel money already in the
//! reserve; "I moved it" on a treat's take back is the only move (reserve → spending account).
//!
//! S4-M20: the locked part of the jar is dipped by an answered withdrawal right after free
//! savings and before any need goal ([`TREAT_JAR_REF`] draws); unlocked jar money never is.

use serde::Serialize;
use time::{Date, Duration};

use super::budget::Budget;
use super::calendar::{first_of_month, month_name};
use super::earmarks::goal_account;
use super::goals::{first_pass, GoalStatus};
use super::how::{format_inr, How, Term};
use super::input::{Accounts, GoalBucket, GoalIn, PlanInput, TakeBackReason};
use super::period::Period;
use crate::rules::dates::week_start_of;

/// The jar's line before the safety net is full.
pub const TREAT_BASE_PAISE: i64 = 100_000;
/// The least and most a proposal (and an approved budget) can be.
pub const TREAT_MIN_PAISE: i64 = 100_000;
pub const TREAT_MAX_PAISE: i64 = 500_000;
/// A proposal is 5% of what was saved and invested last month.
pub const PROPOSAL_BPS: i64 = 500;
/// Unlocked money carries for up to this many months' budget (S4-14).
pub const CAP_MONTHS: i64 = 3;
/// The `goal_id` of a withdrawal's draw on the jar's locked money (S4-M20).
pub const TREAT_JAR_REF: &str = "treat_jar";

/// A money treat costs paise; a free one unlocks after good weeks or once the jar holds enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TreatKind {
    Money,
    Free,
}

impl TreatKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "money" => Some(Self::Money),
            "free" => Some(Self::Free),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Money => "money",
            Self::Free => "free",
        }
    }
}

/// One row of the jar's ledger (`treat_jar`): a fill by a move, or a sweep to a goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarEntryIn {
    pub period_key: Date,
    /// A fill: `tap:…` / `txn:…`; a sweep: `sweep:<n>`.
    pub move_ref: String,
    pub amount: i64,
    /// Its local day and instant (`…Z`): a fill's move's, a sweep's `created_at` (F-C1).
    pub on: Date,
    pub at: String,
    /// A sweep's goal (`None`: it stayed free savings).
    pub goal_id: Option<String>,
}

/// One period's frozen line (`treat_months`), with when its money first moved (F-C1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JarMonthIn {
    pub period_key: Date,
    pub budget: i64,
    pub on: Date,
    pub at: String,
}

/// One treat on the list (`treats`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreatListIn {
    pub id: String,
    pub name: String,
    pub kind: TreatKind,
    pub cost: Option<i64>,
    pub unlock_weeks: Option<i64>,
    pub unlock_jar: Option<i64>,
    pub created_on: Date,
    /// Put away: never offered, but its claims still name it.
    pub archived: bool,
}

/// A treat enjoyed (`treat_claims`); a money treat's names its take back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimIn {
    pub id: String,
    pub treat_id: String,
    pub on: Date,
    pub take_back_id: Option<String>,
}

/// A treat's take back still to move whose money the bank already shows leaving the reserve: a debit
/// of its amount, on or after its day, that nothing else holds (`db::money::tap_links::already_left`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlreadyLeft {
    pub take_back_id: String,
    /// What of it the bank shows in the spending account too.
    pub landed: i64,
}

/// Everything the engine reads about the jar (`PlanInput.treat`, `db::money::treats::load`).
#[derive(Debug, Clone, Default)]
pub struct TreatIn {
    /// The first pay period with a jar (`user_settings.treat_since`); `None`: no jar.
    pub since: Option<Date>,
    /// `user_settings.treat_budget_paise`: 0 = off; the line once the safety net is full.
    pub setting_paise: i64,
    /// The period whose proposal was answered.
    pub answered_period: Option<Date>,
    pub months: Vec<JarMonthIn>,
    pub fills: Vec<JarEntryIn>,
    pub sweeps: Vec<JarEntryIn>,
    /// F-I14: last period's moved savings (the allocation moves less reserve needs, want
    /// set-asides and envelope rows) and its SIP: the proposal's base.
    pub last_period_moved_paise: i64,
    pub last_period_sip_paise: i64,
    pub treats: Vec<TreatListIn>,
    pub claims: Vec<ClaimIn>,
    /// The enjoyed treats whose money has really moved, to be confirmed whatever the reserve holds.
    pub already_left: Vec<AlreadyLeft>,
    /// Every decided week (frozen, or ended): its start and its reward units (5 for a good week). Derived by
    /// `plan()` (`replay`), never by the loader.
    pub decided: Vec<(Date, i64)>,
    /// Answered withdrawals' draws on the jar's locked money: (day, paise). Derived by `plan()`.
    pub draws: Vec<(Date, i64)>,
}

/// Part of a sweep: money for one need goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SweepPart {
    pub goal_id: String,
    pub amount_paise: i64,
}

/// A closed period's locked jar money due to be swept (F-C3: in parts, to need goals held in the
/// jar's reserve, each up to what it still needs; what no goal takes stays free savings).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SweepDue {
    #[ts(type = "string")]
    pub period_key: Date,
    pub amount_paise: i64,
    pub parts: Vec<SweepPart>,
}

/// "Make treats ₹2,300 a month from January money?"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct TreatProposal {
    pub paise: i64,
    /// "January money".
    pub from_label: String,
    pub text: String,
}

/// The jar today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct TreatJarOut {
    /// Already consumed after a transfer correction. Never available to spend.
    #[serde(skip)]
    #[ts(skip)]
    pub shortfall: i64,
    #[serde(skip)]
    #[ts(skip)]
    pub earned_units: i64,
    #[serde(skip)]
    #[ts(skip)]
    pub filled_now: i64,
    /// The jar is enabled and has started.
    pub on: bool,
    /// This period's line (the budget it was frozen at, else today's).
    pub budget_paise: i64,
    /// What the savings split gives it this month.
    pub line_paise: i64,
    /// Fills less sweeps, treats and draws: the reserve's `treat_jar` earmark plus treats still to
    /// move.
    pub balance_paise: i64,
    pub unlocked_paise: i64,
    /// `balance − unlocked` (F-I1).
    pub locked_paise: i64,
    /// The most unlocked money that carries (three months' budget).
    pub cap_paise: i64,
    pub good_weeks_this_period: i64,
    pub sweeps_due: Vec<SweepDue>,
    pub proposal: Option<TreatProposal>,
    pub how: How,
    /// The decided weeks it read (start, reward units): what treats count their weeks from.
    #[serde(skip)]
    #[ts(skip)]
    pub decided: Vec<(Date, i64)>,
}

impl Default for TreatJarOut {
    fn default() -> Self {
        TreatJarOut {
            shortfall: 0, earned_units: 0, filled_now: 0,
            on: false,
            budget_paise: 0,
            line_paise: 0,
            balance_paise: 0,
            unlocked_paise: 0,
            locked_paise: 0,
            cap_paise: 0,
            good_weeks_this_period: 0,
            sweeps_due: Vec::new(),
            proposal: None,
            how: How::new(Term::new("Put in", 0)).equals("In the jar"),
            decided: Vec::new(),
        }
    }
}

/// The safety net is full: at least one safety-net need goal, and every one saved to its target.
pub fn safety_full(goals: &[GoalIn]) -> bool {
    let net: Vec<&GoalIn> = goals.iter().filter(|g| g.safety_net && g.bucket == GoalBucket::Needs).collect();
    !net.is_empty() && net.iter().all(|g| g.saved >= g.target)
}

/// The line of the pay period starting `period_start`: 0 before the jar starts or once it is
/// turned off; the frozen `treat_months` row when there is one; else ₹1,000 while the safety net is
/// not full, the setting once it is.
pub fn budget_for(input: &PlanInput, period_start: Date) -> i64 {
    let t = &input.treat;
    if t.since.is_none_or(|since| period_start < since) {
        return 0;
    }
    if let Some(m) = t.months.iter().find(|m| m.period_key == period_start) {
        return m.budget.max(0);
    }
    if t.setting_paise <= 0 {
        0
    } else if safety_full(&input.goals) {
        t.setting_paise
    } else {
        TREAT_BASE_PAISE
    }
}

/// `budget`, out of what savings have left after the safety minimums (`reserved`, [`reserved`]).
pub fn treat_line(budget: i64, rest_savings: i64, reserved: i64) -> i64 {
    budget.max(0).min(rest_savings.saturating_sub(reserved).max(0))
}

/// What the treat line must leave in savings (F-C4): the pass-one shares of every need ordered at
/// or before the last unfinished safety-net goal, and (M23) for an undated safety goal among them
/// its pass-two share too (with the shares of the needs before it). Also where the jar fills in a
/// move: the index in plan order before which it fills.
pub fn reserved(goals: &[GoalIn], rest_savings: i64, today: Date) -> (i64, usize) {
    let fp = first_pass(goals, rest_savings, today);
    let Some(last) = fp.iter().rposition(|g| g.need && g.safety_net && !g.done) else { return (0, 0) };
    let mut out: i64 = fp[..=last].iter().map(|g| g.first).fold(0i64, i64::saturating_add);
    if let Some(undated) = fp[..=last].iter().rposition(|g| g.need && g.safety_net && !g.done && !g.dated) {
        let mut pool = rest_savings.saturating_sub(fp.iter().map(|g| g.first).fold(0i64, i64::saturating_add)).max(0);
        for g in &fp[..=undated] {
            let more = g.more.min(pool);
            pool -= more;
            out = out.saturating_add(more);
        }
    }
    (out, last + 1)
}

/// One, three or five twentieths per completed week, capped by actual fills.
pub fn unlocked_for(budget: i64, filled: i64, units: i64) -> i64 {
    let units = units.clamp(0, 20);
    let by_weeks = i64::try_from(i128::from(budget.max(0)) * i128::from(units) / 20).unwrap_or(i64::MAX);
    filled.max(0).min(by_weeks)
}

/// A proposal from `base` (last month's saved and invested): 5%, floored to ₹100, between ₹1,000
/// and ₹5,000.
pub fn proposal_paise(base: i64) -> i64 {
    let five = i64::try_from(i128::from(base.max(0)) * i128::from(PROPOSAL_BPS) / 10_000).unwrap_or(i64::MAX);
    (five / 10_000 * 10_000).clamp(TREAT_MIN_PAISE, TREAT_MAX_PAISE)
}

fn sum(it: impl Iterator<Item = i64>) -> i64 {
    it.fold(0i64, i64::saturating_add)
}

/// The treat take backs (moved or not): what treats spent.
fn treat_spends(input: &PlanInput) -> impl Iterator<Item = &super::input::TakeBackIn> {
    input.take_backs.iter().filter(|t| t.reason == TakeBackReason::Treat)
}

/// One period of the jar's walk: `[start, end]` (`end` the day before the next key; the last
/// period runs on).
struct Walked {
    start: Date,
    end: Option<Date>,
}

/// The jar today. Periods are the stored keys (F-I13: fills, sweeps, frozen months and this
/// period), each ending the day before the next; a week belongs to the period holding its last
/// day, and only decided weeks unlock.
pub fn jar(input: &PlanInput, b: &Budget, period: &Period) -> TreatJarOut {
    let t = &input.treat;
    let today = input.today;
    let started = t.since.is_some_and(|s| s <= period.start);
    let on = started && t.setting_paise > 0;
    let mut keys: Vec<Date> = t.fills.iter().chain(&t.sweeps).map(|e| e.period_key).chain(t.months.iter().map(|m| m.period_key)).collect();
    if started {
        keys.push(period.start);
    }
    keys.retain(|k| *k <= period.start);
    keys.sort();
    keys.dedup();
    let walked: Vec<Walked> = keys.iter().enumerate().map(|(i, k)| Walked { start: *k, end: keys.get(i + 1).map(|n| *n - Duration::days(1)) }).collect();
    let wsd = input.week.week_start_day;
    let holds = |w: &Walked, day: Date| day >= w.start && w.end.is_none_or(|e| day <= e);
    let decided: Vec<(Date, i64)> = t.decided.iter().copied().filter(|(s, _)| *s + Duration::days(6) < today).collect();
    let mut earned_units = 0;
    let mut filled_now = 0;
    let budget_of = |w: &Walked| if w.start == period.start { budget_for(input, period.start) } else { t.months.iter().find(|m| m.period_key == w.start).map_or_else(|| budget_for(input, w.start), |m| m.budget.max(0)) };

    let mut draws_left = sum(t.draws.iter().map(|d| d.1.max(0)));
    let mut available = 0i64;
    let mut dues: Vec<(Date, i64)> = Vec::new();
    let mut good_now = 0;
    for w in &walked {
        let budget = budget_of(w);
        let filled = sum(t.fills.iter().filter(|f| f.period_key == w.start).map(|f| f.amount.max(0)));
        let swept = sum(t.sweeps.iter().filter(|s| s.period_key == w.start).map(|s| s.amount.max(0)));
        let weeks = decided.iter().filter(|(s, _)| holds(w, *s + Duration::days(6)));
        let units = weeks.clone().map(|(_, units)| *units).sum::<i64>().min(20);
        if w.start == period.start {
            good_now = weeks.filter(|(_, units)| *units == 5).count() as i64;
            earned_units = units;
            filled_now = filled;
        }
        let unlocked = unlocked_for(budget, filled, units);
        let spent = sum(treat_spends(input).filter(|x| holds(w, x.on)).map(|x| x.amount.max(0)));
        // S4-13: a spend made while unlocked stays spent; a relock takes the difference out of the
        // sweep, never below 0.
        let eff = unlocked.max(filled.min(spent.saturating_sub(available).max(0)));
        available = available.saturating_add(eff).saturating_sub(spent);
        let closed = w.end.is_some_and(|end| {
            let ws = week_start_of(end, wsd);
            let last_week = if ws + Duration::days(6) == end { ws } else { ws - Duration::days(7) };
            today >= last_week + Duration::days(14)
        });
        let locked = filled.saturating_sub(eff).max(0);
        if closed {
            // S4-R26: a period with no line (treats off) has no cap to go past: the earned money
            // stays in the jar until treats are back on or it is spent.
            let excess = if budget > 0 { available.saturating_sub(CAP_MONTHS.saturating_mul(budget)).max(0) } else { 0 };
            available -= excess;
            let raw = locked.saturating_add(excess).saturating_sub(swept).max(0);
            // S4-M20: what withdrawals took of locked money is not swept again.
            let took = draws_left.min(raw);
            draws_left -= took;
            if raw - took > 0 {
                dues.push((w.start, raw - took));
            }
        } else {
            let took = draws_left.min(locked.saturating_sub(swept).max(0));
            draws_left -= took;
        }
    }
    let fills = sum(t.fills.iter().map(|f| f.amount.max(0)));
    let sweeps = sum(t.sweeps.iter().map(|s| s.amount.max(0)));
    let treats = sum(treat_spends(input).map(|x| x.amount.max(0)));
    let drawn = sum(t.draws.iter().map(|d| d.1.max(0)));
    let net = fills.saturating_sub(sweeps).saturating_sub(treats).saturating_sub(drawn);
    // A corrected transfer can disappear. Carry the reconciliation separately,
    // never as negative locked money or a fabricated deposit.
    let shortfall = net.saturating_neg().max(0);
    let balance = net.max(0);
    let unlocked = available.clamp(0, balance.max(0));
    // Never more swept than is locked (a relock after an unlocked spend in a later period takes
    // the difference out of the sweep, S4-13): the jar never goes below 0.
    let mut room = balance.saturating_sub(unlocked).max(0);
    for d in &mut dues {
        d.1 = d.1.min(room);
        room -= d.1;
    }
    dues.retain(|d| d.1 > 0);
    let budget_now = budget_for(input, period.start);
    let mut how = How::new(Term::new("Put in", fills)).minus("Swept to goals", sweeps).minus("Treats", treats).minus("Taken by withdrawals", drawn);
    if shortfall > 0 {
        how = how.plus("Shortfall to recover", shortfall);
    }
    let how = how.equals("In the jar");
    TreatJarOut {
        on, shortfall, earned_units, filled_now,
        budget_paise: budget_now,
        line_paise: b.treat_paise,
        balance_paise: balance,
        unlocked_paise: unlocked,
        locked_paise: balance.saturating_sub(unlocked),
        cap_paise: CAP_MONTHS.saturating_mul(budget_now),
        good_weeks_this_period: good_now,
        sweeps_due: sweep_parts(input, b, dues),
        proposal: if on { proposal(input, period, budget_now) } else { None },
        how,
        decided,
    }
}

/// Each due split into parts (F-C3): the need goals in plan order that are not done, not skipped
/// and held in the jar's reserve, each up to what it still needs (across every due); what is left
/// stays free savings.
fn sweep_parts(input: &PlanInput, b: &Budget, dues: Vec<(Date, i64)>) -> Vec<SweepDue> {
    let accts = Accounts::of(&input.accounts);
    let reserve = accts.reserve.first().map(|a| a.id.as_str());
    let mut room: Vec<(String, i64)> = b
        .goals
        .iter()
        .filter(|g| g.bucket == GoalBucket::Needs && !matches!(g.status, GoalStatus::Done | GoalStatus::Skipped))
        .filter(|g| reserve.is_some() && goal_account(g, &input.accounts, &accts) == reserve)
        .map(|g| (g.id.clone(), g.target_paise.saturating_sub(g.saved_paise).max(0)))
        .collect();
    dues.into_iter()
        .map(|(period_key, amount)| {
            let mut left = amount;
            let mut parts = Vec::new();
            for (id, r) in room.iter_mut() {
                let take = left.min(*r);
                if take > 0 {
                    *r -= take;
                    left -= take;
                    parts.push(SweepPart { goal_id: id.clone(), amount_paise: take });
                }
            }
            SweepDue { period_key, amount_paise: amount, parts }
        })
        .collect()
}

/// The proposal (S4-17): once the safety net is full, the period's proposal is unanswered and it
/// differs from the budget.
fn proposal(input: &PlanInput, period: &Period, budget: i64) -> Option<TreatProposal> {
    let t = &input.treat;
    if !safety_full(&input.goals) || t.answered_period == Some(period.start) || t.setting_paise <= 0 {
        return None;
    }
    let paise = proposal_paise(t.last_period_moved_paise.saturating_add(t.last_period_sip_paise));
    if paise == budget {
        return None;
    }
    let this = super::budget::period_money_month(period, input);
    let moved = input.allocation.moved > 0 || !input.allocation.moves.is_empty();
    let month = if moved { this.saturating_add(1) } else { this };
    let name = month_name(first_of_month(month).month());
    Some(TreatProposal {
        paise,
        from_label: format!("{name} money"),
        text: format!("Your safety net is full. Make treats {} a month from {name} money? That's 5% of what you saved and invested last month.", format_inr(paise)),
    })
}

/// What the "Treat from the jar" term adds to personal: treats moved to the spending account this
/// pay period.
pub fn treat_back(input: &PlanInput, period_start: Date) -> i64 {
    sum(treat_spends(input).filter(|t| t.to_spending && t.moved_on.is_some_and(|d| d >= period_start && d <= input.today)).map(|t| t.amount.max(0)))
}

/// What the jar has given out (treats, sweeps, draws) beyond what earlier periods put in: this
/// period's savings owe it that much before any goal, whatever changed since. Worked out from what
/// was given out alone, never from this period's own fills, which are worked out from it: a move
/// undone and recorded again, or savings that dip and come back, end where they were. It puts
/// nothing in the jar: a fill is never more than was moved (`move_share::fill`).
pub fn committed(input: &PlanInput, start: Date) -> i64 {
    let t = &input.treat;
    let past = sum(t.fills.iter().filter(|f| f.period_key < start).map(|f| f.amount));
    let used = sum(treat_spends(input).map(|x| x.amount)
        .chain(t.sweeps.iter().map(|x| x.amount)).chain(t.draws.iter().map(|x| x.1)));
    used.saturating_sub(past).max(0)
}

/// The name of the treat a take back paid for.
pub fn treat_name<'a>(input: &'a PlanInput, take_back_id: &str) -> &'a str {
    let t = &input.treat;
    t.claims
        .iter()
        .find(|c| c.take_back_id.as_deref() == Some(take_back_id))
        .and_then(|c| t.treats.iter().find(|x| x.id == c.treat_id))
        .map_or("a treat", |x| x.name.as_str())
}

#[cfg(test)]
#[path = "treat_jar_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "treat_jar_props.rs"]
mod props;

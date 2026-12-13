//! The month's budget in amounts: needs = listed bills, spending = the allowance, savings = the
//! rest, split into the SIP, need goals and plain savings; and the personal part of the allowance
//! with its how line. Ported from the old `planner::budget_of`, by month index so a later stage can
//! walk months.

use serde::Serialize;

use super::calendar::monthly_equivalent;
use super::envelopes::back_from_envelopes;
use super::goals::{goal_plan, GoalPlan};
use super::how::{Figure, How, Term};
use super::input::{Accounts, Bucket, GoalBucket, PlanInput, DEFAULT_SPENDING_PCT};
use super::period::Period;

/// One line of the monthly savings split. Keys, in order: `sip`, `need_goals`, `plain_savings`
/// (Stage 4 inserts `treat_jar` after `need_goals`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SplitLine {
    pub key: &'static str,
    pub label: String,
    pub paise: i64,
}

/// The monthly budget in amounts.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Budget {
    pub income_paise: i64,
    /// Of `income_paise`, what a partner puts in (0 when there is none).
    pub partner_paise: i64,
    pub needs_paise: i64,
    /// The spending (wants) allowance, the partner's money included.
    pub spending_paise: i64,
    pub savings_paise: i64,
    pub sip_paise: i64,
    /// Savings beyond the SIP: moves to the reserve every month.
    pub rest_savings_paise: i64,
    /// The monthly share of the needs the reserve pays (yearly bills, every-few-months ones).
    pub reserve_needs_paise: i64,
    /// The monthly share of the wants the reserve pays (a yearly subscription paid in one go).
    pub wants_set_aside_paise: i64,
    /// What should reach the reserve each month: the rest of savings + the reserve's needs and
    /// wants shares + the wants goals' monthly amounts, less what is skipped or kept.
    pub allocation_paise: i64,
    /// Of the rest of savings, what goes to needs goals by priority this month.
    pub needs_goals_paise: i64,
    /// Out of the spending allowance, what goes to wants goals this month.
    pub wants_goals_paise: i64,
    /// The rest of savings no goal takes.
    pub plain_savings_paise: i64,
    /// Needs goals skipped this month: their share is yours to spend.
    pub skipped_paise: i64,
    /// Goals kept in the spending account: this month's share stays there.
    pub kept_paise: i64,
    /// Every goal this month, needs first by priority, then wants.
    pub goals: Vec<GoalPlan>,
    /// The wants listed as fixed payments, a month's share each.
    pub wants_listed_paise: i64,
    /// Savings in order: the SIP, need goals, plain savings.
    pub savings_split: Vec<SplitLine>,
    /// The allowance less Dates, want goals and wants paid as fixed payments (skipped needs and
    /// money back from envelopes this period added): yours to spend on anything else this month.
    pub personal: Figure,
}

/// The month (a month index) the current pay period's money is for (G1, F-I5): the money month of
/// the period's start (pay on the 30th of November is December money, so 30 November to 1 December
/// are budgeted as December), the old app's calendar month only for a person with no income (whose
/// period starts today).
pub fn period_money_month(p: &Period, input: &PlanInput) -> i32 {
    if input.settings.household.calendar_budget {
        return super::calendar::month_index(input.today);
    }
    money_month_for(input, p.start)
}

/// The money month of a pay period starting on `start` for this person (S4-R3: the one rule every
/// engine path uses): with an income, the month that pay is for; with none, the calendar month.
pub fn money_month_for(input: &PlanInput, start: time::Date) -> i32 {
    if input.incomes.is_empty() {
        super::calendar::month_index(start)
    } else {
        super::calendar::money_month(start, input.settings.household.pays_next_month_from_day)
    }
}

/// The budget of month `month` (a month index; fixed payments are counted as that month's). Goals
/// are planned as `input.goals` stand on `input.today`. The live plan passes today's goals; the
/// month walk (`ahead::walk`, S2-R49) passes each later pay period's input, its goals carried
/// forward from the months before it (net of draws, nothing skipped, bought or taken back) and
/// `month` that period's money month (F-I4). Money back from envelopes is the pay period of
/// `input.today`'s (M16): the walk clears `take_backs`.
pub fn budget(input: &PlanInput, month: i32) -> Budget {
    let sum_bucket = |b: Bucket| -> i64 {
        input
            .commitments
            .iter()
            .filter(|c| c.bucket == b)
            .map(|c| monthly_equivalent(c, month))
            .fold(0i64, i64::saturating_add)
    };
    let income = input.incomes.iter().map(|i| i.amount).fold(0i64, i64::saturating_add);
    // A percentage allowance is a share of your own pay; the partner's spending part is added on top.
    let own_income = income.saturating_sub(input.partner.amount).max(0);
    let (needs, sip, wants_listed) = (sum_bucket(Bucket::Needs), sum_bucket(Bucket::Savings), sum_bucket(Bucket::Wants));
    // What the reserve pays is what moves to it. Without a reserve every need counts.
    let accts = Accounts::of(&input.accounts);
    let reserve_share = |b: Bucket| -> i64 {
        input
            .commitments
            .iter()
            .filter(|c| c.bucket == b && (!accts.have_reserve() || accts.paid_from_reserve(c)))
            .map(|c| monthly_equivalent(c, month))
            .fold(0i64, i64::saturating_add)
    };
    let reserve_needs = reserve_share(Bucket::Needs);
    let wants_set_aside = if accts.have_reserve() { reserve_share(Bucket::Wants) } else { 0 };
    let st = &input.settings;
    let allowance = st
        .spending
        .or_else(|| st.spending_bps.map(|bps| share(own_income, bps, 10_000)))
        .unwrap_or_else(|| share(own_income, DEFAULT_SPENDING_PCT, 100))
        .saturating_add(input.partner.spending());
    let savings_total = income.saturating_sub(needs).saturating_sub(allowance).max(0);
    let rest_savings = savings_total.saturating_sub(sip).max(0);
    let goals = goal_plan(&input.goals, rest_savings, input.today);
    let goal_sum = |b: GoalBucket| {
        goals.iter().filter(|g| g.bucket == b).map(|g| g.this_month_paise).fold(0i64, i64::saturating_add)
    };
    let (needs_goals, wants_goals) = (goal_sum(GoalBucket::Needs), goal_sum(GoalBucket::Wants));
    let skipped = goals
        .iter()
        .filter(|g| g.bucket == GoalBucket::Needs)
        .map(|g| g.skipped_paise)
        .fold(0i64, i64::saturating_add);
    let kept = goals.iter().filter(|g| g.keep).map(|g| g.this_month_paise).fold(0i64, i64::saturating_add);
    let plain_savings = rest_savings.saturating_sub(needs_goals).saturating_sub(skipped);
    let savings_split = vec![
        SplitLine { key: "sip", label: "SIP".into(), paise: sip },
        SplitLine { key: "need_goals", label: "Need goals".into(), paise: needs_goals },
        SplitLine { key: "plain_savings", label: "Savings".into(), paise: plain_savings },
    ];
    // Taken back out of envelopes and moved this pay period (M16: the period, never the calendar
    // month; M15: one helper).
    let back = back_from_envelopes(input, Period::of(input.today, &input.incomes).start);
    let personal = Figure::of(personal_how(input, allowance, wants_goals, skipped, back, wants_listed));
    Budget {
        income_paise: income,
        partner_paise: input.partner.amount,
        needs_paise: needs,
        spending_paise: allowance,
        savings_paise: savings_total,
        sip_paise: sip,
        rest_savings_paise: rest_savings,
        reserve_needs_paise: reserve_needs,
        wants_set_aside_paise: wants_set_aside,
        allocation_paise: rest_savings
            .saturating_sub(skipped)
            .saturating_add(reserve_needs)
            .saturating_add(wants_set_aside)
            .saturating_add(wants_goals)
            .saturating_sub(kept)
            .max(0),
        needs_goals_paise: needs_goals,
        wants_goals_paise: wants_goals,
        plain_savings_paise: plain_savings,
        skipped_paise: skipped,
        kept_paise: kept,
        goals,
        wants_listed_paise: wants_listed,
        savings_split,
        personal,
    }
}

/// `amount * num / den` without overflow, clamped into i64 (`den > 0`).
fn share(amount: i64, num: i64, den: i64) -> i64 {
    (i128::from(amount) * i128::from(num) / i128::from(den)).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

/// The Dates part of the allowance this month: your share of the Dates budget and everything the
/// partner puts in. 0 without Dates (the partner's money then stays in the allowance as personal,
/// as the old engine did).
pub fn dates_part(input: &PlanInput) -> i64 {
    input.dates.map_or(0, |d| (d.budget - d.partner_covers).max(0).saturating_add(input.partner.spending()))
}

/// Personal = the old `personal_allowance` (allowance − Dates − want goals + skipped needs, never
/// below 0) − wants paid as fixed payments (D8), plus what came back from envelopes this period.
fn personal_how(input: &PlanInput, allowance: i64, wants_goals: i64, skipped: i64, back: i64, wants_listed: i64) -> How {
    let dates = dates_part(input);
    let mut how = How::new(Term::new("Wants", allowance));
    let mut before_wants = allowance;
    for (label, paise) in [("Dates", -dates), ("Want goals", -wants_goals), ("Skipped goals", skipped), ("Back from envelopes", back)] {
        if paise != 0 {
            how = how.plus(label, paise);
            before_wants = before_wants.saturating_add(paise);
        }
    }
    // The old personal allowance never went below nothing.
    if before_wants < 0 {
        how = how.plus("Not below ₹0", before_wants.saturating_neg());
    }
    if wants_listed != 0 {
        how = how.minus("Wants paid as fixed payments", wants_listed);
    }
    how.equals("Personal")
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;

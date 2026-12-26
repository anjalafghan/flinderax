//! The month's budget in amounts: needs = listed bills, spending = the allowance, savings = the
//! rest, split into card EMIs (first, S6-R1), the SIP, need goals and plain savings; and the personal part of the allowance
//! with its how line. Ported from the old `planner::budget_of`, by month index so a later stage can
//! walk months.

use serde::Serialize;

use super::bills::monthly_provision;
use super::envelopes::back_from_envelopes;
use super::goals::{goal_plan, GoalPlan};
use super::how::{Figure, How, Term};
use super::input::{Accounts, Bucket, GoalBucket, PlanInput, DEFAULT_SPENDING_PCT};
use super::period::Period;

/// One line of the monthly savings split. Keys, in order: `card_emis`, `sip`, `need_goals`,
/// `treat_jar`, `plain_savings`.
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
    /// Card EMI instalments this month: the first savings line (S6-R1), moved with the savings to
    /// each card's pay-from account and held there as card money until the bill.
    pub card_emis_paise: i64,
    /// Savings paid as fixed payments (the SIP, an RD), card EMIs left out.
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
    /// Needs goals skipped this month: their share stays in plain savings.
    pub skipped_paise: i64,
    /// Goals kept in the spending account: this month's share stays there.
    pub kept_paise: i64,
    /// Every goal this month, needs first by priority, then wants.
    pub goals: Vec<GoalPlan>,
    /// The wants listed as fixed payments, a month's share each.
    pub wants_listed_paise: i64,
    /// Savings in order: card EMIs, the SIP, need goals, the treat jar, plain savings.
    pub savings_split: Vec<SplitLine>,
    /// The allowance less Dates, want goals and wants paid as fixed payments,
    /// plus money back from envelopes this period: yours to spend on anything else this month.
    pub personal: Figure,
    /// The treat line: out of the rest of savings after the safety-net minimums (F-C4), to the
    /// treat jar with the month's move. In the split as `treat_jar`.
    #[serde(skip)]
    #[ts(skip)]
    pub treat_paise: i64,
    /// Of `treat_paise`, what the jar has already given out (`treat_jar::committed`): the jar's before
    /// any goal's, however the goals changed since.
    #[serde(skip)]
    #[ts(skip)]
    pub treat_committed_paise: i64,
    /// Of `personal`, the "Treat from the jar" term (F-I2: the week's share leaves it out).
    #[serde(skip)]
    #[ts(skip)]
    pub treat_back_paise: i64,
    /// Where the rest of the jar's line fills in a move: before `goals[treat_fill_at]` (S4-11, F-C4).
    #[serde(skip)]
    #[ts(skip)]
    pub treat_fill_at: usize,
    /// Of the rest of savings, money that came in this pay period and was saved (S7-T13).
    #[serde(skip)]
    #[ts(skip)]
    pub money_in_saved_paise: i64,
    /// Money that came in this pay period to spend: in `personal` (S7-T13).
    #[serde(skip)]
    #[ts(skip)]
    pub money_in_spent_paise: i64,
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
    if input.incomes.is_empty() || super::calendar::cutover(&input.incomes).is_some_and(|c| start >= c.first_month) {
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
    let sum_of = |keep: &dyn Fn(&super::input::CommitmentIn) -> bool| -> i64 {
        input.commitments.iter().filter(|c| keep(c)).map(|c| monthly_provision(input, c, month)).fold(0i64, i64::saturating_add)
    };
    let sum_bucket = |b: Bucket| sum_of(&|c| c.bucket == b);
    let income = input.incomes.iter().map(|i| i.amount).fold(0i64, i64::saturating_add);
    // A percentage allowance is a share of your own pay; the partner's spending part is added on top.
    let own_income = income.saturating_sub(input.partner.amount).max(0);
    let (needs, wants_listed) = (sum_bucket(Bucket::Needs), sum_bucket(Bucket::Wants));
    // Card EMIs come first on the savings side (S6-R1); the SIP is the rest of the savings payments.
    let card_emis = sum_of(&|c| c.is_card_emi());
    let sip = sum_of(&|c| c.bucket == Bucket::Savings && !c.is_card_emi());
    // What the reserve pays is what moves to it. Without a reserve every need counts.
    let accts = Accounts::of(&input.accounts);
    let reserve_share = |b: Bucket| -> i64 {
        input
            .commitments
            .iter()
            .filter(|c| c.bucket == b && (!accts.have_reserve() || accts.paid_from_reserve(c)))
            .map(|c| monthly_provision(input, c, month))
            .fold(0i64, i64::saturating_add)
    };
    let reserve_needs = reserve_share(Bucket::Needs);
    // Card EMIs move to the card's pay-from account with the savings and wait there for the bill.
    let emis_to_move = if accts.have_reserve() { card_emis } else { 0 };
    let wants_set_aside = if accts.have_reserve() { reserve_share(Bucket::Wants) } else { 0 };
    let st = &input.settings;
    let allowance = st
        .spending
        .or_else(|| st.spending_bps.map(|bps| share(own_income, bps, 10_000)))
        .unwrap_or_else(|| share(own_income, DEFAULT_SPENDING_PCT, 100))
        .saturating_add(input.partner.spending());
    let savings_total = income.saturating_sub(needs).saturating_sub(allowance).max(0);
    // A card EMI is billed however small the savings are (like the SIP): the rest of the savings is
    // never below nothing.
    let rest_savings = savings_total.saturating_sub(card_emis).saturating_sub(sip).max(0);
    // The treat line comes out of savings only after the safety-net minimums (F-C4); need goals are
    // planned on what is left.
    let period_start = Period::of(input.today, &input.incomes).start;
    let treat_budget = super::treat_jar::budget_for(input, period_start);
    let (reserved, treat_fill_at) = if treat_budget > 0 { super::treat_jar::reserved(&input.goals, rest_savings, input.today) } else { (0, 0) };
    let committed = super::treat_jar::committed(input, period_start).min(rest_savings);
    let treat = super::treat_jar::treat_line(treat_budget, rest_savings, reserved).max(committed);
    // Money that came in this pay period, said what it was (S7-T13): saved, it joins the rest of
    // savings (after the treat line, which it never changes), so the goals take it by priority and
    // it moves with the savings; to spend, it joins the personal allowance.
    let (money_in_saved, money_in_spent) = super::money_in::totals(&input.bank_rows, period_start, input.today);
    let savings_total = savings_total.saturating_add(money_in_saved);
    let rest_savings = rest_savings.saturating_add(money_in_saved);
    let mut goals = goal_plan(&input.goals, rest_savings.saturating_sub(treat), input.today);
    // Display the planned skip before windfalls. Both stay in savings.
    if money_in_saved > 0 {
        let without = goal_plan(&input.goals, rest_savings.saturating_sub(money_in_saved).saturating_sub(treat), input.today);
        for g in goals.iter_mut().filter(|g| g.skipped_paise > 0) {
            g.skipped_paise = without.iter().find(|w| w.id == g.id).map_or(0, |w| w.skipped_paise).min(g.skipped_paise);
        }
    }
    super::goals::apply_refills(input, &mut goals);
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
    // Carried cash does not change income, monthly goal shares or the percentage target.
    let rest_savings = rest_savings.saturating_add(input.rollover.save);
    let savings_total = savings_total.saturating_add(input.rollover.save);
    let plain_savings = rest_savings.saturating_sub(treat).saturating_sub(needs_goals);
    let savings_split = vec![
        SplitLine { key: "card_emis", label: "Card EMIs".into(), paise: card_emis },
        SplitLine { key: "sip", label: "SIP".into(), paise: sip },
        SplitLine { key: "need_goals", label: "Need goals".into(), paise: needs_goals },
        SplitLine { key: "treat_jar", label: "Treat jar".into(), paise: treat },
        SplitLine { key: "plain_savings", label: "Savings".into(), paise: plain_savings },
    ];
    // Taken back out of envelopes and moved this pay period (M16: the period, never the calendar
    // month; M15: one helper).
    let back = back_from_envelopes(input, period_start);
    let treat_back = super::treat_jar::treat_back(input, period_start);
    let personal = Figure::of(personal_how(input, allowance, wants_goals, back, treat_back, money_in_spent, wants_listed));
    Budget {
        income_paise: income,
        partner_paise: input.partner.amount,
        needs_paise: needs,
        spending_paise: allowance,
        savings_paise: savings_total,
        card_emis_paise: card_emis,
        sip_paise: sip,
        rest_savings_paise: rest_savings,
        reserve_needs_paise: reserve_needs,
        wants_set_aside_paise: wants_set_aside,
        allocation_paise: rest_savings
            .saturating_add(emis_to_move)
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
        treat_paise: treat,
        treat_committed_paise: committed,
        treat_back_paise: treat_back,
        treat_fill_at,
        money_in_saved_paise: money_in_saved,
        money_in_spent_paise: money_in_spent,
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

/// Personal = the old `personal_allowance` (allowance − Dates − want goals, never
/// below 0) − wants paid as fixed payments (D8), plus what came back from envelopes and the treat
/// jar this period (S4-18) and money that came in to spend (S7-T13).
#[allow(clippy::too_many_arguments)]
fn personal_how(input: &PlanInput, allowance: i64, wants_goals: i64, back: i64, treat_back: i64, money_in: i64, wants_listed: i64) -> How {
    let dates = dates_part(input);
    let mut how = How::new(Term::new("Wants", allowance));
    let mut before_wants = allowance;
    for (label, paise) in [("Dates", -dates), ("Fronted for Dates", -input.partner.fronted()), ("Want goals", -wants_goals), ("Back from envelopes", back), ("Treat from the jar", treat_back), ("Money in", money_in), ("Kept from last month", input.rollover.keep)] {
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
    if input.groceries.advanced_paise > 0 { how = how.minus("Groceries to reclaim", input.groceries.advanced_paise); }
    if input.groceries.restored_paise > 0 { how = how.plus("Groceries repaid", input.groceries.restored_paise); }
    how.equals("Personal")
}

#[cfg(test)]
#[path = "budget_tests.rs"]
mod tests;

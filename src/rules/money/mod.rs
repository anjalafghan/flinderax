//! The money engine's pure rules (Stage 2). No IO and no clock: `today` comes in.
//!
//! `plan(input)` is the one place money is worked out: the month's budget, spending against the
//! allowance, cash in the spending account and Safe to Spend (with its how line), every account's
//! earmarks (summing exactly to its balance, a gap shown with its causes), the reserve's questions,
//! the month in order, what is coming, what to do, and spare money in the reserve.

pub mod account;
pub mod actions;
pub mod afford;
pub mod ahead;
pub mod targets;
pub mod autopost;
pub mod bills;
pub mod budget;
pub mod calendar;
pub mod card_emis;
pub mod card_paid;
pub mod card_payment;
pub mod card_spend;
pub mod cards;
pub mod cash;
pub mod daily;
pub mod duplicates;
pub mod earmarks;
pub mod envelopes;
pub mod funding;
pub mod funding_ahead;
pub mod goals;
pub mod how;
pub mod input;
pub mod input_dated;
pub mod money_in;
pub mod move_share;
pub mod order;
pub mod period;
pub mod picker;
pub mod pots;
pub mod planning;
pub mod questions;
pub mod recurring;
pub mod replay;
pub mod soon;
pub mod spare;
pub mod spending;
pub mod standing;
pub mod tap_cover;
pub mod transfers;
pub mod treat_jar;
pub mod treats;
pub mod treats_apply;
pub mod wants;

use serde::Serialize;
use time::Date;

use actions::{Action, ActionsIn};
use bills::Upcoming;
use budget::Budget;
use cash::{CardBills, CardOut, Cash, FixedOut, InHand, Outflows};
use earmarks::{AccountEarmarks, EarmarksIn, QuestionOut};
use envelopes::WantsOut;
use goals::GoalStatus;
use how::Figure;
use input::{Accounts, PlanInput};
use order::{DatesPot, Step, StepsIn};
use period::{NextPeriod, Period, PeriodOut, Planned, Recovery, Status};
use spare::{SpareBill, SpareGoal, SpareIn, SparePlan};
use spending::Spending;

/// Cash in the spending account, as the plan works it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CashOut {
    pub free_before_top_up: i64,
    pub alloc_remaining: i64,
    pub alloc_to_move: i64,
    pub alloc_unfunded: i64,
    /// S5-R1: what reserve withdrawals answered "Just spending" took this pay period. It is part
    /// of `alloc_remaining` (the savings move puts it back), never of the allocation.
    pub myself_back: i64,
    pub free: i64,
    pub for_dates: i64,
}

/// Everything the engine says about the money today.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Plan {
    #[ts(type = "string")]
    pub today: Date,
    pub period: PeriodOut,
    pub safe_to_spend: Figure,
    /// Safe to spend said as money in hand, free and held (O-1).
    pub in_hand: InHand,
    /// Each fixed payment the spending account pays this pay period: amount, paid so far, left (O-2).
    pub fixed: Vec<FixedOut>,
    /// What those fixed payments still hold until payday: their `left_paise` added up.
    pub fixed_left_paise: i64,
    pub per_week: Figure,
    pub status: Status,
    pub budget: Budget,
    pub spending: Spending,
    pub cash: CashOut,
    pub accounts: Vec<AccountEarmarks>,
    pub cards: Vec<CardOut>,
    pub questions: Vec<QuestionOut>,
    pub dates_pot: Option<DatesPot>,
    /// The month in order: save, invest, needs, wants, dates, cards, spend.
    pub order: Vec<Step>,
    pub upcoming: Vec<Upcoming>,
    pub actions: Vec<Action>,
    pub recovery: Option<Recovery>,
    pub next_period: Option<NextPeriod>,
    /// Planned dates still to come: said beside Safe to Spend.
    pub planned: Planned,
    /// Spare money in the reserve and the job it is given.
    pub spare: SparePlan,
    /// Cash in the spending account beyond what this pay period still needs.
    pub idle_paise: i64,
    /// The month's wants: Dates, envelopes, wants paid as fixed payments, personal money, and
    /// money taken back out of envelopes (Stage 3).
    pub wants: WantsOut,
    /// The weekly check: this week and last, the run, food nudges (Stage 4). Worked out on the
    /// final pass only (`replay::run`, F-M22); a replayed pass leaves it empty.
    pub week: crate::rules::week::out::WeekOut,
    /// The treat jar today (Stage 4).
    pub treat_jar: treat_jar::TreatJarOut,
    /// The four pots: Myself, Dates, Needs and Savings (Stage 5).
    pub pots: pots::Pots,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub date_transfer: Option<actions::DateTransfer>,
    /// The month in one sentence (S5-R10).
    pub month_line: String,
    /// Money that came into the spending account, still to say what it was (S7-T13).
    pub money_in: Vec<money_in::MoneyInOut>,
    /// Card bills paid through an app that names no card, still to say which card.
    pub card_payments: Vec<card_payment::CardPaymentOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub daily: Option<daily::DailyCheck>,
    /// Allocated, funded and awaiting money in every account and goal, in one order of who is paid
    /// first; each goal's projected fully-funded month and how a gap closes (ruling
    /// 2026-12-21-funded-money). The forecasts and recovery are worked out on the final pass.
    pub funding: funding::FundingOut,
    /// What the accounts hold, split by what it is kept for, and what is promised beyond it
    /// (ruling 2026-12-22-left-to-spend). Worked out on the final pass.
    pub standing: standing::Standing,
    /// This period's pay is due and the bank has not shown it (ruling 2026-12-23-bank-says).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pay_waiting_text: Option<String>,
}

pub fn plan(input: &PlanInput) -> Plan {
    // The reserve's stored answers are replayed into draws on every plan (S2-R13).
    replay::run(input)
}

/// [`plan`] without the funding forecast and recovery (`funding_ahead`): for a caller that reads
/// only the budget (an ended week's share), so it is not walked five years ahead for nothing.
pub fn plan_unforecast(input: &PlanInput) -> Plan {
    replay::run_with(input, false)
}

/// One plan of `input` as it stands (answers already worked into its draws).
pub(crate) fn plan_once(input: &PlanInput) -> Plan {
    let period = Period::of(input.today, &input.incomes);
    let mut budget = budget::budget(input, budget::period_money_month(&period, input));
    let accts = Accounts::of(&input.accounts);
    let seen = spending::spend_seen(input, period.start, input.today);
    let mut out = Outflows::of(input, &accts, &period, &seen);
    out.owed = earmarks::owed_short(input, &accts, &period, &out, &budget);
    let bills = CardBills::of(&input.cards);
    let card_charge = bills.charge(accts.have_reserve());
    let spending = spending::spending_of(input, &period, &budget, &seen, out.wants_in_period);
    let kept = earmarks::kept_goals(input, &accts, &budget.goals);
    let money_in_left = money_in::to_move(input, period.start, budget.money_in_saved_paise);
    let cash = Cash::of(input, &accts, &out, card_charge, kept, &spending, &budget, input.myself_spent(period.start, input.today), money_in_left);

    let safe_to_spend = cash::safe_to_spend(&accts, &out, card_charge, &cash, period.payday1);
    let in_hand = cash::in_hand(&accts, &out, card_charge, &cash, safe_to_spend.paise);
    let per_week = cash::per_week(cash.safe, period.days_left);
    let recovery = period::recovery_of(input, cash.free_before_top_up, cash.alloc_unfunded);
    let (next_income, label, next_period) = period::next_period_of(input, &period);
    let funds = bills::sinking_funds(input, &budget);
    let treat_jar = treat_jar::jar(input, &budget, &period);
    let (accounts, questions) = earmarks::earmarks(&EarmarksIn {
        jar: &treat_jar,
        input,
        accts: &accts,
        period: &period,
        out: &out,
        card_charge,
        cash: &cash,
        goals: &budget.goals,
        funds: &funds,
    });
    let idle = if spending.tracked { cash.safe_cash.saturating_sub(spending.left_paise).max(0) } else { 0 };
    let dates_pot = order::dates_pot(input);
    let order = order::steps(&StepsIn {
        input,
        period: &period,
        accts: &accts,
        budget: &budget,
        cash: &cash,
        seen: &seen,
        pot: dates_pot.as_ref(),
    });
    let spare = spare_of(input, &accts, &budget, &accounts, &funds);
    let funding = funding::funding(&accounts, &budget.goals);
    // Keep the allocation and pace intact. Purchase readiness requires actual cash.
    for (g, f) in budget.goals.iter_mut().zip(&funding.goals) {
        if f.funded_paise < g.target_paise {
            g.ready = false;
            if g.status == GoalStatus::Done {
                g.status = GoalStatus::AwaitingFunding;
            }
            if f.awaiting_paise > 0 {
                g.ready_by = None; // Only the funding forecast can give a date here.
            }
        }
    }
    let wants = envelopes::wants(input, &budget, &funding);

    let actions = actions::actions(&ActionsIn {
        input,
        period: &period,
        accts: &accts,
        from_spending: out.from_spending,
        owed_at: out.owed_at(&cash),
        bills: &bills,
        budget: &budget,
        cash: &cash,
        accounts: &accounts,
        take_backs: &wants.take_backs,
    });

    let mut plan = Plan {
        today: input.today,
        period: PeriodOut { start: period.start, until: period.payday1, days_left: period.days_left, label, next_income },
        status: period::status_of(per_week.paise, cash.safe, spending.overspend_paise, input.settings.household.green_per_week),
        safe_to_spend,
        in_hand,
        fixed_left_paise: out.items.iter().map(|f| f.left_paise).fold(0i64, i64::saturating_add),
        fixed: out.items.clone(),
        per_week,
        cash: CashOut {
            free_before_top_up: cash.free_before_top_up,
            alloc_remaining: cash.alloc_remaining,
            alloc_to_move: cash.alloc_to_move,
            alloc_unfunded: cash.alloc_unfunded,
            myself_back: cash.myself_back,
            free: cash.free,
            for_dates: cash.for_dates,
        },
        accounts,
        cards: input.cards.iter().map(cash::card_out).collect(),
        questions,
        dates_pot,
        order,
        upcoming: bills::upcoming(input, period.payday2),
        actions,
        recovery,
        next_period,
        planned: period::planned_of(input),
        spare,
        idle_paise: idle,
        wants,
        budget,
        spending,
        week: Default::default(),
        treat_jar,
        pots: Default::default(),
        date_transfer: None,
        month_line: String::new(),
        money_in: money_in::outs(input),
        card_payments: card_payment::outs(input),
        daily: None,
        funding,
        standing: Default::default(),
        pay_waiting_text: input.pay_waiting.as_ref().map(input::PayWaiting::text),
    };
    plan.pots = pots::pots(&plan, &input.goals);
    plan.pots.segments = pots::segments(&plan, &spending::spent_by_category(input, &plan.spending, plan.period.start, input.today));
    plan.date_transfer = actions::date_transfer(&plan);
    plan.month_line = pots::month_line(&plan);
    plan
}

/// [`plan_once`]'s plan with the week worked out (the final pass, F-M22).
pub(crate) fn with_week(input: &PlanInput, mut p: Plan, forecast: bool) -> Plan {
    let period = Period::of(input.today, &input.incomes);
    let unlocked = (p.treat_jar.on || p.treat_jar.balance_paise > 0).then(|| treats::available(&p));
    p.daily = daily::check(input, &p);
    if forecast {
        funding_ahead::fill(input, &mut p);
    }
    p.standing = standing::standing(&p);
    p.week = crate::rules::week::out::week_out(input, &p.budget, &period, unlocked);
    p
}

/// The goals spare money in reserve `reserve_id` may top up, highest priority first: the need goals
/// kept there. Envelopes stay out (M11): they are filled, and dipped, only when picked.
fn spare_goals<'a>(input: &'a PlanInput, accts: &Accounts, budget: &'a Budget, reserve_id: &str) -> Vec<(&'a input::GoalIn, &'a goals::GoalPlan)> {
    let mut goals: Vec<_> = budget
        .goals
        .iter()
        .filter(|g| g.bucket == input::GoalBucket::Needs && earmarks::goal_account(g, &input.accounts, accts) == Some(reserve_id))
        .filter_map(|g| input.goals.iter().find(|i| i.id == g.id).map(|i| (i, g)))
        .collect();
    goals.sort_by(|(a, _), (b, _)| (a.priority, &a.name).cmp(&(b.priority, &b.name)));
    goals
}

/// The ids of [`spare_goals`] in the plan's reserve (tests).
#[cfg(test)]
fn spare_goal_ids(input: &PlanInput, budget: &Budget) -> Vec<String> {
    let accts = Accounts::of(&input.accounts);
    let Some(reserve) = accts.reserve.first() else { return Vec::new() };
    spare_goals(input, &accts, budget, &reserve.id).into_iter().map(|(_, g)| g.id.clone()).collect()
}

/// Spare money in the reserve: what is free there beyond its floor, given a job.
fn spare_of(input: &PlanInput, accts: &Accounts, budget: &Budget, accounts: &[AccountEarmarks], funds: &[bills::SinkingFund]) -> SparePlan {
    let Some(reserve) = accts.reserve.first() else { return SparePlan::default() };
    let free = accounts.iter().find(|a| a.account_id == reserve.id).map_or(0, |a| a.free.paise);
    let floor = input.settings.savings_floor.unwrap_or(0);
    let goals = spare_goals(input, accts, budget, &reserve.id);
    spare::plan(&SpareIn {
        today: Some(input.today),
        spare: free.saturating_sub(floor).max(0),
        reserve_account: reserve.name.clone(),
        bills: funds
            .iter()
            .filter(|f| f.account_id.as_deref() == Some(reserve.id.as_str()))
            .map(|f| SpareBill { commitment_id: f.commitment_id.clone(), label: f.label.clone(), due: f.due, amount: f.amount_paise, saved: f.saved_paise })
            .collect(),
        goals: goals
            .into_iter()
            .map(|(i, g)| SpareGoal {
                id: g.id.clone(),
                name: g.name.clone(),
                target: g.target_paise,
                saved: g.saved_paise,
                by: i.by,
                behind: g.status == GoalStatus::Behind,
            })
            .collect(),
    })
}

#[cfg(test)]
pub(crate) mod test_fixtures;
#[cfg(test)]
mod golden;
#[cfg(test)]
#[path = "protect_tests.rs"]
mod protect_tests;
#[cfg(test)]
#[path = "plan_tests.rs"]
mod plan_tests;
#[cfg(test)]
#[path = "office_travel_tests.rs"]
mod office_travel_tests;
#[cfg(test)]
#[path = "plan_props.rs"]
mod plan_props;

//! Read-only calendar projections. Never settle a projected month or move actual cash.
use super::{
    ahead::{AHEAD_MONTHS, advance},
    budget::{budget, money_month_for},
    calendar::{first_of_month, year_month_of},
    input::PlanInput,
    period::Period,
};

#[derive(Debug, serde::Serialize, ts_rs::TS)]
pub struct CalendarTarget {
    pub month: String,
    pub own_income_paise: i64,
    pub lifestyle_paise: i64,
    pub dates_own_paise: i64,
    pub partner_expected_paise: i64,
    pub dates_deposit_paise: i64,
    pub dates_target_paise: i64,
    pub needs_paise: i64,
    pub investments_paise: i64,
    pub card_emi_paise: i64,
    pub treat_paise: i64,
    pub personal_paise: i64,
    pub personal_gap_paise: i64,
    pub savings_goals_paise: i64,
    pub remaining_paise: i64,
    pub goals: Vec<super::goals::GoalPlan>,
}

/// Start after the month already planned by the old engine. A late payday must never
/// project the same goal contribution twice. No assumed spending or personal rollover.
pub fn targets(input: &PlanInput) -> Vec<CalendarTarget> {
    let period = Period::of(input.today, &input.incomes);
    let base = money_month_for(input, period.start);
    let mut i = input.clone();
    // The raw contribution rows still include money drawn from goals. Start
    // with the same replayed balances and refill deadlines as Today.
    let mut goals = super::plan_unforecast(input).budget.goals;
    let mut rows = Vec::new();
    for month in base + 1..=base + AHEAD_MONTHS as i32 {
        i = advance(&i, &goals, first_of_month(month), month);
        i.settings.household.calendar_budget = true;
        i.money_in.clear();
        for source in &mut i.incomes {
            source.day = 1;
        }
        let b = budget(&i, month);
        let own = b.income_paise.saturating_sub(b.partner_paise);
        let lifestyle = b.spending_paise.saturating_sub(b.partner_paise);
        let share = i.dates.map_or(0, |d| d.budget.saturating_sub(d.partner_covers).max(0));
        let deposit = i.dates_saving(month);
        let personal = lifestyle
            .saturating_sub(share)
            .saturating_sub(b.wants_goals_paise)
            .saturating_sub(b.wants_listed_paise);
        let remaining = own
            .saturating_sub(lifestyle)
            .saturating_sub(b.needs_paise)
            .saturating_sub(b.sip_paise)
            .saturating_sub(b.card_emis_paise)
            .saturating_sub(b.needs_goals_paise)
            .saturating_sub(b.treat_paise);
        goals = b.goals;
        rows.push(CalendarTarget {
            month: year_month_of(month),
            own_income_paise: own,
            lifestyle_paise: lifestyle,
            dates_own_paise: share,
            partner_expected_paise: b.partner_paise,
            dates_deposit_paise: deposit,
            dates_target_paise: share.saturating_add(b.partner_paise).saturating_sub(deposit),
            needs_paise: b.needs_paise,
            investments_paise: b.sip_paise,
            card_emi_paise: b.card_emis_paise,
            treat_paise: b.treat_paise,
            personal_paise: personal.max(0),
            personal_gap_paise: personal.saturating_neg().max(0),
            savings_goals_paise: b.needs_goals_paise,
            remaining_paise: remaining,
            goals: goals.clone(),
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::money::test_fixtures::fixture;
    use time::macros::date;

    #[test]
    fn a_late_payday_rolls_the_forecast_once_and_shortfalls_are_signed() {
        let mut i = fixture();
        i.today = date!(2026 - 11 - 30);
        i.settings.spending = None;
        i.settings.spending_bps = Some(3000);
        let rows = targets(&i);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0].month, "2027-01");
        assert_eq!(rows[0].lifestyle_paise, 2_264_970);
        i.today = date!(2026 - 12 - 01);
        i.incomes[0].amount = 100;
        let next = targets(&i);
        assert_eq!(next[0].month, rows[0].month);
        assert!(next[0].remaining_paise < 0);
        assert_eq!(next[11].month, "2027-12");
    }

    #[test]
    fn pauses_follow_the_money_month_and_recurring_needs_restart_after_renewal() {
        use crate::rules::money::{calendar::month_index, test_fixtures::{need, want}};
        let mut i = fixture();
        i.today = date!(2026 - 12 - 15);
        let mut subscription = need("annual", 1200, 1200, Some(date!(2027 - 01 - 01)), 1);
        subscription.repeat_months = Some(12);
        // A lower priority goal takes the rest, so the subscription gets only its monthly share.
        i.goals = vec![subscription, need("backup", 500_000, 0, Some(date!(2027 - 04 - 01)), 2), want("clothes", 3000, 0, Some(date!(2027 - 05 - 01)))];
        i.future_goal_skips = vec![("clothes".into(), month_index(date!(2027 - 01 - 01)))];
        let rows = targets(&i);
        assert_eq!(rows[0].goals[2].this_month_paise, 0);
        assert!(rows[1].goals[2].this_month_paise > 0);
        assert_eq!(rows[0].goals[0].saved_paise, 120_000);
        assert_eq!(rows[1].goals[0].saved_paise, 0);
        assert_eq!(rows[1].goals[0].this_month_paise, 10_000);
        assert_eq!(rows[2].goals[0].saved_paise, 10_000);
        assert_eq!(i.goals[0].saved, 120_000);
    }

    #[test]
    fn refill_extension_survives_the_first_projection_only_once() {
        use crate::rules::money::{input::GoalDraw, test_fixtures::need};
        let mut i = fixture();
        i.today = date!(2026 - 12 - 15);
        let mut g = need("emergency", 100_000, 15_000, Some(date!(2027 - 06 - 01)), 1);
        g.draws.push(GoalDraw { at: None, on: i.today, amount: 500_000, refill_monthly: 250_000 });
        i.goals = vec![g];
        let rows = targets(&i);
        assert_eq!(rows[0].goals[0].months_left, 8);
        assert_eq!(rows[1].goals[0].months_left, 7);
    }
}

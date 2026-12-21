use super::*;
use crate::rules::money::{
    calendar::{commitment_dates, first_of_month, month_index},
    period::scale,
    targets::targets,
};

#[derive(Debug, Serialize, TS)]
pub struct Retirement {
    pub first_month_paise: i64,
    pub required_paise: i64,
    pub projected_paise: i64,
    pub required_monthly_paise: i64,
    pub gap_paise: i64,
    pub earliest_age: Option<i64>,
    pub purchase_cost_paise: i64,
    pub raised_paise: i64,
    pub step_up_paise: i64,
}

// Month-end contributions, month-start pension withdrawals. Annual nominal
// rates divided by 12. Stop before an estimate exceeds exact JS integer range.
fn grow(value: i64, bps: i64) -> i64 {
    value.saturating_add(scale(value, bps, 120000))
}
fn future(f: &Profile, years: i64, opening: i64, mut monthly: i64, step: i64) -> i64 {
    let mut pot = opening;
    for _ in 0..years {
        for _ in 0..12 {
            pot = grow(pot, f.return_bps).saturating_add(monthly);
        }
        monthly = monthly.saturating_add(scale(monthly, step, 10000));
    }
    pot
}
fn need(f: &Profile, age: i64) -> (i64, i64) {
    let mut spend = f.retirement_spend;
    for _ in 0..12 * (age - f.age) {
        spend = grow(spend, f.inflation_bps)
    }
    let mut flow = spend.saturating_sub(f.pension).max(0);
    let mut payments = Vec::new();
    for _ in 0..12 * (f.through - age) {
        payments.push(flow);
        flow = grow(flow, f.inflation_bps);
    }
    let required = payments.into_iter().rev().fold(0i64, |balance, due| {
        due.saturating_add(scale(balance, 120000, 120000 + f.pension_bps))
    });
    (spend, required)
}
pub(super) fn retirement(f: &Profile, loss: i64) -> Option<Retirement> {
    if f.age == 0 || f.retirement_spend == 0 {
        return None;
    }
    let opening = (f.retirement_assets - loss).max(0);
    let years = f.retire - f.age;
    let (spend, target) = need(f, f.retire);
    let projected = future(f, years, opening, f.investing, f.step_bps);
    let mut lo = 0;
    let mut hi = target;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if future(f, years, opening, mid, f.step_bps) >= target {
            hi = mid
        } else {
            lo = mid + 1
        }
    }
    let earliest_age = (f.age..f.through).find(|&a| future(f, a - f.age, opening, f.investing, f.step_bps) >= need(f, a).1);
    let purchase = future(f, years, f.purchase, 0, 0);
    let raised = future(f, years, opening, f.investing + f.extra_income, f.step_bps);
    let step = future(f, years, opening, f.investing, 500);
    if [spend, target, projected, purchase, raised, step]
        .iter()
        .any(|&v| v > 9_007_199_254_740_991)
    {
        return None;
    }
    Some(Retirement {
        first_month_paise: spend,
        required_paise: target,
        projected_paise: projected,
        required_monthly_paise: lo,
        gap_paise: (lo - f.investing).max(0),
        earliest_age,
        purchase_cost_paise: purchase,
        raised_paise: raised,
        step_up_paise: step,
    })
}

#[derive(Debug, Serialize, TS)]
pub struct Scenario {
    pub name: String,
    pub first_short: Option<String>,
    pub needs_inputs: bool,
    pub gap_paise: i64,
    pub impact_paise: i64,
    pub response: String,
}

pub(super) fn stress(i: &PlanInput, p: &Plan, r: &Runway, w: &Wealth) -> Vec<Scenario> {
    let f = &i.planning;
    let mut tests = Vec::new();
    let start = p.period.until;
    let dates = targets(i);
    let mut elapsed = 0i64;
    // The next payday is missed. Use only emergency cash and genuinely
    // unassigned cash. Charge dated needs on the day and variable costs daily.
    let mut bridge = r.emergency_paise.saturating_add(p.idle_paise);
    let mut first = None;
    let variable = r
        .essential_paise
        .saturating_sub(p.budget.needs_paise)
        .saturating_sub(p.budget.card_emis_paise)
        .max(0);
    // Card-funded commitments have no bank debit date. The next allocation
    // must cover them on payday, even when the salary credit does not arrive.
    let month = super::super::budget::money_month_for(i, start);
    let card_reserve = i
        .commitments
        .iter()
        .filter(|c| c.card_id.is_some() && (c.bucket == super::super::input::Bucket::Needs || c.is_card_emi()))
        .map(|c| super::super::bills::monthly_provision(i, c, month))
        .fold(0i64, i64::saturating_add);
    for day in 0..15 {
        let d = start + time::Duration::days(day);
        let until = d + time::Duration::days(1);
        let fixed = i
            .commitments
            .iter()
            .filter(|c| {
                (c.bucket == crate::rules::money::input::Bucket::Needs || c.is_card_emi()) && !commitment_dates(c, d, until).is_empty()
            })
            .map(|c| i.still_due(c, d))
            .fold(0i64, i64::saturating_add);
        let cost = fixed
            .saturating_add(if day == 0 { card_reserve } else { 0 })
            .saturating_add(scale(variable, day + 1, 30) - scale(variable, day, 30));
        elapsed = elapsed.saturating_add(cost);
        bridge = bridge.saturating_sub(cost);
        if bridge < 0 {
            first.get_or_insert(d.to_string());
        }
    }
    tests.push(Scenario {
        name: "Pay delayed 15 days".into(),
        needs_inputs: f.essentials == 0 || i.incomes.is_empty(),
        first_short: first,
        gap_paise: bridge.saturating_neg().max(0),
        impact_paise: elapsed,
        response: "Allow for card commitments on payday, dated bills and everyday essentials. Check separately funded bills.".into(),
    });
    for length in [3, 6] {
        let mut cost = 0i64;
        let mut first = None;
        for d in dates.iter().take(length) {
            cost = cost
                .saturating_add(d.needs_paise.max(f.essentials))
                .saturating_add(d.card_emi_paise);
            if cost > r.emergency_paise {
                first.get_or_insert(d.month.clone());
            }
        }
        tests.push(Scenario {
            name: format!("No income for {length} months"),
            needs_inputs: f.essentials == 0,
            first_short: first,
            gap_paise: (cost - r.emergency_paise).max(0),
            impact_paise: cost,
            response: "Pause discretionary purchases and voluntary transfers. Build the gap before relying on this runway.".into(),
        })
    }
    for (name, partner) in [("20% pay cut for a year", false), ("Partner stops contributing for a year", true)] {
        let mut gap = 0i64;
        let mut loss = 0i64;
        let mut first = None;
        for d in &dates {
            let cut = if partner {
                d.partner_expected_paise
            } else {
                d.own_income_paise / 5
            };
            loss = loss.saturating_add(cut);
            // The allowance can absorb variable essentials only up to its personal portion.
            let extra = f.essentials.saturating_sub(d.needs_paise).saturating_sub(d.personal_paise).max(0);
            let short = cut
                .saturating_sub(d.remaining_paise)
                .saturating_add(d.personal_gap_paise)
                .saturating_add(extra)
                .max(0);
            if short > 0 {
                first.get_or_insert(d.month.clone());
            }
            gap = gap.max(short);
        }
        tests.push(Scenario {
            name: name.into(),
            needs_inputs: i.incomes.is_empty() || f.essentials == 0,
            first_short: first,
            gap_paise: gap,
            impact_paise: loss,
            response: if partner {
                "Peak monthly gap if you maintain Dates. Reduce shared spending or explicitly front your share."
            } else {
                "Peak monthly gap to keep the budget. Reduce flexible spending first, then reschedule optional goals."
            }
            .into(),
        });
    }
    for (name, amount) in [("Medical emergency", 10_000_000), ("Unexpected repair", 5_000_000)] {
        tests.push(Scenario {
            name: name.into(),
            needs_inputs: false,
            first_short: (amount > r.emergency_paise).then(|| i.today.to_string()),
            gap_paise: (amount - r.emergency_paise).max(0),
            impact_paise: amount,
            response: "Use emergency cash explicitly. Count reimbursement only upon receipt.".into(),
        })
    }
    let health = |job| {
        f.policies
            .iter()
            .filter(|x| x.kind == "health" && x.employer == job && date(&x.renewal).is_none_or(|d| d >= i.today))
            .map(|x| x.cover)
            .sum::<i64>()
    };
    let gap = (f.health_target - health(false)).max(0);
    tests.push(Scenario {
        name: "Employer health cover ends".into(),
        needs_inputs: f.health_target == 0,
        first_short: (gap > 0).then(|| i.today.to_string()),
        gap_paise: gap,
        impact_paise: health(true),
        response: if f.health_target == 0 {
            "Set a health target before assessing the coverage gap."
        } else {
            "Compare independent cover with your target and check co-pays and waiting periods."
        }
        .into(),
    });
    let loss = scale(w.equity_paise, 30, 100);
    let after = retirement(f, scale(f.equity_exposure, 30, 100));
    let gap = after.as_ref().map_or(0, |t| (t.required_paise - t.projected_paise).max(0));
    tests.push(Scenario {
        name: "Equities fall 30%".into(),
        needs_inputs: after.is_none(),
        first_short: (gap > 0).then(|| first_of_month(month_index(i.today) + 12 * (f.retire - f.age) as i32).to_string()),
        gap_paise: gap,
        impact_paise: loss,
        response: if after.is_some() {
            "Projected retirement shortfall after the shock. Keep near-term goal money separate from equities."
        } else {
            "Set retirement inputs to test the future shortfall. Impact shows today's equity loss."
        }
        .into(),
    });
    tests
}

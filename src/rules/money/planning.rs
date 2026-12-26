//! Household planning. All balances and projections use integer paise. The
//! profile contains user estimates, never synthetic movements in an account.
use super::{
    Plan,
    budget::Budget,
    goals::months_covered_tenths,
    how::format_inr,
    input::{Kind, PlanInput, Role},
};
use serde::{Deserialize, Serialize};
use time::Date;
use ts_rs::TS;

mod forecasts;
#[cfg(test)]
mod tests;
pub use forecasts::{Retirement, Scenario};

mod rupees {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &i64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&crate::validate::plain_rupees(*value))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        let v = String::deserialize(d)?;
        if v.trim().is_empty() {
            return Ok(0);
        }
        crate::validate::paise_from_text(&v).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub name: String,
    pub kind: String,
    pub renewal: String,
    pub terms: String,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub cover: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub premium: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub deductible: i64,
    pub employer: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub policies: Vec<Policy>,
    pub liquid_deposits: Vec<String>,
    pub target_months: i64,
    pub age: i64,
    pub retire: i64,
    pub through: i64,
    pub inflation_bps: i64,
    pub return_bps: i64,
    pub pension_bps: i64,
    pub step_bps: i64,
    pub tax_due: String,
    pub tax_year: String,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub essentials: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub tax_estimate: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub tds: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub advance: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub retirement_assets: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub retirement_spend: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub investing: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub pension: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub other_assets: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub equity: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub other_debt: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub other_investments: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub support: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub future_needs: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub available_for_family: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub health_target: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub parents_target: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub disability_target: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub revolving: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub equity_exposure: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub purchase: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub extra_income: i64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            target_months: 6,
            age: 0,
            retire: 60,
            through: 90,
            inflation_bps: 600,
            return_bps: 900,
            pension_bps: 700,
            step_bps: 0,
            policies: vec![],
            liquid_deposits: vec![],
            tax_due: String::new(),
            tax_year: String::new(),
            essentials: 0,
            tax_estimate: 0,
            tds: 0,
            advance: 0,
            retirement_assets: 0,
            retirement_spend: 0,
            investing: 0,
            pension: 0,
            other_assets: 0,
            equity: 0,
            other_debt: 0,
            other_investments: 0,
            support: 0,
            future_needs: 0,
            available_for_family: 0,
            health_target: 0,
            parents_target: 0,
            disability_target: 0,
            revolving: 0,
            equity_exposure: 0,
            purchase: 0,
            extra_income: 0,
        }
    }
}

fn date(s: &str) -> Option<Date> {
    crate::rules::dates::parse_ymd_prefix(s).filter(|d| d.to_string() == s)
}
impl Profile {
    pub fn tax_left(&self) -> i64 {
        (self.tax_estimate - self.tds - self.advance).max(0)
    }
    pub fn check(&self, i: &PlanInput) -> Result<(), &'static str> {
        if !(1..=24).contains(&self.target_months)
            || !(0..=99).contains(&self.age)
            || !(1..=100).contains(&self.retire)
            || self.age >= self.retire
            || self.retire >= self.through
            || self.through > 110
        {
            return Err("Choose 1–24 months and increasing ages through age 110.");
        }
        if [self.inflation_bps, self.return_bps, self.pension_bps, self.step_bps]
            .iter()
            .any(|b| !(0..=3000).contains(b))
        {
            return Err("Use annual rates from 0% to 30%.");
        }
        if self.policies.len() > 40
            || self.policies.iter().any(|p| {
                p.name.trim().is_empty()
                    || p.name.len() > 120
                    || p.terms.len() > 1000
                    || !matches!(p.kind.as_str(), "health" | "parents" | "life" | "disability" | "motor" | "other")
                    || (!p.renewal.is_empty() && date(&p.renewal).is_none())
            })
        {
            return Err("Check the policy name, type, terms and renewal date.");
        }
        if self.liquid_deposits.len() > 100
            || self
                .liquid_deposits
                .iter()
                .any(|id| !i.accounts.iter().any(|a| a.id == *id && deposit(a)))
        {
            return Err("Review which deposits you can actually withdraw.");
        }
        if self.tax_year.len() > 20 || (!self.tax_due.is_empty() && date(&self.tax_due).is_none()) {
            return Err("Check the tax year and payment date.");
        }
        if self.equity_exposure > self.retirement_assets || self.revolving > debt(i) {
            return Err("Retirement equity and revolving card balances must be part of the recorded totals.");
        }
        Ok(())
    }
}

pub fn deposit(a: &super::input::AccountIn) -> bool {
    matches!(a.kind, Kind::Fd | Kind::Rd) && a.role == Role::Other && a.locked && !a.dates_purpose
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Runway {
    pub emergency_paise: i64,
    pub essential_paise: i64,
    pub lifestyle_paise: i64,
    pub target_paise: i64,
    pub months: Option<i64>,
    pub lifestyle_months: Option<i64>,
    pub gap_paise: i64,
    pub status: String,
}
pub fn essentials(b: &Budget, f: &Profile) -> i64 {
    b.needs_paise.max(f.essentials).saturating_add(b.card_emis_paise)
}
pub fn runway(i: &PlanInput, p: &Plan) -> Runway {
    let f = &i.planning;
    let b = &p.budget;
    let essential = essentials(b, f);
    let lifestyle = essential.max(
        b.needs_paise
            .saturating_add(b.card_emis_paise)
            .saturating_add(b.spending_paise.saturating_sub(b.partner_paise).max(0)),
    );
    // What is really there for an emergency: each account's funded Emergency money (the funding
    // waterfall pays card money and committed bills first, then the emergency fund, so a gap
    // falls on lower tiers before it; ruling 2026-12-21-funded-money), plus the deposits picked as
    // reachable. Dates money and wallets never count.
    let mut cash = 0i64;
    for a in &p.funding.accounts {
        let Some(raw) = i.accounts.iter().find(|x| x.id == a.account_id) else {
            continue;
        };
        if raw.dates_purpose || raw.kind == Kind::Wallet {
            continue;
        }
        let locked = deposit(raw) && f.liquid_deposits.contains(&raw.id);
        if raw.locked && !locked {
            continue;
        }
        let backed = a
            .lines
            .iter()
            .filter(|l| l.tier == super::funding::FundingTier::Emergency || (locked && l.kind == super::earmarks::EarmarkKind::Locked))
            .map(|l| l.funded_paise)
            .fold(0i64, i64::saturating_add);
        cash = cash.saturating_add(backed);
    }
    let months = months_covered_tenths(cash, essential);
    let target = essential.saturating_mul(f.target_months);
    let status = match months {
        None => "Set essential expenses",
        Some(0..=9) => "Critical",
        Some(10..=29) => "Vulnerable",
        Some(30..=59) => "Building security",
        Some(60..=89) => "Comfortable",
        _ => "Higher protection",
    };
    Runway {
        emergency_paise: cash,
        essential_paise: essential,
        lifestyle_paise: lifestyle,
        target_paise: target,
        months,
        lifestyle_months: months_covered_tenths(cash, lifestyle),
        gap_paise: (target - cash).max(0),
        status: status.into(),
    }
}

/// A deficit in the agreed budget needs a decision before taking new credit.
/// Costs already inside spending (including Dates and wants) count only once.
pub(super) fn budget_balance(b: &Budget) -> i64 {
    b.income_paise
        .saturating_sub(b.needs_paise)
        .saturating_sub(b.spending_paise)
        .saturating_sub(b.card_emis_paise)
        .saturating_sub(b.sip_paise)
        .saturating_sub(b.needs_goals_paise)
        .saturating_sub(b.treat_paise)
}

/// Monthly disposable income after existing plans. The allowance may already
/// contain variable essentials. Do not add them twice or borrow a partner's share.
pub fn capacity(b: &Budget, f: &Profile, loss_bps: i64) -> i64 {
    let own = b.income_paise.saturating_sub(b.partner_paise).max(0);
    let income = super::period::scale(own, 10000 - loss_bps, 10000);
    let non_personal = b
        .spending_paise
        .saturating_sub(b.partner_paise)
        .saturating_sub(b.personal.paise)
        .max(0);
    income
        .saturating_sub(essentials(b, f))
        .saturating_sub(non_personal)
        .saturating_sub(b.sip_paise)
        .saturating_sub(b.needs_goals_paise)
        .saturating_sub(b.treat_paise)
}

pub fn snapshot(i: &PlanInput, flows: Option<Flows>, history: &[Wealth]) -> Wealth {
    let mut w = wealth(i);
    if let Some(flow) = &flows
        && let Some(last) = history.iter().find(|h| h.month < w.month)
    {
        w.investment_change_paise = Some(
            w.invested_paise
                .saturating_sub(last.invested_paise)
                .saturating_sub(flow.invested)
                .saturating_add(flow.withdrawn),
        );
    }
    w.flows = flows;
    w
}

fn debt(i: &PlanInput) -> i64 {
    i.cards
        .iter()
        .map(|c| {
            c.due_now
                .max(0)
                .saturating_add(c.next_bill_est.max(0))
                .saturating_add(c.loan_not_due.max(0))
        })
        .fold(0i64, i64::saturating_add)
}
/// Cash movements since the previous snapshot. Kept separately from the
/// persistent assumptions so a new month cannot silently repeat these amounts.
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Flows {
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub invested: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub withdrawn: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub principal: i64,
    #[serde(with = "rupees")]
    #[ts(type = "string")]
    pub interest: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, TS)]
pub struct Wealth {
    pub flows: Option<Flows>,
    pub investment_change_paise: Option<i64>,
    pub month: String,
    pub assets_paise: i64,
    pub debt_paise: i64,
    pub net_paise: i64,
    pub liquid_net_paise: i64,
    pub cards_paise: i64,
    pub retirement_paise: i64,
    pub invested_paise: i64,
    pub equity_paise: i64,
}
pub fn wealth(i: &PlanInput) -> Wealth {
    let f = &i.planning;
    let bank = i.accounts.iter().map(|a| a.balance).fold(0i64, i64::saturating_add);
    let liquid = i
        .accounts
        .iter()
        .filter(|a| (!a.locked && a.kind != Kind::Wallet && !a.dates_purpose) || (deposit(a) && f.liquid_deposits.contains(&a.id)))
        .map(|a| a.balance)
        .fold(0i64, i64::saturating_add);
    let assets = bank.saturating_add(f.retirement_assets + f.equity + f.other_investments + f.other_assets);
    let cards = debt(i);
    let liabilities = cards.saturating_add(f.other_debt + f.tax_left());
    Wealth {
        flows: None,
        investment_change_paise: None,
        month: crate::rules::dates::month_key_of(i.today),
        assets_paise: assets,
        debt_paise: liabilities,
        net_paise: assets.saturating_sub(liabilities),
        liquid_net_paise: liquid.saturating_sub(liabilities),
        cards_paise: cards,
        retirement_paise: f.retirement_assets,
        invested_paise: f.retirement_assets + f.equity + f.other_investments,
        equity_paise: f.equity + f.equity_exposure,
    }
}

#[derive(Debug, Serialize, TS)]
pub struct Protection {
    pub kind: String,
    pub personal_paise: i64,
    pub employer_paise: i64,
    pub required_paise: i64,
    pub gap_paise: i64,
}
/// One thing to look at, and where it is put right: a page, or (`#tax`) that part of the assumptions.
#[derive(Debug, Serialize, TS)]
pub struct ReviewStep {
    pub text: String,
    pub to: &'static str,
}
#[derive(Debug, Serialize, TS)]
pub struct Review {
    pub runway: Runway,
    pub wealth: Wealth,
    pub retirement: Option<Retirement>,
    pub scenarios: Vec<Scenario>,
    pub policies: Vec<Protection>,
    pub actions: Vec<ReviewStep>,
    pub tax_paise: i64,
    pub budget_margin_paise: i64,
}
pub fn review(i: &PlanInput, p: &Plan) -> Review {
    let f = &i.planning;
    let r = runway(i, p);
    let w = wealth(i);
    let retirement = forecasts::retirement(f, 0);
    let b = &p.budget;
    let margin = capacity(b, f, 0);
    let mut actions: Vec<ReviewStep> = vec![];
    let mut step = |to: &'static str, text: String| actions.push(ReviewStep { text, to });
    if p.cash.free < 0 || p.accounts.iter().any(|a| a.gap.is_some()) {
        step("/money", "Resolve uncovered cash and card obligations in Money.".into())
    }
    let deficit = margin.min(budget_balance(b));
    if deficit < 0 {
        step("/money/budget", format!(
            "Reduce the monthly budget by at least {}.",
            format_inr(deficit.saturating_neg())
        ))
    }
    if p.cash.alloc_unfunded > 0 {
        step("/money", format!(
            "{} of the planned savings transfer is unfunded.",
            format_inr(p.cash.alloc_unfunded)
        ))
    }
    if i.cards.iter().any(|c| c.due_now > 0 && c.due_date.is_some_and(|d| d < i.today)) || f.revolving > 0 {
        step("/money/cards", "Review overdue or revolving card balances before taking on new debt.".into());
    }
    if let Some(d) = date(&f.tax_due)
        && (d - i.today).whole_days() <= 30
    {
        step("#tax", format!(
            "Review tax for {} by {}. Reconcile any payments.",
            if f.tax_year.is_empty() { "this year" } else { &f.tax_year },
            d
        ));
    } else if f.tax_left() > 0 {
        step("#tax", format!(
            "{} set aside for tax. Reconcile payments and update the estimate.",
            format_inr(f.tax_left())
        ))
    } else if f.tax_year.is_empty() {
        step("#tax", "Check your annual tax estimate and expected withholding.".into())
    }
    if f.essentials == 0 {
        step("#safety", "Confirm essential living costs including food, housing, health and transport.".into())
    }
    if r.gap_paise > 0 {
        step("/money/goals", format!("Build another {} of accessible emergency money.", format_inr(r.gap_paise)))
    }
    for policy in &f.policies {
        if let Some(d) = date(&policy.renewal)
            && (d - i.today).whole_days() <= 30
        {
            step("#insurance", format!("Check {} renewal on {}.", policy.name, d));
        }
    }
    if f.policies.is_empty() || f.health_target == 0 || f.disability_target == 0 {
        step("#insurance", "Check independent health and disability cover, life insurance and family needs.".into())
    }
    let life = w
        .debt_paise
        .saturating_add(f.support + f.future_needs)
        .saturating_sub(f.available_for_family)
        .max(0);
    let mut policies = vec![];
    for (kind, target) in [
        ("health", f.health_target),
        ("parents", f.parents_target),
        ("life", life),
        ("disability", f.disability_target),
    ] {
        let cover = |job| {
            f.policies
                .iter()
                .filter(|p| p.kind == kind && p.employer == job && date(&p.renewal).is_none_or(|d| d >= i.today))
                .map(|p| p.cover)
                .sum::<i64>()
        };
        let gap = (target - cover(false) - cover(true)).max(0);
        if gap > 0 {
            step("#insurance", format!("Review {kind} cover, {} below target.", format_inr(gap)))
        }
        policies.push(Protection {
            kind: kind.into(),
            personal_paise: cover(false),
            employer_paise: cover(true),
            required_paise: target,
            gap_paise: gap,
        });
    }
    if let Some(t) = &retirement {
        if t.gap_paise > 0 {
            step("#retirement", format!(
                "Review a retirement contribution gap of {} per month.",
                format_inr(t.gap_paise)
            ))
        }
    } else if f.age > 0 && f.retirement_spend > 0 {
        step("#retirement", "Retirement projection exceeds the supported range. Review the assumptions.".into())
    } else {
        step("#retirement", "Set your age and retirement spending to estimate your pension needs.".into())
    }
    let scenarios = forecasts::stress(i, p, &r, &w);
    Review {
        runway: r,
        wealth: w,
        retirement,
        scenarios,
        policies,
        actions,
        tax_paise: f.tax_left(),
        budget_margin_paise: margin,
    }
}

//! "Can I afford it?" over the next 12 pay periods, on the engine's own figures (Stage 3).
//!
//! 1. **Now:** from personal money that is both left and safe to spend (the live plan's figures,
//!    money moved back from envelopes included, S3-R14, and take backs still waiting to move, which
//!    are on their way to it, S3-R35), less this period's EMI instalments, held
//!    back always (S3-R25) and owed even when more than is free (S3-R28: no floor); a named envelope first; else by pausing envelopes whose money has not
//!    moved this month (each counted for what planning again with it made really frees, S3-R23),
//!    then taking back from what they hold, lowest priority first.
//! 2. **Later:** the first number of months `k` (1..=12) where putting `ceil(need / k)` a month into
//!    a new envelope fits each walked month's room, pausing each envelope at most once over the
//!    whole plan when a month needs it ([`super::ahead`]).
//! 3. **EMI:** its monthly amount (integer maths, whole rupees) must fit the room of each month it
//!    runs (up to 24), and its fee with GST the personal money free now.
//!
//! Never a need: only envelopes (`bucket = Wants`) are paused or taken from. Every answer's how line
//! sums. Pure: the input, its plan and the ask in, the answer out.

use serde::{Deserialize, Serialize};
use time::Date;

use super::ahead::{held_now, walk, MonthAhead, AHEAD_MONTHS};
use super::calendar::{first_of_month, month_word};
use super::goals::GoalPlan;
use super::how::{format_inr, How, Term};
use super::input::{GoalBucket, GoalIn, PlanInput};
use super::wants::{apply, decide, preview, WantAction};
use super::{plan_unforecast as plan_of, Plan};

/// GST on a processing fee (18%).
const GST_BPS: i64 = 1_800;
/// The longest EMI asked about (M5).
pub const MAX_EMI_MONTHS: i64 = 24;
/// The highest yearly rate asked about (60%).
pub const MAX_RATE_BPS: i64 = 6_000;

/// When the money is wanted: now, or by a money month (a month index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    Now,
    Month(i32),
}

/// How it is paid (serde as the old `Pay`, M5: rate and fee default to 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, ts_rs::TS)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Pay {
    #[default]
    Now,
    Emi {
        /// 1..=24.
        months: i64,
        /// Yearly interest, 0..=6000; 0 for a "no-cost" EMI.
        #[serde(default)]
        rate_bps: i64,
        /// Processing fee (GST is added on top).
        #[serde(default)]
        fee_paise: i64,
    },
}

/// What is asked: a price, when, an envelope saved for it, and how it is paid.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ts_rs::TS)]
pub struct AffordAsk {
    pub price_paise: i64,
    #[serde(default)]
    pub when: When,
    #[serde(default)]
    pub envelope_id: Option<String>,
    #[serde(default)]
    pub pay: Pay,
}

/// Why an ask is refused: each is a 422 naming its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AffordRefusal {
    /// The price is 0 or less.
    Price,
    /// An EMI's months are outside 1..=24.
    Months,
    /// An EMI's yearly rate is outside 0..=6000 basis points.
    Rate,
    /// An EMI's processing fee is below 0.
    Fee,
}

impl AffordRefusal {
    pub fn field(self) -> &'static str {
        match self {
            Self::Price => "price_paise",
            Self::Months => "months",
            Self::Rate => "rate_bps",
            Self::Fee => "fee_paise",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Price => "The price must be more than ₹0.",
            Self::Months => "An EMI runs 1 to 24 months.",
            Self::Rate => "The yearly rate must be 0% to 60%.",
            Self::Fee => "The fee can't be below ₹0.",
        }
    }
}

/// Whether `ask` can be answered (M5: 25 to 60 months is refused until Stage 5's MCP).
pub fn check(ask: &AffordAsk) -> Result<(), AffordRefusal> {
    if ask.price_paise <= 0 {
        return Err(AffordRefusal::Price);
    }
    if let Pay::Emi { months, rate_bps, fee_paise } = ask.pay {
        if !(1..=MAX_EMI_MONTHS).contains(&months) {
            return Err(AffordRefusal::Months);
        }
        if !(0..=MAX_RATE_BPS).contains(&rate_bps) {
            return Err(AffordRefusal::Rate);
        }
        if fee_paise < 0 {
            return Err(AffordRefusal::Fee);
        }
    }
    Ok(())
}

/// The answer in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    FitsNow,
    FitsIf,
    FitsLater,
    #[serde(rename = "not_within_12")]
    NotWithin12,
    EmiFits,
    EmiRisky,
    EmiTooMuch,
}

/// Pause an envelope this month, or take money back out of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Pause,
    TakeBack,
}

/// One thing to do so it fits. Never a need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct AffordStep {
    pub kind: StepKind,
    pub goal_id: String,
    pub name: String,
    pub paise: i64,
    /// "Want B is ready in May, not March." / "Want B is ready a month later" / "pause Want B in
    /// January".
    pub effect: String,
}

/// What FitsLater's one tap does. With no envelope named, it makes a new envelope that saves
/// `monthly_paise` a month (a set monthly amount, F-I8, so it asks exactly that from next period),
/// full by `by`. With one named (`goal_id`, S3-R24), it makes no new one: that envelope's monthly
/// becomes `monthly_paise` and its target `target_paise` (the price).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NewEnvelope {
    pub goal_id: Option<String>,
    pub name: Option<String>,
    pub target_paise: i64,
    pub monthly_paise: i64,
    #[ts(type = "string")]
    pub by: Date,
}

/// What an EMI really costs, and how it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct EmiOut {
    pub monthly_paise: i64,
    pub months: i64,
    pub fees_paise: i64,
    pub total_paise: i64,
    pub extra_paise: i64,
    #[ts(type = "string")]
    pub until: Date,
    /// "Estimated instalments of ₹2,611 a month on your card until June".
    pub kept_text: String,
    pub assessment: String,
    pub warnings: Vec<String>,
}

/// The answer: what fits and how, said plainly, with the sum behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct AffordAnswer {
    pub verdict: Verdict,
    pub headline: String,
    /// A second sentence: what it costs, or what it would take (F-I7: never in a how line).
    pub say: String,
    pub how: How,
    pub steps: Vec<AffordStep>,
    #[ts(type = "string | null")]
    /// FitsLater: the payday the last month's money arrives.
    pub month: Option<Date>,
    /// FitsLater: what to put aside a month; NotWithin12: what 12 months would take; EMI: the EMI.
    pub monthly_paise: i64,
    pub new_envelope: Option<NewEnvelope>,
    pub emi: Option<EmiOut>,
}

/// The monthly EMI on `principal` over `months` at `rate_bps` a year, in integer maths: the smallest
/// whole-rupee amount `M` such that `months` months of `balance += ceil(balance × rate / 120_000);
/// balance −= M` end at or below 0. At 0% it is `ceil(principal / months)` to the whole rupee (M13).
pub fn emi_monthly(principal: i64, rate_bps: i64, months: i64) -> i64 {
    if principal <= 0 {
        return 0;
    }
    let (p, n, rate) = (i128::from(principal), i128::from(months.max(1)), i128::from(rate_bps.max(0)));
    let rupees = |paise: i128| (paise + 99) / 100;
    let ceil_div = |a: i128, b: i128| (a + b - 1) / b;
    let pays_off = |m_rupees: i128| {
        let m = m_rupees * 100;
        let mut balance = p;
        for _ in 0..n {
            if balance > 0 {
                balance += ceil_div(balance * rate, 120_000);
            }
            balance -= m;
        }
        balance <= 0
    };
    // The 0% amount never pays off a loan with interest, and the whole loan plus a month's interest
    // always does in the first month.
    let (mut lo, mut hi) = (rupees(ceil_div(p, n)), rupees(p + ceil_div(p * rate, 120_000)));
    if rate == 0 {
        hi = lo;
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if pays_off(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (lo * 100).min(i128::from(i64::MAX)) as i64
}

/// What a fee costs with GST (18%).
pub fn with_gst(fee: i64) -> i64 {
    fee.saturating_add(fee.saturating_mul(GST_BPS) / 10_000)
}

/// Personal money that is both left in the budget and there in cash.
fn raw_free(p: &Plan) -> i64 {
    p.spending.personal_left_paise.min(p.safe_to_spend.paise)
}

/// `input` once every take back that can move has landed in the spending account.
fn landed(input: &PlanInput, plan: &Plan) -> PlanInput {
    let mut out = input.clone();
    for t in plan.wants.take_backs.iter().filter(|t| t.can_move) {
        if let Ok(d) = decide(&out, plan, &WantAction::MovedBack { take_back_id: t.id.clone() }, &mut String::new) {
            apply(&mut out, &d.writes);
        }
    }
    out
}

/// What the take backs still waiting to move add to personal money once they land, found by
/// planning again with them moved (ruling 2026-12-22-left-to-spend). An overrun, Dates, savings or
/// a bill the money is already needed for takes its part first, so that part is never offered twice.
fn arriving(input: &PlanInput, plan: &Plan) -> i64 {
    let total = plan.wants.take_backs.iter().filter(|t| t.can_move).map(|t| t.amount_paise).fold(0i64, i64::saturating_add);
    if total <= 0 {
        return 0;
    }
    raw_free(&plan_of(&landed(input, plan))).saturating_sub(raw_free(&plan_of(input))).clamp(0, total)
}

/// The writes that take `paise` out of an envelope for spending.
fn take_back_writes(input: &PlanInput, plan: &Plan, goal_id: &str, paise: i64, id: &str) -> Result<Vec<super::wants::WantWrite>, super::wants::WantRefusal> {
    let saved = plan.budget.goals.iter().find(|g| g.id == goal_id).map_or(0, |g| g.saved_paise);
    let action = WantAction::TakeBack { goal_id: goal_id.to_string(), amount_paise: paise, to_spending: true, expect_saved_paise: saved };
    decide(input, plan, &action, &mut || id.to_string()).map(|d| d.writes)
}

/// Take backs that bring `need`, from what each envelope holds, in the order given: the last one
/// partial. `None` when they don't hold that much.
fn take_from<'a>(held: &[(Envelope<'a>, i64)], need: i64) -> Option<Vec<(Envelope<'a>, i64)>> {
    let (mut left, mut out) = (need, Vec::new());
    for &(e, holds) in held {
        let take = holds.min(left).max(0);
        if take > 0 {
            out.push((e, take));
            left -= take;
        }
    }
    (left <= 0).then_some(out)
}

/// What `takes` add to personal money once moved, on `input` (nothing in it waiting to move).
fn takes_free(input: &PlanInput, takes: &[(Envelope, i64)]) -> i64 {
    let before = plan_of(input);
    let (mut next, mut p) = (input.clone(), before.clone());
    for (n, ((g, _), paise)) in takes.iter().enumerate() {
        if let Ok(writes) = take_back_writes(&next, &p, &g.id, *paise, &format!("afford-{n}")) {
            apply(&mut next, &writes);
            p = plan_of(&next);
        }
    }
    raw_free(&plan_of(&landed(&next, &p))).saturating_sub(raw_free(&before))
}

/// The answer to `ask` on the plan of `input`. A refused ask ([`check`]) is not answered here.
pub fn afford(input: &PlanInput, plan: &Plan, ask: &AffordAsk) -> AffordAnswer {
    let horizon = match ask.pay {
        Pay::Emi { months, .. } => months.clamp(1, MAX_EMI_MONTHS) as usize,
        _ => AHEAD_MONTHS,
    };
    let ahead = walk(input, plan, horizon);
    // S3-R25: this period's EMI instalments are held back, always.
    let held = held_now(input, super::budget::money_month_for(input, plan.period.start));
    let raw = plan.spending.personal_left_paise.min(plan.safe_to_spend.paise).max(0);
    // S3-R35 (M2): take backs still waiting to move are money already coming to personal, so asking
    // again never proposes a second take back: for as much as they really free once moved.
    // A pending transfer may have lost its backing since it was requested.
    let waiting = || plan.wants.take_backs.iter().filter(|t| t.can_move);
    let coming = arriving(input, plan);
    // S3-R28: no floor. An instalment held back is owed: free below it is a shortfall the steps
    // must cover too.
    let free = raw.saturating_add(coming).saturating_sub(held);
    let named = ask.envelope_id.as_deref().and_then(|id| envelope(input, plan, id));
    // M5 (a): the owed sentence names the envelope only when it gives more than ₹0.
    let named_name = named.filter(|(g, p)| plan.funding.funded_of(&g.id, p.saved_paise) > 0).map(|(g, _)| g.name.clone());
    let at = Ask { input, plan, price: ask.price_paise, free, held, raw, coming, named, ahead: &ahead };
    let mut v = match ask.pay {
        Pay::Emi { months, rate_bps, fee_paise } => at.emi(months, rate_bps, fee_paise),
        Pay::Now => match ask.when {
            // A month still to come is planned for; this month (or one gone) is now.
            When::Month(m) if ahead.first().is_some_and(|a| m >= a.month) => match ahead.iter().position(|a| a.month >= m) {
                Some(i) => at.later(Some(i + 1)),
                // Beyond the months walked: not within 12 months (Minor 3), never the 12th.
                None => at.beyond(m),
            },
            _ => at.now().unwrap_or_else(|| at.later(None)),
        },
    };
    // S3-R31 (amended): below ₹0 free, the instalment is owed beyond what is free; every answer says
    // so once. A FitsIf's steps (pauses, take backs) free money that goes to it first, whatever they are.
    if free < 0 {
        let owed = format_inr(-free);
        let said = if v.verdict == Verdict::FitsIf {
            {
            // A named envelope's money pays part of it too (S3-R31 amended, 2).
            let who = named_name.map_or_else(|| "these steps".to_string(), |n| format!("{n} and these steps"));
            format!("{owed} of what {who} free goes to the EMI instalment your personal money doesn't cover.")
        }
        } else {
            format!("{owed} of this month's EMI instalment isn't covered by your personal money free.")
        };
        v.say = if v.say.is_empty() { said } else { format!("{said} {}", v.say) };
    }
    // S3-R35: an answer that leans on money still to move says to move it first.
    if coming > 0 && matches!(v.verdict, Verdict::FitsNow | Verdict::FitsIf) && ask.price_paise > free.saturating_sub(coming) {
        let mut names: Vec<&str> = Vec::new();
        for t in waiting() {
            let n = t.name.as_str();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let said = format!("{} is on its way from {}: move it first.", format_inr(coming), names.join(" and "));
        v.say = if v.say.is_empty() { said } else { format!("{} {said}", v.say) };
    }
    v
}

/// A live envelope and the plan's figures for it.
type Envelope<'a> = (&'a GoalIn, &'a GoalPlan);

fn envelope<'a>(input: &'a PlanInput, plan: &'a Plan, id: &str) -> Option<Envelope<'a>> {
    let g = input.goals.iter().find(|g| g.id == id && g.bucket == GoalBucket::Wants)?;
    Some((g, plan.budget.goals.iter().find(|p| p.id == id)?))
}

/// A pause in the plan to save up: (month, envelope id, name, share).
type LaterPause = (usize, String, String, i64);

struct Ask<'a> {
    input: &'a PlanInput,
    plan: &'a Plan,
    price: i64,
    /// Personal money both left and safe to spend, less the EMI instalments held back: below ₹0
    /// when the instalment is more than is free (S3-R28, owed all the same).
    free: i64,
    /// This period's EMI instalments, held back (S3-R25).
    held: i64,
    /// Personal money both left and safe to spend, before the hold (never below ₹0).
    raw: i64,
    /// Take backs still waiting to move: on their way to personal money (S3-R35). In `free`.
    coming: i64,
    named: Option<Envelope<'a>>,
    ahead: &'a [MonthAhead],
}

impl Ask<'_> {
    /// What the named envelope holds that is backed by cash (ruling 2026-12-21-funded-money):
    /// money awaiting funding is promised to cards and bills, never spendable.
    fn named_saved(&self) -> i64 {
        self.named.map_or(0, |(g, p)| self.backed(g, p))
    }

    /// An envelope's funded money.
    fn backed(&self, g: &super::input::GoalIn, p: &super::goals::GoalPlan) -> i64 {
        self.plan.funding.funded_of(&g.id, p.saved_paise)
    }

    /// `{Month}` for money month `m`.
    fn month(&self, m: i32) -> String {
        month_word(first_of_month(m), self.input.today)
    }

    /// The how line's start: personal money free, and the named envelope.
    /// Personal money free now: left and safe to spend, less the EMI instalments held back (S3-R25,
    /// its own term so the owner sees why); below ₹0 when the instalment is more than is free (S3-R28).
    fn have(&self) -> How {
        let raw = self.raw;
        let mut how = How::new(Term::new("Personal money free", raw));
        if self.coming > 0 {
            how = how.plus("Coming back from envelopes", self.coming);
        }
        if self.held > 0 {
            how = how.minus("EMI instalment held back", self.held);
        }
        match self.named {
            Some((g, p)) => how.plus(g.name.clone(), self.backed(g, p)),
            None => how,
        }
    }

    fn answer(&self, verdict: Verdict, headline: String, how: How) -> AffordAnswer {
        AffordAnswer { verdict, headline, say: String::new(), how, steps: Vec::new(), month: None, monthly_paise: 0, new_envelope: None, emi: None }
    }

    /// Paying now, or `None` when even every envelope would not cover it.
    fn now(&self) -> Option<AffordAnswer> {
        let price = self.price;
        if let Some((g, _)) = self.named
            && self.named_saved() > 0
            && price <= self.free.saturating_add(self.named_saved())
        {
            let headline = if price <= self.named_saved() { format!("Fits from {}", g.name) } else { format!("Fits from {} and your personal money", g.name) };
            return Some(self.answer(Verdict::FitsNow, headline, self.have().minus("Price", price).equals("Left")));
        }
        if price <= self.free {
            return Some(self.answer(Verdict::FitsNow, "Fits from your personal money".into(), self.have().minus("Price", price).equals("Left")));
        }
        // Envelopes lowest priority first (the last in the list first), the named one left out.
        let mut envelopes: Vec<Envelope> = self
            .input
            .goals
            .iter()
            .filter(|g| g.bucket == GoalBucket::Wants && self.named.is_none_or(|(n, _)| n.id != g.id))
            .filter_map(|g| envelope(self.input, self.plan, &g.id))
            .collect();
        envelopes.sort_by(|(a, _), (b, _)| (b.priority, &b.name, &b.id).cmp(&(a.priority, &a.name, &a.id)));
        // Pauses first: an envelope whose money has not moved this month gives its share back. Each
        // is decided by planning again with it made (S3-R23): it counts for what it really frees
        // (Safe to Spend may not rise when the month's move is short of cash), and one that frees
        // nothing is not offered.
        // Planned with what is on its way already there, as `coming` counts it.
        let mut paused = if self.coming > 0 || self.plan.wants.take_backs.iter().any(|t| t.can_move) { landed(self.input, self.plan) } else { self.input.clone() };
        let base = raw_free(&plan_of(&paused));
        let given = raw_free(self.plan).saturating_add(self.coming);
        let free_of = |p: &Plan| given.saturating_add(raw_free(p).saturating_sub(base)).saturating_sub(self.held);
        // Before the hold: what a pause frees goes first to the EMI instalment held back.
        let total_of = |p: &Plan| given.saturating_add(raw_free(p).saturating_sub(base)).max(0);
        let mut paused_plan = self.plan.clone();
        let mut free = self.free;
        let mut total = self.raw.saturating_add(self.coming);
        // (kind, envelope, what it frees, what of its share refills the EMI hold)
        let mut steps: Vec<(StepKind, Envelope, i64, i64)> = Vec::new();
        for &(g, p) in &envelopes {
            if price.saturating_sub(free).saturating_sub(self.named_saved()) <= 0 {
                break;
            }
            if g.skipped || g.moved_this_period() > 0 || p.this_month_paise <= 0 {
                continue;
            }
            let Ok(d) = decide(&paused, &paused_plan, &WantAction::Pause { goal_id: g.id.clone() }, &mut String::new) else { continue };
            let mut next = paused.clone();
            apply(&mut next, &d.writes);
            let next_plan = plan_of(&next);
            let gain = free_of(&next_plan).saturating_sub(free);
            if gain > 0 {
                let next_total = total_of(&next_plan);
                let refill = next_total.min(self.held).saturating_sub(total.min(self.held)).max(0);
                steps.push((StepKind::Pause, (g, p), gain, refill));
                (paused, paused_plan, free, total) = (next, next_plan, free + gain, next_total);
            }
        }
        // Then take backs from what they hold, the last one partial.
        // What they bring fills what the account is already short of first (an overrun, Dates, the
        // month's savings, a bill), so they bring that too (ruling 2026-12-22-left-to-spend).
        let short = price.saturating_sub(free).saturating_sub(self.named_saved());
        let mut already_short = 0;
        if short > 0 {
            let held: Vec<(Envelope, i64)> = envelopes.iter().map(|&(g, p)| ((g, p), self.backed(g, p).max(0))).collect();
            let all = held.iter().map(|h| h.1).fold(0i64, i64::saturating_add);
            take_from(&held, short)?;
            already_short = all.saturating_sub(takes_free(&paused, &held.iter().copied().filter(|h| h.1 > 0).collect::<Vec<_>>())).clamp(0, all);
            for (e, take) in take_from(&held, short.saturating_add(already_short))? {
                steps.push((StepKind::TakeBack, e, take, 0));
            }
        }
        // A take back's effect is the preview's, on the plan with the pauses made.
        let mut how = self.have();
        let mut out = Vec::new();
        for (kind, (g, gp), paise, refill) in &steps {
            let effect = match kind {
                // T4 note: a pause that frees less than its share because part of it refills the
                // EMI instalment held back says so.
                StepKind::Pause if *refill > 0 => format!(
                    "{} is ready a month later; {} of its {} refills the EMI instalment held back",
                    g.name,
                    format_inr(*refill),
                    format_inr(gp.this_month_paise)
                ),
                StepKind::Pause => format!("{} is ready a month later", g.name),
                StepKind::TakeBack => preview(&paused, &paused_plan, &g.id, *paise).map_or_else(|_| String::new(), |v| v.text.split_once("? ").map_or(v.text.clone(), |(_, rest)| rest.to_string())),
            };
            how = match kind {
                StepKind::Pause => how.plus(format!("Pause {}", g.name), *paise),
                StepKind::TakeBack => how.plus(format!("Take back from {}", g.name), *paise),
            };
            out.push(AffordStep { kind: *kind, goal_id: g.id.clone(), name: g.name.clone(), paise: *paise, effect });
        }
        let pauses: Vec<&str> = steps.iter().filter(|s| s.0 == StepKind::Pause).map(|s| s.1 .0.name.as_str()).collect();
        let mut parts = Vec::new();
        if !pauses.is_empty() {
            parts.push(format!("pause {}", pauses.join(" and ")));
        }
        for (_, (g, _), paise, _) in steps.iter().filter(|s| s.0 == StepKind::TakeBack) {
            parts.push(format!("take back {} from {}", format_inr(*paise), g.name));
        }
        if already_short > 0 {
            how = how.minus("Already short", already_short);
        }
        let mut v = self.answer(Verdict::FitsIf, format!("Fits if you {}", parts.join(" and ")), how.minus("Price", price).equals("Left"));
        if already_short > 0 {
            v.say = format!("{} of what you take back covers what is already short in your spending.", format_inr(already_short));
        }
        v.steps = out;
        Some(v)
    }

    /// Saving up: the first `k` that passes (only `asked` first, when a month was asked).
    fn later(&self, asked: Option<usize>) -> AffordAnswer {
        let need = self.price.saturating_sub(self.named_saved()).max(0);
        let n = self.ahead.len();
        let per = |k: usize| if need <= 0 { 0 } else { (need - 1) / k as i64 + 1 };
        let fits = |k: usize| self.fits(k, per(k)).ok();
        if let Some(k) = asked.filter(|&k| (1..=n).contains(&k))
            && let Some(pauses) = fits(k)
        {
            return self.fits_later(k, per(k), pauses, String::new());
        }
        let prefix = asked.map(|k| format!("Not by {}. ", self.month(self.ahead[k.clamp(1, n.max(1)) - 1].month))).unwrap_or_default();
        match (1..=n).find_map(|k| fits(k).map(|p| (k, p))) {
            Some((k, pauses)) => self.fits_later(k, per(k), pauses, prefix),
            None => self.not_within(need),
        }
    }

    /// Whether `x` a month fits each of the first `k` months, and the pauses it takes: (month,
    /// envelope id, name, share), each envelope at most once over the whole plan, lowest priority
    /// first. Otherwise the first month it does not fit: (month, its room, what pauses add there).
    fn fits(&self, k: usize, x: i64) -> Result<Vec<LaterPause>, (usize, i64, i64)> {
        let mut pauses: Vec<LaterPause> = Vec::new();
        for (j, m) in self.ahead.iter().enumerate().take(k) {
            let mut have = m.room_paise;
            let mut candidates: Vec<&(String, String, i64, i64)> = m
                .envelopes
                .iter()
                .filter(|e| e.3 > 0 && self.named.is_none_or(|(g, _)| g.id != e.0) && !pauses.iter().any(|p| p.1 == e.0))
                .collect();
            candidates.sort_by(|a, b| (b.2, &b.1, &b.0).cmp(&(a.2, &a.1, &a.0)));
            for e in candidates {
                if have >= x {
                    break;
                }
                have = have.saturating_add(e.3);
                pauses.push((j, e.0.clone(), e.1.clone(), e.3));
            }
            if have < x {
                return Err((j, m.room_paise, have.saturating_sub(m.room_paise)));
            }
        }
        Ok(pauses)
    }

    fn fits_later(&self, k: usize, x: i64, pauses: Vec<(usize, String, String, i64)>, prefix: String) -> AffordAnswer {
        let last = &self.ahead[k - 1];
        let when = self.month(last.month);
        let names: Vec<&str> = pauses.iter().map(|p| p.2.as_str()).collect();
        let tail = if names.is_empty() { String::new() } else { format!(", and pause {} once", names.join(" and ")) };
        let headline = format!("{prefix}Fits in {when} if you put {} a month{tail}", format_inr(x));
        let mut how = How::new(Term::new(format!("Saved ({k} × {})", format_inr(x)), x.saturating_mul(k as i64)));
        if let Some((g, p)) = self.named {
            how = how.plus(g.name.clone(), self.backed(g, p));
        }
        let mut v = self.answer(Verdict::FitsLater, headline, how.minus("Price", self.price).equals("Left over"));
        v.say = format!("Put {} a month into a new envelope from {} to {when}.", format_inr(x), self.month(self.ahead[0].month));
        v.steps = pauses
            .into_iter()
            .map(|(j, goal_id, name, paise)| AffordStep { kind: StepKind::Pause, effect: format!("pause {name} in {}", self.month(self.ahead[j].month)), goal_id, name, paise })
            .collect();
        v.month = Some(last.start);
        v.monthly_paise = x;
        v.new_envelope = Some(NewEnvelope { goal_id: self.named.map(|(g, _)| g.id.clone()), name: self.named.map(|(g, _)| g.name.clone()), target_paise: self.price, monthly_paise: x, by: last.start });
        v
    }

    /// A month past the 12 walked: not within 12 months (Minor 3). When an even amount over the 12
    /// would cover it, its how line says so (`Saved (12 × X) − Price = Left over`); else as
    /// [`Self::not_within`].
    fn beyond(&self, m: i32) -> AffordAnswer {
        let need = self.price.saturating_sub(self.named_saved()).max(0);
        let n = self.ahead.len().max(1);
        let x = if need <= 0 { 0 } else { (need - 1) / n as i64 + 1 };
        if self.fits(self.ahead.len(), x).is_err() {
            return self.not_within(need);
        }
        let mut how = How::new(Term::new(format!("Saved ({n} × {})", format_inr(x)), x.saturating_mul(n as i64)));
        if let Some((g, p)) = self.named {
            how = how.plus(g.name.clone(), self.backed(g, p));
        }
        let mut v = self.answer(Verdict::NotWithin12, "Not within 12 months".into(), how.minus("Price", self.price).equals("Left over"));
        v.say = format!("{} is more than 12 months ahead; {} a month for {n} months would cover it.", self.month(m), format_inr(x));
        v.monthly_paise = x;
        v
    }

    /// Not within 12 months, and what it would take: price − Σ room = short when 12 months of room
    /// fall short (F-I7, Minor 1), else the lean month's line (S3-R26). Short is always positive.
    fn not_within(&self, need: i64) -> AffordAnswer {
        let room = self.ahead.iter().map(|m| m.room_paise).fold(0i64, i64::saturating_add);
        let months = self.ahead.len().max(1) as i64;
        let x = if need <= 0 { 0 } else { (need - 1) / months + 1 };
        // 12 months hold enough, but one month is too lean for an even amount: that month's line,
        // `X a month − room in {Month} = short` (S3-R26).
        if room >= need
            && let Err((j, lean, paused)) = self.fits(self.ahead.len(), x)
        {
            let when = self.month(self.ahead[j].month);
            let mut how = How::new(Term::new(format!("{} a month", format_inr(x)), x)).minus(format!("Room in {when}"), lean);
            if paused > 0 {
                how = how.minus(format!("Pauses in {when}"), paused);
            }
            let mut v = self.answer(Verdict::NotWithin12, "Not within 12 months".into(), how.equals("Short"));
            v.say = format!("It would take {} a month for {months} months, but {when} has room for only {}.", format_inr(x), format_inr(lean.saturating_add(paused)));
            v.monthly_paise = x;
            return v;
        }
        // Price − room (− the named envelope) = short, a positive shortfall (Minor 1).
        let mut how = How::new(Term::new("Price", self.price)).minus(format!("Room over {months} months"), room);
        if let Some((g, p)) = self.named {
            how = how.minus(g.name.clone(), self.backed(g, p));
        }
        let mut v = self.answer(Verdict::NotWithin12, "Not within 12 months".into(), how.equals("Short"));
        v.say = format!("It would take {} a month for {months} months, against {} you could put aside in that time.", format_inr(x), format_inr(room));
        v.monthly_paise = x;
        v
    }

    /// On EMI: it fits when the monthly amount fits each month it runs (up to 24) and the fee fits
    /// now. Never pauses or takes back.
    fn emi(&self, months: i64, rate_bps: i64, fee_paise: i64) -> AffordAnswer {
        let months = months.max(1);
        let monthly = emi_monthly(self.price, rate_bps, months);
        let fees = with_gst(fee_paise.max(0));
        let total = monthly.saturating_mul(months).saturating_add(fees);
        let extra = total.saturating_sub(self.price);
        // The first instalment is the first walked month's (the next statement's).
        let first = self
            .ahead
            .first()
            .map_or_else(|| super::budget::money_month_for(self.input, self.plan.period.until), |a| a.month);
        let until = first_of_month(first.saturating_add(months as i32 - 1));
        let kept_text = format!(
            "Estimated instalments of {} a month on your card until {}",
            format_inr(monthly),
            month_word(until, self.input.today)
        );
        let fails = self.ahead.iter().find(|m| monthly > m.room_paise || m.balance_paise < 0);
        let (verdict, headline) = match fails {
            Some(m) if m.balance_paise < 0 => (
                Verdict::EmiTooMuch,
                format!(
                    "The budget is already short by {} in {}",
                    format_inr(m.balance_paise.saturating_neg()),
                    self.month(m.month)
                ),
            ),
            Some(m) => (
                Verdict::EmiTooMuch,
                format!(
                    "Not on this EMI: {} a month is more than you could put aside in {}",
                    format_inr(monthly),
                    self.month(m.month)
                ),
            ),
            // A fee must be payable now, without relying on pending take backs.
            None if fees > 0 && fees > self.free.saturating_sub(self.coming) => (
                Verdict::EmiTooMuch,
                format!(
                    "Not on this EMI: its fee of {} is more than your personal money free now",
                    format_inr(fees)
                ),
            ),
            None if self.plan.cash.free < 0
                || self.raw < self.held
                || self.plan.accounts.iter().any(|a| a.gap.is_some())
                || super::planning::capacity(&self.plan.budget, &self.input.planning, 0) < 0
                || super::planning::budget_balance(&self.plan.budget) < 0 =>
            {
                (Verdict::EmiTooMuch, "Existing obligations are underfunded".into())
            }
            None if self.input.planning.revolving > 0
                || self
                    .input
                    .cards
                    .iter()
                    .any(|c| c.due_now > 0 && c.due_date.is_some_and(|d| d < self.input.today)) =>
            {
                (Verdict::EmiTooMuch, "Clear overdue or revolving card debt first".into())
            }
            None => (Verdict::EmiFits, format!("{} a month for {months} months", format_inr(monthly))),
        };
        let how = How::new(Term::new(
            format!("EMIs ({months} × {})", format_inr(monthly)),
            monthly.saturating_mul(months),
        ))
        .plus("Fee and GST", fees)
        .minus("Price", self.price)
        .equals("Extra cost");
        let mut v = self.answer(verdict, headline, how);
        v.say = if extra > 0 {
            format!("Costs {} more than paying now (interest, fee and GST)", format_inr(extra))
        } else {
            "No extra cost over paying now".into()
        };
        v.monthly_paise = monthly;
        let runway = super::planning::runway(self.input, self.plan);
        let mut warnings = vec![];
        if let Some(m) = self.ahead.iter().find(|m| monthly > m.stressed_paise) {
            warnings.push(format!(
                "A 20% income cut leaves a shortfall of {} in {}.",
                format_inr(monthly.saturating_sub(m.stressed_paise)),
                self.month(m.month)
            ));
        }
        if self.input.planning.essentials == 0 {
            warnings.push("Confirm essential expenses before borrowing.".into())
        }
        let short = runway
            .target_paise
            .saturating_add(monthly.saturating_mul(months.min(self.input.planning.target_months)))
            .saturating_sub(runway.emergency_paise);
        if short > 0 {
            warnings.push(format!("Emergency cover would be {} below target.", format_inr(short)))
        }
        if self.plan.cash.alloc_unfunded > 0 || self.plan.pots.savings.short_paise > 0 {
            warnings.push("Current savings need replenishing.".into())
        }
        let assessment = if verdict == Verdict::EmiTooMuch {
            "Unaffordable"
        } else if !warnings.is_empty() {
            "Financially risky"
        } else if self.ahead.iter().any(|m| monthly > m.room_paise / 2) {
            "Affordable with trade-offs"
        } else {
            "Comfortable"
        };
        if verdict == Verdict::EmiFits && !warnings.is_empty() {
            v.verdict = Verdict::EmiRisky;
            v.headline = format!("Financially risky · {}", v.headline);
        }
        v.emi = Some(EmiOut {
            assessment: assessment.into(),
            warnings,
            monthly_paise: monthly,
            months,
            fees_paise: fees,
            total_paise: total,
            extra_paise: extra,
            until,
            kept_text,
        });
        v
    }

}

#[cfg(test)]
#[path = "afford_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "afford_props.rs"]
mod props;

//! Insights from the user's own transactions: failed payments owed back, bank charges, double
//! charges, unusual months, a money-health score and a spend-to-payday range. Pure: no DB, no
//! clock. The caller passes `today`, the liquid balance and the next payday in. Money is paise.
//!
//! Failed payments are owed back within the RBI turnaround time (P2P T+1, P2M T+5). An unknown
//! rail uses the shorter T+1 so that a claim is never missed. Late payments accrue ₹100 a day.

use std::collections::{BTreeMap, BTreeSet};

use rand::{rngs::StdRng, Rng, SeedableRng};
use serde::Serialize;
use time::{Date, Duration};

use crate::alerts::normalize;
use crate::planner::{cycle::day_in_month_offset, dates::month_key_of_index, life::inr, month_index};

/// A transaction as the insights need it.
#[derive(Debug, Clone, PartialEq)]
pub struct Txn {
    pub txn_id: String,
    pub on: Date,
    pub debit: bool,
    pub amount: i64,
    pub merchant: Option<String>,
    /// Category label; `transfer` marks card bill payments and other known transfers.
    pub category: String,
    pub raw_text: Option<String>,
}

/// Seed for the spend-to-payday bootstrap, so the same data gives the same range.
pub const SEED: u64 = 0x5EED_2026;

const TRANSFER: &str = "transfer";
const P2P_TAT_DAYS: i64 = 1;
const P2M_TAT_DAYS: i64 = 5;
const COMPENSATION_PER_DAY_PAISE: i64 = 10_000;
const REVERSAL_WINDOW_DAYS: i64 = 30;
const CHARGES_WINDOW_DAYS: i64 = 365;
/// Debits at or above ₹25,000 are not "daily discretionary" spend.
const BIG_TICKET_PAISE: i64 = 2_500_000;
const SPEND_WINDOW_DAYS: i64 = 90;
const SIMULATIONS: usize = 500;
const TARGET_SAVINGS_BPS: i64 = 2_000;
/// Most health-score points a savings-rate shortfall can cost.
const SAVINGS_PENALTY_MAX: f64 = 30.0;
/// Most health-score points a thin emergency cover can cost.
const EMERGENCY_PENALTY_MAX: f64 = 25.0;
/// Health-score points lost for swinging income.
const SWINGING_INCOME_PENALTY: f64 = 10.0;
/// Health-score points lost for costly charges.
const COSTLY_CHARGES_PENALTY: f64 = 10.0;
/// Health-score points lost for a month spent beyond what came in.
const OVERSPENT_PENALTY: f64 = 15.0;
const TARGET_EMERGENCY_TENTHS: i64 = 30;
const CV_ALERT_BPS: i64 = 2_500;
const CHARGES_ALERT_PAISE: i64 = 200_000;
const MERCHANT_WORDS: &[&str] = &[
    "store", "pvt", "ltd", "merchant", "bharatpe", "razorpay", "payu", "swiggy", "zomato", "amazon",
    "flipkart", "bigbasket", "blinkit", "zepto", "netflix", "spotify", "mart", "restaurant", "cafe",
];
const FAILED_WORDS: &[&str] = &["failed", "declined", "unsuccessful", "reversal pending", "will be reversed"];
const REVERSAL_WORDS: &[&str] = &["reversal", "refund", "reversed"];
/// Fee needle (lower case) -> label. Checked in order; the first match wins.
const FEE_LABELS: &[(&str, &str)] = &[
    ("annual fee", "Annual fee"),
    ("late payment fee", "Late payment fee"),
    ("finance charge", "Finance charge"),
    ("interest", "Interest"),
    ("sms charge", "SMS charges"),
    ("atm fee", "ATM fee"),
    ("forex markup", "Forex markup"),
    ("processing fee", "Processing fee"),
];

fn haystack(t: &Txn) -> String {
    format!("{} {}", t.merchant.as_deref().unwrap_or(""), t.raw_text.as_deref().unwrap_or("")).to_lowercase()
}

fn has_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| text.contains(*n))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

fn has_merchant_word(text: &str) -> bool {
    words(text).any(|w| MERCHANT_WORDS.contains(&w))
}

pub(super) fn median(mut values: Vec<i64>) -> i64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let n = values.len();
    if n % 2 == 1 { values[n / 2] } else { (values[n / 2 - 1] + values[n / 2]) / 2 }
}

/// Median absolute deviation from `centre`.
fn mad(values: &[i64], centre: i64) -> i64 {
    median(values.iter().map(|v| (v - centre).abs()).collect())
}

// ---------- rail and refunds ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Rail {
    P2p,
    P2m,
    Unknown,
}

impl Rail {
    fn tat_days(self) -> i64 {
        match self {
            Rail::P2m => P2M_TAT_DAYS,
            Rail::P2p | Rail::Unknown => P2P_TAT_DAYS,
        }
    }
}

fn is_person_handle(handle: &str) -> bool {
    handle.starts_with("ok") || matches!(handle, "ybl" | "ibl" | "axl" | "paytm")
}

/// The payment rail from lower-case merchant/raw text. A VPA with a person-like handle whose name
/// has no merchant words is P2P; merchant words otherwise mean P2M.
pub fn rail_of(text: &str) -> Rail {
    let lower = text.to_lowercase();
    let person = lower
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '"' | '\'' | '<' | '>'))
        .map(|tok| tok.trim_end_matches('.'))
        .filter_map(|tok| tok.split_once('@'))
        .any(|(name, handle)| is_person_handle(handle) && !has_merchant_word(name));
    if person {
        Rail::P2p
    } else if has_merchant_word(&lower) {
        Rail::P2m
    } else {
        Rail::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RefundStatus {
    Waiting,
    Overdue,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refund {
    pub txn_id: String,
    pub occurred_on: String,
    pub amount_paise: i64,
    pub merchant: Option<String>,
    pub rail: Rail,
    pub due_by: String,
    pub days_overdue: i64,
    pub compensation_paise: i64,
    pub status: RefundStatus,
}

/// Failed debits not yet reversed. A credit of the same amount that mentions a reversal or refund,
/// dated within 30 days after the debit, clears one debit (each credit clears at most one).
pub fn refunds(txns: &[Txn], today: Date) -> Vec<Refund> {
    let reversals: Vec<&Txn> = txns
        .iter()
        .filter(|t| !t.debit && has_any(&haystack(t), REVERSAL_WORDS))
        .collect();
    let mut failed: Vec<&Txn> = txns
        .iter()
        .filter(|t| t.debit && has_any(&haystack(t), FAILED_WORDS))
        .collect();
    failed.sort_by_key(|t| t.on);

    let mut used: BTreeSet<usize> = BTreeSet::new();
    let mut out = Vec::new();
    for d in failed {
        let rail = rail_of(&haystack(d));
        let due = d.on + Duration::days(rail.tat_days());
        let cleared = reversals
            .iter()
            .enumerate()
            .find(|(i, r)| {
                !used.contains(i)
                    && r.amount == d.amount
                    && r.on >= d.on
                    && (r.on - d.on).whole_days() <= REVERSAL_WINDOW_DAYS
            })
            .map(|(i, _)| i);
        if let Some(i) = cleared {
            used.insert(i);
            continue;
        }
        let overdue = (today - due).whole_days().max(0);
        out.push(Refund {
            txn_id: d.txn_id.clone(),
            occurred_on: d.on.to_string(),
            amount_paise: d.amount,
            merchant: d.merchant.clone(),
            rail,
            due_by: due.to_string(),
            days_overdue: overdue,
            compensation_paise: overdue * COMPENSATION_PER_DAY_PAISE,
            status: if overdue > 0 { RefundStatus::Overdue } else { RefundStatus::Waiting },
        });
    }
    out
}

// ---------- charges ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChargeItem {
    pub label: String,
    pub amount_paise: i64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Charges {
    pub last_12m_paise: i64,
    pub items: Vec<ChargeItem>,
}

/// The label of a fee debit. A GST line that names a fee (e.g. "GST on annual fee") groups with
/// that fee; any other GST-on-fee line is "GST on fees".
pub fn charge_label(text: &str) -> Option<&'static str> {
    if let Some(&(_, label)) = FEE_LABELS.iter().find(|(needle, _)| text.contains(*needle)) {
        return Some(label);
    }
    (text.contains("gst") && text.contains("fee")).then_some("GST on fees")
}

/// Fee debits in the last 12 months, grouped by label, largest first.
pub fn charges(txns: &[Txn], today: Date) -> Charges {
    let since = today - Duration::days(CHARGES_WINDOW_DAYS);
    let mut by_label: BTreeMap<&'static str, (i64, usize)> = BTreeMap::new();
    for t in txns.iter().filter(|t| t.debit && t.on >= since && t.on <= today) {
        if let Some(label) = charge_label(&haystack(t)) {
            let e = by_label.entry(label).or_insert((0, 0));
            e.0 = e.0.saturating_add(t.amount);
            e.1 += 1;
        }
    }
    let mut items: Vec<ChargeItem> = by_label
        .into_iter()
        .map(|(label, (amount_paise, count))| ChargeItem { label: label.to_string(), amount_paise, count })
        .collect();
    items.sort_by(|a, b| b.amount_paise.cmp(&a.amount_paise).then_with(|| a.label.cmp(&b.label)));
    let last_12m_paise = items.iter().fold(0_i64, |acc, i| acc.saturating_add(i.amount_paise));
    Charges { last_12m_paise, items }
}

// ---------- duplicates ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Duplicate {
    pub merchant: String,
    /// The amount of ONE charge.
    pub amount_paise: i64,
    pub occurred_on: String,
    /// How many identical charges were seen that day.
    pub count: usize,
    pub txn_ids: Vec<String>,
}

/// Debits that look like one charge recorded twice. Transfers excluded. Two debits of the same
/// amount are the same charge when they share a merchant and a day, or when one was typed in by
/// hand (no bank text), the other came from the bank within a day of it, and they share a word
/// ("Shell petrol" / "SHELL PETROL BANDRA", "Car battery" / "AMARON BATTERY POINT") or a category.
/// Round amounts repeat too often for the amount and day alone to say it.
pub fn duplicates(txns: &[Txn]) -> Vec<Duplicate> {
    let debits: Vec<&Txn> = txns.iter().filter(|t| t.debit && t.category != TRANSFER).collect();
    let key = |t: &Txn| t.merchant.as_deref().map(normalize).unwrap_or_default();
    let words = |t: &Txn| -> BTreeSet<String> { key(t).split(' ').filter(|w| w.len() >= 3).map(str::to_string).collect() };
    let same = |a: &Txn, b: &Txn| {
        if a.amount != b.amount {
            return false;
        }
        let exact = a.on == b.on && !key(a).is_empty() && key(a) == key(b);
        let hand_and_bank = a.raw_text.is_some() != b.raw_text.is_some() && (a.on - b.on).whole_days().abs() <= 1;
        let alike = !words(a).is_disjoint(&words(b)) || (a.category == b.category && a.category != "uncategorized");
        exact || (hand_and_bank && alike)
    };
    // A debit joins the first group whose every member it matches: a hand entry alike to two
    // different bank charges must not chain those two into one "duplicate".
    let mut groups: Vec<Vec<&Txn>> = Vec::new();
    for t in debits {
        match groups.iter_mut().find(|g| g.iter().all(|o| same(o, t))) {
            Some(g) => g.push(t),
            None => groups.push(vec![t]),
        }
    }
    let mut out: Vec<Duplicate> = groups
        .into_iter()
        .filter(|g| g.len() >= 2)
        .map(|g| {
            let named = g.iter().find(|t| t.raw_text.is_some()).unwrap_or(&g[0]);
            Duplicate {
                merchant: named.merchant.clone().or_else(|| g.iter().find_map(|t| t.merchant.clone())).unwrap_or_default(),
                amount_paise: g[0].amount,
                occurred_on: g[0].on.to_string(),
                count: g.len(),
                txn_ids: g.iter().map(|t| t.txn_id.clone()).collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| (a.occurred_on.as_str(), a.amount_paise, a.merchant.as_str()).cmp(&(b.occurred_on.as_str(), b.amount_paise, b.merchant.as_str())));
    out
}

// ---------- unusual months ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unusual {
    pub category: String,
    /// YYYY-MM
    pub month: String,
    pub amount_paise: i64,
    /// Median of the previous 6 months.
    pub typical_paise: i64,
}

/// A completed month whose debit total in a category is above median + 3 x MAD of the previous 6
/// calendar months (missing months count as zero), and by at least a quarter and ₹1,000. Needs at
/// least 4 non-zero months in that window.
/// The month in progress is skipped because it is not complete.
/// Smallest rupee margin over the usual month that counts as unusual (₹1,000).
const UNUSUAL_MIN_MARGIN_PAISE: i64 = 100_000;

pub fn unusual(txns: &[Txn], today: Date) -> Vec<Unusual> {
    let current = month_index(today);
    let mut by_cat: BTreeMap<&str, BTreeMap<i32, i64>> = BTreeMap::new();
    for t in txns.iter().filter(|t| t.debit && t.category != TRANSFER) {
        let m = month_index(t.on);
        if m >= current {
            continue;
        }
        let e = by_cat.entry(t.category.as_str()).or_default().entry(m).or_insert(0);
        *e = e.saturating_add(t.amount);
    }
    let mut out = Vec::new();
    for (category, months) in &by_cat {
        for (&m, &amount) in months {
            let window: Vec<i64> = (m - 6..m).map(|p| months.get(&p).copied().unwrap_or(0)).collect();
            if window.iter().filter(|v| **v > 0).count() < 4 {
                continue;
            }
            let typical = median(window.clone());
            let spread = mad(&window, typical);
            // A floor on the margin: when spending barely varies (MAD ≈ 0) a few rupees over the
            // usual would otherwise be "unusual". Needs 3×MAD, a quarter over usual, and ₹1,000.
            let margin = spread.saturating_mul(3).max(typical / 4).max(UNUSUAL_MIN_MARGIN_PAISE);
            if amount > typical.saturating_add(margin) {
                out.push(Unusual {
                    category: category.to_string(),
                    month: month_key_of_index(m),
                    amount_paise: amount,
                    typical_paise: typical,
                });
            }
        }
    }
    out.sort_by(|a, b| b.month.cmp(&a.month).then_with(|| a.category.cmp(&b.category)));
    out
}

// ---------- health ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Impact {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Action {
    pub text: String,
    pub impact: Impact,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Health {
    /// 0..=100.
    pub score: i64,
    pub savings_rate_bps: Option<i64>,
    pub emergency_months_tenths: Option<i64>,
    pub income_cv_bps: Option<i64>,
    /// Ranked by impact, at most 4.
    pub actions: Vec<Action>,
}

/// (credits, debits) per completed calendar month, keyed by month index. Credits that are only
/// money moving (transfers, refunds, investment proceeds) are not income, so they are left out.
/// Debits stay whole: a card-bill payment is the only trace of card spend when no card statement
/// is imported.
fn monthly(txns: &[Txn], today: Date) -> BTreeMap<i32, (i64, i64)> {
    let current = month_index(today);
    let mut map: BTreeMap<i32, (i64, i64)> = BTreeMap::new();
    for t in txns.iter().filter(|t| month_index(t.on) < current) {
        let e = map.entry(month_index(t.on)).or_insert((0, 0));
        if t.debit {
            e.1 = e.1.saturating_add(t.amount);
        } else if !matches!(t.category.as_str(), TRANSFER | "refund" | "investments") {
            e.0 = e.0.saturating_add(t.amount);
        }
    }
    map
}

/// Population coefficient of variation in basis points. None with fewer than 2 values.
fn cv_bps(values: &[i64]) -> Option<i64> {
    if values.len() < 2 {
        return None;
    }
    let n = values.len() as f64;
    let mean = values.iter().map(|v| *v as f64).sum::<f64>() / n;
    if mean <= 0.0 {
        return None;
    }
    let var = values.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / n;
    Some((var.sqrt() / mean * 10_000.0).round() as i64)
}

/// The figures the health score and its advice are worked out from.
struct HealthFacts {
    liquid: i64,
    avg_credits: i64,
    avg_debits: i64,
    avg_surplus: i64,
    savings_rate_bps: Option<i64>,
    /// Months of spending the liquid balances cover, in tenths.
    emergency: Option<i64>,
    income_cv: Option<i64>,
    charges: Charges,
    /// This month (once pay is in) or last month spent more than came in: (which, by how much).
    overspent: Option<(&'static str, i64)>,
}

/// (money in, spending) for one month: in leaves out transfers, refunds and investments;
/// spending is what `alerts::is_spending` counts, less refunds.
fn in_and_spent(txns: &[Txn], month: i32) -> (i64, i64) {
    txns.iter().filter(|t| month_index(t.on) == month).fold((0_i64, 0_i64), |(inc, sp), t| match (t.debit, t.category.as_str()) {
        (true, c) if crate::alerts::is_spending(c) => (inc, sp.saturating_add(t.amount)),
        (false, "refund") => (inc, sp.saturating_sub(t.amount)),
        (false, c) if !matches!(c, TRANSFER | "investments" | "lent") => (inc.saturating_add(t.amount), sp),
        _ => (inc, sp),
    })
}

/// The month spent beyond its money in: this month once some pay has come in (before that it
/// is only early), else last month.
fn overspent(txns: &[Txn], today: Date) -> Option<(&'static str, i64)> {
    let current = month_index(today);
    let (now_in, now_spent) = in_and_spent(txns, current);
    if now_in > 0 && now_spent > now_in {
        return Some(("This month", now_spent - now_in));
    }
    let (last_in, last_spent) = in_and_spent(txns, current - 1);
    (last_spent > last_in && last_in > 0).then_some(("Last month", last_spent - last_in))
}

impl HealthFacts {
    fn of(txns: &[Txn], liquid_paise: i64, today: Date) -> Self {
        let months = monthly(txns, today);
        let current = month_index(today);
        let (credits, debits) = (current - 3..current)
            .filter_map(|m| months.get(&m).copied())
            .fold((0_i64, 0_i64), |(c, d), (mc, md)| (c.saturating_add(mc), d.saturating_add(md)));
        let avg_debits = debits / 3;
        let incomes: Vec<i64> = (current - 6..current).filter_map(|m| months.get(&m).map(|v| v.0)).filter(|c| *c > 0).collect();
        HealthFacts {
            liquid: liquid_paise,
            avg_credits: credits / 3,
            avg_debits,
            avg_surplus: (credits - debits) / 3,
            savings_rate_bps: (credits > 0).then(|| (credits - debits).saturating_mul(10_000) / credits),
            emergency: (avg_debits > 0).then(|| liquid_paise.max(0).saturating_mul(10) / avg_debits),
            income_cv: cv_bps(&incomes),
            charges: charges(txns, today),
            overspent: overspent(txns, today),
        }
    }

    fn low_savings_rate(&self) -> Option<i64> {
        self.savings_rate_bps.filter(|r| *r < TARGET_SAVINGS_BPS)
    }

    fn low_emergency_cover(&self) -> Option<i64> {
        self.emergency.filter(|t| *t < TARGET_EMERGENCY_TENTHS)
    }

    fn swinging_income(&self) -> Option<i64> {
        self.income_cv.filter(|cv| *cv > CV_ALERT_BPS)
    }

    fn costly_charges(&self) -> bool {
        self.charges.last_12m_paise > CHARGES_ALERT_PAISE
    }

    /// 100, less points for each shortfall (see [`health`]).
    fn score(&self) -> i64 {
        let mut score = 100.0_f64;
        if let Some(rate) = self.low_savings_rate() {
            score -= ((TARGET_SAVINGS_BPS - rate) as f64 * SAVINGS_PENALTY_MAX / TARGET_SAVINGS_BPS as f64).min(SAVINGS_PENALTY_MAX);
        }
        if let Some(t) = self.low_emergency_cover() {
            score -= ((TARGET_EMERGENCY_TENTHS - t) as f64 * EMERGENCY_PENALTY_MAX / TARGET_EMERGENCY_TENTHS as f64).min(EMERGENCY_PENALTY_MAX);
        }
        if self.swinging_income().is_some() {
            score -= SWINGING_INCOME_PENALTY;
        }
        if self.costly_charges() {
            score -= COSTLY_CHARGES_PENALTY;
        }
        if self.overspent.is_some() {
            score -= OVERSPENT_PENALTY;
        }
        score.round().clamp(0.0, 100.0) as i64
    }

    fn refund_action(open_refunds: &[Refund]) -> Option<Action> {
        if open_refunds.is_empty() {
            return None;
        }
        let total = open_refunds.iter().fold(0_i64, |acc, r| acc.saturating_add(r.amount_paise));
        let overdue = open_refunds.iter().filter(|r| r.status == RefundStatus::Overdue).count();
        Some(Action {
            text: match overdue {
                0 => format!("Watch {} of failed payments that haven't been reversed yet.", inr(total)),
                1 => format!("Chase {} of failed payments that haven't been reversed; one is past its refund deadline.", inr(total)),
                n => format!("Chase {} of failed payments that haven't been reversed; {n} are past their refund deadline.", inr(total)),
            },
            impact: if overdue > 0 { Impact::High } else { Impact::Medium },
        })
    }

    fn emergency_action(&self) -> Option<Action> {
        let tenths = self.low_emergency_cover()?;
        let needed = (3 * self.avg_debits - self.liquid.max(0)).max(0);
        (needed > 0).then(|| Action {
            text: format!("Keep {} more in liquid balances to reach 3 months of spending.", inr(needed)),
            impact: if tenths < 10 { Impact::High } else { Impact::Medium },
        })
    }

    fn savings_action(&self) -> Option<Action> {
        let rate = self.low_savings_rate()?;
        let gap = self.avg_credits * TARGET_SAVINGS_BPS / 10_000 - self.avg_surplus;
        (gap > 0).then(|| Action {
            text: format!("Save {} more a month to keep 20% of your income.", inr(gap)),
            impact: if rate < 1_000 { Impact::High } else { Impact::Medium },
        })
    }

    fn charges_action(&self) -> Option<Action> {
        if !self.costly_charges() {
            return None;
        }
        let top = self.charges.items.first().map(|i| i.label.clone()).unwrap_or_default();
        Some(Action {
            text: format!(
                "Bank charges cost {} in the last 12 months, mostly {}. Ask the bank to waive or switch off the ones you do not need.",
                inr(self.charges.last_12m_paise),
                top
            ),
            impact: Impact::Medium,
        })
    }

    fn overspent_action(&self) -> Option<Action> {
        let (when, over) = self.overspent?;
        Some(Action {
            text: format!("{when} you spent {} more than came in. Find it before it lands on a card.", inr(over)),
            impact: Impact::High,
        })
    }

    fn income_action(&self) -> Option<Action> {
        let cv = self.swinging_income()?;
        Some(Action {
            text: format!("Your monthly income swings by about {}%. Plan spending on your lowest month and keep the emergency fund liquid.", cv / 100),
            impact: Impact::Medium,
        })
    }

    /// The advice, most important first, at most 4.
    fn actions(&self, open_refunds: &[Refund]) -> Vec<Action> {
        let mut actions: Vec<Action> = [Self::refund_action(open_refunds), self.overspent_action(), self.emergency_action(), self.savings_action(), self.charges_action(), self.income_action()]
            .into_iter()
            .flatten()
            .collect();
        if actions.is_empty() {
            actions.push(Action { text: "Nothing urgent: keep saving steadily.".to_string(), impact: Impact::Low });
        }
        actions.sort_by_key(|a| a.impact);
        actions.truncate(4);
        actions
    }
}

/// Money health. Score starts at 100 and loses points for:
/// - savings rate below 20% (up to 30, scaled by the shortfall),
/// - emergency cover below 3 months (up to 25, scaled),
/// - income CV above 25% (10),
/// - bank charges above ₹2,000 in 12 months (10),
/// - spending beyond money in this month (once pay is in) or last month (15).
///
/// Savings rate and emergency cover use the last 3 completed months. Income CV uses the last 6.
/// Missing data gives no penalty and no number.
pub fn health(txns: &[Txn], liquid_paise: i64, open_refunds: &[Refund], today: Date) -> Health {
    let facts = HealthFacts::of(txns, liquid_paise, today);
    Health {
        score: facts.score(),
        savings_rate_bps: facts.savings_rate_bps,
        emergency_months_tenths: facts.emergency,
        income_cv_bps: facts.income_cv,
        actions: facts.actions(open_refunds),
    }
}

// ---------- spend to payday ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SpendToPayday {
    pub days: i64,
    pub p10_paise: i64,
    pub p50_paise: i64,
    pub p90_paise: i64,
}

fn end_of_month(d: Date) -> Date {
    day_in_month_offset(d, 1, 1) - Duration::days(1)
}

/// Bootstrap of the discretionary spend until the next payday. Daily totals from the last 90 days
/// (excluding transfers and debits of ₹25,000 or more) are resampled `days` times per simulation.
/// `next_payday` None (or not after today) means the end of the month. None when there is no
/// discretionary debit in the window.
pub fn spend_to_payday(txns: &[Txn], today: Date, next_payday: Option<Date>, seed: u64) -> Option<SpendToPayday> {
    let payday = match next_payday.filter(|p| *p > today) {
        Some(p) => p,
        None => {
            let eom = end_of_month(today);
            if eom > today { eom } else { end_of_month(today + Duration::days(1)) }
        }
    };
    let days = (payday - today).whole_days().max(1);

    let start = today - Duration::days(SPEND_WINDOW_DAYS);
    let mut daily = vec![0_i64; SPEND_WINDOW_DAYS as usize];
    let mut seen = false;
    for t in txns.iter().filter(|t| {
        t.debit && t.category != TRANSFER && t.amount < BIG_TICKET_PAISE && t.on >= start && t.on < today
    }) {
        let idx = (t.on - start).whole_days() as usize;
        daily[idx] = daily[idx].saturating_add(t.amount);
        seen = true;
    }
    if !seen {
        return None;
    }

    let mut rng = StdRng::seed_from_u64(seed);
    let len = daily.len();
    let mut sums = Vec::with_capacity(SIMULATIONS);
    for _ in 0..SIMULATIONS {
        let mut total = 0_i64;
        for _ in 0..days {
            total = total.saturating_add(daily[rng.gen_range(0..len)]);
        }
        sums.push(total);
    }
    sums.sort_unstable();
    let pct = |p: usize| sums[(sums.len() - 1) * p / 100];
    Some(SpendToPayday { days, p10_paise: pct(10), p50_paise: pct(50), p90_paise: pct(90) })
}

// ---------- everything ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsightsOut {
    pub refunds: Vec<Refund>,
    pub charges: Charges,
    pub duplicates: Vec<Duplicate>,
    pub unusual: Vec<Unusual>,
    pub health: Health,
    pub spend_to_payday: Option<SpendToPayday>,
}

/// Runs every insight. `next_payday` None means end of month.
pub fn build(txns: &[Txn], liquid_paise: i64, next_payday: Option<Date>, today: Date) -> InsightsOut {
    let refunds = refunds(txns, today);
    InsightsOut {
        charges: charges(txns, today),
        duplicates: duplicates(txns),
        unusual: unusual(txns, today),
        health: health(txns, liquid_paise, &refunds, today),
        spend_to_payday: spend_to_payday(txns, today, next_payday, SEED),
        refunds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
    }

    fn today() -> Date {
        d(2026, 11, 9)
    }

    fn txn(id: &str, on: Date, debit: bool, amount: i64, merchant: Option<&str>, category: &str, raw: Option<&str>) -> Txn {
        Txn {
            txn_id: id.into(),
            on,
            debit,
            amount,
            merchant: merchant.map(Into::into),
            category: category.into(),
            raw_text: raw.map(Into::into),
        }
    }

    #[test]
    fn failed_p2p_debit_is_due_next_day_and_accrues_compensation() {
        let txns = [txn("t1", d(2026, 11, 1), true, 145_000, Some("rahul.k@okaxis"), "uncategorized", Some("UPI payment to rahul.k@okaxis failed"))];
        let r = refunds(&txns, today());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].rail, Rail::P2p);
        assert_eq!(r[0].due_by, "2026-11-02");
        assert_eq!(r[0].days_overdue, 7);
        assert_eq!(r[0].compensation_paise, 70_000);
        assert_eq!(r[0].status, RefundStatus::Overdue);
        // On the due day itself it is still waiting, with nothing owed.
        let r = refunds(&txns, d(2026, 11, 2));
        assert_eq!((r[0].status, r[0].days_overdue, r[0].compensation_paise), (RefundStatus::Waiting, 0, 0));
    }

    #[test]
    fn failed_p2m_debit_is_due_in_five_days() {
        let txns = [txn("t2", d(2026, 11, 1), true, 80_000, Some("SWIGGY"), "food", Some("Payment to SWIGGY failed"))];
        let r = refunds(&txns, d(2026, 11, 4));
        assert_eq!(r[0].rail, Rail::P2m);
        assert_eq!(r[0].due_by, "2026-11-06");
        assert_eq!((r[0].status, r[0].days_overdue), (RefundStatus::Waiting, 0));
        let r = refunds(&txns, today());
        assert_eq!((r[0].days_overdue, r[0].compensation_paise), (3, 30_000));
    }

    #[test]
    fn reversal_credit_clears_the_refund_but_other_amounts_do_not() {
        let failed = txn("t1", d(2026, 11, 1), true, 14_500, Some("rahul.k@okaxis"), "uncategorized", Some("UPI failed"));
        let other_amount = txn("c0", d(2026, 11, 3), false, 9_900, None, "uncategorized", Some("UPI reversal"));
        let reversal = txn("c1", d(2026, 11, 3), false, 14_500, None, "uncategorized", Some("UPI reversal of failed txn"));
        assert_eq!(refunds(&[failed.clone(), other_amount.clone()], today()).len(), 1);
        assert!(refunds(&[failed, other_amount, reversal], today()).is_empty());
    }

    #[test]
    fn fees_group_by_label_with_their_gst_and_ignore_old_ones() {
        let txns = [
            txn("f1", d(2026, 10, 20), true, 50_000, Some("HDFC Bank"), "uncategorized", Some("Annual fee debited for card")),
            txn("f2", d(2026, 10, 20), true, 9_000, Some("HDFC Bank"), "uncategorized", Some("GST on annual fee")),
            txn("f3", d(2025, 9, 1), true, 40_000, Some("HDFC Bank"), "uncategorized", Some("Annual fee debited")),
        ];
        let c = charges(&txns, today());
        assert_eq!(c.last_12m_paise, 59_000);
        assert_eq!(
            c.items.iter().map(|i| (i.label.as_str(), i.amount_paise, i.count)).collect::<Vec<_>>(),
            vec![("Annual fee", 59_000, 2)]
        );
    }

    #[test]
    fn duplicate_same_day_same_amount_is_flagged_once() {
        let txns = [
            txn("s1", d(2026, 11, 2), true, 25_000, Some("Swiggy"), "food", None),
            txn("s2", d(2026, 11, 2), true, 25_000, Some("SWIGGY"), "food", None),
            txn("s3", d(2026, 11, 3), true, 25_000, Some("Swiggy"), "food", None),
            txn("x1", d(2026, 11, 4), true, 10_000, Some("Rent"), "transfer", None),
            txn("x2", d(2026, 11, 4), true, 10_000, Some("Rent"), "transfer", None),
        ];
        let dups = duplicates(&txns);
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].count, 2);
        assert_eq!(dups[0].amount_paise, 25_000, "amount is one charge, not the total");
        assert_eq!(dups[0].txn_ids, vec!["s1", "s2"]);
    }

    #[test]
    fn a_hand_entry_and_the_banks_text_for_it_are_a_duplicate() {
        let txns = [
            txn("h1", d(2026, 6, 10), true, 200_000, Some("Shell petrol"), "fuel", None),
            txn("b1", d(2026, 6, 9), true, 200_000, Some("SHELL PETROL BANDRA"), "fuel", Some("Rs 2000 spent...")),
            // Two bank texts a day apart are two charges.
            txn("b2", d(2026, 6, 20), true, 50_000, Some("Chaayos"), "food", Some("Rs 500 spent...")),
            txn("b3", d(2026, 6, 21), true, 50_000, Some("Chaayos"), "food", Some("Rs 500 spent...")),
            // A hand entry two days off is not the same charge.
            txn("h2", d(2026, 6, 23), true, 50_000, Some("Chai"), "food", None),
            // Nor is one the next day that names something else ("Office commute" vs a Subway lunch).
            txn("b4", d(2026, 6, 12), true, 24_000, Some("SUBWAY BKC"), "uncategorized", Some("Rs 240 spent...")),
            txn("h3", d(2026, 6, 11), true, 24_000, Some("Office commute"), "transport", None),
        ];
        let dups = duplicates(&txns);
        assert_eq!(dups.len(), 1, "{dups:?}");
        assert_eq!((dups[0].merchant.as_str(), dups[0].txn_ids.len()), ("SHELL PETROL BANDRA", 2));
    }

    #[test]
    fn a_hand_entry_does_not_chain_two_real_charges() {
        let txns = [
            txn("b1", d(2026, 6, 20), true, 50_000, Some("Chaayos"), "food", Some("Rs 500 spent...")),
            txn("h1", d(2026, 6, 20), true, 50_000, Some("Chai"), "food", None),
            txn("b2", d(2026, 6, 21), true, 50_000, Some("Chaayos"), "food", Some("Rs 500 spent...")),
        ];
        let dups = duplicates(&txns);
        assert_eq!(dups.len(), 1, "{dups:?}");
        assert_eq!(dups[0].txn_ids, vec!["b1", "h1"]);
    }

    #[test]
    fn unusual_month_is_flagged_and_a_normal_one_is_not() {
        let mut txns = Vec::new();
        // Food: Apr..Oct 2026 in hundreds of rupees; October spikes (₹15,000 vs a usual ₹10,000).
        let food = [100, 104, 96, 98, 102, 100, 150];
        for (i, k) in food.iter().enumerate() {
            txns.push(txn(&format!("f{i}"), d(2026, 4 + i as u8, 15), true, k * 10_000, Some("Cafe X"), "food", None));
        }
        // Groceries: only 3 months of data plus a spike, so not enough history.
        for (i, k) in [1, 1, 1, 50].iter().enumerate() {
            txns.push(txn(&format!("g{i}"), d(2026, 7 + i as u8, 10), true, k * 1_000, Some("Mart"), "groceries", None));
        }
        let u = unusual(&txns, today());
        assert_eq!(u.len(), 1, "{u:?}");
        assert_eq!((u[0].category.as_str(), u[0].month.as_str()), ("food", "2026-10"));
        assert_eq!((u[0].amount_paise, u[0].typical_paise), (1_500_000, 1_000_000));
    }

    #[test]
    fn health_with_no_data_does_not_panic() {
        let h = health(&[], 0, &[], today());
        assert_eq!(h.score, 100);
        assert_eq!((h.savings_rate_bps, h.emergency_months_tenths, h.income_cv_bps), (None, None, None));
        assert_eq!(h.actions.len(), 1);
        assert_eq!(h.actions[0].impact, Impact::Low);
    }

    #[test]
    fn a_month_spent_beyond_its_income_is_not_nothing_urgent() {
        // Pay in, and more than it spent this month (a transfer and an SIP aren't spending).
        let txns = vec![
            txn("pay", d(2026, 11, 1), false, 10_000_000, Some("Employer"), "income", None),
            txn("rent", d(2026, 11, 2), true, 9_000_000, Some("Landlord"), "rent", None),
            txn("tv", d(2026, 11, 3), true, 5_000_000, Some("Croma"), "shopping", None),
            txn("back", d(2026, 11, 4), false, 1_000_000, Some("Croma"), "refund", None),
            txn("sip", d(2026, 11, 4), true, 2_000_000, Some("ICCL"), "investments", None),
            txn("move", d(2026, 11, 4), true, 3_000_000, None, "transfer", None),
        ];
        let h = health(&txns, 0, &[], today());
        assert_eq!(h.score, 85);
        assert_eq!(h.actions[0].impact, Impact::High);
        assert!(h.actions[0].text.starts_with("This month you spent ₹30,000 more"), "{:?}", h.actions);
        // Before any pay has come in, a month's spending is only early.
        let early: Vec<Txn> = txns.into_iter().filter(|t| t.debit).collect();
        assert_eq!(health(&early, 0, &[], today()).score, 100);
    }

    #[test]
    fn savings_rate_and_score_follow_the_documented_maths() {
        let mut txns = Vec::new();
        for m in [8u8, 9, 10] {
            txns.push(txn("c", d(2026, m, 5), false, 5_000_000, Some("Employer"), "salary", None));
            txns.push(txn("d", d(2026, m, 10), true, 4_000_000, Some("Rent"), "bills", None));
        }
        // The current month is not a full month, so it must not count.
        txns.push(txn("now", d(2026, 11, 2), false, 9_000_000, Some("Employer"), "salary", None));
        let h = health(&txns, 0, &[], today());
        // (15M - 12M) / 15M = 20%: exactly on target, no savings penalty.
        assert_eq!(h.savings_rate_bps, Some(2_000));
        // No emergency money against 4M a month of spending: 0 tenths, a 25 point penalty.
        assert_eq!(h.emergency_months_tenths, Some(0));
        assert_eq!(h.score, 75);
        assert!(h.actions.iter().any(|a| a.text.starts_with("Keep")));
    }

    #[test]
    fn transfers_and_refunds_credited_are_not_income_for_the_savings_rate() {
        let mut txns = Vec::new();
        for m in [8u8, 9, 10] {
            txns.push(txn("c", d(2026, m, 5), false, 5_000_000, Some("Employer"), "income", None));
            txns.push(txn("t", d(2026, m, 6), false, 9_000_000, Some("Me"), "transfer", None));
            txns.push(txn("f", d(2026, m, 7), false, 4_000_000, Some("Bank"), "investments", None));
            txns.push(txn("d", d(2026, m, 10), true, 4_000_000, Some("Rent"), "bills", None));
        }
        let h = health(&txns, 0, &[], today());
        assert_eq!(h.savings_rate_bps, Some(2_000));
    }

    #[test]
    fn bootstrap_is_deterministic_and_ordered() {
        let txns: Vec<Txn> = (1..=60)
            .map(|k| txn(&format!("b{k}"), today() - Duration::days(k), true, 1_000 * k, Some("Grocer"), "groceries", None))
            .collect();
        let payday = d(2026, 11, 20);
        let a = spend_to_payday(&txns, today(), Some(payday), SEED).unwrap();
        let b = spend_to_payday(&txns, today(), Some(payday), SEED).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.days, 11);
        assert!(a.p10_paise <= a.p50_paise && a.p50_paise <= a.p90_paise);
        assert!(a.p10_paise > 0);
        // With no payday given, the window runs to the end of the month.
        assert_eq!(spend_to_payday(&txns, today(), None, SEED).unwrap().days, 21);
    }

    #[test]
    fn no_transactions_gives_no_spend_estimate() {
        assert_eq!(spend_to_payday(&[], today(), None, 1), None);
        assert_eq!(build(&[], 0, None, today()).spend_to_payday, None);
    }

    #[test]
    fn rails_are_classified_from_the_payee() {
        assert_eq!(rail_of("upi payment to rahul.k@okaxis"), Rail::P2p);
        assert_eq!(rail_of("paid to swiggy@icici"), Rail::P2m);
        assert_eq!(rail_of("atm withdrawal"), Rail::Unknown);
    }

    #[test]
    fn median_and_mad_are_robust_to_one_outlier() {
        let v = vec![100, 101, 99, 100, 10_000];
        let m = median(v.clone());
        assert_eq!(m, 100);
        assert_eq!(mad(&v, m), 1);
    }

    #[test]
    fn a_steady_category_is_not_flagged_for_a_few_rupees_more() {
        let today = time::macros::date!(2026 - 11 - 09);
        let mut txns = Vec::new();
        // Six months at exactly ₹2,000 (MAD 0), then October at ₹2,300: not unusual.
        for (m, amount) in [(4u8, 200_000), (5, 200_000), (6, 200_000), (7, 200_000), (8, 200_000), (9, 200_000), (10, 230_000)] {
            txns.push(Txn {
                on: Date::from_calendar_date(2026, time::Month::try_from(m).unwrap(), 10).unwrap(),
                debit: true,
                amount,
                merchant: Some("Airtel".into()),
                category: "phone".into(),
                raw_text: None,
                txn_id: format!("t{m}"),
            });
        }
        assert!(unusual(&txns, today).is_empty());
    }

}

//! Safe-to-Spend engine. Pure: no DB, no clock. Everything comes in through `PlanInput`
//! and money is INTEGER paise (`i64`).
//!
//! The money model is two pots plus a ledger:
//!
//! * **Spending account (HDFC):** salary lands here, the SIP debits here, and what is left is the
//!   spending pot. Every card swipe should be matched by moving the same amount to the reserve.
//! * **Reserve account (Kotak):** savings, card bills and needs are paid from here.
//! * **Ledger (`moves`):** each "I moved it" / "already covered" / "skip this month" click.
//!   A bill is only "to move" for the part not yet covered.
//!
//! Safe to spend covers the CURRENT PAY PERIOD only (today up to the next payday); the next salary
//! is never used.

pub mod afford;
pub mod analytics;
pub mod autopost;
pub mod bills;
pub mod calibration;
pub mod card_alert;
pub mod checkin;
pub mod coming;
pub mod couple_goals;
pub mod wedding;
pub mod cycle;
pub mod dates;
pub mod diet;
pub mod discipline;
pub mod forecast;
pub mod goals;
pub mod habits;
pub mod history;
pub mod insights;
pub mod joy;
pub mod life;
pub mod education;
pub mod guidance;
pub mod lifeline;
pub mod merchant;
pub mod merchant_seed;
pub mod people;
pub mod projection;
pub mod reconcile;
pub mod recurring;
pub mod reminders;
pub mod review;
pub mod reward_fund;
pub mod road;
pub mod rewards;
pub mod spend;
pub mod spare;
pub mod surplus;
pub mod order;
pub mod streaks;
pub mod activity;
pub mod tax;
pub mod transfers;
pub mod week_digest;
pub mod work;
pub mod year_ahead;

use serde::Serialize;
use time::{Date, Duration, Month};

use cycle::{add_months, clamped, day_in_month_offset};

pub const STALE_AFTER_DAYS: i64 = 7;
/// `per_week` at or above this is "green" (₹2,000), unless the household set its own.
pub const GREEN_PER_WEEK_PAISE: i64 = 200_000;
/// An income landing on or after this day pays for the *next* month ("30 Oct" -> November money),
/// unless the household set its own.
pub const PAYS_NEXT_MONTH_FROM_DAY: u8 = 20;

/// The household's own rules where it has set them (`user_settings`); the defaults are the
/// constants above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Household {
    pub green_per_week: i64,
    pub pays_next_month_from_day: u8,
}

impl Default for Household {
    fn default() -> Self {
        Household { green_per_week: GREEN_PER_WEEK_PAISE, pays_next_month_from_day: PAYS_NEXT_MONTH_FROM_DAY }
    }
}
const URGENT_WITHIN_DAYS: i64 = 3;
/// Spending share of income when the user has not set an amount.
const DEFAULT_SPENDING_PCT: i64 = 20;

// ---------- input ----------

/// Which share of income a fixed payment is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Bucket {
    Needs,
    Savings,
    Wants,
    /// Saved for dates: a deposit into an account marked for Dates (a trips RD). Stored as a
    /// savings payment; the planner takes it out of the Dates pot instead of the savings.
    Dates,
}

impl Bucket {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "needs" => Some(Self::Needs),
            "savings" => Some(Self::Savings),
            "wants" => Some(Self::Wants),
            _ => None,
        }
    }
}

/// Default bucket for a category label (the user can override it per payment).
pub fn default_bucket(category: &str) -> Bucket {
    match category {
        "sip" | "rd" | "savings" | "investment" => Bucket::Savings,
        "subscription" | "donation" | "entertainment" | "shopping" | "dates" | "gifts" | "travel" => Bucket::Wants,
        _ => Bucket::Needs,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Spending,
    Reserve,
    Other,
}

impl Role {
    pub fn parse(s: &str) -> Self {
        match s {
            "spending" => Self::Spending,
            "reserve" => Self::Reserve,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Monthly,
    Yearly,
    /// Every `months` months (2-11), starting at month index `first` and never before it: a
    /// perfume every four months, a service every six. Like a yearly bill it is set aside evenly
    /// (a `months`th a month) and falls due only in its own months.
    Every { months: u8, first: i32 },
}

impl Freq {
    /// From the stored columns. A cadence that does not make sense (a yearly bill with a gap, a
    /// gap without a readable first month) falls back to the plainer reading rather than failing:
    /// monthly over-plans, which is the safe side.
    pub fn from_columns(frequency: &str, every_months: i64, first_month: Option<&str>) -> Freq {
        if frequency == "yearly" {
            return Freq::Yearly;
        }
        match (u8::try_from(every_months), first_month.and_then(parse_year_month)) {
            (Ok(months @ 2..=11), Some(first)) => Freq::Every { months, first },
            _ => Freq::Monthly,
        }
    }

    /// Whether a payment of this kind falls in `d`'s month.
    pub fn due_in(self, d: Date, due_month: Option<u8>) -> bool {
        match self {
            Freq::Monthly => true,
            Freq::Yearly => due_month.is_some_and(|m| m == d.month() as u8),
            Freq::Every { months, first } => {
                let mi = month_index(d);
                mi >= first && (mi - first) % i32::from(months) == 0
            }
        }
    }

    /// Months between one payment and the next, for set-aside maths: 12 for a yearly bill.
    pub fn period_months(self) -> i64 {
        match self {
            Freq::Monthly => 1,
            Freq::Yearly => 12,
            Freq::Every { months, .. } => i64::from(months),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AccountIn {
    pub id: String,
    pub name: String,
    pub balance: i64,
    pub locked: bool,
    pub role: Role,
    pub updated: Option<Date>,
}

#[derive(Debug, Clone)]
pub struct CommitmentIn {
    /// The stored commitment's id ("" in tests that never need it).
    pub id: String,
    pub label: String,
    pub amount: i64,
    /// Day of the month it is paid.
    pub day: u8,
    pub account_id: Option<String>,
    pub active: bool,
    pub bucket: Bucket,
    pub freq: Freq,
    /// 1-12, for yearly bills. `None` on a yearly bill = month unknown: it is set aside monthly
    /// but no due-date event is scheduled.
    pub due_month: Option<u8>,
    /// Where the money lands when this is a transfer to savings (an RD, an FD top-up...).
    pub to_account_id: Option<String>,
    /// Month index (`year * 12 + month0`), see [`month_index`].
    pub start_month: Option<i32>,
    pub end_month: Option<i32>,
    /// Month index a payment every few months was first due before it was put off (see
    /// [`put_off`]). Its money is already set aside, so nothing more is until it falls due.
    pub waiting_from: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct IncomeIn {
    #[allow(dead_code)] // shown by callers building inputs; the engine only needs amounts and days
    pub label: String,
    pub amount: i64,
    pub day: u8,
    pub account_id: Option<String>,
}

/// One card, with its bills, ledger coverage and (when known) spending this period.
#[derive(Debug, Clone)]
pub struct CardIn {
    pub card_id: String,
    pub name: String,
    pub due_now: i64,
    pub due_date: Option<Date>,
    pub next_bill_est: i64,
    pub next_due_date: Option<Date>,
    pub last_updated: Option<Date>,
    /// Account that pays this card's bill (usually the reserve).
    pub pay_from: Option<String>,
    /// Already moved to the reserve (or marked as already there) for the current / next bill.
    pub due_covered: i64,
    pub next_covered: i64,
    /// Spent on this card since the baseline snapshot; `None` when it can't be inferred.
    pub spent_this_period: Option<i64>,
    /// The date that baseline was taken. Spending before it is assumed to follow the pace of the
    /// allowance (we weren't watching yet).
    pub tracked_since: Option<Date>,
}

#[derive(Debug, Clone)]
pub struct SettingsIn {
    /// Monthly spending allowance as an amount. Wins over `spending_bps`.
    pub spending: Option<i64>,
    /// Monthly spending allowance as a share of income, in basis points (2500 = 25%).
    /// With neither set, the allowance is 20% of income.
    pub spending_bps: Option<i64>,
    /// Day of the month the savings/needs money should have reached the reserve.
    pub allocation_day: u8,
    /// Savings in the reserve that card bills must not eat; `None` = no floor.
    pub savings_floor: Option<i64>,
    /// Pay periods over which an overspend / shortfall is paid back.
    pub recovery_months: i64,
    pub household: Household,
}

/// What the ledger says about this period's savings top-up (needs + rest of savings -> reserve).
#[derive(Debug, Clone, Copy, Default)]
pub struct AllocationState {
    pub moved: i64,
    pub skipped: i64,
}

/// A date from Dates that is planned for later and still unpaid: its estimated cost is held back
/// from Safe to Spend until it is kept.
#[derive(Debug, Clone)]
pub struct PlannedDateIn {
    pub date: Date,
    pub label: String,
    /// Estimated cost in paise, less what the jar already covers.
    pub amount: i64,
}

#[derive(Debug, Clone)]
pub struct PlanInput {
    pub today: Date,
    pub accounts: Vec<AccountIn>,
    pub incomes: Vec<IncomeIn>,
    pub commitments: Vec<CommitmentIn>,
    pub cards: Vec<CardIn>,
    pub settings: SettingsIn,
    pub allocation: AllocationState,
    pub planned_dates: Vec<PlannedDateIn>,
    /// Goals not put away yet, with what is saved: needs fill from savings, wants from spending.
    pub goals: Vec<goals::GoalIn>,
    /// Spent from the spending account this period (UPI, debit card; not transfers, bills, EMIs,
    /// rent, investments or fees, which the plan already holds), less refunds. Counts against the
    /// allowance together with the cards' spending.
    pub bank_spent: i64,
    /// What a partner puts in each month (their "covers" in Dates), when they have said so. It is
    /// also listed among `incomes` on the salary's day; here it says how much of it is spending.
    pub partner: PartnerIn,
    /// Ids of the fixed payments seen paid from the spending account this period (`spend`).
    pub paid_commitments: Vec<String>,
    /// This month in Dates, when you share it with someone.
    pub dates: Option<DatesIn>,
    /// Money in the reserve put toward a yearly bill ahead of its calendar (`bill_set_asides`).
    pub bill_set_asides: Vec<BillSetAside>,
    /// Fixed payments paid in small bits through the month (`commitments.spread`), with what their
    /// debits have paid so far this period.
    pub spread: Vec<SpreadPaid>,
}

/// A spread fixed payment and what its debits have paid so far this period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpreadPaid {
    pub commitment_id: String,
    pub paid: i64,
}

impl PlanInput {
    /// For a spread fixed payment, what its debits have paid so far this period.
    pub fn spread_paid(&self, c: &CommitmentIn) -> Option<i64> {
        self.spread.iter().find(|s| s.commitment_id == c.id && !c.id.is_empty()).map(|s| s.paid)
    }
}

/// Money put toward the bill `commitment_id` falls due on `due`, beyond what its calendar saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillSetAside {
    pub commitment_id: String,
    pub due: Date,
    pub amount: i64,
}

/// This month in Dates: the monthly budget to spend (carry-over left out: what is left at payday
/// goes to savings; a trips RD left out too), what the partner covers of it (their money less what
/// goes into the RD), and what has gone on dates so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DatesIn {
    pub budget: i64,
    pub partner_covers: i64,
    pub spent: i64,
}

/// A partner's monthly money. All of it is for Dates: it joins the spending allowance, and a part
/// saved for dates (a trips RD) is a payment into an account marked for Dates ([`Bucket::Dates`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartnerIn {
    pub amount: i64,
}

impl PartnerIn {
    pub fn spending(&self) -> i64 {
        self.amount.max(0)
    }
}

pub fn month_index(d: Date) -> i32 {
    d.year() * 12 + (d.month() as i32 - 1)
}

/// Parses `'2026-12'` into a month index.
pub fn parse_year_month(s: &str) -> Option<i32> {
    let (y, m) = s.split_once('-')?;
    let (y, m): (i32, i32) = (y.parse().ok()?, m.parse().ok()?);
    (1..=12).contains(&m).then_some(y * 12 + (m - 1))
}

// ---------- output ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Green,
    Yellow,
    Red,
}

#[derive(Debug, Clone, Serialize)]
pub struct NextIncome {
    pub label: String,
    pub arrives: Date,
}

/// One line of the "how this is calculated" walk-through.
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub label: String,
    /// Signed: money in is positive, money set aside or going out is negative.
    pub amount_paise: i64,
    pub note: Option<String>,
    /// A subtotal / result row rather than an item.
    pub total: bool,
}

/// A button the user clicks after doing something in their bank.
#[derive(Debug, Clone, Serialize)]
pub struct LedgerAction {
    /// `card_bill` | `allocation`
    pub kind: &'static str,
    pub key: String,
    /// How much to move now.
    pub amount_paise: i64,
    pub from_account_id: Option<String>,
    pub to_account_id: Option<String>,
    /// The part of the plan that cannot be moved right now (offered as "skip this month").
    pub skippable_paise: i64,
    /// When one move covers several ledger keys (a card's current bill and its spends since), the
    /// key and amount of each; `key` and `amount_paise` are then the first key and the total.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<LedgerPart>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LedgerPart {
    pub key: String,
    pub amount_paise: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub text: String,
    /// `urgent` | `warn` | `info`
    pub severity: &'static str,
    pub ledger: Option<LedgerAction>,
}

/// The monthly budget in amounts: needs = listed bills, spending = allowance, savings = the rest.
#[derive(Debug, Clone, Serialize)]
pub struct Budget {
    pub income_paise: i64,
    /// Of `income_paise`, what a partner puts in (0 when there is none).
    pub partner_paise: i64,
    pub needs_paise: i64,
    pub spending_paise: i64,
    pub savings_paise: i64,
    pub sip_paise: i64,
    /// Savings beyond the SIP: moves to the reserve every month.
    pub rest_savings_paise: i64,
    /// The monthly share of the needs the reserve pays (yearly bills, every-few-months ones).
    /// Needs paid from the spending account stay there and leave it on their own dates.
    pub reserve_needs_paise: i64,
    /// The monthly share of the wants the reserve pays (a yearly subscription paid in one go): set
    /// aside out of the spending allowance so the month it falls due is not a heavy one.
    pub wants_set_aside_paise: i64,
    /// What should reach the reserve each month: the rest of savings + the reserve's needs and
    /// wants shares + the wants goals' monthly amounts.
    pub allocation_paise: i64,
    /// Of the rest of savings, what goes to needs goals by priority this month.
    pub needs_goals_paise: i64,
    /// Out of the spending allowance, what goes to wants goals this month (moved with savings).
    pub wants_goals_paise: i64,
    /// The rest of savings no goal takes.
    pub plain_savings_paise: i64,
    /// Needs goals skipped this month: their share of savings stays in the spending account and
    /// is yours to spend (it joins the personal allowance). Skipped wants simply take nothing.
    pub skipped_paise: i64,
    /// Goals kept in the spending account: this month's share stays there, set aside, and is not
    /// part of the move to the reserve.
    pub kept_paise: i64,
    /// Every goal this month, needs first by priority, then wants.
    pub goals: Vec<goals::GoalPlan>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpendingPot {
    pub account_name: Option<String>,
    pub balance_paise: i64,
    /// Fixed payments leaving this account before payday (the SIP...).
    pub committed_paise: i64,
    /// Money still to be moved to the reserve (card bills not yet covered + savings top-up).
    pub to_move_paise: i64,
    pub free_paise: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReservePot {
    pub account_name: Option<String>,
    pub balance_paise: i64,
    /// Card bills (covered or not) plus needs payable from here before payday.
    pub required_paise: i64,
    /// What the yearly and every-few-months bills paid from here have set aside so far (a twelfth
    /// a month), beyond the ones already in `required_paise`. It belongs to those bills.
    pub set_aside_paise: i64,
    /// How much less the account holds than `required_paise + set_aside_paise`: money the plan
    /// counts on that is not there. 0 when it is all there.
    pub short_paise: i64,
    pub free_savings_paise: i64,
    pub floor_paise: i64,
    pub below_floor: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LockedPot {
    pub total_paise: i64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Pots {
    pub spending: SpendingPot,
    pub reserve: ReservePot,
    pub locked: LockedPot,
}

/// Spending so far this period against the spending allowance.
#[derive(Debug, Clone, Serialize)]
pub struct Spending {
    /// False when card snapshots can't tell us, so `spent_paise` is unknown.
    pub tracked: bool,
    pub spent_paise: i64,
    /// Allowance assumed used before tracking started, at an even pace.
    pub before_tracking_paise: i64,
    pub allowance_paise: i64,
    /// Personal left plus Dates left, each counted from zero: one part going over never eats the other.
    pub left_paise: i64,
    pub overspend_paise: i64,
    /// The allowance less your share of Dates: what is yours to spend on anything else.
    pub personal_allowance_paise: i64,
    pub personal_left_paise: i64,
    /// The Dates part, when you share Dates: kept apart from personal spending.
    pub dates: Option<DatesSpending>,
}

/// The Dates part of the allowance: your share of the Dates budget plus the partner's spending
/// money, less what has gone on dates. `left_paise` is negative when dates went over.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct DatesSpending {
    pub allowance_paise: i64,
    pub spent_paise: i64,
    pub left_paise: i64,
}

/// Money already earmarked out of Safe to Spend: planned dates. It is not taken off the number;
/// it is said beside it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Planned {
    pub total_paise: i64,
    pub items: Vec<PlannedItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlannedItem {
    /// `date`
    pub kind: &'static str,
    pub label: String,
    pub amount_paise: i64,
    pub on: Option<Date>,
}

/// How to pay back a shortfall in small monthly chunks instead of breaking an FD.
#[derive(Debug, Clone, Serialize)]
pub struct Recovery {
    pub owed_paise: i64,
    pub months: i64,
    pub per_month_paise: i64,
}

/// What the next pay period already has to cover, shown as a heads-up only.
#[derive(Debug, Clone, Serialize)]
pub struct NextPeriod {
    pub label: String,
    pub arrives: Date,
    pub income_paise: i64,
    pub committed_paise: i64,
    pub left_paise: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Upcoming {
    pub date: Date,
    pub label: String,
    pub amount_paise: i64,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stale {
    pub what: String,
    pub days_old: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub safe_to_spend_paise: i64,
    pub per_week_paise: i64,
    pub status: Status,
    /// The next payday: the safe number covers today up to this date.
    pub until: Date,
    pub days_left: i64,
    /// Start of the current pay period (the key for this period's allocation in the ledger).
    pub period_start: Date,
    pub period_label: Option<String>,
    pub next_income: Option<NextIncome>,
    /// How far the spending account is under water (0 when there is room).
    pub short_by_paise: i64,
    pub breakdown: Vec<Line>,
    pub budget: Budget,
    pub pots: Pots,
    pub spending: Spending,
    pub recovery: Option<Recovery>,
    pub next_period: Option<NextPeriod>,
    pub upcoming: Vec<Upcoming>,
    pub actions: Vec<Action>,
    pub stale: Vec<Stale>,
    /// The month in order: save, invest, needs, wants, dates, spend, and what has happened.
    pub order: Vec<order::Step>,
    /// This month in Dates, when you share it.
    pub dates_pot: Option<order::DatesPot>,
    /// Planned dates still to come: said beside Safe to Spend.
    pub planned: Planned,
    /// Cash in the spending account beyond what this pay period still needs (the allowance left,
    /// the bills, the moves): money under the allowance from before, for the surplus helper.
    pub idle_paise: i64,
    /// The day this pay period's savings move was made, filled in by the handler (the planner has
    /// no clock on moves). Today shows the finished "Save" step only on that day; Money keeps it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_on: Option<Date>,
}

// ---------- card breakdown ----------

/// What the bank app shows for a card, plus EMIs and not-yet-posted charges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardNumbers {
    pub total_due: i64,
    pub outstanding: i64,
    /// Bank-reported "unbilled spent - unbilled credit", when entered. Preferred for the next
    /// bill because EMI conversions make `outstanding` include loan principal that is not billed.
    pub unbilled_net: Option<i64>,
    pub emi_monthly: i64,
    pub emi_remaining: i64,
    pub pending_charges: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CardAmounts {
    pub due_now_paise: i64,
    pub next_bill_est_paise: i64,
    pub loan_not_due_paise: i64,
}

pub fn card_amounts(n: CardNumbers) -> CardAmounts {
    match n.unbilled_net {
        Some(unbilled) => {
            let unbilled = unbilled.max(0);
            CardAmounts {
                due_now_paise: n.total_due,
                next_bill_est_paise: unbilled + n.pending_charges,
                loan_not_due_paise: (n.outstanding - n.total_due - unbilled).max(0),
            }
        }
        None => CardAmounts {
            due_now_paise: n.total_due,
            next_bill_est_paise: (n.outstanding - n.total_due - n.emi_remaining
                + n.emi_monthly
                + n.pending_charges)
                .max(0),
            loan_not_due_paise: (n.emi_remaining - n.emi_monthly).max(0),
        },
    }
}

/// The figures were read before a statement that has since closed: the bank billed what was
/// unbilled then, so it is due now rather than "next bill". Charges not yet posted stay for the next.
pub fn after_statement(a: CardAmounts, pending_charges: i64) -> CardAmounts {
    let billed = (a.next_bill_est_paise - pending_charges).max(0);
    CardAmounts {
        due_now_paise: a.due_now_paise + billed,
        next_bill_est_paise: a.next_bill_est_paise - billed,
        loan_not_due_paise: a.loan_not_due_paise,
    }
}

/// An EMI's monthly amount and remaining balance as of `now_idx` (a [`month_index`]), given
/// that `months_left` / `remaining` were true in month `as_of_idx`. The balance is assumed to
/// fall linearly. Returns `(monthly, remaining, months_left)`; a finished EMI is all zeros so it
/// stops counting toward the next bill.
pub fn emi_effective(
    monthly: i64,
    remaining: i64,
    months_left: i64,
    as_of_idx: i32,
    now_idx: i32,
) -> (i64, i64, i64) {
    let elapsed = i64::from((now_idx - as_of_idx).max(0));
    let left = (months_left - elapsed).max(0);
    if left == 0 || months_left == 0 {
        return (0, 0, 0);
    }
    (monthly, (i128::from(remaining) * i128::from(left) / i128::from(months_left)) as i64, left)
}

// ---------- helpers ----------

/// "November money" for an income arriving on `arrives`: from `next_month_from` on, pay is for
/// the next month.
pub fn money_label(arrives: Date, next_month_from: u8) -> String {
    let (_, m) = if arrives.day() >= next_month_from {
        add_months(arrives.year(), arrives.month(), 1)
    } else {
        (arrives.year(), arrives.month())
    };
    format!("{} money", month_name(m))
}

fn month_name(m: Month) -> &'static str {
    [
        "January", "February", "March", "April", "May", "June", "July", "August", "September",
        "October", "November", "December",
    ][m as usize - 1]
}

pub fn short_date(d: Date) -> String {
    format!("{} {}", d.day(), &month_name(d.month())[..3])
}

/// ₹1,23,456 (Indian grouping); paise shown only when non-zero.
pub fn format_inr(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let abs = paise.unsigned_abs();
    let (rupees, rem) = (abs / 100, abs % 100);
    let digits = rupees.to_string();
    let grouped = if digits.len() <= 3 {
        digits
    } else {
        let (head, tail) = digits.split_at(digits.len() - 3);
        let mut parts: Vec<String> = Vec::new();
        let hb = head.as_bytes();
        let mut i = hb.len();
        while i > 0 {
            let start = i.saturating_sub(2);
            parts.push(head[start..i].to_string());
            i = start;
        }
        parts.reverse();
        format!("{},{}", parts.join(","), tail)
    };
    if rem == 0 {
        format!("{sign}₹{grouped}")
    } else {
        format!("{sign}₹{grouped}.{rem:02}")
    }
}

/// Every date in `[from, to)` on which a "day of month" recurrence falls (clamped per month).
pub(crate) fn occurrences(day: u8, from: Date, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    let mut anchor = from;
    for _ in 0..=((to - from).whole_days() / 28 + 2) {
        let d = clamped(anchor.year(), anchor.month(), day);
        if d >= from && d < to {
            out.push(d);
        }
        anchor = day_in_month_offset(anchor, 1, 1);
    }
    out.sort();
    out.dedup();
    out
}

fn next_after(day: u8, after: Date) -> Date {
    let d = clamped(after.year(), after.month(), day);
    if d > after { d } else { day_in_month_offset(after, 1, day) }
}

/// The current pay period: `start` (last payday) .. `payday1` (next payday), then `payday2`.
#[derive(Debug, Clone, Copy)]
pub struct PayPeriod {
    pub start: Date,
    pub payday1: Date,
    pub payday2: Date,
}

/// Income dated today is assumed to be in the balances already; income on the payday itself
/// belongs to the NEXT period.
pub fn pay_period(today: Date, incomes: &[IncomeIn]) -> PayPeriod {
    let next = incomes.iter().map(|i| (next_after(i.day, today), i.day)).min_by_key(|(d, _)| *d);
    let payday1 = next.map_or(today + Duration::days(30), |(d, _)| d);
    let payday2 = incomes
        .iter()
        .map(|i| next_after(i.day, payday1))
        .min()
        .unwrap_or(payday1 + Duration::days(30));
    let start = next.map_or(today, |(p1, day)| day_in_month_offset(p1, -1, day));
    PayPeriod { start, payday1, payday2 }
}

/// Dates in `[from, to)` on which `c` is paid, honouring its frequency and first/last month.
pub fn commitment_dates(c: &CommitmentIn, from: Date, to: Date) -> Vec<Date> {
    if !c.active {
        return Vec::new();
    }
    occurrences(c.day, from, to)
        .into_iter()
        .filter(|d| {
            let mi = month_index(*d);
            let in_range = !(c.start_month.is_some_and(|s| mi < s) || c.end_month.is_some_and(|e| mi > e));
            in_range && c.freq.due_in(*d, c.due_month)
        })
        .collect()
}

/// What `c` costs per month: yearly bills are set aside at a twelfth a month.
pub fn monthly_equivalent(c: &CommitmentIn, month_idx: i32) -> i64 {
    let in_range = !(c.start_month.is_some_and(|s| month_idx < s) || c.end_month.is_some_and(|e| month_idx > e));
    if !c.active || !in_range || c.is_waiting(month_idx) {
        return 0;
    }
    c.amount / c.freq.period_months()
}

impl CommitmentIn {
    /// Put off and waiting in month `mi`: from the month it was first due until the month it now
    /// falls due. Its money is already set aside.
    pub fn is_waiting(&self, mi: i32) -> bool {
        match (self.freq, self.waiting_from) {
            (Freq::Every { first, .. }, Some(from)) => mi >= from && mi < first,
            _ => false,
        }
    }
}

/// Why a payment can't be put off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutOffRefusal {
    /// Only a payment every few months can be put off (a monthly bill or a yearly one can't).
    NotEveryFewMonths,
    /// Inactive, or nothing falls due in the next year.
    NothingDue,
    /// The next one is its last: a month later is after its end month.
    PastEnd,
}

/// The stored cadence after putting off a payment every few months: `(first_month, waiting_from)`
/// as month indices. The next one due (today or later) moves a month on, and the schedule counts
/// on from there. Putting the same one off again keeps the month it was first due.
pub fn put_off(c: &CommitmentIn, today: Date) -> Result<(i32, i32), PutOffRefusal> {
    let Freq::Every { months, first } = c.freq else {
        return Err(PutOffRefusal::NotEveryFewMonths);
    };
    let horizon = today + Duration::days(31 * (i64::from(months) + 1));
    let due = commitment_dates(c, today, horizon).into_iter().next().ok_or(PutOffRefusal::NothingDue)?;
    let due_mi = month_index(due);
    let new_first = due_mi + 1;
    if c.end_month.is_some_and(|e| new_first > e) {
        return Err(PutOffRefusal::PastEnd);
    }
    let waiting = match c.waiting_from {
        // Already put off, and this is the same one: it was first due back then.
        Some(from) if due_mi == first && from < first => from,
        _ => due_mi,
    };
    Ok((new_first, waiting))
}

/// Undoes one [`put_off`]: `(first_month, waiting_from)`, the payment back a month. `None` when
/// it isn't put off.
pub fn undo_put_off(c: &CommitmentIn) -> Option<(i32, Option<i32>)> {
    let (Freq::Every { first, .. }, Some(from)) = (c.freq, c.waiting_from) else { return None };
    if first <= from {
        return None;
    }
    let back = first - 1;
    Some((back, (back > from).then_some(from)))
}

/// `2026-12` for a month index.
pub fn year_month_of(mi: i32) -> String {
    crate::planner::dates::month_key(mi.div_euclid(12), (mi.rem_euclid(12) + 1) as u8)
}

/// Everything due from today up to `payday2`, soonest first.
fn upcoming_list(input: &PlanInput, payday2: Date) -> Vec<Upcoming> {
    let today = input.today;
    let mut upcoming: Vec<Upcoming> = Vec::new();
    for c in &input.commitments {
        for d in commitment_dates(c, today, payday2) {
            upcoming.push(Upcoming { date: d, label: c.label.clone(), amount_paise: c.amount, kind: "commitment" });
        }
    }
    for d in input.planned_dates.iter().filter(|d| d.date >= today && d.date < payday2 && d.amount > 0) {
        upcoming.push(Upcoming { date: d.date, label: d.label.clone(), amount_paise: d.amount, kind: "planned_date" });
    }
    for card in &input.cards {
        if card.due_now > 0 {
            upcoming.push(Upcoming {
                date: card.due_date.map_or(today, |d| d.max(today)),
                label: format!("{} bill", card.name),
                amount_paise: card.due_now,
                kind: "card_due",
            });
        }
        if let (true, Some(d)) = (card.next_bill_est > 0, card.next_due_date)
            && d >= today && d < payday2 {
                upcoming.push(Upcoming {
                    date: d,
                    label: format!("{} next bill (est.)", card.name),
                    amount_paise: card.next_bill_est,
                    kind: "card_bill",
                });
            }
    }
    upcoming.sort_by_key(|u| u.date);
    upcoming
}

/// Balances and card snapshots that have not been updated for a while.
fn stale_items(input: &PlanInput) -> Vec<Stale> {
    let today = input.today;
    let mut stale = Vec::new();
    for a in input.accounts.iter().filter(|a| !a.locked) {
        if let Some(u) = a.updated {
            let age = (today - u).whole_days();
            if age > STALE_AFTER_DAYS {
                stale.push(Stale { what: format!("{} balance", a.name), days_old: age });
            }
        }
    }
    for c in &input.cards {
        if let Some(u) = c.last_updated {
            let age = (today - u).whole_days();
            if age > STALE_AFTER_DAYS {
                stale.push(Stale { what: format!("{} snapshot", c.name), days_old: age });
            }
        }
    }
    stale
}

/// The current pay period in days: how much is left of it, for prorating a monthly figure.
struct Period {
    start: Date,
    payday1: Date,
    payday2: Date,
    days_left: i64,
    days_total: i64,
}

impl Period {
    fn of(today: Date, incomes: &[IncomeIn]) -> Self {
        let p = pay_period(today, incomes);
        Period {
            start: p.start,
            payday1: p.payday1,
            payday2: p.payday2,
            days_total: (p.payday1 - p.start).whole_days().max(1),
            days_left: (p.payday1 - today).whole_days().max(1),
        }
    }

    fn prorate(&self, monthly: i64) -> i64 {
        monthly * self.days_left / self.days_total
    }
}

/// What everyday spending takes in a month: the spending allowance less the wants already listed
/// as fixed payments (those are counted on their own dates, so they are not counted twice).
pub fn everyday_spending(input: &PlanInput) -> i64 {
    let (budget, wants_listed) = budget_of(input);
    // A trips RD kept for Dates leaves as a fixed payment on its own date: not counted twice.
    (budget.spending_paise + budget.skipped_paise).saturating_sub(wants_listed).saturating_sub(budget.wants_goals_paise).saturating_sub(dates_saving(input)).max(0)
}

/// The monthly budget in amounts, and the part of it already listed as wants.
fn budget_of(input: &PlanInput) -> (Budget, i64) {
    let this_month = month_index(input.today);
    let sum_bucket = |b: Bucket| -> i64 {
        input.commitments.iter().filter(|c| c.bucket == b).map(|c| monthly_equivalent(c, this_month)).sum()
    };
    let income: i64 = input.incomes.iter().map(|i| i.amount).sum();
    // A percentage allowance is a share of your own pay; the partner's spending part is added on top.
    let own_income = (income - input.partner.amount).max(0);
    let (needs, sip, wants_listed) = (sum_bucket(Bucket::Needs), sum_bucket(Bucket::Savings), sum_bucket(Bucket::Wants));
    // What the reserve pays is what moves to it. Without a reserve there is nothing to move, and
    // every need counts (the figure is then only shown, never asked for).
    let accts = Accounts::of(&input.accounts);
    let reserve_share = |b: Bucket| -> i64 {
        input
            .commitments
            .iter()
            .filter(|c| c.bucket == b && (!accts.have_reserve() || accts.paid_from_reserve(c)))
            .map(|c| monthly_equivalent(c, this_month))
            .sum()
    };
    let (reserve_needs, wants_set_aside) = (reserve_share(Bucket::Needs), if accts.have_reserve() { reserve_share(Bucket::Wants) } else { 0 });
    let st = &input.settings;
    let allowance = st
        .spending
        .or_else(|| st.spending_bps.map(|bps| own_income * bps / 10_000))
        .unwrap_or(own_income * DEFAULT_SPENDING_PCT / 100)
        + input.partner.spending();
    let savings_total = (income - needs - allowance).max(0);
    let rest_savings = (savings_total - sip).max(0);
    let goals = goals::plan(&input.goals, rest_savings, input.today, format_inr);
    let goal_sum = |b: goals::GoalBucket| goals.iter().filter(|g| g.bucket == b).map(|g| g.this_month_paise).fold(0i64, i64::saturating_add);
    let (needs_goals, wants_goals) = (goal_sum(goals::GoalBucket::Needs), goal_sum(goals::GoalBucket::Wants));
    let skipped: i64 = goals.iter().filter(|g| g.bucket == goals::GoalBucket::Needs).map(|g| g.skipped_paise).fold(0i64, i64::saturating_add);
    let kept: i64 = goals.iter().filter(|g| g.keep).map(|g| g.this_month_paise).fold(0i64, i64::saturating_add);
    let budget = Budget {
        income_paise: income,
        partner_paise: input.partner.amount,
        needs_paise: needs,
        spending_paise: allowance,
        savings_paise: savings_total,
        sip_paise: sip,
        rest_savings_paise: rest_savings,
        reserve_needs_paise: reserve_needs,
        wants_set_aside_paise: wants_set_aside,
        allocation_paise: (rest_savings - skipped + reserve_needs + wants_set_aside).saturating_add(wants_goals).saturating_sub(kept).max(0),
        needs_goals_paise: needs_goals,
        wants_goals_paise: wants_goals,
        plain_savings_paise: rest_savings - needs_goals - skipped,
        skipped_paise: skipped,
        kept_paise: kept,
        goals,
    };
    (budget, wants_listed)
}

/// The accounts that matter, by role. Accounts without a role: everything unlocked is "spending",
/// with no reserve checks.
struct Accounts<'a> {
    spend: Vec<&'a AccountIn>,
    reserve: Vec<&'a AccountIn>,
    locked_total: i64,
    locked_count: usize,
}

impl<'a> Accounts<'a> {
    fn of(accounts: &'a [AccountIn]) -> Self {
        let unlocked = || accounts.iter().filter(|a| !a.locked);
        let reserve = unlocked().filter(|a| a.role == Role::Reserve).collect();
        let mut spend: Vec<&AccountIn> = unlocked().filter(|a| a.role == Role::Spending).collect();
        if spend.is_empty() {
            spend = unlocked().filter(|a| a.role == Role::Other).collect();
        }
        Accounts {
            spend,
            reserve,
            locked_total: accounts.iter().filter(|a| a.locked).map(|a| a.balance).sum(),
            locked_count: accounts.iter().filter(|a| a.locked).count(),
        }
    }

    fn have_reserve(&self) -> bool {
        !self.reserve.is_empty()
    }

    fn spend_balance(&self) -> i64 {
        self.spend.iter().map(|a| a.balance).sum()
    }

    fn reserve_balance(&self) -> i64 {
        self.reserve.iter().map(|a| a.balance).sum()
    }

    /// Whether a fixed payment leaves the reserve: by its account, else needs when there is a reserve.
    fn paid_from_reserve(&self, c: &CommitmentIn) -> bool {
        let among = |set: &[&AccountIn]| c.account_id.as_ref().is_some_and(|id| set.iter().any(|a| &a.id == id));
        if among(&self.reserve) {
            true
        } else if among(&self.spend) {
            false
        } else {
            self.have_reserve() && c.bucket == Bucket::Needs
        }
    }
}

/// Fixed payments dated before payday, and who pays them.
struct Outflows {
    from_spending: i64,
    from_reserve: i64,
    wants_in_period: i64,
}

impl Outflows {
    fn of(input: &PlanInput, accts: &Accounts, period: &Period) -> Self {
        let mut out = Outflows { from_spending: 0, from_reserve: 0, wants_in_period: 0 };
        for c in &input.commitments {
            // A spread payment is paid in bits all period: what its debits have not paid yet is
            // still to go, whatever its day.
            let due = match input.spread_paid(c) {
                Some(paid) => (commitment_dates(c, period.start, period.payday1).len() as i64 * c.amount - paid).max(0),
                None => commitment_dates(c, input.today, period.payday1).len() as i64 * c.amount,
            };
            if accts.paid_from_reserve(c) {
                out.from_reserve += due;
            } else {
                out.from_spending += due;
            }
            if c.bucket == Bucket::Wants {
                out.wants_in_period += due;
            }
        }
        out
    }
}

/// Card bills, and the part the ledger does not yet cover.
struct CardBills {
    total: i64,
    uncovered: i64,
}

impl CardBills {
    fn of(cards: &[CardIn]) -> Self {
        CardBills {
            total: cards.iter().map(|c| c.due_now.max(0) + c.next_bill_est.max(0)).sum(),
            uncovered: cards
                .iter()
                .map(|c| (c.due_now - c.due_covered).max(0) + (c.next_bill_est - c.next_covered).max(0))
                .sum(),
        }
    }

    /// With no reserve account there is nothing to move to: every bill is a charge on the pool.
    fn charge(&self, have_reserve: bool) -> i64 {
        if have_reserve { self.uncovered } else { self.total }
    }
}

/// The Dates part of the allowance this month: your share of the Dates budget plus the partner's
/// spending money. `None` without Dates.
pub(super) fn dates_allowance(input: &PlanInput) -> Option<(i64, i64)> {
    let d = input.dates?;
    let yours = (d.budget - d.partner_covers).max(0);
    Some((yours, (yours + input.partner.spending() - dates_saving(input)).max(0)))
}

/// What goes each month into accounts kept for Dates (a trips RD): part of the Dates pot, so it
/// is not there to spend on dates. It leaves the spending account as a fixed payment.
pub fn dates_saving(input: &PlanInput) -> i64 {
    let this_month = month_index(input.today);
    input.commitments.iter().filter(|c| c.bucket == Bucket::Dates).map(|c| monthly_equivalent(c, this_month)).sum()
}

/// The spending allowance, split into Personal and Dates when you share Dates: actual spend when
/// known, else an even pace over the period. Date spending counts only against Dates (it reaches
/// the bank too, so it is taken out of what counts against Personal), and neither part going over
/// eats the other.
fn spending_of(input: &PlanInput, period: &Period, budget: &Budget, wants_listed: i64, wants_in_period: i64) -> Spending {
    let allowance = budget.spending_paise;
    let cards = &input.cards;
    // With no cards, the bank's own debits are the whole picture once there are any.
    let tracked = if cards.is_empty() { input.bank_spent > 0 } else { cards.iter().all(|c| c.spent_this_period.is_some()) };
    let card_spent: i64 = cards.iter().filter_map(|c| c.spent_this_period).sum();
    let spent = if tracked { card_spent + input.bank_spent.max(0) } else { card_spent };

    let split = dates_allowance(input);
    // Wants goals come out of personal money: moved to the reserve with savings, never spent here.
    let personal = match split {
        Some((yours, _)) => allowance - input.partner.spending() - yours,
        None => allowance,
    }
    .saturating_sub(budget.wants_goals_paise)
    .saturating_add(budget.skipped_paise)
    .max(0);
    let dates = split.map(|(_, all)| {
        let spent = input.dates.map_or(0, |d| d.spent.max(0));
        DatesSpending { allowance_paise: all, spent_paise: spent, left_paise: all - spent }
    });
    let personal_spent = (spent - dates.map_or(0, |d| d.spent_paise)).max(0);

    let before_tracking = match (tracked, cards.iter().filter_map(|c| c.tracked_since).min()) {
        (true, Some(b)) => personal * (b - period.start).whole_days().clamp(0, period.days_total) / period.days_total,
        _ => 0,
    };
    let personal_raw = if tracked {
        personal - wants_listed - before_tracking - personal_spent
    } else {
        period.prorate(personal) - wants_in_period
    };
    let personal_left = personal_raw.max(0);
    let dates_left = dates.map_or(0, |d| d.left_paise.max(0));
    let overspend = if tracked { (-personal_raw).max(0) } else { 0 } + dates.map_or(0, |d| (-d.left_paise).max(0));
    Spending {
        tracked,
        spent_paise: spent,
        before_tracking_paise: before_tracking,
        allowance_paise: allowance,
        left_paise: personal_left + dates_left,
        overspend_paise: overspend,
        personal_allowance_paise: personal,
        personal_left_paise: personal_left,
        dates,
    }
}

/// Cash in the spending account. The savings top-up (needs money + the rest of savings -> reserve)
/// only ever comes from cash BEYOND the spending pot you still have: it never eats it.
struct Cash {
    free_before_top_up: i64,
    alloc_remaining: i64,
    alloc_to_move: i64,
    alloc_unfunded: i64,
    free: i64,
    safe_cash: i64,
    /// Cash kept for what is left of the Dates budget: never part of Safe to Spend.
    for_dates: i64,
    safe: i64,
}

impl Cash {
    /// `spending_left` is the whole pot (personal and Dates) the top-up never eats; Safe to Spend
    /// is only the personal part of it: what is left for Dates is said in Dates, not here.
    fn of(input: &PlanInput, accts: &Accounts, out: &Outflows, card_charge: i64, spending: &Spending, allocation_plan: i64) -> Self {
        let spending_left = spending.left_paise;
        let free_before_top_up = accts.spend_balance() - out.from_spending - card_charge;
        let alloc_remaining = if accts.have_reserve() {
            (allocation_plan - input.allocation.moved - input.allocation.skipped).max(0)
        } else {
            0
        };
        let beyond_pot = (free_before_top_up - free_before_top_up.max(0).min(spending_left)).max(0);
        let alloc_to_move = alloc_remaining.min(beyond_pot);
        let free = free_before_top_up - alloc_to_move;
        let safe_cash = free.max(0);
        let dates_left = spending.dates.map_or(0, |d| d.left_paise.max(0));
        let for_dates = dates_left.min(safe_cash);
        // Planned dates are not taken off: they are said beside the number.
        Cash {
            free_before_top_up,
            alloc_remaining,
            alloc_to_move,
            alloc_unfunded: alloc_remaining - alloc_to_move,
            free,
            safe_cash,
            for_dates,
            safe: (safe_cash - for_dates).min(spending.personal_left_paise),
        }
    }
}

/// Planned dates still to come, soonest first.
fn planned_of(input: &PlanInput) -> Planned {
    let today = input.today;
    let mut items: Vec<PlannedItem> = input
        .planned_dates
        .iter()
        .filter(|d| d.date >= today && d.amount > 0)
        .map(|d| PlannedItem { kind: "date", label: d.label.clone(), amount_paise: d.amount, on: Some(d.date) })
        .collect();
    items.sort_by_key(|i| (i.on.is_none(), i.on));
    let total_paise = items.iter().map(|i| i.amount_paise).fold(0i64, i64::saturating_add);
    Planned { total_paise, items }
}

/// Green only when you are on plan: money left for the week and not over your own allowance
/// (what's left can be the Dates pot alone, which says nothing about the rest of your spending).
fn status_of(per_week: i64, safe: i64, overspend: i64, green_per_week: i64) -> Status {
    if per_week >= green_per_week && overspend == 0 {
        Status::Green
    } else if safe > 0 {
        Status::Yellow
    } else {
        Status::Red
    }
}

/// What is missing this month: cash that can't cover the SIP/bills, plus savings that can't be
/// funded or were skipped. Paying it back over a few months keeps the FDs untouched.
fn recovery_of(input: &PlanInput, cash: &Cash) -> (i64, Option<Recovery>) {
    let short_by = (-cash.free_before_top_up).max(0);
    let owed = short_by + cash.alloc_unfunded + input.allocation.skipped;
    let months = input.settings.recovery_months.max(1);
    let recovery = (owed > 0).then(|| Recovery { owed_paise: owed, months, per_month_paise: (owed + months - 1) / months });
    (short_by, recovery)
}

fn reserve_pot(input: &PlanInput, accts: &Accounts, bills: &CardBills, out: &Outflows) -> ReservePot {
    let floor = input.settings.savings_floor.unwrap_or(0);
    let required = if accts.have_reserve() { bills.total + out.from_reserve } else { 0 };
    // Set-asides of bills the reserve pays that are not due before payday (those are in `required`).
    let set_aside: i64 = if accts.have_reserve() {
        let ids: Vec<&str> = accts.reserve.iter().map(|a| a.id.as_str()).collect();
        let payday = Period::of(input.today, &input.incomes).payday1;
        bills::sinking_funds(input)
            .iter()
            .filter(|f| f.due >= payday && f.account_id.as_deref().is_some_and(|a| ids.contains(&a)))
            .map(|f| f.saved_paise)
            .sum()
    } else {
        0
    };
    let balance = accts.reserve_balance();
    let free_savings = balance - required - set_aside;
    ReservePot {
        account_name: accts.reserve.first().map(|a| a.name.clone()),
        balance_paise: balance,
        required_paise: required,
        set_aside_paise: set_aside,
        short_paise: (required + set_aside - balance).max(0),
        free_savings_paise: free_savings,
        floor_paise: floor,
        below_floor: accts.have_reserve() && free_savings < floor,
    }
}

/// Labels, heads-up for next period, from the next payday.
fn next_period_of(input: &PlanInput, period: &Period) -> (Option<NextIncome>, Option<String>, Option<NextPeriod>) {
    let next_pay = input.incomes.iter().map(|i| (next_after(i.day, input.today), i)).min_by_key(|(d, _)| *d);
    let Some((p1, src)) = next_pay else { return (None, None, None) };
    let from = input.settings.household.pays_next_month_from_day;
    let money_label = |d: Date| money_label(d, from);
    let income_in: i64 = input.incomes.iter().map(|i| occurrences(i.day, p1, period.payday2).len() as i64 * i.amount).sum();
    let committed: i64 = input.commitments.iter().map(|c| commitment_dates(c, p1, period.payday2).len() as i64 * c.amount).sum();
    (
        Some(NextIncome { label: money_label(p1), arrives: p1 }),
        Some(money_label(day_in_month_offset(p1, -1, src.day))),
        Some(NextPeriod { label: money_label(p1), arrives: p1, income_paise: income_in, committed_paise: committed, left_paise: income_in - committed }),
    )
}

/// Everything worked out so far, for the parts that explain it: the walk-through and the actions.
struct Facts<'a> {
    input: &'a PlanInput,
    period: &'a Period,
    accts: &'a Accounts<'a>,
    out: &'a Outflows,
    bills: &'a CardBills,
    budget: &'a Budget,
    card_charge: i64,
    spending: &'a Spending,
    wants_listed: i64,
    cash: &'a Cash,
    reserve: &'a ReservePot,
    /// Names for the sentences: the spending account and the reserve.
    sn: String,
    rn: String,
}

fn line(label: impl Into<String>, amount_paise: i64, note: Option<String>, total: bool) -> Line {
    Line { label: label.into(), amount_paise, note, total }
}

/// The "how this is calculated" walk-through, from the spending balance down to Safe to Spend.
fn breakdown(f: &Facts) -> Vec<Line> {
    let (sn, rn, cash) = (&f.sn, &f.rn, f.cash);
    let have_reserve = f.accts.have_reserve();
    let mut rows = vec![line(format!("{sn} balance"), f.accts.spend_balance(), None, false)];
    if f.out.from_spending > 0 {
        rows.push(line(format!("Fixed payments from it before {}", short_date(f.period.payday1)), -f.out.from_spending, None, false));
    }
    if f.card_charge > 0 {
        rows.push(line(
            if have_reserve { format!("Card bills still to move to {rn}") } else { "Card bills already spent".into() },
            -f.card_charge,
            Some(if have_reserve {
                format!("{} of {} is already covered", format_inr(f.bills.total - f.bills.uncovered), format_inr(f.bills.total))
            } else {
                "Counted now, even if due after payday".into()
            }),
            false,
        ));
    }
    if cash.alloc_to_move > 0 {
        rows.push(line(
            format!("Savings top-up to move to {rn}"),
            -cash.alloc_to_move,
            Some("Only from cash beyond your spending pot".into()),
            false,
        ));
    }
    rows.push(line(format!("Free in {sn}"), cash.free, None, true));
    if cash.alloc_unfunded > 0 {
        rows.push(line(
            "Savings top-up you can't fund this month",
            0,
            Some(format!("{} of the plan; see \"Paying it back\"", format_inr(cash.alloc_unfunded))),
            false,
        ));
    }
    if cash.for_dates > 0 {
        rows.push(line("Kept for Dates", -cash.for_dates, Some("What is left of this month's Dates budget".into()), false));
    }
    if cash.safe_cash - cash.for_dates > cash.safe {
        let s = f.spending;
        // With Dates kept apart, the note speaks of the personal part only.
        let (used, of) = match s.dates {
            Some(d) => ((s.spent_paise - d.spent_paise).max(0) + s.before_tracking_paise + f.wants_listed, s.personal_allowance_paise),
            None => (s.spent_paise + s.before_tracking_paise + f.wants_listed, s.allowance_paise),
        };
        rows.push(line(
            "Held back to fit your spending allowance",
            -(cash.safe_cash - cash.for_dates - cash.safe),
            Some(if s.tracked {
                format!("{} of {} is already used this period", format_inr(used), format_inr(of))
            } else {
                "Spare cash beyond your spending allowance is better saved".into()
            }),
            false,
        ));
    }
    rows.push(line("Safe to spend", cash.safe, None, true));
    rows
}

fn urgency(today: Date, date: Option<Date>) -> &'static str {
    match date {
        Some(d) if (d - today).whole_days() <= URGENT_WITHIN_DAYS => "urgent",
        _ => "warn",
    }
}

/// One button per card for everything the ledger has not covered yet: the current bill and the
/// spends since, moved to the card's payer in one go.
fn card_bill_actions(f: &Facts, actions: &mut Vec<Action>) {
    let (today, sn, rn) = (f.input.today, &f.sn, &f.rn);
    for c in &f.input.cards {
        let open_due = (c.due_now - c.due_covered).max(0);
        let open_next = (c.next_bill_est - c.next_covered).max(0);
        let total = open_due + open_next;
        if total == 0 {
            continue;
        }
        let key = |due: Option<Date>| format!("{}:{}", c.card_id, due.map_or("none".to_string(), |d| d.to_string()));
        let parts: Vec<LedgerPart> = [(open_due, c.due_date), (open_next, c.next_due_date)]
            .into_iter()
            .filter(|(open, _)| *open > 0)
            .map(|(open, due)| LedgerPart { key: key(due), amount_paise: open })
            .collect();
        let due = if open_due > 0 { c.due_date } else { c.next_due_date };
        let by = due.map_or(String::new(), |d| format!(", pay by {}", short_date(d)));
        let what = match (open_due > 0, open_next > 0) {
            (true, true) => format!("{}'s bill ({}) and spends since ({})", c.name, format_inr(open_due), format_inr(open_next)),
            (true, false) => format!("{}'s current bill", c.name),
            _ => format!("{}'s spends so far", c.name),
        };
        actions.push(Action {
            text: format!("Move {} {} → {} for {}{}", format_inr(total), sn, rn, what, by),
            severity: urgency(today, due),
            ledger: Some(LedgerAction {
                kind: "card_bill",
                key: parts[0].key.clone(),
                amount_paise: total,
                from_account_id: f.accts.spend.first().map(|a| a.id.clone()),
                to_account_id: c.pay_from.clone().or_else(|| f.accts.reserve.first().map(|a| a.id.clone())),
                skippable_paise: 0,
                parts: if parts.len() > 1 { parts } else { Vec::new() },
            }),
        });
    }
}

/// The savings top-up to the reserve: what to move, by when, and what can be skipped.
fn allocation_action(f: &Facts) -> Action {
    let (sn, rn, cash) = (&f.sn, &f.rn, f.cash);
    let start = f.period.start;
    let day = f.input.settings.allocation_day;
    let alloc_date = clamped(start.year(), start.month(), day);
    // A top-up day that falls on payday is due that payday, not a month later.
    let alloc_date = if alloc_date < start { day_in_month_offset(start, 1, day) } else { alloc_date };
    let when = match (alloc_date == start, f.input.today > alloc_date) {
        (true, false) => "Today, payday".to_string(),
        (true, true) => format!("Now (due on payday, {})", short_date(alloc_date)),
        _ => format!("By {}", short_date(alloc_date)),
    };
    let text = if cash.alloc_to_move == 0 {
        format!(
            "Savings top-up of {} {} → {} is due by {}, but nothing is free in {}. Skip it this month, or move money in first",
            format_inr(cash.alloc_remaining), sn, rn, short_date(alloc_date), sn
        )
    } else if cash.alloc_to_move < cash.alloc_remaining {
        format!(
            "{when}: move {} {} → {} (savings and set-asides). The plan is {}, but only {} is free this month",
            format_inr(cash.alloc_to_move), sn, rn, format_inr(cash.alloc_remaining), format_inr(cash.alloc_to_move)
        )
    } else {
        // The parts add up to the month's plan, so they are spelled out only when nothing of it has moved yet.
        let what = if cash.alloc_to_move == f.budget.allocation_paise { allocation_parts(f.budget) } else { "the rest of savings and set-asides".into() };
        format!("{when}: move {} {} → {} ({what})", format_inr(cash.alloc_to_move), sn, rn)
    };
    // The one payday number: this top-up and the card lines above it, together.
    let cards = f.bills.uncovered;
    let text = if cards > 0 && cash.alloc_to_move > 0 {
        format!("{text}. With the card bills, {} in all", format_inr(cash.alloc_to_move + cards))
    } else {
        text
    };
    Action {
        text,
        severity: urgency(f.input.today, Some(alloc_date)),
        ledger: Some(LedgerAction {
            kind: "allocation",
            key: start.to_string(),
            amount_paise: cash.alloc_to_move,
            from_account_id: f.accts.spend.first().map(|a| a.id.clone()),
            to_account_id: f.accts.reserve.first().map(|a| a.id.clone()),
            skippable_paise: cash.alloc_remaining - cash.alloc_to_move,
            parts: Vec::new(),
        }),
    }
}

/// What the monthly top-up is made of, for the sentence: "savings ₹17,901 + yearly bills ₹3,758 +
/// wants set aside ₹4,107". Parts that are zero are left out.
/// The move, itemised: plain savings, the bills' shares, then each goal by name.
fn allocation_parts(b: &Budget) -> String {
    let fixed = [("savings", b.plain_savings_paise), ("yearly bills", b.reserve_needs_paise), ("wants set aside", b.wants_set_aside_paise)]
        .into_iter()
        .map(|(l, v)| (l.to_string(), v));
    let goals = b.goals.iter().filter(|g| !g.keep).map(|g| (g.name.clone(), g.this_month_paise));
    let parts: Vec<String> = fixed.chain(goals).filter(|(_, v)| *v > 0).map(|(l, v)| format!("{l} {}", format_inr(v))).collect();
    if parts.is_empty() { "savings".into() } else { parts.join(" + ") }
}

/// Ledger buttons first, then warnings, then reminders to update stale figures.
fn actions_of(f: &Facts, stale: &[Stale]) -> Vec<Action> {
    let mut actions = Vec::new();
    if f.accts.have_reserve() {
        let (sn, rn, spend_bal, leaving) = (&f.sn, &f.rn, f.accts.spend_balance(), f.out.from_spending);
        card_bill_actions(f, &mut actions);
        if f.cash.alloc_remaining > 0 {
            actions.push(allocation_action(f));
        }
        if spend_bal < leaving {
            actions.push(Action {
                text: format!(
                    "{sn} holds {} but {} leaves it before {}: move {} {rn} → {sn}",
                    format_inr(spend_bal), format_inr(leaving), short_date(f.period.payday1), format_inr(leaving - spend_bal)
                ),
                severity: "urgent",
                ledger: None,
            });
        }
        if f.reserve.short_paise > 0 {
            actions.push(Action {
                text: format!(
                    "{rn} holds {} but {} of it is promised (bills due {} and yearly set-asides {}): it is {} short. Move {} {sn} → {rn} when you can",
                    format_inr(f.reserve.balance_paise),
                    format_inr(f.reserve.required_paise + f.reserve.set_aside_paise),
                    format_inr(f.reserve.required_paise),
                    format_inr(f.reserve.set_aside_paise),
                    format_inr(f.reserve.short_paise),
                    format_inr(f.reserve.short_paise),
                ),
                severity: "warn",
                ledger: None,
            });
        }
        if f.reserve.below_floor {
            actions.push(Action {
                text: format!("{rn} free savings are {}, below your {} floor", format_inr(f.reserve.free_savings_paise), format_inr(f.reserve.floor_paise)),
                severity: "warn",
                ledger: None,
            });
        }
    }
    for s in stale {
        actions.push(Action { text: format!("Update {} (last updated {} days ago)", s.what, s.days_old), severity: "info", ledger: None });
    }
    actions
}

pub fn compute(input: &PlanInput) -> Summary {
    let period = Period::of(input.today, &input.incomes);
    let (budget, wants_listed) = budget_of(input);
    let accts = Accounts::of(&input.accounts);
    let out = Outflows::of(input, &accts, &period);
    let bills = CardBills::of(&input.cards);
    let card_charge = bills.charge(accts.have_reserve());
    let spending = spending_of(input, &period, &budget, wants_listed, out.wants_in_period);
    let cash = Cash::of(input, &accts, &out, card_charge, &spending, budget.allocation_paise);

    let weeks = ((period.days_left + 6) / 7).max(1);
    let per_week = cash.safe / weeks;
    let (short_by, recovery) = recovery_of(input, &cash);
    let reserve = reserve_pot(input, &accts, &bills, &out);
    let (next_income, period_label, next_period) = next_period_of(input, &period);
    let stale = stale_items(input);

    let spend_name = accts.spend.first().map(|a| a.name.clone());
    let facts = Facts {
        input,
        period: &period,
        accts: &accts,
        out: &out,
        bills: &bills,
        budget: &budget,
        card_charge,
        spending: &spending,
        wants_listed,
        cash: &cash,
        reserve: &reserve,
        sn: spend_name.clone().unwrap_or_else(|| "spending account".into()),
        rn: reserve.account_name.clone().unwrap_or_else(|| "reserve".into()),
    };
    let breakdown = breakdown(&facts);
    let actions = actions_of(&facts, &stale);
    let idle = if spending.tracked { (cash.safe_cash - spending.left_paise).max(0) } else { 0 };
    let dates_pot = order::dates_pot(input);
    let order = order::steps(input, &period, &accts, &budget, &cash, dates_pot.as_ref());

    Summary {
        safe_to_spend_paise: cash.safe,
        per_week_paise: per_week,
        status: status_of(per_week, cash.safe, spending.overspend_paise, input.settings.household.green_per_week),
        until: period.payday1,
        days_left: period.days_left,
        period_start: period.start,
        period_label,
        next_income,
        short_by_paise: short_by,
        breakdown,
        budget,
        pots: Pots {
            spending: SpendingPot {
                account_name: spend_name,
                balance_paise: accts.spend_balance(),
                committed_paise: out.from_spending,
                to_move_paise: card_charge + cash.alloc_to_move,
                free_paise: cash.free,
            },
            reserve,
            locked: LockedPot { total_paise: accts.locked_total, count: accts.locked_count },
        },
        spending,
        recovery,
        next_period,
        upcoming: upcoming_list(input, period.payday2),
        actions,
        stale,
        order,
        dates_pot,
        planned: planned_of(input),
        idle_paise: idle,
        saved_on: None,
    }
}

#[cfg(test)]
mod compute_golden;
#[cfg(test)]
mod projection_golden;
#[cfg(test)]
mod life_golden;
#[cfg(test)]
mod afford_golden;
#[cfg(test)]
mod insights_golden;
#[cfg(test)]
mod reconcile_golden;
#[cfg(test)]
mod tests;

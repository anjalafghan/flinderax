//! What the money engine reads: one `PlanInput`, built by the loader (`db::money::load_input`) and
//! by tests. Money is integer paise. Ported from the old `planner/mod.rs` input types, with goal
//! draws, bank rows and the reserve's questions added (Stage 2).

use serde::{Deserialize, Serialize};
use time::Date;

use super::calendar::{month_index, Freq};
use super::questions::AnswerPart;

/// `per_week` at or above this is "green" (₹2,000), unless the household set its own.
pub const GREEN_PER_WEEK_PAISE: i64 = 200_000;
/// An income landing on or after this day pays for the *next* month ("30 Oct" -> November money),
/// unless the household set its own.
pub const PAYS_NEXT_MONTH_FROM_DAY: u8 = 20;
/// Spending share of income when the user has not set an amount.
pub const DEFAULT_SPENDING_PCT: i64 = 20;

/// The household's own rules where it has set them (`user_settings`); the defaults are the
/// constants above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Household {
    pub green_per_week: i64,
    pub pays_next_month_from_day: u8,
    /// Budget the plan by the calendar month of today, as before G1. Never set by the loader: the
    /// checker replans with it to tell a G1 difference from any other (S4-R3).
    pub calendar_budget: bool,
}

impl Default for Household {
    fn default() -> Self {
        Household { green_per_week: GREEN_PER_WEEK_PAISE, pays_next_month_from_day: PAYS_NEXT_MONTH_FROM_DAY, calendar_budget: false }
    }
}

/// Which share of income a fixed payment is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Bucket {
    Needs,
    Savings,
    Wants,
    /// Saved for dates: a deposit into an account marked for Dates (a trips RD). Stored as a
    /// savings payment; the engine takes it out of the Dates pot instead of the savings.
    Dates,
}

impl Bucket {
    /// The stored word (`needs`, `savings`, `wants`, `dates`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Needs => "needs",
            Self::Savings => "savings",
            Self::Wants => "wants",
            Self::Dates => "dates",
        }
    }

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

pub use super::account::{Account, Kind, Role};

/// Where a goal's money comes from. A need (an emergency fund, insurance) is filled from savings
/// by priority; a want (shoes) takes a monthly amount out of the spending allowance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum GoalBucket {
    Needs,
    Wants,
}

impl GoalBucket {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "needs" => Some(Self::Needs),
            "wants" => Some(Self::Wants),
            _ => None,
        }
    }
}

/// Pay that should be there and is not yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayWaiting {
    pub amount: i64,
    /// The name of the account it lands in.
    pub account: String,
}

impl PayWaiting {
    pub fn text(&self) -> String {
        format!("Your pay of {} hasn't shown up in {} yet, so none of it is counted. Once it lands, paste the bank's text or set the balance", super::how::format_inr(self.amount), self.account)
    }
}

#[derive(Debug, Clone)]
pub struct AccountIn {
    pub id: String,
    pub name: String,
    pub balance: i64,
    pub locked: bool,
    pub role: Role,
    /// An account kept for Dates (`accounts.purpose = 'dates'`, a trips RD).
    pub dates_purpose: bool,
    pub kind: Kind,
    /// When the balance was last true (RFC 3339), R17 freshness.
    pub balance_as_of: Option<String>,
    /// Where that balance came from (`accounts.balance_source`: `bank_text`, `statement`,
    /// `typed`...), for the freshness pill (S5-R11).
    pub balance_source: Option<String>,
    /// The category its debits take when nothing else names one (`accounts.default_category`). A
    /// wallet whose category the plan holds on its own line (the Rail wallet for office travel)
    /// keeps its money for that line ([`AccountIn::held_for`], S7-T1).
    pub default_category: Option<String>,
    /// Its bank's own texts reach joy: only they (and typed or statement figures) move its balance,
    /// never the calendar (ruling 2026-12-23-bank-says).
    pub bank_fed: bool,
}

impl AccountIn {
    /// The category an unlocked wallet keeps its money for (S7-T1): its default category, when that
    /// is a need with a budget of its own (`spending::BUDGETED`, office travel). Its money is then
    /// that need's, out of the spending pool; `None` for every other account.
    pub fn held_for(&self) -> Option<&str> {
        let c = self.default_category.as_deref()?;
        (self.kind == Kind::Wallet && !self.locked && super::spending::BUDGETED.contains(&c)).then_some(c)
    }

    /// As the one door reads it.
    pub fn account(&self) -> Account {
        Account { kind: self.kind, role: self.role, locked: self.locked, dates: self.dates_purpose }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// [`super::calendar::put_off`]). Its money is already set aside, so nothing more is until it
    /// falls due.
    pub waiting_from: Option<i32>,
    /// The category its bank debits carry (`commitments.category`): what pays a spread payment.
    pub category: String,
    /// Paid in bits through the month (`commitments.spread`, monthly only).
    pub spread: bool,
    /// Paid by this card (`commitments.card_id`): its money is billed on the card, never taken by a
    /// bank debit of its own. On the savings side it is a card EMI (S6-R1).
    pub card_id: Option<String>,
    /// Month index up to which it is paused (`commitments.paused_until`, 'YYYY-MM'): it costs
    /// nothing and falls due nowhere in those months.
    pub paused_until: Option<i32>,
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

    /// Paused in month `mi`: on or before its `paused_until` month.
    pub fn is_paused(&self, mi: i32) -> bool {
        self.paused_until.is_some_and(|until| mi <= until)
    }

    /// A card EMI: paid by a card, on the savings side. Counted first in the savings split and
    /// held as card money in the card's pay-from account until the bill (S6-R1).
    pub fn is_card_emi(&self) -> bool {
        self.card_id.is_some() && self.bucket == Bucket::Savings
    }

    /// Whether month `mi` is inside its first and last month.
    pub fn in_range(&self, mi: i32) -> bool {
        !(self.start_month.is_some_and(|s| mi < s) || self.end_month.is_some_and(|e| mi > e))
    }
}

#[derive(Debug, Clone)]
pub struct IncomeIn {
    pub cutover: Option<super::calendar::Cutover>,
    pub label: String,
    pub amount: i64,
    pub day: u8,
    pub account_id: Option<String>,
}

/// One card, with its bills, ledger coverage and (when known) spending this period.
#[derive(Debug, Clone)]
pub struct CardIn {
    pub loan_not_due: i64,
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
    pub evidence: Option<super::card_spend::CardEvidence>,
    /// Net ledger spend, with a snapshot estimate for cards without payment rows.
    pub spent_this_period: Option<i64>,
    /// The date that baseline was taken. Spending before it is assumed to follow the pace of the
    /// allowance (we weren't watching yet).
    pub tracked_since: Option<Date>,
    /// The statement the bill due now came from (`None` without the card's days).
    pub statement_date: Option<Date>,
    /// Card money held for the bill due now while it is unpaid (S6-R1): its statement month's EMI
    /// instalments (not paused). Filled by `card_emis::fill`.
    pub emi_held_due: i64,
    /// The paused EMI instalments on the bill due now while it is unpaid: savings pays them.
    pub emi_from_savings_due: i64,
    /// Card money held for the bill due now while it is unpaid: the wants and needs the card pays,
    /// for its statement month, and envelopes bought on the card that statement carries.
    pub payments_held_due: i64,
    /// Card money held for the next bill (not billed yet): this money month's instalments and
    /// card-paid payments when no statement has carried them yet, and envelopes bought on the card
    /// since the last statement. Never capped at what the snapshots show.
    pub held_next: i64,
    /// Envelopes bought on this card: (the day, what came out of the envelope). Loaded.
    pub bought: Vec<(Date, i64)>,
    /// What of this pay period's spending on the card paid a want or need it pays (its spends of
    /// that payment's category, up to its amount): planned, so never Myself spending. Filled by
    /// `card_paid::fill`.
    pub planned_paid: i64,
    /// The wants and needs this card has paid in full this pay period. Filled by `card_paid::fill`.
    pub paid_payments: Vec<String>,
}

/// One spend or refund on a card (a transaction with its `card_id`), for [`CardIn::planned_paid`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardRow {
    pub txn_id: String,
    pub card_id: String,
    pub on: Date,
    pub amount: i64,
    pub debit: bool,
    pub category: String,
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
/// Not `Copy` since Stage 4 (F-I8): it carries the period's moves.
#[derive(Debug, Clone, Default)]
pub struct AllocationState {
    pub moved: i64,
    pub skipped: i64,
    /// Every counted allocation move of the current period, ordered by `(at, rowid)` (S3-R37): each
    /// is shared among the goals on its own (`move_share`).
    pub moves: Vec<super::move_share::MoveIn>,
}

/// A date from Dates that is planned for later and still unpaid.
#[derive(Debug, Clone)]
pub struct PlannedDateIn {
    pub date: Date,
    pub label: String,
    /// Estimated cost in paise, less what the jar already covers.
    pub amount: i64,
}

/// A goal and what is saved towards it.
#[derive(Debug, Clone)]
pub struct GoalIn {
    pub id: String,
    pub name: String,
    pub target: i64,
    /// Everything put in so far (contributions), this pay period's move included. Draws are not
    /// taken off here: the plan takes them off.
    pub saved: i64,
    /// Put in before this pay period: this month's share is worked out from it, so moving the
    /// money never changes what the month asks for. Draws are not taken off here either, nor is
    /// money taken back out of it this period (F-C1: labelling money never re-paces the month);
    /// next period that counts as before.
    pub saved_before: i64,
    /// Taken back out of it this pay period (the take backs' negative contributions, as a positive
    /// amount): in `saved`, not in `saved_before` (F-C1). The period's move is then
    /// [`GoalIn::moved_this_period`].
    pub taken_back: i64,
    /// Swept into it from the treat jar this pay period (F-C2(a)): in `saved`, not in
    /// `saved_before` (a sweep never re-paces the month), and no part of this period's move.
    pub swept: i64,
    /// `None` = no deadline. A need without one fills as savings allow; a want without one asks
    /// nothing and waits for a date.
    pub by: Option<Date>,
    /// 1 = first.
    pub priority: i64,
    pub bucket: GoalBucket,
    /// Something to buy once it is saved (not an emergency fund): Today says when it is ready.
    pub to_buy: bool,
    /// Skipped this pay period: nothing goes in, and its share is yours to spend.
    pub skipped: bool,
    /// Bought this pay period (a "Bought" restarted it): its share this period is what was already
    /// moved for it, and its new cycle starts next period (S2-R28).
    pub bought: bool,
    /// Kept in the spending account rather than moved to the reserve with the payday move.
    pub keep: bool,
    /// The account it is kept in (`goals.account_id`).
    pub account_id: Option<String>,
    /// Money taken out of it by answered reserve withdrawals. Empty from the loader: `plan()`
    /// derives the draws from the stored answers.
    pub draws: Vec<GoalDraw>,
    /// An envelope's set amount a month (`goals.monthly_paise`). `None`: it follows its date, the
    /// Stage 2 pace (every want goal starts so).
    pub monthly: Option<i64>,
    /// Starts over this many months after "Bought" (`goals.repeat_months`).
    pub repeat_months: Option<i64>,
    /// Part of the safety net (`goals.safety_net`, needs only): the treat line comes out of
    /// savings only after these goals' monthly minimums (Stage 4).
    pub safety_net: bool,
}

impl GoalIn {
    /// A goal with nothing saved, no date, kept nowhere special: set the rest with `..`.
    pub fn new(id: &str, name: &str, target: i64, priority: i64, bucket: GoalBucket) -> Self {
        GoalIn {
            id: id.into(),
            name: name.into(),
            target,
            saved: 0,
            saved_before: 0,
            taken_back: 0,
            swept: 0,
            by: None,
            priority,
            bucket,
            to_buy: true,
            skipped: false,
            bought: false,
            keep: false,
            account_id: None,
            draws: Vec::new(),
            monthly: None,
            repeat_months: None,
            safety_net: false,
        }
    }
}

impl GoalIn {
    /// What this pay period's move put in: `saved − saved_before`, less nothing for what was taken
    /// back this period (F-C1 keeps that out of `saved_before`), and less what was swept in from the
    /// treat jar (F-C2(a)).
    pub fn moved_this_period(&self) -> i64 {
        self.saved.saturating_sub(self.saved_before).saturating_add(self.taken_back).saturating_sub(self.swept)
    }
}

/// Why money came back out of an envelope (`take_backs.reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TakeBackReason {
    TakeBack,
    Pause,
    Bought,
    /// From personal money for something that is no envelope: it names none.
    Treat,
}

impl TakeBackReason {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "take_back" => Some(Self::TakeBack),
            "pause" => Some(Self::Pause),
            "bought" => Some(Self::Bought),
            "treat" => Some(Self::Treat),
            _ => None,
        }
    }
}

/// One take back the plan needs: going back to spending, moved or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeBackIn {
    pub id: String,
    /// `None` for a treat.
    pub goal_id: Option<String>,
    pub reason: TakeBackReason,
    pub amount: i64,
    /// The local day it was taken back.
    pub on: Date,
    /// Back to the spending account; otherwise left in savings.
    pub to_spending: bool,
    /// The local day its "I moved it" move was made; `None` while it waits (or once undone).
    pub moved_on: Option<Date>,
}

/// One card EMI as stored, with the month its figures speak for (`as_of_month`, else the month it
/// was added): the rules age it (`cards::emi_effective`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmiIn {
    pub card_id: String,
    pub monthly: i64,
    /// Principal still owed as of `as_of_month`.
    pub remaining: i64,
    pub months_left: i64,
    /// Month index (`year * 12 + month0`).
    pub as_of_month: i32,
}

/// One withdrawal's draw on a goal, with the goal's monthly amount when it was answered: the goal
/// refills at that pace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalDraw {
    pub at: Option<String>,
    pub amount: i64,
    pub on: Date,
    pub refill_monthly: i64,
}

/// One own-account bank row in the pay period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankRow {
    pub personal_extra: bool,
    pub txn_id: String,
    pub on: Date,
    pub amount: i64,
    /// A debit (money out); otherwise a credit / refund coming back.
    pub debit: bool,
    pub account_id: String,
    pub role: Role,
    /// Its debits are spending ([`super::account::Account::counts_spending`]).
    pub spends: bool,
    pub category: String,
    /// One half of a CRED pass-through pair: money passing through, never spending.
    pub pass_through: bool,
    /// Linked to a move or a tap (the money it says moved): never a wallet's top-up (S7-T1).
    pub moved: bool,
}

/// A reserve withdrawal answered as (part of) a fixed payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsweredBill {
    /// The withdrawal: its bank row then never pays a spread payment a second time (PF9).
    pub txn_id: String,
    pub commitment_id: String,
    pub on: Date,
    pub amount: i64,
    /// The due date it paid (a bill that is not spread, S2-R14): never held again.
    pub due: Option<Date>,
}

/// A stored answer to one of the reserve's questions: only its parts. `plan()` works out its draws
/// every time, replaying the answers oldest withdrawal first (S2-R13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerIn {
    pub txn_id: String,
    pub parts: Vec<AnswerPart>,
}

/// One answer to a reserve's "money that went before" question (S2-R12): how much of it, and what.
/// It explains only money that left before `window_start`, the start of the questions' window when
/// it was given (S2-R17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeforeAnswerIn {
    pub account_id: String,
    pub window_start: Date,
    pub parts: Vec<AnswerPart>,
    /// What of the reserve's shortfall no withdrawal showed when it was given: it covers no more of
    /// that kind of money (S2-R18), so a later "Avl Bal" correction down is asked.
    pub undated_seen: i64,
}

/// An account's latest "Avl Bal" check: the balance joy expected at `at` (`…Z`) and the bank's own
/// figure then, which joy took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceCheckIn {
    pub account_id: String,
    pub at: String,
    pub expected: i64,
    pub bank: i64,
}

/// A reserve debit that needs an answer, with what has been answered of it so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionIn {
    pub txn_id: String,
    pub account_id: String,
    /// The merchant or narration the bank gave, to say what the money was.
    pub merchant: Option<String>,
    pub on: Date,
    pub amount: i64,
    pub answered: i64,
    /// What of its answer nothing could cover (set by `plan()`; 0 from the loader): it stays a gap
    /// labelled with this withdrawal (S2-R17).
    pub uncovered: i64,
    /// What of its answer is "Just spending" (`myself`, S5-R1): personal spending in the pay period
    /// of the withdrawal, and that much more for this month's savings move. Set by `plan()`; 0 from
    /// the loader, so it is always derived from the stored answers (PF-I6).
    pub myself: i64,
    /// What of `myself` free money did not cover: it stays a gap, your own money paid from the
    /// reserve, until the savings move brings it back. Set by `plan()`; 0 from the loader.
    pub myself_gap: i64,
}

/// Money put toward the bill `commitment_id` falls due on `due`, beyond what its calendar saved
/// (already net of draws).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillSetAside {
    pub commitment_id: String,
    pub due: Date,
    pub amount: i64,
}

/// This month in Dates: the monthly budget to spend, what the partner covers of it, and what has
/// gone on dates so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DatesIn {
    /// Your own payments of this pay period filed as Dates, or linked to one: what of your spending
    /// is not Myself's (ruling 2026-12-22-one-label). Never worked out from `spent`, which counts
    /// dates by their month and holds costs you did not pay in this period, or at all.
    pub own_paid: i64,
    /// Previously funded shared money. Neither partner owes it again.
    pub carry: i64,
    pub budget: i64,
    pub partner_covers: i64,
    pub spent: i64,
}

/// A partner's monthly money. All of it is for Dates: it joins the spending allowance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Contribution {
    Waiting,
    Fronted,
    #[default]
    Received,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartnerIn {
    pub contribution: Contribution,
    pub amount: i64,
}

impl PartnerIn {
    pub fn fronted(self) -> i64 {
        if self.contribution == Contribution::Fronted { self.spending() } else { 0 }
    }

    pub fn available(self) -> i64 {
        if self.contribution == Contribution::Waiting { 0 } else { self.spending() }
    }

    pub fn spending(&self) -> i64 {
        self.amount.max(0)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PersonalRollover {
    pub keep: i64,
    pub save: i64,
}

#[derive(Default, Debug, Clone, serde::Serialize, ts_rs::TS)]
pub struct Groceries {
    pub outstanding_paise: i64,
    pub advanced_paise: i64,
    pub restored_paise: i64,
    pub personal: Vec<String>,
    pub advances: Vec<String>,
    pub repayments: Vec<String>,
    pub candidates: Vec<String>,
    pub unmatched: Vec<String>,
}

impl Groceries {
    pub fn delta(&self) -> i64 {
        self.restored_paise.saturating_sub(self.advanced_paise)
    }
}

#[derive(Debug, Clone)]
pub struct PlanInput {
    /// Pay whose day has come and that the bank has not shown (2026-12-23-bank-says).
    pub pay_waiting: Option<PayWaiting>,
    pub planning: super::planning::Profile,
    /// Scheduled pauses as (goal id, money month), independent of forecast payday changes.
    pub future_goal_skips: Vec<(String, i32)>,
    pub groceries: Groceries,
    pub rollover: PersonalRollover,
    pub today: Date,
    pub accounts: Vec<AccountIn>,
    pub incomes: Vec<IncomeIn>,
    pub commitments: Vec<CommitmentIn>,
    pub cards: Vec<CardIn>,
    pub settings: SettingsIn,
    pub allocation: AllocationState,
    pub planned_dates: Vec<PlannedDateIn>,
    pub goals: Vec<GoalIn>,
    /// Every own-account row from the period start to today.
    pub bank_rows: Vec<BankRow>,
    /// Reserve withdrawals answered as fixed payments.
    pub answered_bills: Vec<AnsweredBill>,
    pub partner: PartnerIn,
    /// This month in Dates, when you share it.
    pub dates: Option<DatesIn>,
    pub bill_set_asides: Vec<BillSetAside>,
    /// Reserve debits that are questions (answered or not).
    pub questions: Vec<QuestionIn>,
    /// The stored answers to them (parts only).
    pub answers: Vec<AnswerIn>,
    /// The stored answers to each reserve's "money that went before" question, oldest first.
    pub before_answers: Vec<BeforeAnswerIn>,
    /// Each account's latest "Avl Bal" check (PF3): `plan()` shows it when the bank disagreed.
    pub balance_checks: Vec<BalanceCheckIn>,
    /// Goals put away. They take no share and hold no earmark, but an answer given while one was
    /// live still draws on it (S2-R31): archiving never re-opens an answered withdrawal.
    pub archived_goals: Vec<GoalIn>,
    /// How each reserve stood at its withdrawals, from dated data (S2-R45).
    pub dated: super::input_dated::DatedIn,
    /// Taps the bank has shown only part of: the rest stays earmarked where it left (S2-R47).
    pub tapped: Vec<super::input_dated::TappedIn>,
    /// Money taken back out of envelopes going back to spending: every one still to move, and every
    /// one moved (with its day; only this pay period's count as back, F-C2 keeps the rest for
    /// answered withdrawals).
    pub take_backs: Vec<TakeBackIn>,
    /// Card EMIs held back from personal money (afford, S3-R25). Since S6-R1 card EMIs are savings
    /// payments in `commitments`, paid out of savings first, so the loader leaves this empty; it
    /// goes with `card_emis` in the later cleanup.
    pub emis: Vec<EmiIn>,
    /// The weekly check's ticks, frozen weeks and rows (`db::week::load`).
    pub week: crate::rules::week::WeekIn,
    /// The treat jar: its settings, ledger, treats and claims (`db::money::treats::load`).
    pub treat: super::treat_jar::TreatIn,
    /// Money that came into the spending account still to say what it was (S7-T13).
    pub money_in: Vec<super::money_in::MoneyInIn>,
    /// Card bills paid through an app that names no card, still to say which card.
    pub card_payments: Vec<super::card_payment::CardPaymentIn>,
}

impl PlanInput {
    /// S5-R1: reserve withdrawals answered "Just spending" (`myself`) whose day is in `[from, to]`:
    /// personal spending of that pay period, and that much more for its savings move.
    pub fn myself_spent(&self, from: Date, to: Date) -> i64 {
        self.questions.iter().filter(|q| q.on >= from && q.on <= to).map(|q| q.myself.max(0)).fold(0i64, i64::saturating_add)
    }

    /// What answered reserve withdrawals paid toward bill `commitment_id`'s due date `due`.
    pub fn paid_toward(&self, commitment_id: &str, due: Date) -> i64 {
        self.answered_bills.iter().filter(|b| b.commitment_id == commitment_id && b.due == Some(due)).map(|b| b.amount.max(0)).fold(0i64, i64::saturating_add)
    }

    /// What `c` still needs on `due` (S2-R16): its amount less what answers paid toward that due
    /// date. 0 once it is paid; a due date that is paid is held nowhere (set-aside, fixed payments,
    /// upcoming, the next period's committed money).
    pub fn still_due(&self, c: &CommitmentIn, due: Date) -> i64 {
        c.amount.saturating_sub(self.paid_toward(&c.id, due)).max(0)
    }

    /// Reserve late-month salary in the account that actually received it.
    /// A schedule alone is never evidence. Keep every matching credit protected.
    pub fn early_pay(&self, account: &str) -> i64 {
        let Some(c) = super::calendar::cutover(&self.incomes) else { return 0 };
        let first = super::calendar::first_of_month(month_index(self.today)).max(c.bridge_start);
        self.bank_rows.iter().filter(|r| {
            r.on >= first && r.on <= self.today && !r.debit && !r.moved && !r.pass_through && r.account_id == account
                && r.on.day() >= self.settings.household.pays_next_month_from_day
                && self.incomes.iter().any(|i| i.cutover.is_some() && i.account_id.as_deref() == Some(account) && r.amount >= i.amount.saturating_mul(3) / 5)
        }).map(|r| r.amount.max(0)).fold(0i64, i64::saturating_add)
    }

    /// What goes each month into accounts kept for Dates (a trips RD), in month `month`.
    pub fn dates_saving(&self, month: i32) -> i64 {
        self.commitments
            .iter()
            .filter(|c| c.bucket == Bucket::Dates)
            .map(|c| super::calendar::monthly_equivalent(c, month))
            .fold(0i64, i64::saturating_add)
    }

    /// [`Self::dates_saving`] for today's month.
    pub fn dates_saving_now(&self) -> i64 {
        self.dates_saving(month_index(self.today))
    }
}

/// The accounts that matter, by role. The spending money is the spending account's and any unlocked
/// wallet's. Accounts without a role: everything unlocked is "spending", with no reserve checks.
pub struct Accounts<'a> {
    pub spend: Vec<&'a AccountIn>,
    pub reserve: Vec<&'a AccountIn>,
    pub locked: Vec<&'a AccountIn>,
}

impl<'a> Accounts<'a> {
    pub fn of(accounts: &'a [AccountIn]) -> Self {
        // A wallet kept for a need with a budget (the Rail wallet, S7-T1) is that need's money,
        // never spending money.
        let unlocked = || accounts.iter().filter(|a| !a.locked && a.held_for().is_none());
        let reserve = unlocked().filter(|a| a.role == Role::Reserve).collect();
        let spend = if unlocked().any(|a| a.role == Role::Spending) {
            // C13-R2: the spending account itself first, then any wallet, whatever order they were
            // made in: `spend.first()` is the account "Do this" moves from and names.
            let mut spend: Vec<&AccountIn> = unlocked().filter(|a| a.account().counts_spending()).collect();
            spend.sort_by_key(|a| a.role != Role::Spending);
            spend
        } else {
            unlocked().filter(|a| a.role == Role::Other).collect()
        };
        Accounts { spend, reserve, locked: accounts.iter().filter(|a| a.locked).collect() }
    }

    pub fn have_reserve(&self) -> bool {
        !self.reserve.is_empty()
    }

    pub fn spend_balance(&self) -> i64 {
        self.spend.iter().map(|a| a.balance).fold(0i64, i64::saturating_add)
    }

    /// Whether a fixed payment leaves the reserve: by its account, else needs when there is a reserve.
    pub fn paid_from_reserve(&self, c: &CommitmentIn) -> bool {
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

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;

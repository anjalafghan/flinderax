//! Cash in the spending account: the fixed payments leaving it, card money still to move, the
//! savings top-up (only ever from cash beyond the spending pot), goals kept there (D2), Dates, and
//! what is safe to spend, with its how line. Ported from the old `planner/mod.rs` (`Outflows`,
//! `CardBills`, `Cash`); the walk-through (`breakdown`) is now `safe_to_spend.how` (D6).

use serde::Serialize;
use time::{Date, Duration};

use super::calendar::{commitment_dates, short_date};
use super::how::{Figure, How, Term};
use super::input::{Accounts, Bucket, CardIn, CommitmentIn, PlanInput};
use super::period::Period;
use super::spending::{SpendSeen, Spending, MATCH_DAYS};
use crate::rules::dates::parse_ymd_prefix;

/// Fixed payments dated before payday, and who pays them.
pub struct Outflows {
    pub from_spending: i64,
    pub from_reserve: i64,
    pub wants_in_period: i64,
    /// Each fixed payment the spending account pays this pay period, one by one: its `left_paise`
    /// add up to `from_spending` exactly.
    pub items: Vec<FixedOut>,
    /// What needs with a budget of their own took past it ([`SpendSeen::budget_over`]).
    pub need_over: i64,
    /// What accounts outside the pool lack for the card money and bills they pay, before the move
    /// ([`super::earmarks::owed_short`]); empty until the plan fills it.
    pub owed: Vec<super::earmarks::Owed>,
}

impl Outflows {
    /// What is still owed at each of them once `moved` has reached the reserve.
    fn owed_after(&self, moved: i64) -> impl Iterator<Item = (&str, i64)> {
        self.owed.iter().map(move |o| (o.name.as_str(), if o.gets_move { o.short.saturating_sub(moved) } else { o.short })).filter(|(_, short)| *short > 0)
    }

    /// The account [`Cash::reserve_bills`] is held for (the first, when several lack money).
    pub fn owed_at(&self, cash: &Cash) -> &str {
        self.owed_after(cash.alloc_to_move).next().map_or("savings", |(name, _)| name)
    }
}

/// One fixed payment leaving the spending account this pay period (O-2): what it comes to, what has
/// paid it so far and what is still held for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FixedOut {
    pub commitment_id: String,
    pub label: String,
    /// The commitment's category (`office_travel`, `donation`...): the Today boxes read it.
    pub category: String,
    /// The commitment's bucket as stored: `needs`, `savings`, `wants` or `dates`.
    pub bucket: String,
    /// Paid in bits through the month by debits of its category (`commitments.spread`).
    pub spread: bool,
    /// What falls due this pay period, every due date in it.
    pub amount_paise: i64,
    /// What has paid it: a spread one's debits so far, or a due date the reserve paid.
    pub paid_paise: i64,
    /// Still held in the spending account for it (part of "Fixed payments" in Safe to spend).
    pub left_paise: i64,
    /// A due date in this period has passed (it is no longer held), whether or not the bank has
    /// shown it leaving: not a spread one.
    pub day_passed: bool,
}

impl Outflows {
    pub fn of(input: &PlanInput, accts: &Accounts, period: &Period, seen: &SpendSeen) -> Self {
        let mut out = Outflows { from_spending: 0, from_reserve: 0, wants_in_period: 0, items: Vec::new(), need_over: seen.budget_over, owed: Vec::new() };
        let tax = input.planning.tax_left();
        if tax > 0 {
            out.from_spending = tax;
            out.items.push(FixedOut {
                commitment_id: "planning-tax".into(), label: "Unpaid tax estimate".into(),
                category: "bills".into(), bucket: "needs".into(), spread: false,
                amount_paise: tax, paid_paise: 0, left_paise: tax, day_passed: false,
            });
        }
        for c in &input.commitments {
            // What answered reserve withdrawals paid toward a due date is not held again (S2-R14/R16).
            let times = |from: Date| commitment_dates(c, from, period.payday1).into_iter().map(|d| input.still_due(c, d)).fold(0i64, i64::saturating_add);
            // A spread payment is paid in bits all period: what has not paid it yet is still to go,
            // whatever its day.
            let spread = seen.spread_of(c);
            let mut unseen = 0i64;
            let due = match spread {
                Some(paid) => times(period.start).saturating_sub(paid).max(0),
                // Its bank reports to joy, so the bank says whether it has gone (2026-12-23-bank-says):
                // seen leaving, it is held no more, even on its own day; not seen, it stays held after
                // its day, until the bank's own balance is from well past it.
                None if from_fed_account(input, c) => {
                    if seen.paid.contains(&c.id) {
                        times(input.today + Duration::days(MATCH_DAYS + 1))
                    } else {
                        let read_on = input.accounts.iter().find(|a| Some(&a.id) == c.account_id.as_ref()).and_then(|a| parse_ymd_prefix(a.balance_as_of.as_deref()?));
                        unseen = commitment_dates(c, period.start, input.today)
                            .into_iter()
                            .filter(|d| read_on.is_none_or(|r| r <= *d + Duration::days(LATE_DAYS)))
                            .map(|d| input.still_due(c, d))
                            .fold(0i64, i64::saturating_add);
                        times(input.today).saturating_add(unseen)
                    }
                }
                None => times(input.today),
            };
            if accts.paid_from_reserve(c) {
                out.from_reserve = out.from_reserve.saturating_add(due);
            } else {
                out.from_spending = out.from_spending.saturating_add(due);
                let dates = commitment_dates(c, period.start, period.payday1);
                let amount = (dates.len() as i64).saturating_mul(c.amount);
                if amount > 0 {
                    let (paid, day_passed) = match spread {
                        Some(p) => (p.min(amount), false),
                        None => {
                            let passed = unseen == 0 && dates.iter().any(|d| *d < input.today);
                            let answered = dates.iter().map(|d| c.amount.saturating_sub(input.still_due(c, *d))).fold(0i64, i64::saturating_add);
                            (if passed { amount.saturating_sub(due) } else { answered }, passed)
                        }
                    };
                    out.items.push(FixedOut {
                        commitment_id: c.id.clone(),
                        label: c.label.clone(),
                        category: c.category.clone(),
                        bucket: c.bucket.as_str().to_string(),
                        spread: spread.is_some(),
                        amount_paise: amount,
                        paid_paise: paid,
                        left_paise: due,
                        day_passed,
                    });
                }
            }
            if c.bucket == Bucket::Wants {
                out.wants_in_period = out.wants_in_period.saturating_add(due);
            }
        }
        out
    }
}

/// How late a bank takes a payment due on a weekend: Saturday's leaves by Monday. A bank balance read
/// after that has it, or it was paid another way.
const LATE_DAYS: i64 = 2;

/// Whether the account `c` is paid from hears from its bank ([`super::input::AccountIn::bank_fed`]).
fn from_fed_account(input: &PlanInput, c: &CommitmentIn) -> bool {
    input.accounts.iter().any(|a| a.bank_fed && Some(&a.id) == c.account_id.as_ref())
}

/// The covered and uncovered parts of one card's bills (the bill due and the one building up).
/// Covered: the card money in the pay-from account (moved, and held for the bills, S6-R1: its money
/// came with the savings or stayed there, so it is never card money to move from the spending
/// account). Uncovered: what is still to move ([`super::card_emis::figures`]).
pub fn card_parts(c: &CardIn) -> (i64, i64) {
    let f = super::card_emis::figures(c);
    (f.card_money, f.to_move_due.saturating_add(f.to_move_next))
}

/// Card bills, and the part the ledger does not yet cover.
pub struct CardBills {
    pub total: i64,
    pub covered: i64,
    pub uncovered: i64,
}

impl CardBills {
    pub fn of(cards: &[CardIn]) -> Self {
        let (mut total, mut covered, mut uncovered) = (0i64, 0i64, 0i64);
        for c in cards {
            let (cov, unc) = card_parts(c);
            total = total.saturating_add(c.due_now.max(0)).saturating_add(c.next_bill_est.max(0));
            covered = covered.saturating_add(cov);
            uncovered = uncovered.saturating_add(unc);
        }
        CardBills { total, covered, uncovered }
    }

    /// With no reserve account there is nothing to move to: every bill is a charge on the pool.
    pub fn charge(&self, have_reserve: bool) -> i64 {
        if have_reserve { self.uncovered } else { self.total }
    }
}

/// One card as the plan sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardOut {
    pub card_id: String,
    pub name: String,
    pub due_now_paise: i64,
    #[ts(type = "string | null")]
    pub due_date: Option<Date>,
    pub next_bill_est_paise: i64,
    #[ts(type = "string | null")]
    pub next_due_date: Option<Date>,
    pub pay_from_account_id: Option<String>,
    /// Already moved for the bill due / the next bill (never past the bill).
    pub due_covered_paise: i64,
    pub next_covered_paise: i64,
    /// Still to move to the account that pays it.
    pub to_move_paise: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub evidence: Option<super::card_spend::CardEvidence>,
    pub spent_this_period_paise: Option<i64>,
    #[ts(type = "string | null")]
    pub last_updated: Option<Date>,
    /// The bill due now, split into its EMI part (held) and card spending (to move), S6-R1. `None`
    /// without the card's statement and due days.
    pub bill_split: Option<super::card_emis::BillSplit>,
}

pub fn card_out(c: &CardIn) -> CardOut {
    let (_, to_move) = card_parts(c);
    CardOut {
        card_id: c.card_id.clone(),
        name: c.name.clone(),
        due_now_paise: c.due_now,
        due_date: c.due_date,
        next_bill_est_paise: c.next_bill_est,
        next_due_date: c.next_due_date,
        pay_from_account_id: c.pay_from.clone(),
        due_covered_paise: c.due_covered.clamp(0, c.due_now.max(0)),
        next_covered_paise: c.next_covered.clamp(0, c.next_bill_est.max(0)),
        to_move_paise: to_move,
        evidence: c.evidence.clone(),
        spent_this_period_paise: c.spent_this_period,
        last_updated: c.last_updated,
        bill_split: super::card_emis::bill_split(c),
    }
}

/// Cash in the spending account, in the order it is spoken for: what is owed (fixed payments, card
/// money, bills the reserve can't pay), this month's savings, Dates, then personal spending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Cash {
    /// Balance less fixed payments, card money still to move, taps not seen leaving yet and goals
    /// kept here.
    pub free_before_top_up: i64,
    /// The savings still to move this pay period: the allocation not yet moved, plus `myself_back`.
    pub alloc_remaining: i64,
    pub alloc_to_move: i64,
    pub alloc_unfunded: i64,
    /// S5-R1: reserve withdrawals answered "Just spending" this pay period; the savings move puts
    /// them back.
    #[serde(skip)]
    pub myself_back: i64,
    /// What is left once the top-up has moved: below zero is how far the account is short.
    pub free: i64,
    /// Kept for what is left of the Dates budget: never part of Safe to Spend.
    pub for_dates: i64,
    #[serde(skip)]
    pub safe_cash: i64,
    #[serde(skip)]
    pub safe: i64,
    #[serde(skip)]
    pub kept_goals: i64,
    #[serde(skip)]
    pub early_pay: i64,
    #[serde(skip)]
    pub tapped: i64,
    /// Of `alloc_to_move`, money that came in and was saved, still to move (S7-T13): its own held
    /// line and action ([`super::money_in::to_move`]).
    #[serde(skip)]
    pub money_in_to_move: i64,
    /// Held for the card money and bills the reserve can't pay, even once this month's move is in
    /// ([`super::earmarks::owed_short`]).
    #[serde(skip)]
    pub reserve_bills: i64,
}

impl Cash {
    /// `kept_goals` is what the goals kept in the spending account hold (D2).
    /// `myself_back` is what reserve withdrawals answered "Just spending" took this pay period
    /// (S5-R1): it joins the savings still to move, so the move puts it back.
    #[allow(clippy::too_many_arguments)]
    /// `money_in` is the saved money in still to move (S7-T13, part of `allocation_plan`): it is
    /// held first, before the spending pot, as it was never part of it.
    pub fn of(input: &PlanInput, accts: &Accounts, out: &Outflows, card_charge: i64, kept_goals: i64, spending: &Spending, budget: &super::budget::Budget, myself_back: i64, money_in: i64) -> Self {
        // What taps took out of the spending account that the bank has not shown leaving (S2-R47).
        let tapped = accts.spend.iter().map(|a| input.tapped_from(&a.id)).fold(0i64, i64::saturating_add);
        let early_pay = accts.spend.iter().map(|a| input.early_pay(&a.id)).fold(0i64, i64::saturating_add);
        let free_before_top_up = accts
            .spend_balance()
            .saturating_sub(out.from_spending)
            .saturating_sub(card_charge)
            .saturating_sub(tapped)
            .saturating_sub(kept_goals)
            .saturating_sub(early_pay);
        let alloc_remaining = if accts.have_reserve() {
            budget.allocation_paise.saturating_add(myself_back.max(0)).saturating_sub(input.allocation.moved).saturating_sub(input.allocation.skipped).max(0)
        } else {
            0
        };
        // Never more than the account has free after what it must hold (review I1): the rest is
        // unfunded, like any top-up.
        let money_in = money_in.clamp(0, alloc_remaining).min(free_before_top_up.max(0));
        let after_money_in = free_before_top_up.saturating_sub(money_in);
        // This month's savings come before personal spending, never out of the shared Dates pot
        // (ruling 2026-12-22-left-to-spend): making the move leaves what is left unchanged. Only a
        // need past its own budget (office travel, S7-T1) comes out of the savings instead.
        let dates_left = spending.dates.map_or(0, |d| d.left_paise.max(0));
        let (room, rest) = (after_money_in.saturating_sub(dates_left), alloc_remaining.saturating_sub(money_in));
        let yours = room.saturating_add(out.need_over).saturating_sub(rest).clamp(0, spending.personal_left_paise.max(0));
        let alloc_to_move = money_in.saturating_add(rest.min(room.saturating_sub(yours).max(0)));
        let free = free_before_top_up.saturating_sub(alloc_to_move);
        // What the reserve still can't pay of its card money and bills once the move is in is owed:
        // it is held here, before Dates and personal spending, as far as there is cash for it.
        let reserve_bills = out.owed_after(alloc_to_move).map(|(_, short)| short).fold(0i64, i64::saturating_add).min(free.max(0));
        let free = free.saturating_sub(reserve_bills);
        let safe_cash = free.max(0);
        let for_dates = dates_left.min(safe_cash);
        Cash {
            free_before_top_up,
            alloc_remaining,
            alloc_to_move,
            alloc_unfunded: alloc_remaining.saturating_sub(alloc_to_move),
            myself_back: if accts.have_reserve() { myself_back.max(0) } else { 0 },
            free,
            safe_cash,
            for_dates,
            safe: safe_cash.saturating_sub(for_dates).min(spending.personal_left_paise),
            kept_goals,
            early_pay,
            tapped,
            money_in_to_move: money_in,
            reserve_bills,
        }
    }
}

/// Safe to spend with its working: the spending account's balance less what is earmarked in it,
/// then held to what is left of your personal allowance.
pub fn safe_to_spend(accts: &Accounts, out: &Outflows, card_charge: i64, cash: &Cash, payday: Date) -> Figure {
    // The cash is the whole spending pool's: name every account in it.
    let first = match accts.spend.as_slice() {
        [] => "Spending account balance".to_string(),
        [one] => format!("{} balance", one.name),
        many => format!("in {}", many.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" + ")),
    };
    let mut how = How::new(Term::new(first, accts.spend_balance()));
    let card_label = if accts.have_reserve() { "Card money to move" } else { "Card bills" };
    for (label, paise) in [
        (format!("Fixed payments before {}", short_date(payday)), out.from_spending),
        (card_label.to_string(), card_charge),
        (super::input_dated::TAPPED_LABEL.to_string(), cash.tapped),
        ("Next month’s pay".to_string(), cash.early_pay),
        ("Goals kept here".to_string(), cash.kept_goals),
        ("Savings to move".to_string(), cash.alloc_to_move.saturating_sub(cash.money_in_to_move)),
        ("Money in to move".to_string(), cash.money_in_to_move),
        (format!("Bills {} can't cover", out.owed_at(cash)), cash.reserve_bills),
    ] {
        if paise != 0 {
            how = how.minus(label, paise);
        }
    }
    if cash.free < 0 {
        how = how.plus("Not below ₹0", cash.free.saturating_neg());
    }
    if cash.for_dates != 0 {
        how = how.minus("Kept for Dates", cash.for_dates);
    }
    let held = cash.safe_cash.saturating_sub(cash.for_dates).saturating_sub(cash.safe);
    if held != 0 {
        how = how.minus("Held back to fit your allowance", held);
    }
    Figure::of(how.equals("Safe to spend"))
}

/// What one held part of the spending account's money is for (O-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum HeldKind {
    /// One fixed payment still to leave before payday (`ref_id` is the commitment).
    Fixed,
    /// Card money still to move to the account that pays the bill (or the bills, with no reserve).
    Cards,
    /// Taps the bank has not shown leaving yet.
    Tapped,
    EarlyPay,
    /// Goals kept in the spending account.
    Goals,
    /// This month's savings still to move.
    Savings,
    /// Money that came in and was saved, still to move to the reserve (S7-T13).
    MoneyIn,
    /// Card money and bills the reserve (`label`) can't pay with what it holds.
    ReserveBills,
    /// What is left of the Dates budget.
    Dates,
    /// Beyond what is left of your personal allowance.
    Allowance,
}

/// One part of the money in hand that is held for something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct HeldPart {
    pub kind: HeldKind,
    /// The fixed payment's name; for the other kinds the page words it.
    pub label: String,
    pub paise: i64,
    pub ref_id: Option<String>,
}

/// The money in the spending account, said as what is free and what is held (O-1): "₹0 free to
/// spend · ₹4,522 in hand: ₹2,934 for Dates, ₹1,588 for office travel". The same figures as Safe to
/// spend's how line: `in_hand + short = Σ held + free`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct InHand {
    pub in_hand_paise: i64,
    /// Safe to spend.
    pub free_paise: i64,
    /// How far what is held is beyond what is in hand (0 unless the account is short).
    pub short_paise: i64,
    /// Largest first; a fixed payment fully paid is not held.
    pub held: Vec<HeldPart>,
}

/// [`InHand`] from the parts [`safe_to_spend`] takes off, a fixed payment at a time.
pub fn in_hand(accts: &Accounts, out: &Outflows, card_charge: i64, cash: &Cash, safe: i64) -> InHand {
    let part = |kind, paise| HeldPart { kind, label: String::new(), paise, ref_id: None };
    let mut held: Vec<HeldPart> = out
        .items
        .iter()
        .filter(|f| f.left_paise > 0)
        .map(|f| HeldPart { kind: HeldKind::Fixed, label: f.label.clone(), paise: f.left_paise, ref_id: Some(f.commitment_id.clone()) })
        .collect();
    let allowance = cash.safe_cash.saturating_sub(cash.for_dates).saturating_sub(cash.safe);
    for (kind, paise) in [
        (HeldKind::Cards, card_charge),
        (HeldKind::Tapped, cash.tapped),
        (HeldKind::EarlyPay, cash.early_pay),
        (HeldKind::Goals, cash.kept_goals),
        (HeldKind::Savings, cash.alloc_to_move.saturating_sub(cash.money_in_to_move)),
        (HeldKind::MoneyIn, cash.money_in_to_move),
        (HeldKind::Dates, cash.for_dates),
        (HeldKind::Allowance, allowance),
    ] {
        if paise != 0 {
            held.push(part(kind, paise));
        }
    }
    if cash.reserve_bills > 0 {
        held.push(HeldPart { label: out.owed_at(cash).to_string(), ..part(HeldKind::ReserveBills, cash.reserve_bills) });
    }
    held.sort_by_key(|h| std::cmp::Reverse(h.paise));
    InHand { in_hand_paise: accts.spend_balance(), free_paise: safe, short_paise: cash.free.saturating_neg().max(0), held }
}

/// Per week: safe to spend over the weeks left (rounded down).
pub fn per_week(safe: i64, days_left: i64) -> Figure {
    let weeks = (days_left.saturating_add(6) / 7).max(1);
    let per = safe / weeks;
    let mut how = How::new(Term::new("Safe to spend", safe));
    if weeks > 1 {
        how = how.minus(format!("For the other {} weeks", weeks - 1), safe.saturating_sub(per));
    }
    Figure::of(how.equals("Per week"))
}

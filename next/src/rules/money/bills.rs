//! The bills calendar: every fixed payment and card bill due in a window, the upcoming list up to
//! the payday after next, and how far each yearly (or every-few-months) bill's set-aside has got.
//! Ported from the old `planner/bills.rs` and `upcoming_list`.

use serde::Serialize;
use time::Date;

use super::budget::Budget;
use super::calendar::{add_months, commitment_dates, month_index, month_word, put_off, short_date, Freq};
use super::input::{Bucket, CommitmentIn, PlanInput, Role};
use crate::rules::ingest::format_inr;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum BillKind {
    Monthly,
    Yearly,
    /// Every few months (2-11): a perfume every four, a service every six.
    Periodic,
    CardBill,
    /// A date planned in Dates.
    Date,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Bill {
    #[ts(type = "string")]
    pub date: Date,
    pub label: String,
    pub amount_paise: i64,
    pub kind: BillKind,
    /// Account it's paid from (card bills: the card's pay-from account).
    pub account_id: Option<String>,
    /// Already covered: for a card bill, what was moved to the reserve for it; for a fixed payment,
    /// what answered reserve withdrawals paid toward this due date (S2-R16). A paid due stays listed
    /// with `covered_paise == amount_paise`: what is still to pay is `amount_paise - covered_paise`.
    pub covered_paise: i64,
    /// The fixed payment this is (None for card bills and dates), so it can be put off.
    pub commitment_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SinkingFund {
    pub label: String,
    pub amount_paise: i64,
    #[ts(type = "string")]
    pub due: Date,
    /// What its monthly share has put aside by today since it was last paid, plus money put
    /// toward this due date ahead of the calendar (never past the bill).
    pub saved_paise: i64,
    #[serde(skip)]
    pub account_id: Option<String>,
    #[serde(skip)]
    pub commitment_id: String,
}

/// One thing due before the payday after next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Upcoming {
    #[ts(type = "string")]
    pub date: Date,
    pub label: String,
    pub amount_paise: i64,
    pub kind: &'static str,
}

/// Bills dated in `[from, to)`, soonest first.
pub fn calendar(input: &PlanInput, from: Date, to: Date) -> Vec<Bill> {
    let mut out = Vec::new();
    for c in &input.commitments {
        for date in commitment_dates(c, from, to) {
            out.push(Bill {
                date,
                label: c.label.clone(),
                amount_paise: c.amount,
                // What answered reserve withdrawals already paid toward it (S2-R16).
                covered_paise: input.paid_toward(&c.id, date).min(c.amount),
                kind: match c.freq {
                    Freq::Monthly => BillKind::Monthly,
                    Freq::Yearly => BillKind::Yearly,
                    Freq::Every { .. } => BillKind::Periodic,
                },
                account_id: c.account_id.clone(),
                commitment_id: Some(c.id.clone()),
            });
        }
    }
    for card in &input.cards {
        let bills = [(card.due_date, card.due_now, card.due_covered), (card.next_due_date, card.next_bill_est, card.next_covered)];
        for (date, amount, covered) in bills {
            if let Some(date) = date.filter(|d| *d >= from && *d < to && amount > 0) {
                out.push(Bill {
                    date,
                    label: format!("{} bill", card.name),
                    amount_paise: amount,
                    kind: BillKind::CardBill,
                    account_id: card.pay_from.clone(),
                    covered_paise: covered.clamp(0, amount),
                    commitment_id: None,
                });
            }
        }
    }
    for d in input.planned_dates.iter().filter(|d| d.date >= from && d.date < to && d.amount > 0) {
        out.push(Bill {
            date: d.date,
            label: d.label.clone(),
            amount_paise: d.amount,
            kind: BillKind::Date,
            account_id: None,
            covered_paise: 0,
            commitment_id: None,
        });
    }
    out.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| b.amount_paise.cmp(&a.amount_paise)));
    out
}

/// Everything due from today up to `payday2`, soonest first.
pub fn upcoming(input: &PlanInput, payday2: Date) -> Vec<Upcoming> {
    let today = input.today;
    let mut out: Vec<Upcoming> = Vec::new();
    for c in &input.commitments {
        // A due date answered as paid is not coming up; one partly paid shows what is left (S2-R16).
        for d in commitment_dates(c, today, payday2) {
            let left = input.still_due(c, d);
            if left > 0 {
                out.push(Upcoming { date: d, label: c.label.clone(), amount_paise: left, kind: "commitment" });
            }
        }
    }
    for d in input.planned_dates.iter().filter(|d| d.date >= today && d.date < payday2 && d.amount > 0) {
        out.push(Upcoming { date: d.date, label: d.label.clone(), amount_paise: d.amount, kind: "planned_date" });
    }
    for card in &input.cards {
        if card.due_now > 0 {
            out.push(Upcoming {
                date: card.due_date.map_or(today, |d| d.max(today)),
                label: format!("{} bill", card.name),
                amount_paise: card.due_now,
                kind: "card_due",
            });
        }
        if let (true, Some(d)) = (card.next_bill_est > 0, card.next_due_date)
            && d >= today
            && d < payday2
        {
            out.push(Upcoming { date: d, label: format!("{} next bill (est.)", card.name), amount_paise: card.next_bill_est, kind: "card_bill" });
        }
    }
    out.sort_by_key(|u| u.date);
    out
}

/// A new annual need may have fewer than twelve deposits before renewal.
/// Count only the unfunded part of that first cycle. Subsequent cycles use
/// the normal annual cadence. Cumulative division keeps the final paise.
fn first_cycle(input: &PlanInput, c: &CommitmentIn, month: i32) -> Option<(i32, i32, i64)> {
    if c.freq != Freq::Yearly || c.bucket != Bucket::Needs || c.card_id.is_some()
        || !input.accounts.iter().any(|a| !a.locked && a.role == Role::Reserve && c.account_id.as_ref() == Some(&a.id))
    {
        return None;
    }
    let start = c.start_month?;
    let months = (i32::from(c.due_month?) - 1 - start.rem_euclid(12)).rem_euclid(12);
    let due = start.checked_add(months)?;
    if !(start..due).contains(&month) {
        return None;
    }
    let seed = input.bill_set_asides.iter()
        .filter(|s| s.commitment_id == c.id && month_index(s.due) == due && s.amount > 0)
        .map(|s| s.amount).fold(0i64, i64::saturating_add);
    Some((start, due, c.amount.saturating_sub(seed).max(0)))
}

fn cumulative(amount: i64, elapsed: i32, months: i32) -> i64 {
    (i128::from(amount) * i128::from(elapsed.clamp(0, months)) / i128::from(months)) as i64
}

pub(super) fn monthly_provision(input: &PlanInput, c: &CommitmentIn, month: i32) -> i64 {
    let usual = super::calendar::monthly_equivalent(c, month);
    if !c.active || !c.in_range(month) || c.is_paused(month) {
        return usual;
    }
    let Some((start, due, amount)) = first_cycle(input, c, month) else { return usual };
    cumulative(amount, month - start + 1, due - start) - cumulative(amount, month - start, due - start)
}

/// Each active yearly or every-few-months bill with a date to come: its next due date and the
/// set-aside so far. A month's share counts once the month is over, or sooner for a bill the
/// reserve pays once this pay period's move has carried the set-asides there.
pub fn sinking_funds(input: &PlanInput, budget: &Budget) -> Vec<SinkingFund> {
    let today = input.today;
    let set_asides = budget.reserve_needs_paise.saturating_add(budget.wants_set_aside_paise);
    let moved_this_month = set_asides > 0 && input.allocation.moved >= set_asides;
    let reserve_ids: Vec<&str> = input.accounts.iter().filter(|a| !a.locked && a.role == Role::Reserve).map(|a| a.id.as_str()).collect();
    let today_mi = month_index(today);
    let mut out: Vec<SinkingFund> = input
        .commitments
        .iter()
        .filter(|c| c.active && c.freq != Freq::Monthly)
        .filter_map(|c| {
            // The next due date not yet paid by answered reserve withdrawals (S2-R16), so a cycle
            // further than the soonest one is looked at.
            let horizon = {
                let (y, m) = add_months(today.year(), today.month(), 13 + i32::try_from(c.freq.period_months()).unwrap_or(12));
                Date::from_calendar_date(y, m, 1).ok()?
            };
            let due = commitment_dates(c, today, horizon).into_iter().find(|d| input.still_due(c, *d) > 0)?;
            let paid = input.paid_toward(&c.id, due);
            // Put off: the saving still runs to the month it was first due.
            let saved_by = match (c.freq, c.waiting_from) {
                (Freq::Every { first, .. }, Some(from)) if today_mi < first => from,
                _ => month_index(due),
            };
            let period = c.freq.period_months();
            // Saving runs for the `period` months before it is due, never from before its start.
            let round_start = saved_by - period as i32;
            let from = c.start_month.map_or(round_start, |s| s.max(round_start));
            let in_reserve = c.account_id.as_deref().is_some_and(|id| reserve_ids.contains(&id));
            let this_month = i64::from(moved_this_month && in_reserve && today_mi >= from);
            let months_saved = (i64::from(today_mi - from).max(0) + this_month).min(period);
            // Money put toward this due date, and (negative) what answered withdrawals drew on it.
            let toward = |drawn: bool| {
                input
                    .bill_set_asides
                    .iter()
                    .filter(|s| s.commitment_id == c.id && s.due == due && (s.amount < 0) == drawn)
                    .map(|s| s.amount)
                    .fold(0i64, i64::saturating_add)
            };
            let calendar = match first_cycle(input, c, saved_by - 1) {
                Some((start, end, amount)) if end == saved_by => cumulative(amount, months_saved as i32, end - start),
                _ => (i128::from(c.amount) * i128::from(months_saved) / i128::from(period)) as i64,
            };
            // Draws come off what it holds, after the cap, so a draw lowers it by exactly its amount.
            // What answers already paid toward this due date lowers what it still needs (S2-R16):
            // the saving keeps its pace and stops at what is left.
            let saved = calendar.saturating_add(toward(false)).min(c.amount).saturating_add(toward(true)).saturating_sub(paid).max(0);
            Some(SinkingFund {
                label: c.label.clone(),
                amount_paise: c.amount.saturating_sub(paid),
                due,
                saved_paise: saved,
                account_id: c.account_id.clone(),
                commitment_id: c.id.clone(),
            })
        })
        .collect();
    out.sort_by_key(|f| f.due);
    out
}

// ---------- the Bills page (`GET /api/bills/overview`) ----------

/// How far ahead the Bills page looks.
pub const OVERVIEW_DAYS: i64 = 30;

/// One bill on the Bills page, with what is left to pay and what can be done with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BillLine {
    pub bill: Bill,
    /// `amount_paise - covered_paise`: what every total on the page adds up.
    pub left_paise: i64,
    /// Days from today (0 is today).
    pub days_away: i64,
    /// "₹10,000 of ₹24,000 moved" (a card bill), "₹500 of ₹1,000 paid" (a fixed payment), "Paid".
    pub covered_line: Option<String>,
    /// "Not in December": set when this payment every few months can be put off a month
    /// (`POST /api/plan/commitment/put-off` with its `commitment_id`).
    pub put_off: Option<String>,
}

/// A week of the next 30 days: days 0-6 are this week, 7-13 next week, and so on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BillWeek {
    /// "This week", "Next week", "Week of 29 Nov".
    pub label: String,
    #[ts(type = "string")]
    pub start: Date,
    pub left_paise: i64,
    pub bills: Vec<BillLine>,
}

/// A yearly or every-few-months bill being saved up for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FundLine {
    pub fund: SinkingFund,
    /// Saved of its amount, 0-100.
    pub pct: i64,
}

/// The Bills page's figures, all from here: the tiles, the weeks and the saving up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct BillsOverview {
    /// Left to pay in the next 30 days.
    pub due_paise: i64,
    /// "3 bills across 2 weeks".
    pub due_note: String,
    /// Left to pay this week (days 0-6).
    pub week_paise: i64,
    /// "Rent on 10 Nov and 2 more", "Nothing due this week".
    pub week_note: String,
    /// What the yearly and every-few-months bills come to, and what is set aside for them.
    pub saving_paise: i64,
    pub saved_paise: i64,
    pub saving_pct: i64,
    /// "2 irregular bills · ₹8,000 set aside".
    pub saving_note: String,
    pub weeks: Vec<BillWeek>,
    pub funds: Vec<FundLine>,
}

fn pct(part: i64, whole: i64) -> i64 {
    if whole <= 0 {
        return 0;
    }
    ((i128::from(part.max(0)) * 100 + i128::from(whole) / 2) / i128::from(whole)).min(100) as i64
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// The Bills page for `input.today`: bills of the next [`OVERVIEW_DAYS`] by week, and the funds
/// (`budget` is the plan's, for how far each fund has got).
pub fn overview(input: &PlanInput, budget: &Budget) -> BillsOverview {
    let today = input.today;
    let mut weeks: Vec<BillWeek> = Vec::new();
    for bill in calendar(input, today, today + time::Duration::days(OVERVIEW_DAYS)) {
        let days_away = (bill.date - today).whole_days();
        let left = bill.amount_paise.saturating_sub(bill.covered_paise).max(0);
        let covered_line = match (&bill.kind, bill.covered_paise) {
            (_, c) if c <= 0 => None,
            (BillKind::CardBill, c) => Some(format!("{} of {} moved", format_inr(c), format_inr(bill.amount_paise))),
            (_, c) if c >= bill.amount_paise => Some("Paid".into()),
            (_, c) => Some(format!("{} of {} paid", format_inr(c), format_inr(bill.amount_paise))),
        };
        let can_put_off = bill.kind == BillKind::Periodic
            && bill.commitment_id.as_deref().and_then(|id| input.commitments.iter().find(|c| c.id == id)).is_some_and(|c| put_off(c, today).is_ok());
        let line = BillLine { put_off: can_put_off.then(|| format!("Not in {}", month_word(bill.date, today))), bill, left_paise: left, days_away, covered_line };
        let idx = days_away / 7;
        let start = today + time::Duration::days(idx * 7);
        match weeks.last_mut() {
            Some(w) if w.start == start => {
                w.left_paise = w.left_paise.saturating_add(left);
                w.bills.push(line);
            }
            _ => weeks.push(BillWeek {
                label: match idx {
                    0 => "This week".into(),
                    1 => "Next week".into(),
                    _ => format!("Week of {}", short_date(start)),
                },
                start,
                left_paise: left,
                bills: vec![line],
            }),
        }
    }
    let due_paise = weeks.iter().map(|w| w.left_paise).fold(0i64, i64::saturating_add);
    let due_count = weeks.iter().flat_map(|w| &w.bills).filter(|b| b.left_paise > 0).count();
    let this_week: Vec<&BillLine> = weeks.first().filter(|w| w.start == today).map(|w| w.bills.iter().filter(|b| b.left_paise > 0).collect()).unwrap_or_default();
    let week_paise = this_week.iter().map(|b| b.left_paise).fold(0i64, i64::saturating_add);
    let week_note = match this_week.as_slice() {
        [] => "Nothing due this week".into(),
        [first] => format!("{} on {}", first.bill.label, short_date(first.bill.date)),
        [first, rest @ ..] => format!("{} on {} and {} more", first.bill.label, short_date(first.bill.date), rest.len()),
    };
    let funds: Vec<FundLine> = sinking_funds(input, budget).into_iter().map(|f| FundLine { pct: pct(f.saved_paise, f.amount_paise), fund: f }).collect();
    let saving_paise = funds.iter().map(|f| f.fund.amount_paise).fold(0i64, i64::saturating_add);
    let saved_paise = funds.iter().map(|f| f.fund.saved_paise).fold(0i64, i64::saturating_add);
    BillsOverview {
        due_paise,
        due_note: format!("{} across {}", count(due_count, "bill"), count(weeks.iter().filter(|w| w.left_paise > 0).count(), "week")),
        week_paise,
        week_note,
        saving_paise,
        saved_paise,
        saving_pct: pct(saved_paise, saving_paise),
        saving_note: format!("{} · {} set aside", count(funds.len(), "irregular bill"), format_inr(saved_paise)),
        weeks,
        funds,
    }
}

#[cfg(test)]
#[path = "bills_tests.rs"]
mod tests;

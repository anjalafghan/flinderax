//! Calendar maths for money: how often a payment falls due, the pay period, putting a payment off,
//! card statement dates and the words for months. Pure; ported from the old `planner/mod.rs` and
//! `planner/cycle.rs` with the same results.
//!
//! A statement date is "passed" on the day itself: on the 23rd the bank app already shows the
//! new statement, so `next_statement_date` is strictly after `today`.

use time::{Date, Duration, Month};

pub use crate::rules::dates::{month_index, month_key_of_index as year_month_of, parse_year_month};

use super::input::{CommitmentIn, IncomeIn};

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

// ---------- days and months ----------

pub fn days_in_month(year: i32, month: Month) -> u8 {
    time::util::days_in_month(month, year)
}

/// The years the `time` crate can represent. Anything outside is clamped into this range, so the
/// helpers below can never panic, whatever a caller passes in.
const MIN_YEAR: i32 = -9999;
const MAX_YEAR: i32 = 9999;

/// `day` clamped to the length of the month (31 -> 30/28). A year beyond `time`'s range is pulled
/// back to the nearest representable year rather than panicking.
pub fn clamped(year: i32, month: Month, day: u8) -> Date {
    let year = year.clamp(MIN_YEAR, MAX_YEAR);
    let d = day.clamp(1, days_in_month(year, month));
    Date::from_calendar_date(year, month, d).expect("year and day are clamped into range")
}

/// `month` moved `delta` months (either way) from `year`, with the year clamped to `time`'s range.
pub fn add_months(year: i32, month: Month, delta: i32) -> (i32, Month) {
    let idx = i64::from(year) * 12 + (month as i64 - 1) + i64::from(delta);
    let y = idx.div_euclid(12).clamp(i64::from(MIN_YEAR), i64::from(MAX_YEAR)) as i32;
    let m = Month::try_from((idx.rem_euclid(12) + 1) as u8).expect("rem_euclid(12) + 1 is 1..=12");
    (y, m)
}

/// The `day`-of-month date in the month `delta` months away from `anchor`'s month.
pub fn day_in_month_offset(anchor: Date, delta: i32, day: u8) -> Date {
    let (y, m) = add_months(anchor.year(), anchor.month(), delta);
    clamped(y, m, day)
}

/// The first day of month index `mi`.
pub fn first_of_month(mi: i32) -> Date {
    let (y, m) = add_months(0, Month::January, mi);
    clamped(y, m, 1)
}

// ---------- card statements ----------

/// First statement date strictly after `today`.
pub fn next_statement_date(today: Date, statement_day: u8) -> Date {
    let this_month = clamped(today.year(), today.month(), statement_day);
    if this_month > today { this_month } else { day_in_month_offset(today, 1, statement_day) }
}

/// Latest statement date on or before `today`.
pub fn last_statement_date(today: Date, statement_day: u8) -> Date {
    let this_month = clamped(today.year(), today.month(), statement_day);
    if this_month <= today { this_month } else { day_in_month_offset(today, -1, statement_day) }
}

/// The first `due_day` strictly after the statement date.
pub fn due_date_for(statement_date: Date, due_day: u8) -> Date {
    let same_month = clamped(statement_date.year(), statement_date.month(), due_day);
    if same_month > statement_date { same_month } else { day_in_month_offset(statement_date, 1, due_day) }
}

// ---------- words ----------

pub(crate) fn month_name(m: Month) -> &'static str {
    [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ][m as usize - 1]
}

/// "November money" for an income arriving on `arrives`: from `next_month_from` on, pay is for
/// the next month.
pub fn money_label(arrives: Date, next_month_from: u8) -> String {
    month_money_label(money_month(arrives, next_month_from))
}

/// "December money": the label of money month `month` (a month index).
pub fn month_money_label(month: i32) -> String {
    format!("{} money", month_name(first_of_month(month).month()))
}

/// The month (a month index) that pay arriving on `arrives` is for: the month [`money_label`]
/// names. From `next_month_from` on, pay is for the next month.
pub fn money_month(arrives: Date, next_month_from: u8) -> i32 {
    month_index(arrives).saturating_add(i32::from(arrives.day() >= next_month_from))
}

/// "9 Dec".
pub fn short_date(d: Date) -> String {
    format!("{} {}", d.day(), &month_name(d.month())[..3])
}

/// "February", "March 2028": the month's full name, with the year only when the month is 12 or
/// more months after `today`'s, or already gone (F-I6). Every `{Month}` in Stage 3 copy.
pub fn month_word(d: Date, today: Date) -> String {
    let ahead = month_index(d) - month_index(today);
    if (0..12).contains(&ahead) {
        month_name(d.month()).to_string()
    } else {
        format!("{} {}", month_name(d.month()), d.year())
    }
}

/// "Mar 2027".
pub fn short_month(d: Date) -> String {
    format!("{} {}", &month_name(d.month())[..3], d.year())
}

// ---------- recurrences and the pay period ----------

/// Every date in `[from, to)` on which a "day of month" recurrence falls (clamped per month).
pub fn occurrences(day: u8, from: Date, to: Date) -> Vec<Date> {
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

/// The first day after `after` on which a "day of month" recurrence falls.
pub fn next_after(day: u8, after: Date) -> Date {
    let d = clamped(after.year(), after.month(), day);
    if d > after { d } else { day_in_month_offset(after, 1, day) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cutover {
    pub bridge_start: Date,
    pub first_month: Date,
}

pub fn cutover(incomes: &[IncomeIn]) -> Option<Cutover> {
    incomes.iter().find_map(|i| i.cutover)
}

/// The current pay period: `start` (last payday) .. `payday1` (next payday), then `payday2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayPeriod {
    pub start: Date,
    pub payday1: Date,
    pub payday2: Date,
}

/// Income dated today is assumed to be in the balances already; income on the payday itself
/// belongs to the NEXT period.
pub fn pay_period(today: Date, incomes: &[IncomeIn]) -> PayPeriod {
    if let Some(c) = cutover(incomes) {
        if today >= c.first_month {
            let m = month_index(today);
            return PayPeriod { start: first_of_month(m), payday1: first_of_month(m + 1), payday2: first_of_month(m + 2) };
        }
        if today >= c.bridge_start {
            return PayPeriod { start: c.bridge_start, payday1: c.first_month, payday2: day_in_month_offset(c.first_month, 1, 1) };
        }
    }
    let next = incomes.iter().map(|i| (next_after(i.day, today), i.day)).min_by_key(|(d, _)| *d);
    let payday1 = next.map_or(today + Duration::days(30), |(d, _)| d);
    let payday2 =
        incomes.iter().map(|i| next_after(i.day, payday1)).min().unwrap_or(payday1 + Duration::days(30));
    let start = next.map_or(today, |(p1, day)| day_in_month_offset(p1, -1, day));
    PayPeriod { start, payday1, payday2 }
}

/// Dates in `[from, to)` on which `c` is paid, honouring its frequency, first/last month and pause.
/// A payment paid by a card has none: the card's bill pays it, so no bank debit is ever its payment
/// and nothing is held for a day of its own (its money is the card's, S6-R1).
pub fn commitment_dates(c: &CommitmentIn, from: Date, to: Date) -> Vec<Date> {
    if !c.active || c.card_id.is_some() {
        return Vec::new();
    }
    occurrences(c.day, from, to)
        .into_iter()
        .filter(|d| c.in_range(month_index(*d)) && !c.is_paused(month_index(*d)) && c.freq.due_in(*d, c.due_month))
        .collect()
}

/// What `c` costs in month `month` (a [`month_index`]): yearly bills are set aside at a twelfth a
/// month, and nothing while a put-off payment waits or while it is paused.
pub fn monthly_equivalent(c: &CommitmentIn, month: i32) -> i64 {
    if !c.active || !c.in_range(month) || c.is_waiting(month) || c.is_paused(month) {
        return 0;
    }
    c.amount / c.freq.period_months()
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

#[cfg(test)]
#[path = "calendar_tests.rs"]
mod tests;

//! The four pots (Stage 5): Myself, Dates, Needs and Savings, each said as "₹X of ₹Y left", and
//! the month's status in one sentence. Built only from figures the plan already worked out, so no
//! figure changes (S5-R3 to S5-R6, S5-R10). Pure.

use serde::Serialize;
use time::Date;

use super::calendar::{first_of_month, month_index, month_word, short_date};
use super::cash::{HeldKind, HeldPart};
use super::goals;
use super::how::format_inr;
use super::input::{GoalIn, Role};
use super::Plan;

/// A pot to spend from: what is left of what it was given, and that per day until payday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PotOut {
    pub left_paise: i64,
    pub of_paise: i64,
    /// `left / days_left`, rounded down; with no days left, all of it (S5-R4).
    pub per_day_paise: i64,
    pub days_left: i64,
    /// What the account holds less than the allowance left (never below 0, S5-R3).
    pub held_back_paise: i64,
}

/// The fixed payments of bucket needs or wants that the spending account pays this pay period
/// (S5-R5, amended 21 Dec): invest and dates payments are named in `also_paid`, not counted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NeedsOut {
    pub left_paise: i64,
    pub of_paise: i64,
    /// The payments counted above, one by one.
    pub items: Vec<NeedsItem>,
    /// Fixed payments paid from the same account but left out of the sums above.
    pub also_paid: Vec<AlsoPaid>,
}

/// One fixed payment counted in Needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct NeedsItem {
    pub label: String,
    pub left_paise: i64,
    pub amount_paise: i64,
}

/// A fixed payment left out of Needs: `kind` is `invest` (a savings-bucket payment) or `dates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct AlsoPaid {
    pub label: String,
    pub kind: String,
    pub amount_paise: i64,
    pub paid: bool,
}

/// One month of putting dipped goals back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct RefillMonth {
    /// `2027-01`.
    pub month: String,
    pub paise: i64,
}

/// The reserve: its gap, what withdrawals took out of goals, and when they are whole (S5-R6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SavingsOut {
    pub gap_paise: i64,
    /// Taken out of goals and not yet back: those that say when they are back on track, and those
    /// with no refill pace (S5-T2).
    pub dipped_paise: i64,
    /// The part of `dipped_paise` with no refill pace: no date can be said for it.
    pub no_refill_paise: i64,
    /// The first goal dipped with no refill pace, for "give <goal> a date in Goals to set one": a
    /// date gives it a monthly amount, which is the pace its draws refill at (T1-c6).
    pub no_refill_goal: Option<String>,
    /// What of `gap_paise` is this pay period's "Just spending" from the reserve (S5-R1): it goes
    /// back to savings with this month's move, so it is not said as short.
    pub back_with_move_paise: i64,
    /// What savings are short and not on their way back: `gap + dipped − back_with_move`, never
    /// below 0. The month line says this figure; `short + back_with_move = gap + dipped`.
    pub short_paise: i64,
    /// The latest date of the goals that have one.
    #[ts(type = "string | null")]
    pub back_on_track_by: Option<Date>,
    /// This month up to the month before `back_on_track_by`.
    pub refill: Vec<RefillMonth>,
    /// The reserve.
    pub account_id: Option<String>,
    /// When the savings the goals don't take close the reserve's gap, if the monthly move is made
    /// (the funding forecast, ruling 2026-12-21-funded-money; filled on the final pass).
    #[ts(type = "string | null")]
    pub gap_closed_by: Option<Date>,
}

/// The four pots. `dates` is absent without a Dates budget.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Pots {
    pub myself: PotOut,
    pub dates: Option<PotOut>,
    pub needs: NeedsOut,
    pub savings: SavingsOut,
    /// The boxes under Myself and Dates on Today: read from figures the plan already holds.
    pub segments: SegmentsOut,
}

/// This month's goal money: what the move puts towards goals and what they need each month.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct GoalsBox {
    pub this_month_paise: i64,
    pub needs_monthly_paise: i64,
    pub count: i64,
}

/// A fixed payment of one category: what it comes to this pay period, paid so far, still to pay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FixedBox {
    pub amount_paise: i64,
    pub paid_paise: i64,
    pub left_paise: i64,
}

/// The Today boxes beyond Myself and Dates. Display only: nothing here moves a figure. A box with
/// nothing behind it is `None` (or 0 for the two spends) and the page hides it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct SegmentsOut {
    pub goals: Option<GoalsBox>,
    /// The reserve's balance (Savings).
    pub reserve_balance_paise: Option<i64>,
    pub office_travel: Option<FixedBox>,
    pub donation: Option<FixedBox>,
    /// This period's `travel` spending (never office or date travel), never below 0.
    pub travel_paise: i64,
    /// This period's `date_travel` spending: said inside Dates, not in Travel.
    pub date_travel_paise: i64,
}

fn fixed_box(p: &Plan, category: &str) -> Option<FixedBox> {
    let mut found = p.fixed.iter().filter(|f| f.category == category).peekable();
    found.peek()?;
    Some(found.fold(FixedBox::default(), |b, f| FixedBox {
        amount_paise: b.amount_paise.saturating_add(f.amount_paise),
        paid_paise: b.paid_paise.saturating_add(f.paid_paise),
        left_paise: b.left_paise.saturating_add(f.left_paise),
    }))
}

/// The boxes of a built plan; `by_category` is `spending::spent_by_category` for this pay period.
pub fn segments(p: &Plan, by_category: &[(String, i64, i64)]) -> SegmentsOut {
    let spent = |cat: &str| by_category.iter().filter(|c| c.0 == cat).map(|c| c.1).fold(0i64, i64::saturating_add).max(0);
    let goals = (!p.budget.goals.is_empty()).then(|| GoalsBox {
        this_month_paise: p.budget.goals.iter().map(|g| g.this_month_paise).fold(0, i64::saturating_add),
        needs_monthly_paise: p.budget.goals.iter().map(|g| g.needs_monthly_paise).fold(0, i64::saturating_add),
        count: p.budget.goals.len() as i64,
    });
    SegmentsOut {
        goals,
        reserve_balance_paise: p.accounts.iter().find(|a| a.role == Role::Reserve).map(|a| a.balance_paise),
        office_travel: fixed_box(p, "office_travel"),
        donation: fixed_box(p, "donation"),
        travel_paise: spent("travel"),
        date_travel_paise: spent("date_travel"),
    }
}

/// `left / days`, rounded down to whole paise; with no days left, `left` (S5-R4).
pub fn per_day(left: i64, days: i64) -> i64 {
    if days <= 0 { left } else { left.div_euclid(days) }
}

fn pot(left: i64, of: i64, allowance_left: i64, days: i64) -> PotOut {
    PotOut { left_paise: left, of_paise: of, per_day_paise: per_day(left, days), days_left: days, held_back_paise: allowance_left.saturating_sub(left).max(0) }
}

/// The pots of a built plan. `goals` are the plan's input goals with their draws (the refill pace
/// lives on each draw, PF-I1).
pub fn pots(p: &Plan, goals: &[GoalIn]) -> Pots {
    let days = p.period.days_left;
    let myself = pot(p.safe_to_spend.paise, p.spending.personal_allowance_paise, p.spending.personal_left_paise, days);
    let dates = p.spending.dates.as_ref().map(|d| pot(p.cash.for_dates, d.allowance_paise, d.left_paise, days));
    let (mut items, mut also_paid) = (Vec::new(), Vec::new());
    for f in &p.fixed {
        match f.bucket.as_str() {
            "savings" | "dates" => also_paid.push(AlsoPaid {
                label: f.label.clone(),
                kind: if f.bucket == "dates" { "dates" } else { "invest" }.to_string(),
                amount_paise: f.amount_paise,
                paid: f.left_paise == 0,
            }),
            _ => items.push(NeedsItem { label: f.label.clone(), left_paise: f.left_paise, amount_paise: f.amount_paise }),
        }
    }
    let needs = NeedsOut {
        left_paise: items.iter().map(|i| i.left_paise).fold(0, i64::saturating_add),
        of_paise: items.iter().map(|i| i.amount_paise).fold(0, i64::saturating_add),
        items,
        also_paid,
    };
    Pots { myself, dates, needs, savings: savings(p, goals), segments: SegmentsOut::default() }
}

fn savings(p: &Plan, goals: &[GoalIn]) -> SavingsOut {
    let reserve = p.accounts.iter().find(|a| a.role == Role::Reserve);
    let now = month_index(p.today);
    let mut dipped = 0i64;
    let (mut no_refill, mut no_refill_goal) = (0i64, None);
    let mut back_on_track_by: Option<Date> = None;
    let mut by_month: Vec<(i32, i64)> = Vec::new();
    for g in &p.budget.goals {
        let Some(input) = goals.iter().find(|i| i.id == g.id) else { continue };
        if g.back_on_track_by.is_none() {
            // A dip with no refill pace still counts (S5-T2), while the goal is not whole.
            if g.refill_left_paise > 0 && g.saved_paise < g.target_paise && goals::unpaced(input) {
                dipped = dipped.saturating_add(g.refill_left_paise);
                no_refill = no_refill.saturating_add(g.refill_left_paise);
                no_refill_goal = no_refill_goal.or_else(|| Some(g.name.clone()));
            }
            continue;
        }
        dipped = dipped.saturating_add(g.refill_left_paise);
        back_on_track_by = back_on_track_by.max(g.back_on_track_by);
        // Only actual contributions repay a draw. Project the balance from this month.
        let mut lack = g.target_paise.saturating_sub(g.saved_paise).max(0);
        for (month, paise) in g.schedule.iter().copied() {
            let paise = paise.min(lack);
            lack -= paise;
            match by_month.iter_mut().find(|(m, _)| *m == month) {
                Some((_, sum)) => *sum = sum.saturating_add(paise),
                None => by_month.push((month, paise)),
            }
        }
    }
    let refill = match back_on_track_by {
        Some(by) => (now..month_index(by))
            .map(|m| {
                let d = first_of_month(m);
                RefillMonth {
                    month: format!("{:04}-{:02}", d.year(), d.month() as u8),
                    paise: by_month.iter().find(|(bm, _)| *bm == m).map_or(0, |(_, s)| *s),
                }
            })
            .collect(),
        None => Vec::new(),
    };
    let gap = reserve.and_then(|a| a.gap.as_ref()).map_or(0, |g| g.paise);
    // This period's Just spending is on its way back with the move (S5-T5), never more than the
    // move still has to bring (final review I-1).
    let back = reserve.and_then(|a| a.gap.as_ref()).map_or(0, |g| {
        g.causes.iter().filter(|c| !c.not_moved_back).map(|c| c.myself_paise.max(0)).fold(0i64, i64::saturating_add).min(g.paise)
    });
    let back = back.min(p.cash.alloc_remaining.max(0));
    SavingsOut {
        gap_paise: gap,
        dipped_paise: dipped,
        no_refill_paise: no_refill,
        no_refill_goal,
        back_with_move_paise: back,
        short_paise: gap.saturating_add(dipped).saturating_sub(back).max(0),
        back_on_track_by,
        refill,
        account_id: reserve.map(|a| a.account_id.clone()),
        gap_closed_by: None,
    }
}

/// The month in one sentence (S5-R10): what is fine first, then the first thing to fix and when
/// it is fixed. Reads `p.pots`, so the pots are worked out first. Never "On track" while Myself is
/// ₹0 or over a dip (S5-T3).
pub fn month_line(p: &Plan) -> String {
    let pots = &p.pots;
    let until = short_date(p.period.until);
    let over = p.spending.overspend_paise;
    let s = &pots.savings;
    // This period's Just spending is on its way back with the move, not short (fix round 1).
    let back = s.back_with_move_paise.max(0);
    let short = s.short_paise;
    let empty = pots.myself.left_paise <= 0;
    // Money owed that the reserve can't pay comes before anything else to say.
    if let Some(h) = p.in_hand.held.iter().find(|h| h.kind == HeldKind::ReserveBills) {
        return format!(
            "{} left for you until {until}. {} is kept back because {} can't cover its card money and bills.",
            format_inr(pots.myself.left_paise.max(0)),
            format_inr(h.paise),
            h.label
        );
    }
    if over <= 0 && short <= 0 && back <= 0 && !empty {
        return match &pots.dates {
            Some(d) => format!("On track: {} left for you and {} for Dates until {until}.", format_inr(pots.myself.left_paise), format_inr(d.left_paise)),
            None => format!("On track: {} left for you until {until}.", format_inr(pots.myself.left_paise)),
        };
    }
    let goes_back = format!("{} goes back to savings with this month's move.", format_inr(back));
    let short_fix = || match (s.no_refill_paise > 0, s.back_on_track_by) {
        (true, _) => format!(
            "savings are {} short — no refill set yet (give {} a date in Goals to set one).",
            format_inr(short),
            s.no_refill_goal.as_deref().unwrap_or("the goal")
        ),
        (false, Some(by)) if s.gap_paise > 0 => format!(
            "savings are {} short. The {} goal refill is projected by {}. Review the separate cash gap.",
            format_inr(short), format_inr(s.dipped_paise), month_word(by, p.today)
        ),
        (false, Some(by)) => format!("savings are {} short, back on track by {}.", format_inr(short), month_word(by, p.today)),
        (false, None) => match s.gap_closed_by.filter(|_| s.dipped_paise == 0) {
            Some(by) => format!(
                "savings are {} short of what they hold for goals and bills; the savings your goals don't take cover it by {}.",
                format_inr(short),
                month_word(by, p.today)
            ),
            None => format!("savings are {} short of what they hold for goals and bills.", format_inr(short)),
        },
    };
    let savings_fix = || match (short > 0, back > 0) {
        (true, true) => format!("{} {goes_back}", short_fix()),
        (true, false) => short_fix(),
        (false, _) => goes_back.clone(),
    };
    let savings_out = short > 0 || back > 0;
    let spending_fix = || format!("spending is {} over, and your allowance starts again on {until}.", format_inr(over));
    if over > 0 {
        return match (short > 0, back > 0) {
            (true, _) => capitalised(&spending_fix()),
            (false, true) => format!("{} {goes_back}", capitalised(&spending_fix())),
            (false, false) => format!("Savings are on track; {}", spending_fix()),
        };
    }
    if empty {
        let held = held_line(p, &until);
        return if savings_out { format!("{}; {}", held, savings_fix()) } else { format!("{held}.") };
    }
    format!("Spending is on track; {}", savings_fix())
}

/// "₹0 left for you until 30 Dec · ₹4,000 is held for Rent": Myself is empty, and the largest
/// thing the spending account holds instead.
fn held_line(p: &Plan, until: &str) -> String {
    let first = format!("{} left for you until {until}", format_inr(p.pots.myself.left_paise.max(0)));
    match p.in_hand.held.iter().filter(|h| h.paise > 0).max_by_key(|h| h.paise) {
        Some(h) => format!("{first} · {} is held for {}", format_inr(h.paise), held_word(h)),
        None => first,
    }
}

fn held_word(h: &HeldPart) -> String {
    match h.kind {
        HeldKind::Fixed => h.label.clone(),
        HeldKind::Cards => "card bills".into(),
        HeldKind::EarlyPay => "next month’s pay".into(),
        HeldKind::Tapped => "taps the bank hasn't shown yet".into(),
        HeldKind::Goals => "goals kept here".into(),
        HeldKind::Savings => "this month's savings move".into(),
        HeldKind::MoneyIn => "money in to move to savings".into(),
        HeldKind::ReserveBills => format!("bills {} can't cover", h.label),
        HeldKind::Dates => "Dates".into(),
        HeldKind::Allowance => "beyond your allowance".into(),
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

#[cfg(test)]
#[path = "pots_tests.rs"]
mod tests;

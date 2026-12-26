//! What to do next: one ledger button per card for the money not yet moved, the savings top-up,
//! each take back still to move back from the reserve, and warnings (the spending account short of its fixed payments, the reserve short of what it
//! holds for goals and bills, free savings below the floor). Ported from the old `actions_of`; the
//! "update the balance" reminders are gone with `stale` (D6), and the reserve's shortfall is its
//! gap (D1).

use serde::Serialize;
use time::Date;

use super::budget::Budget;
use super::calendar::{clamped, day_in_month_offset, short_date};
use super::cash::{CardBills, Cash};
use super::earmarks::{card_home, AccountEarmarks};
use super::envelopes::TakeBackOut;
use super::how::format_inr;
use super::input::{Accounts, PlanInput};
use super::order::allocation_parts;
use super::period::Period;

const URGENT_WITHIN_DAYS: i64 = 3;

/// A button the user clicks after doing something in their bank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct LedgerAction {
    /// `card_bill` | `allocation` | `take_back` (M6: money taken back out of an envelope, to move
    /// from the reserve to the spending account; `key` is the take back)
    pub kind: &'static str,
    pub key: String,
    /// How much to move now.
    pub amount_paise: i64,
    pub from_account_id: Option<String>,
    pub to_account_id: Option<String>,
    /// The part of the plan that cannot be moved right now (offered as "skip this month").
    pub skippable_paise: i64,
    /// When one move covers several ledger keys (a card's bill and its spends since), each one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<LedgerPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct LedgerPart {
    pub key: String,
    pub amount_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Action {
    pub text: String,
    /// `urgent` | `warn` | `info`
    pub severity: &'static str,
    pub ledger: Option<LedgerAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fixed_top_up: Option<FixedTopUp>,
}

/// A shortfall for fixed payments only. No card money is included in this bank transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct FixedTopUp {
    pub from: String,
    pub to: String,
    pub amount_paise: i64,
    pub payments_paise: i64,
    #[ts(type = "string")]
    pub before: Date,
}

/// What the actions are worked out from.
pub struct ActionsIn<'a> {
    pub input: &'a PlanInput,
    pub period: &'a Period,
    pub accts: &'a Accounts<'a>,
    pub from_spending: i64,
    pub bills: &'a CardBills,
    pub budget: &'a Budget,
    pub cash: &'a Cash,
    pub accounts: &'a [AccountEarmarks],
    pub take_backs: &'a [TakeBackOut],
    /// The account [`Cash::reserve_bills`] is held for.
    pub owed_at: &'a str,
}

impl ActionsIn<'_> {
    fn sn(&self) -> &str {
        self.accts.spend.first().map_or("spending account", |a| a.name.as_str())
    }

    fn rn(&self) -> &str {
        self.accts.reserve.first().map_or("reserve", |a| a.name.as_str())
    }
}

fn urgency(today: Date, date: Option<Date>) -> &'static str {
    match date {
        Some(d) if (d - today).whole_days() <= URGENT_WITHIN_DAYS => "urgent",
        _ => "warn",
    }
}

/// One button per card for everything the ledger has not covered yet: the current bill and the
/// spends since, moved to the card's payer in one go.
fn card_bill_actions(f: &ActionsIn, actions: &mut Vec<Action>) {
    let (today, sn, rn) = (f.input.today, f.sn(), f.rn());
    for c in &f.input.cards {
        // What is held for each bill came with the savings or stayed in the pay-from account
        // (S6-R1): only the card spending not held is moved here, as the bill sheet says.
        let fig = super::card_emis::figures(c);
        let (open_due, open_next) = (fig.to_move_due, fig.to_move_next);
        let total = open_due.saturating_add(open_next);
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
            text: if f.cash.free < 0 {
                format!("Review {} in {} for {}{}. {} is short after holds.", format_inr(total), rn, what, by, sn)
            } else {
                format!("Move {} {} → {} for {}{}", format_inr(total), sn, rn, what, by)
            },
            severity: urgency(today, due),
            fixed_top_up: None,
            ledger: Some(LedgerAction {
                kind: "card_bill",
                key: parts[0].key.clone(),
                amount_paise: total,
                from_account_id: f.accts.spend.first().map(|a| a.id.clone()),
                to_account_id: card_home(c.pay_from.as_deref(), f.input, f.accts).map(str::to_string),
                skippable_paise: 0,
                parts: if parts.len() > 1 { parts } else { Vec::new() },
            }),
        });
    }
}

/// The savings top-up to the reserve: what to move, by when, and what can be skipped.
fn allocation_action(f: &ActionsIn) -> Action {
    let (sn, rn, cash) = (f.sn(), f.rn(), f.cash);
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
            format_inr(cash.alloc_remaining),
            sn,
            rn,
            short_date(alloc_date),
            sn
        )
    } else if cash.alloc_to_move < cash.alloc_remaining {
        format!(
            "{when}: move {} {} → {} (savings and set-asides). The plan is {}, but only {} is free this month",
            format_inr(cash.alloc_to_move),
            sn,
            rn,
            format_inr(cash.alloc_remaining),
            format_inr(cash.alloc_to_move)
        )
    } else {
        let what = if f.budget.money_in_saved_paise == 0 && cash.alloc_to_move == f.budget.allocation_paise { allocation_parts(f.budget) } else { "the rest of savings and set-asides".into() };
        format!("{when}: move {} {} → {} ({what})", format_inr(cash.alloc_to_move), sn, rn)
    };
    // The one payday number: this top-up and the card lines above it, together.
    let cards = f.bills.uncovered;
    let text = if cards > 0 && cash.alloc_to_move > 0 {
        format!("{text}. With the card bills, {} in all", format_inr(cash.alloc_to_move.saturating_add(cards)))
    } else {
        text
    };
    Action {
        text,
        severity: urgency(f.input.today, Some(alloc_date)),
        fixed_top_up: None,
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

/// S7-T13: money that came in and was saved, to move to the reserve now. An allocation move (the
/// same ledger key as the top-up), so "I moved" fills the goals as every savings move does.
fn money_in_action(f: &ActionsIn, amount: i64) -> Action {
    Action {
        text: format!("Move {} {} → {}: money that came in, to savings", format_inr(amount), f.sn(), f.rn()),
        severity: "warn",
        fixed_top_up: None,
        ledger: Some(LedgerAction {
            kind: "allocation",
            key: f.period.start.to_string(),
            amount_paise: amount,
            from_account_id: f.accts.spend.first().map(|a| a.id.clone()),
            to_account_id: f.accts.reserve.first().map(|a| a.id.clone()),
            skippable_paise: 0,
            parts: Vec::new(),
        }),
    }
}

/// One button per take back still to move back to the spending account (M6).
fn take_back_actions(f: &ActionsIn, actions: &mut Vec<Action>) {
    for t in f.take_backs.iter().filter(|t| t.can_move) {
        actions.push(Action {
            text: t.text.clone(),
            severity: "info",
            fixed_top_up: None,
            ledger: Some(LedgerAction {
                kind: "take_back",
                key: t.id.clone(),
                amount_paise: t.amount_paise,
                from_account_id: f.accts.reserve.first().map(|a| a.id.clone()),
                to_account_id: f.accts.spend.first().map(|a| a.id.clone()),
                skippable_paise: 0,
                parts: Vec::new(),
            }),
        });
    }
}

/// Ledger buttons first, then warnings.
pub fn actions(f: &ActionsIn) -> Vec<Action> {
    let mut actions = Vec::new();
    if !f.accts.have_reserve() {
        return actions;
    }
    let (sn, rn, spend_bal, leaving) = (f.sn(), f.rn(), f.accts.spend_balance(), f.from_spending);
    let waiting = f.input.pay_waiting.as_ref();
    if let Some(w) = waiting {
        actions.push(Action {
            text: w.text(),
            severity: "warn",
            fixed_top_up: None,
            ledger: None,
        });
    }
    card_bill_actions(f, &mut actions);
    // Money that came in and was saved (S7-T13) has its own button; the savings top-up is the rest.
    let money_in = f.cash.money_in_to_move.max(0);
    if money_in > 0 {
        actions.push(money_in_action(f, money_in));
    }
    let cash = Cash { alloc_remaining: f.cash.alloc_remaining.saturating_sub(money_in), alloc_to_move: f.cash.alloc_to_move.saturating_sub(money_in), ..*f.cash };
    if cash.alloc_remaining > 0 {
        actions.push(allocation_action(&ActionsIn { cash: &cash, ..*f }));
    }
    take_back_actions(f, &mut actions);
    // Pay on its way covers it: no move is asked for.
    if spend_bal.saturating_add(waiting.map_or(0, |w| w.amount)) < leaving {
        let amount_paise = leaving.saturating_sub(spend_bal);
        actions.push(Action {
            text: format!(
                "{sn} holds {} but {} leaves it before {}: move {} {rn} → {sn}",
                format_inr(spend_bal),
                format_inr(leaving),
                short_date(f.period.payday1),
                format_inr(amount_paise)
            ),
            severity: "urgent",
            fixed_top_up: Some(FixedTopUp {
                from: rn.to_owned(),
                to: sn.to_owned(),
                amount_paise,
                payments_paise: leaving,
                before: f.period.payday1,
            }),
            ledger: None,
        });
    }
    // Owed and not there: said on its own, before the goals' gap.
    if f.cash.reserve_bills > 0 {
        actions.push(Action {
            text: format!("Move {} {sn} → {}: it can't cover its card money and bills", format_inr(f.cash.reserve_bills), f.owed_at),
            severity: "urgent",
            fixed_top_up: None,
            ledger: None,
        });
    }
    let reserve = f.accts.reserve.first().and_then(|r| f.accounts.iter().find(|a| a.account_id == r.id));
    if let Some(r) = reserve {
        if let Some(gap) = &r.gap {
            actions.push(Action {
                text: format!(
                    "{rn} promises {} more than it holds. Say what each withdrawal was for, then see Goals for the ways to close it",
                    format_inr(gap.paise)
                ),
                severity: "warn",
                fixed_top_up: None,
                ledger: None,
            });
        }
        // Below the floor is said only while nothing is short: a gap already says more.
        let floor = f.input.settings.savings_floor.unwrap_or(0);
        if r.gap.is_none() && r.free.paise < floor {
            actions.push(Action {
                text: format!("{rn} free savings are {}, below your {} floor", format_inr(r.free.paise), format_inr(floor)),
                severity: "warn",
                fixed_top_up: None,
                ledger: None,
            });
        }
    }
    actions
}

/// Money stays in the reserve for the card. Only the difference crosses the bank boundary.
/// The offset is a coverage decision, never a synthetic transfer or a payment to the issuer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DateTransfer {
    pub reserve: String,
    pub spending: String,
    pub gap_paise: i64,
    pub short_paise: i64,
    pub keep_for_cards_paise: i64,
    pub net_paise: i64,
}

pub fn date_transfer(p: &super::Plan) -> Option<DateTransfer> {
    use super::{cash::HeldKind, input::Role};
    let gap = p.pots.dates.as_ref()?.held_back_paise;
    // When card holds exhaust spending cash, Dates readiness is clamped at zero.
    // Restore that omitted shortfall before offsetting cards against the Dates top-up.
    let short = p.in_hand.short_paise;
    let gross = gap.checked_add(short)?;
    if gap <= 0 || short != p.cash.free.saturating_neg().max(0) || p.cash.alloc_unfunded > 0 {
        return None;
    }
    let reserve = p.accounts.iter().find(|a| {
        Some(&a.account_id) == p.pots.savings.account_id.as_ref() && a.role == Role::Reserve
    })?;
    let spending = p.accounts.iter().find(|a| a.role == Role::Spending)?;
    // An offset is also a decision to use existing savings. Leave the floor
    // and the bill and goal amounts in the spare-money plan untouched.
    if reserve.gap.is_some() || reserve.free.paise < gross || p.spare.kept_paise < gross {
        return None;
    }
    let mut cards = 0_i64;
    for l in p.actions.iter().filter_map(|a| a.ledger.as_ref()) {
        if l.kind != "card_bill"
            || l.from_account_id.as_ref() != Some(&spending.account_id)
            || l.to_account_id.as_ref() != Some(&reserve.account_id)
        {
            return None;
        }
        cards = cards.checked_add(l.amount_paise)?;
    }
    let held = p
        .in_hand
        .held
        .iter()
        .filter(|h| h.kind == HeldKind::Cards)
        .map(|h| h.paise)
        .sum::<i64>();
    if cards != held || cards < short {
        return None;
    }
    Some(DateTransfer {
        reserve: reserve.name.clone(),
        spending: spending.name.clone(),
        gap_paise: gap,
        short_paise: short,
        keep_for_cards_paise: cards.min(gross),
        net_paise: gross - cards,
    })
}

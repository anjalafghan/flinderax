//! The reserve's own earmarks (a sibling of `earmarks.rs`): money taken back out of envelopes that
//! waits to move back to the spending account, and the bills' set-asides.

use time::Date;

use super::super::envelopes::{envelope_name, waits_to_move};
use super::{card_money_at, item, EarmarkKind, Item};
use crate::rules::money::bills::{sinking_funds, SinkingFund};
use crate::rules::money::budget::Budget;
use crate::rules::money::cash::Outflows;
use crate::rules::money::input::{AccountIn, Accounts, PlanInput, Role};
use crate::rules::money::period::Period;

/// One promise per take back still to move back to the spending account ("Taken back from Shoes";
/// the page says "Waiting to move: ₹X taken back from Shoes", O-3), in the order they were taken back. It is never cut and never spare (S2-R6).
pub(super) fn to_move_back(input: &PlanInput) -> Vec<Item> {
    input
        .take_backs
        .iter()
        .filter(|t| waits_to_move(t))
        .map(|t| item(EarmarkKind::ToMoveBack, format!("Taken back from {}", envelope_name(input, t)), t.amount, Some(t.id.clone()), false))
        .collect()
}

/// A treat take back still to move to the spending account ("Treat: Perfume, to move"): a promise,
/// like an envelope's (Stage 4).
fn treat_waits(t: &crate::rules::money::input::TakeBackIn) -> bool {
    t.reason == crate::rules::money::input::TakeBackReason::Treat && t.to_spending && t.moved_on.is_none()
}

/// One promise per treat still to move.
pub(super) fn treat_to_move_back(input: &PlanInput) -> Vec<Item> {
    input
        .take_backs
        .iter()
        .filter(|t| treat_waits(t))
        .map(|t| item(EarmarkKind::ToMoveBack, format!("Treat: {}, to move", crate::rules::money::treat_jar::treat_name(input, &t.id)), t.amount, Some(t.id.clone()), false))
        .collect()
}

/// The set-asides of the bills paid from `a` that are not due before payday (those are fixed
/// payments), plus money put toward a later due date of the same bill.
pub(super) fn set_asides(input: &PlanInput, period: &Period, funds: &[SinkingFund], a: &AccountIn) -> Vec<Item> {
    funds
        .iter()
        .filter(|fund| fund.account_id.as_deref() == Some(a.id.as_str()))
        .filter_map(|fund| {
            let calendar = if fund.due >= period.payday1 { fund.saved_paise } else { 0 };
            // Later due dates: what was put toward each, net of the draws on it and of what answers
            // paid toward it (S2-R16), never below zero.
            let mut dues: Vec<Date> = input.bill_set_asides.iter().filter(|s| s.commitment_id == fund.commitment_id && s.due > fund.due).map(|s| s.due).collect();
            dues.sort();
            dues.dedup();
            let later = dues
                .into_iter()
                .map(|due| {
                    input
                        .bill_set_asides
                        .iter()
                        .filter(|s| s.commitment_id == fund.commitment_id && s.due == due)
                        .map(|s| s.amount)
                        .fold(0i64, i64::saturating_add)
                        .saturating_sub(input.paid_toward(&fund.commitment_id, due))
                        .max(0)
                })
                .fold(0i64, i64::saturating_add);
            let paise = calendar.saturating_add(later);
            (paise > 0).then(|| item(EarmarkKind::BillSetAside, fund.label.clone(), paise, Some(fund.commitment_id.clone()), false))
        })
        .collect()
}

/// What an account outside the spending pool lacks for what is owed from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owed {
    pub name: String,
    pub short: i64,
    /// The reserve this month's move goes to: the move pays its part first.
    pub gets_move: bool,
}

/// What each account outside the spending pool lacks for what is owed from it: card money, fixed
/// payments before payday and bills' set-asides, less what it holds (a tap still on its way in
/// counted, one on its way out not). While this month's move is still to come it is worked out as
/// if the move had put its share of the bills there, so the caller takes the whole move off it.
/// Goals never count: a goal that lost its money is not a debt. No reserve: nothing (its bills are
/// already charged to the spending account).
pub(crate) fn owed_short(input: &PlanInput, accts: &Accounts, period: &Period, out: &Outflows, budget: &Budget) -> Vec<Owed> {
    let Some(first) = accts.reserve.first().map(|a| a.id.as_str()) else { return Vec::new() };
    let to_come = budget.allocation_paise > input.allocation.moved.saturating_add(input.allocation.skipped);
    let share = budget.reserve_needs_paise.saturating_add(budget.wants_set_aside_paise);
    let funds = if to_come && input.allocation.moved < share {
        let mut after = input.clone();
        after.allocation.moved = share;
        sinking_funds(&after, budget)
    } else {
        sinking_funds(input, budget)
    };
    input
        .accounts
        .iter()
        .filter(|a| !a.locked && !accts.spend.iter().any(|s| s.id == a.id))
        .filter_map(|a| {
            let bills = if a.role == Role::Reserve { set_asides(input, period, &funds, a).iter().map(|i| i.mark.paise).fold(0i64, i64::saturating_add) } else { 0 };
            let fixed = if first == a.id { out.from_reserve } else { 0 };
            let owed = bills.saturating_add(fixed).saturating_add(card_money_at(input, accts, &a.id));
            let there = a.balance.saturating_add(input.tapped_to(&a.id)).saturating_sub(input.tapped_from(&a.id));
            let short = owed.saturating_sub(there);
            (short > 0).then(|| Owed { name: a.name.clone(), short, gets_move: first == a.id })
        })
        .collect()
}

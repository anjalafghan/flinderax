//! The reserve's own earmarks (a sibling of `earmarks.rs`): money taken back out of envelopes that
//! waits to move back to the spending account, and the bills' set-asides.

use time::Date;

use super::super::envelopes::{envelope_name, waits_to_move};
use super::{item, EarmarkKind, EarmarksIn, Item};
use crate::rules::money::input::{AccountIn, PlanInput};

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
pub(super) fn set_asides(f: &EarmarksIn, a: &AccountIn) -> Vec<Item> {
    f.funds
        .iter()
        .filter(|fund| fund.account_id.as_deref() == Some(a.id.as_str()))
        .filter_map(|fund| {
            let calendar = if fund.due >= f.period.payday1 { fund.saved_paise } else { 0 };
            // Later due dates: what was put toward each, net of the draws on it and of what answers
            // paid toward it (S2-R16), never below zero.
            let mut dues: Vec<Date> = f.input.bill_set_asides.iter().filter(|s| s.commitment_id == fund.commitment_id && s.due > fund.due).map(|s| s.due).collect();
            dues.sort();
            dues.dedup();
            let later = dues
                .into_iter()
                .map(|due| {
                    f.input
                        .bill_set_asides
                        .iter()
                        .filter(|s| s.commitment_id == fund.commitment_id && s.due == due)
                        .map(|s| s.amount)
                        .fold(0i64, i64::saturating_add)
                        .saturating_sub(f.input.paid_toward(&fund.commitment_id, due))
                        .max(0)
                })
                .fold(0i64, i64::saturating_add);
            let paise = calendar.saturating_add(later);
            (paise > 0).then(|| item(EarmarkKind::BillSetAside, fund.label.clone(), paise, Some(fund.commitment_id.clone()), false))
        })
        .collect()
}


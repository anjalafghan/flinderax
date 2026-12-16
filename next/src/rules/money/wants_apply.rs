//! [`apply`]: what the database holds after an envelope action's writes, on the loader's view of
//! it. `db::money::wants::execute` does exactly this (tested write by write against the loader).

use super::{shift, WantWrite};
use crate::rules::money::input::{AnswerIn, GoalIn, PlanInput, TakeBackReason};

/// What the database holds after `writes`, on `input` (the loader's view of it): the model the
/// property tests run actions through.
pub fn apply(input: &mut PlanInput, writes: &[WantWrite]) {
    let mut just_added: Option<(String, i64)> = None;
    // The take back last added: (id, day, amount), for a hold on a card that follows it.
    let mut last_take_back: Option<(String, time::Date, i64)> = None;
    for w in writes {
        let added = std::mem::take(&mut just_added);
        match w {
            WantWrite::SetPriority { goal_id, priority } => {
                if let Some(g) = goal(input, goal_id) {
                    g.priority = *priority;
                }
            }
            WantWrite::SetMonthly { goal_id, monthly } => {
                if let Some(g) = goal(input, goal_id) {
                    g.monthly = *monthly;
                }
            }
            WantWrite::SetTarget { goal_id, target } => {
                if let Some(g) = goal(input, goal_id) {
                    g.target = *target;
                }
            }
            WantWrite::AddSkip { goal_id, .. } => {
                if let Some(g) = goal(input, goal_id) {
                    g.skipped = true;
                }
            }
            WantWrite::RemoveSkip { goal_id, .. } => {
                if let Some(g) = goal(input, goal_id) {
                    g.skipped = false;
                }
            }
            WantWrite::AddContribution { goal_id, amount, .. } => {
                // A contribution outside any period's move counts as before this period, until a
                // take back links it (F-C1).
                if let Some(g) = goal(input, goal_id) {
                    g.saved = g.saved.saturating_add(*amount);
                    g.saved_before = g.saved_before.saturating_add(*amount);
                }
                just_added = Some((goal_id.clone(), *amount));
            }
            WantWrite::AddTakeBack { take_back } => {
                last_take_back = Some((take_back.id.clone(), take_back.on, take_back.amount));
                let period_start = crate::rules::money::period::Period::of(input.today, &input.incomes).start;
                if let Some(id) = &take_back.goal_id
                    && let Some(g) = goal(input, id)
                {
                    if let Some((gid, amount)) = &added
                        && gid == id
                        && take_back.on >= period_start
                    {
                        g.saved_before = g.saved_before.saturating_sub(*amount);
                        g.taken_back = g.taken_back.saturating_sub(*amount);
                    }
                    if take_back.reason == TakeBackReason::Bought && g.repeat_months.is_some() && take_back.on >= period_start {
                        g.bought = true;
                    }
                }
                // One left in savings is never read back (M14: it is final).
                if take_back.to_spending {
                    input.take_backs.push(take_back.clone());
                }
            }
            WantWrite::RemoveTakeBack { take_back_id } => {
                let Some(at) = input.take_backs.iter().position(|t| &t.id == take_back_id) else { continue };
                let t = input.take_backs.remove(at);
                let period_start = crate::rules::money::period::Period::of(input.today, &input.incomes).start;
                if t.reason != TakeBackReason::Treat
                    && let Some(g) = t.goal_id.as_deref().and_then(|id| goal(input, id))
                {
                    g.saved = g.saved.saturating_add(t.amount);
                    if t.on >= period_start {
                        g.taken_back = g.taken_back.saturating_sub(t.amount);
                    } else {
                        g.saved_before = g.saved_before.saturating_add(t.amount);
                    }
                }
            }
            WantWrite::HoldOnCard { take_back_id, card_id } => {
                if let Some((id, on, amount)) = &last_take_back
                    && id == take_back_id
                    && let Some(c) = input.cards.iter_mut().find(|c| &c.card_id == card_id)
                {
                    c.bought.push((*on, *amount));
                }
            }
            WantWrite::MoveTargetDate { goal_id, months } => {
                if let Some(g) = goal(input, goal_id) {
                    g.by = g.by.map(|by| shift(by, *months));
                }
            }
            WantWrite::SetTargetDate { goal_id, by } => {
                if let Some(g) = goal(input, goal_id) {
                    g.by = Some(*by);
                }
            }
            WantWrite::Archive { goal_id } => {
                if let Some(at) = input.goals.iter().position(|g| &g.id == goal_id) {
                    let g = input.goals.remove(at);
                    input.archived_goals.push(g);
                }
            }
            WantWrite::Answer { txn_id, parts } => {
                input.answers.retain(|a| &a.txn_id != txn_id);
                input.answers.push(AnswerIn { txn_id: txn_id.clone(), parts: parts.clone() });
            }
            WantWrite::RecordTap { take_back_id, amount, from_account_id, to_account_id } => {
                let today = input.today;
                if let Some(t) = input.take_backs.iter_mut().find(|t| &t.id == take_back_id) {
                    t.moved_on = Some(today);
                }
                for (id, signed) in [(from_account_id, -amount), (to_account_id, *amount)] {
                    if let Some(a) = input.accounts.iter_mut().find(|a| &a.id == id) {
                        a.balance = a.balance.saturating_add(signed);
                    }
                }
            }
        }
    }
}

fn goal<'a>(input: &'a mut PlanInput, id: &str) -> Option<&'a mut GoalIn> {
    input.goals.iter_mut().chain(input.archived_goals.iter_mut()).find(|g| g.id == id)
}

//! [`apply`]: what the database holds after a treat action's writes, on the loader's view of it
//! (the model the property tests drive, as `wants_apply`); [`apply_sweep`]: after one due sweep.
//! `db::money::treats` does exactly this.

use super::input::{Accounts, PlanInput};
use super::period::Period;
use super::treat_jar::{JarEntryIn, SweepDue};
use super::treats::TreatWrite;

/// What the database holds after `writes`, on `input`.
pub fn apply(input: &mut PlanInput, writes: &[TreatWrite]) {
    for w in writes {
        match w {
            TreatWrite::AddClaim(c) => input.treat.claims.push(c.clone()),
            TreatWrite::AddTakeBack(t) => input.take_backs.push(t.clone()),
            TreatWrite::RemoveClaim { claim_id } => {
                let Some(at) = input.treat.claims.iter().position(|c| &c.id == claim_id) else { continue };
                let c = input.treat.claims.remove(at);
                if let Some(tb) = c.take_back_id {
                    input.take_backs.retain(|t| t.id != tb);
                }
            }
            TreatWrite::RecordTap { take_back_id, amount } => {
                let today = input.today;
                if let Some(t) = input.take_backs.iter_mut().find(|t| &t.id == take_back_id) {
                    t.moved_on = Some(today);
                }
                let accts = Accounts::of(&input.accounts);
                // What the bank showed before the tap has moved the balances already.
                let left = input.treat.already_left.iter().find(|l| &l.take_back_id == take_back_id);
                let (out, into) = left.map_or((*amount, *amount), |l| (0, amount.saturating_sub(l.landed).max(0)));
                let ids = (accts.reserve.first().map(|a| a.id.clone()), accts.spend.first().map(|a| a.id.clone()));
                if let (Some(from), Some(to)) = ids {
                    for (id, signed) in [(from, -out), (to, into)] {
                        if let Some(a) = input.accounts.iter_mut().find(|a| a.id == id) {
                            a.balance = a.balance.saturating_add(signed);
                        }
                    }
                }
            }
        }
    }
}

/// After the sweep `due`: one `sweep:<n>` ledger row per part (and one for what stays free
/// savings), each part a positive contribution to its goal, dated today (this period's: `swept`,
/// F-C2(a)).
pub fn apply_sweep(input: &mut PlanInput, due: &SweepDue) {
    let today = input.today;
    let period_start = Period::of(today, &input.incomes).start;
    let mut n = input.treat.sweeps.iter().filter(|s| s.period_key == due.period_key).count();
    let free = due.amount_paise.saturating_sub(due.parts.iter().map(|p| p.amount_paise).fold(0i64, i64::saturating_add));
    let parts = due.parts.iter().map(|p| (Some(p.goal_id.clone()), p.amount_paise)).chain((free > 0).then_some((None, free)));
    for (goal_id, amount) in parts {
        n += 1;
        if let Some(g) = goal_id.as_deref().and_then(|id| input.goals.iter_mut().find(|g| g.id == id)) {
            g.saved = g.saved.saturating_add(amount);
            if today >= period_start {
                g.swept = g.swept.saturating_add(amount);
            }
        }
        input.treat.sweeps.push(JarEntryIn { period_key: due.period_key, move_ref: format!("sweep:{n}"), amount, on: today, at: format!("{today}T00:00:00Z"), goal_id });
    }
}

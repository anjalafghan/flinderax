//! Wants and needs paid by a card (S6-R1, fix round 1). Card spending is read from the card's
//! snapshots, so a planned payment the card pays (Claude, ₹2,444 a month on Main Card) would count
//! twice: once in its bucket, and again as Myself spending when the card is swiped. Like a spread
//! payment paid down by bank debits of its category (`spending::spend_seen`), a card-paid want or
//! need is paid down by its card's spends of its category this pay period, oldest first, up to what
//! falls due in the period; that much of the card's spending is the payment, and only what goes
//! past it counts against Myself. Card EMIs (savings) are billed by the statement, never by spends.
//! An envelope bought on the card is paid from the envelope, so it is not Myself spending either.
//! Their money is held as card money for the bill (`card_emis`), so it is moved only once.

use time::{Date, Duration};

use super::calendar::commitment_dates;
use super::input::{Bucket, CardRow, CommitmentIn, PlanInput};

/// What `c` (paid by a card) falls due for in `[from, to]`: its amount for each of its days there,
/// as if it were paid from an account (pauses, first and last months, every few months, once a
/// year all apply).
fn owed(c: &CommitmentIn, from: Date, to: Date) -> i64 {
    let unpinned = CommitmentIn { card_id: None, ..c.clone() };
    (commitment_dates(&unpinned, from, to + Duration::days(1)).len() as i64).saturating_mul(c.amount)
}

/// Fills each card's [`super::input::CardIn::planned_paid`] and `paid_payments` for the pay period
/// `[from, to]` from its `rows` and its envelopes bought on it. Only what the card's snapshots
/// already count is taken off (I3): spends after its baseline and up to its latest snapshot, so a
/// swipe the snapshots don't show yet lowers neither Myself nor the payment.
pub fn fill(input: &mut PlanInput, rows: &[CardRow], from: Date, to: Date) {
    let payments: Vec<&CommitmentIn> = input
        .commitments
        .iter()
        .filter(|c| c.active && c.card_id.is_some() && c.bucket != Bucket::Savings && !c.category.is_empty() && !matches!(c.category.as_str(), "uncategorized" | "other"))
        .collect();
    for card in &mut input.cards {
        card.planned_paid = 0;
        card.paid_payments.clear();
        let (Some(base), Some(last)) = (card.tracked_since, card.last_updated) else { continue };
        let seen = |on: Date| on >= from && on <= to && on > base && on <= last;
        let mut order: Vec<&CardRow> = rows.iter().filter(|r| r.debit && r.card_id == card.card_id && seen(r.on)).collect();
        order.sort_by(|a, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
        let mut used = vec![0i64; order.len()];
        for c in payments.iter().filter(|c| c.card_id.as_deref() == Some(card.card_id.as_str())) {
            let owed = owed(c, from, to);
            if owed <= 0 {
                continue;
            }
            let mut got = 0i64;
            for (k, r) in order.iter().enumerate() {
                if got >= owed {
                    break;
                }
                if r.category != c.category {
                    continue;
                }
                let take = r.amount.saturating_sub(used[k]).min(owed - got).max(0);
                used[k] += take;
                got += take;
            }
            card.planned_paid = card.planned_paid.saturating_add(got);
            if got >= owed {
                card.paid_payments.push(c.id.clone());
            }
        }
        // An envelope bought on the card was paid from the envelope (I4).
        let bought: i64 = card.bought.iter().filter(|(on, _)| seen(*on)).map(|(_, a)| *a).sum();
        card.planned_paid = card.planned_paid.saturating_add(bought);
    }
}

#[cfg(test)]
#[path = "card_paid_tests.rs"]
mod tests;

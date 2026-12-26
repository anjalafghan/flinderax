//! "₹4,997 went to CRED Club on 24 Dec. Which card was it for?"
//!
//! A bill paid through a card app leaves the bank with no card named, and the card's own bank may
//! never say it came. The person says which card; the closest bill is only a suggestion, because
//! people pay a few rupees off the exact bill and a wrong guess would call a bill paid that is not.
//! Nothing comes off a card until they answer. Pure.

use std::collections::HashSet;

use serde::Serialize;
use time::Date;

use super::calendar::short_date;
use super::how::format_inr;
use super::input::PlanInput;
use super::questions::LedgerRow;
use crate::rules::classify::pays_card_bill;
use crate::rules::pairing::most_pairs;

/// How far apart a bank debit and the card's own record of the same payment may be.
pub const SAME_PAYMENT_DAYS: i64 = 3;
/// How much more than the debit the card may be credited for the same payment: ₹5. A payment app
/// can round a bill up or add a small reward of its own; it never credits less than was paid.
pub const SAME_PAYMENT_EXTRA: i64 = 500;

/// How much more than `debit` a card was credited, when that can still be the same payment.
fn extra(debit: i64, credit: i64) -> Option<i64> {
    let extra = credit.saturating_sub(debit);
    (0..=SAME_PAYMENT_EXTRA).contains(&extra).then_some(extra)
}

fn days_apart(a: Date, b: Date) -> Option<i64> {
    let days = (a - b).whole_days().abs();
    (days <= SAME_PAYMENT_DAYS).then_some(days)
}

/// Which of the cards' own credits report which bank debits: (debit index, credit index), both
/// lists as (day, amount) in the order they came. A credit is a debit's when it is of its amount up
/// to [`SAME_PAYMENT_EXTRA`] more, within [`SAME_PAYMENT_DAYS`]. One to one, so two payments never
/// share a credit; as many as can be paired are (a payment left without its credit would come off
/// the card twice), then the closest amounts, then the closest days.
pub fn same_payments(debits: &[(Date, i64)], credits: &[(Date, i64)]) -> Vec<(usize, usize)> {
    most_pairs(debits.len(), credits.len(), |d, c| {
        let (d, c) = (debits[d], credits[c]);
        Some(extra(d.1, c.1)? * 1_000 + days_apart(d.0, c.0)?)
    })
}

/// A payment the card's bank credited in two parts: for each of `debits` in order, the two of
/// `credits` (those no payment has, filed as payments) within [`SAME_PAYMENT_DAYS`] of it that add
/// up to it, by the same allowance, the closest first. (debit index, the two credits' indexes).
pub fn in_two_parts(debits: &[(Date, i64)], credits: &[(Date, i64)]) -> Vec<(usize, [usize; 2])> {
    let mut used = vec![false; credits.len()];
    let mut out = Vec::new();
    for (i, d) in debits.iter().enumerate() {
        let near: Vec<(usize, i64)> = (0..credits.len()).filter(|&c| !used[c]).filter_map(|c| Some((c, days_apart(d.0, credits[c].0)?))).collect();
        let pairs = near.iter().enumerate().flat_map(|(k, a)| near[k + 1..].iter().map(move |b| (a, b)));
        let best = pairs.filter_map(|(a, b)| Some((extra(d.1, credits[a.0].1.saturating_add(credits[b.0].1))?, a.1 + b.1, [a.0, b.0]))).min();
        if let Some((_, _, parts)) = best {
            parts.iter().for_each(|&c| used[c] = true);
            out.push((i, parts));
        }
    }
    out
}

/// One card as it stood when the payment left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardThen {
    pub card_id: String,
    pub name: String,
    pub last_4: Option<String>,
    /// The bill due then.
    pub due: i64,
    /// Bought since, for the next bill.
    pub next: i64,
    /// Its figures were read again after the payment: they already say what is owed.
    pub read_since: bool,
}

impl CardThen {
    /// What was there to pay: the bill, else what the next one would be.
    fn to_pay(&self) -> i64 {
        if self.due > 0 { self.due } else { self.next.max(0) }
    }

    /// How far `amount` is from paying the bill, or from clearing the card.
    fn gap(&self, amount: i64) -> i64 {
        let all = self.due.max(0).saturating_add(self.next.max(0));
        (amount.saturating_sub(self.to_pay())).abs().min(amount.saturating_sub(all).abs())
    }
}

/// One card to pick, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardChoice {
    pub card_id: String,
    pub name: String,
    pub last_4_digits: Option<String>,
    /// What there was to pay on it when the money left.
    pub to_pay_paise: i64,
}

/// One payment still to say the card of. `cards` has the closest bill first: the suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPaymentIn {
    pub txn_id: String,
    pub on: Date,
    pub amount: i64,
    pub payee: Option<String>,
    pub cards: Vec<CardChoice>,
}

/// One payment as the page asks about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardPaymentOut {
    pub txn_id: String,
    #[ts(type = "string")]
    pub on: Date,
    pub amount_paise: i64,
    /// "₹4,997 went to CRED Club on 24 Dec. Which card was it for?"
    pub text: String,
    /// Every card, the closest bill first: the first is the one suggested.
    pub cards: Vec<CardChoice>,
}

/// The debits of `[from, today]` whose words pay a card's bill and nothing has placed yet:
/// `settled` holds those answered, linked to a move or passing through CRED; `on_cards` the
/// payments the cards' own banks reported that no placed payment has taken (each explains one
/// debit, [`same_payments`]).
pub fn unplaced<'a>(rows: &'a [LedgerRow], settled: &HashSet<String>, on_cards: &[(Date, i64)], from: Date, today: Date) -> Vec<&'a LedgerRow> {
    let pays = |r: &LedgerRow| [r.merchant.as_deref(), r.raw.as_deref()].into_iter().flatten().any(pays_card_bill);
    let mut paid: Vec<&LedgerRow> = rows
        .iter()
        .filter(|r| r.debit && r.amount > 0 && r.on >= from && r.on <= today && r.category == "transfer" && !settled.contains(&r.txn_id) && pays(r))
        .collect();
    paid.sort_by(|a, b| (a.on, &a.txn_id).cmp(&(b.on, &b.txn_id)));
    let debits: Vec<(Date, i64)> = paid.iter().map(|r| (r.on, r.amount)).collect();
    let seen: HashSet<usize> = same_payments(&debits, on_cards).into_iter().map(|(p, _)| p).collect();
    paid.into_iter().enumerate().filter(|(i, _)| !seen.contains(i)).map(|(_, r)| r).collect()
}

/// The cards to offer for a payment of `amount`, the closest bill first and those with nothing to
/// pay last. `None` (nothing to ask) when no card had anything to pay, or the closest one's
/// figures were read again since: they already hold the payment.
pub fn choices(amount: i64, mut cards: Vec<CardThen>) -> Option<Vec<CardChoice>> {
    // Stable: cards equally close stay in the order they were added.
    cards.sort_by_key(|c| (c.to_pay() == 0, c.gap(amount)));
    let first = cards.first()?;
    if first.to_pay() == 0 || first.read_since {
        return None;
    }
    Some(cards.into_iter().map(|c| CardChoice { to_pay_paise: c.to_pay(), card_id: c.card_id, name: c.name, last_4_digits: c.last_4 }).collect())
}

/// The open questions, worded.
pub fn outs(input: &PlanInput) -> Vec<CardPaymentOut> {
    input
        .card_payments
        .iter()
        .map(|q| CardPaymentOut {
            txn_id: q.txn_id.clone(),
            on: q.on,
            amount_paise: q.amount,
            text: format!("{} went to {} on {}. Which card was it for?", format_inr(q.amount), q.payee.as_deref().unwrap_or("a card"), short_date(q.on)),
            cards: q.cards.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::money::input::Role;
    use time::macros::date;

    fn card(id: &str, due: i64, next: i64) -> CardThen {
        CardThen { card_id: id.into(), name: id.into(), last_4: None, due, next, read_since: false }
    }

    fn row(id: &str, on: Date, amount: i64, merchant: &str) -> LedgerRow {
        LedgerRow {
            personal_extra: false, txn_id: id.into(), account_id: "kotak".into(), role: Role::Reserve, spends: false, wallet: false, on, amount,
            debit: true, category: "transfer".into(), merchant: Some(merchant.into()), raw: None, rail: None,
        }
    }

    fn ids(rows: Vec<&LedgerRow>) -> Vec<&str> {
        rows.into_iter().map(|r| r.txn_id.as_str()).collect()
    }

    fn order(amount: i64, cards: Vec<CardThen>) -> Option<Vec<String>> {
        choices(amount, cards).map(|c| c.into_iter().map(|c| c.card_id).collect())
    }

    #[test]
    fn the_closest_bill_is_offered_first_and_a_card_with_nothing_to_pay_last() {
        let cards = || vec![card("main", 900_000, 0), card("upi", 0, 0), card("cred", 500_042, 0)];
        // ₹3.42 under the bill: still that card.
        assert_eq!(order(499_700, cards()), Some(vec!["cred".into(), "main".into(), "upi".into()]));
        assert_eq!(order(890_000, cards()).unwrap()[0], "main");
    }

    #[test]
    fn paying_the_bill_and_what_was_bought_since_is_as_close_as_paying_the_bill() {
        let cards = || vec![card("a", 100_000, 50_000), card("b", 170_000, 0)];
        assert_eq!(order(150_000, cards()).unwrap()[0], "a");
        assert_eq!(order(100_000, cards()).unwrap()[0], "a");
        // Not billed yet: what the next bill would be.
        assert_eq!(choices(500, vec![card("c", 0, 700)]).unwrap()[0].to_pay_paise, 700);
    }

    #[test]
    fn nothing_is_asked_when_nothing_was_owed_or_the_card_was_read_since() {
        assert_eq!(order(500, vec![card("a", 0, 0)]), None);
        assert_eq!(order(500, vec![]), None);
        let read = CardThen { read_since: true, ..card("cred", 500_042, 0) };
        assert_eq!(order(499_700, vec![card("main", 900_000, 0), read.clone()]), None, "its new figures already say what is owed");
        assert_eq!(order(900_000, vec![card("main", 900_000, 0), read]).unwrap()[0], "main", "another card's reading explains nothing");
    }

    #[test]
    fn only_unplaced_card_bill_debits_ask() {
        let (d, today) = (date!(2026 - 12 - 24), date!(2026 - 12 - 24));
        let mut rent = row("rent", d, 5, "CRED Club");
        rent.category = "rent".into();
        let mut back = row("back", d, 5, "CRED Club");
        back.debit = false;
        let rows = [row("cred", d, 499_700, "CRED Club"), row("friend", d, 5, "RAHUL PAID VIA CRED"), row("old", date!(2026 - 10 - 01), 5, "CRED CLUB"), row("said", d, 5, "CRED Club"), rent, back];
        let settled = HashSet::from(["said".to_string()]);
        assert_eq!(ids(unplaced(&rows, &settled, &[], date!(2026 - 11 - 09), today)), ["cred"]);
    }

    #[test]
    fn a_payment_the_cards_bank_reported_explains_one_debit() {
        let today = date!(2026 - 12 - 24);
        let rows = [row("a", date!(2026 - 12 - 20), 700, "CRED Club"), row("b", date!(2026 - 12 - 21), 700, "CRED Club")];
        let from = date!(2026 - 11 - 09);
        assert_eq!(ids(unplaced(&rows, &HashSet::new(), &[(date!(2026 - 12 - 21), 700)], from, today)).len(), 1);
        assert_eq!(ids(unplaced(&rows[..1], &HashSet::new(), &[(date!(2026 - 12 - 24), 700)], from, today)), ["a"], "4 days apart");
        let one = |credit: i64| ids(unplaced(&rows[..1], &HashSet::new(), &[(date!(2026 - 12 - 20), credit)], from, today)).len();
        assert_eq!((one(699), one(701), one(700 + SAME_PAYMENT_EXTRA), one(701 + SAME_PAYMENT_EXTRA)), (1, 0, 0, 1), "up to ₹5 more, never less");
    }

    #[test]
    fn each_credit_reports_one_payment_and_as_many_as_can_be() {
        let (d1, d2, d3) = (date!(2026 - 12 - 20), date!(2026 - 12 - 21), date!(2026 - 12 - 22));
        // An exact match that would leave another payment without its credit gives way.
        assert_eq!(same_payments(&[(d1, 499_700), (d1, 500_000)], &[(d1, 500_000), (d1, 500_300)]), [(0, 0), (1, 1)]);
        // So does a nearer day.
        assert_eq!(same_payments(&[(d1, 500_000), (date!(2026 - 12 - 24), 500_000)], &[(d3, 500_000), (date!(2026 - 12 - 17), 500_000)]), [(0, 1), (1, 0)]);
        // Two like payments on nearby days, one credit: the second is still unreported.
        assert_eq!(same_payments(&[(d1, 500_000), (d2, 500_000)], &[(d2, 500_042)]).len(), 1);
        assert_eq!(same_payments(&[(d1, 500_000), (d2, 500_000)], &[(d2, 500_042), (d3, 500_000)]).len(), 2);
        // The nearer credit is ₹3 more than the first; it is the second's to the paisa.
        assert_eq!(same_payments(&[(d1, 499_700), (d1, 500_000)], &[(d1, 500_000), (d3, 499_700)]), [(0, 1), (1, 0)]);
        assert!(same_payments(&[(d1, 500_000)], &[(date!(2026 - 12 - 24), 500_000)]).is_empty(), "4 days apart");
    }

    #[test]
    fn two_credits_can_report_one_payment() {
        let d = date!(2026 - 12 - 20);
        assert_eq!(in_two_parts(&[(d, 499_700)], &[(d, 300_000), (d, 50_000), (d, 199_700)]), [(0, [0, 2])]);
        assert!(in_two_parts(&[(d, 499_700)], &[(d, 300_000), (d, 199_699)]).is_empty(), "less than was paid");
        assert!(in_two_parts(&[(d, 499_700)], &[(d, 300_000), (date!(2026 - 12 - 24), 199_700)]).is_empty(), "4 days apart");
        assert_eq!(in_two_parts(&[(d, 499_700), (d, 499_700)], &[(d, 300_000), (d, 199_700)]).len(), 1, "each part once");
    }
}

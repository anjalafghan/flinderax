//! Spending on a card inferred from its bank-app snapshots (ported unchanged from the old
//! `card_cycle::spent_for_card`). Pure: the loader reads the snapshots.

use time::Date;

/// Purchases and merchant refunds are spending evidence. A bill payment only settles debt.
pub fn transaction_amount(debit: bool, category: &str, amount: i64) -> Option<i64> {
    if debit && crate::rules::alerts::is_spending(category) && category != "emi" {
        Some(amount)
    } else if !debit && category == "refund" {
        Some(amount.saturating_neg())
    } else {
        None
    }
}

/// Independent bank figures used to explain a forecast. Never sum them with purchases.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct CardEvidence {
    pub transaction_count: i64,
    pub purchases_paise: i64,
    pub refunds_paise: i64,
    pub outstanding_paise: Option<i64>,
    pub unbilled_paise: Option<i64>,
    pub credits_paise: Option<i64>,
    pub principal_paise: i64,
    pub installment_paise: i64,
    pub projected_due: bool,
    // Change in the estimate from activity newer than the bank figures.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub recent_paise: Option<i64>,
}

impl CardEvidence {
    pub fn count(&mut self, rows: &[super::input::CardRow], id: &str) {
        for r in rows.iter().filter(|r| r.card_id == id) {
            if let Some(amount) = transaction_amount(r.debit, &r.category, r.amount) {
                self.transaction_count += 1;
                if amount >= 0 {
                    self.purchases_paise = self.purchases_paise.saturating_add(amount);
                } else {
                    self.refunds_paise = self.refunds_paise.saturating_sub(amount);
                }
            }
        }
    }

    /// What the rows say was spent: only with a purchase among them. A refund alone (often of an
    /// earlier period's purchase) says nothing of what was bought since, so the readings answer.
    pub fn net(&self) -> Option<i64> {
        (self.purchases_paise > 0).then(|| self.purchases_paise.saturating_sub(self.refunds_paise).max(0))
    }
}


use super::calendar::{day_in_month_offset, due_date_for, last_statement_date, month_index};
use super::input::CommitmentIn;

/// One snapshot of a card, in time order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snap {
    pub date: Date,
    pub total_due: i64,
    /// Everything billed or unbilled on the card, loan principal excluded: the bank's
    /// `total due + unbilled spent - unbilled credit`, or `outstanding - EMI balance` when the
    /// snapshot has no unbilled numbers.
    pub exposure: i64,
    /// The bank's unbilled credit (payments and refunds not yet on a statement), 0 when unknown.
    pub credit: i64,
    pub is_starting: bool,
}

/// One card's snapshots in time order, its billing cycle `(statement day, due day)` and the day it
/// was added: what [`spent_for_card`] reads, kept together so the month and the week read the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardSnaps {
    pub snaps: Vec<Snap>,
    pub cycle: Option<(u8, u8)>,
    pub created: Option<Date>,
    /// The card's EMIs (card-paid savings payments, S6-R1): what a statement bills of them is
    /// savings, never card spending.
    pub emis: Vec<CommitmentIn>,
}

impl CardSnaps {
    /// [`spent_for_card`] for the pay period starting `period_start`, as worked out on `today`,
    /// less the EMI instalments billed in it ([`Self::emis_billed`]).
    pub fn spent(&self, period_start: Date, today: Date) -> Option<(i64, Date)> {
        self.less_emis(&self.snaps, spent_for_card(&self.snaps, self.cycle, self.created, period_start, today))
    }

    /// [`Self::spent`] as it read on `day`: only the snapshots taken by then (S4-R10).
    pub fn spent_on(&self, period_start: Date, day: Date) -> i64 {
        let n = self.snaps.partition_point(|s| s.date <= day);
        let snaps = &self.snaps[..n];
        self.less_emis(snaps, spent_for_card(snaps, self.cycle, self.created, period_start, day)).map_or(0, |(s, _)| s)
    }

    fn less_emis(&self, snaps: &[Snap], spent: Option<(i64, Date)>) -> Option<(i64, Date)> {
        let (spent, base) = spent?;
        let upto = snaps.last().map_or(base, |s| s.date);
        Some((spent.saturating_sub(self.emis_billed(base, upto)).max(0), base))
    }

    /// The EMI instalments the statements closed in `(after, upto]` billed: each statement carries
    /// that month's instalment of every EMI running then, paused or not (the bank bills it anyway).
    /// Without the card's days nothing is taken off: it can't be told when one was billed.
    pub fn emis_billed(&self, after: Date, upto: Date) -> i64 {
        let Some((sd, _)) = self.cycle else { return 0 };
        if self.emis.is_empty() || upto <= after {
            return 0;
        }
        let mut billed = 0i64;
        let mut stmt = last_statement_date(upto, sd);
        while stmt > after {
            let m = month_index(stmt);
            billed = self.emis.iter().filter(|e| e.active && e.in_range(m)).map(|e| e.amount).fold(billed, i64::saturating_add);
            stmt = day_in_month_offset(stmt, -1, sd);
        }
        billed
    }
}

/// `(spent, baseline date)` for one card since the baseline of the pay period starting
/// `period_start`, or `None` when it has no snapshots:
///
/// 1. the latest snapshot on or before the period start; else
/// 2. the card's starting-balance snapshot (money owed before tracking began); else
/// 3. an implicit zero balance on the day the card was added.
///
/// `exposure now - exposure then + the bills paid in between` (assumed paid in full by their due
/// dates).
pub fn spent_for_card(snaps: &[Snap], cycle: Option<(u8, u8)>, card_created: Option<Date>, period_start: Date, today: Date) -> Option<(i64, Date)> {
    let latest = snaps.last()?;
    let last_idx = snaps.len() - 1;
    let base_idx = snaps.iter().rposition(|s| s.date <= period_start).or_else(|| snaps.iter().position(|s| s.is_starting));
    let (base_date, base_total_due, base_exposure) = match base_idx {
        Some(i) => (snaps[i].date, snaps[i].total_due, snaps[i].exposure),
        // The card was added at zero: everything on it since is new spending.
        None => (card_created.unwrap_or(snaps[0].date), 0, 0),
    };
    if base_idx == Some(last_idx) {
        return Some((0, base_date));
    }
    let paid = bills_paid_since(snaps, base_idx, base_date, base_total_due, cycle, today);
    Some((latest.exposure.saturating_sub(base_exposure).saturating_add(paid).max(0), base_date))
}

/// Bills paid in full between the baseline and `today`, added back so repayments don't read as
/// negative spend.
///
/// With a billing cycle, every statement after the baseline whose due date falls in
/// `(baseline, today]` counts as paid: the baseline's own bill for the first one, then the
/// largest balance shown during that statement's window for each later one.
///
/// Without a cycle a repayment is any drop in `total_due`, or any rise in unbilled credit (a
/// payment made before the statement), between consecutive snapshots since the baseline.
fn bills_paid_since(snaps: &[Snap], base_idx: Option<usize>, base_date: Date, base_total_due: i64, cycle: Option<(u8, u8)>, today: Date) -> i64 {
    match cycle {
        Some((sd, dd)) => {
            let first_stmt = last_statement_date(base_date, sd);
            let mut paid = 0i64;
            for k in 0..=crate::validate::MAX_MONTHS as i32 {
                let stmt = day_in_month_offset(first_stmt, k, sd);
                let due = due_date_for(stmt, dd);
                if due > today {
                    break;
                }
                if due > base_date {
                    paid = paid.saturating_add(if k == 0 {
                        base_total_due
                    } else {
                        let next = day_in_month_offset(first_stmt, k + 1, sd);
                        snaps.iter().filter(|s| s.date >= stmt && s.date < next).map(|s| s.total_due).max().unwrap_or(0)
                    });
                }
            }
            paid
        }
        None => snaps[base_idx.unwrap_or(0)..]
            .windows(2)
            .map(|w| w[0].total_due.saturating_sub(w[1].total_due).max(0).saturating_add(w[1].credit.saturating_sub(w[0].credit).max(0)))
            .fold(0i64, i64::saturating_add),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn snap(d: Date, total_due: i64, exposure: i64) -> Snap {
        Snap { date: d, total_due, exposure, credit: 0, is_starting: false }
    }

    #[test]
    fn a_payment_shown_as_unbilled_credit_does_not_hide_new_spending() {
        let with_credit = |d, us: i64, uc: i64| Snap { date: d, total_due: 0, exposure: us - uc, credit: uc, is_starting: false };
        let snaps = [
            with_credit(date!(2026 - 11 - 25), 28, 0),
            with_credit(date!(2026 - 12 - 04), 2_873, 0),
            with_credit(date!(2026 - 12 - 05), 2_873, 58_249),
            with_credit(date!(2026 - 12 - 07), 5_323, 58_249),
        ];
        let got = spent_for_card(&snaps, None, None, date!(2026 - 11 - 30), date!(2026 - 12 - 07));
        assert_eq!(got, Some((5_295, date!(2026 - 11 - 25))));
    }

    #[test]
    fn repayments_across_several_cycles_are_all_added_back() {
        let snaps = [
            snap(date!(2025 - 12 - 20), 1000, 1000),
            snap(date!(2026 - 01 - 12), 800, 800),
            snap(date!(2026 - 02 - 01), 0, 0),
            snap(date!(2026 - 02 - 20), 200, 200),
            snap(date!(2026 - 03 - 01), 0, 0),
        ];
        let got = spent_for_card(&snaps, Some((10, 25)), None, date!(2025 - 12 - 20), date!(2026 - 03 - 01));
        assert_eq!(got, Some((1000, date!(2025 - 12 - 20))));
    }

    #[test]
    fn card_without_cycle_days_does_not_read_zero_after_a_payoff() {
        let snaps = [snap(date!(2026 - 01 - 01), 1000, 1000), snap(date!(2026 - 01 - 15), 0, 0), snap(date!(2026 - 02 - 20), 300, 300)];
        let got = spent_for_card(&snaps, None, None, date!(2026 - 01 - 01), date!(2026 - 02 - 20));
        assert_eq!(got, Some((300, date!(2026 - 01 - 01))));
    }

    #[test]
    fn card_without_cycle_days_with_no_payment_counts_the_increase() {
        let snaps = [snap(date!(2026 - 01 - 01), 100, 100), snap(date!(2026 - 01 - 20), 350, 350)];
        let got = spent_for_card(&snaps, None, None, date!(2026 - 01 - 01), date!(2026 - 01 - 20));
        assert_eq!(got, Some((250, date!(2026 - 01 - 01))));
    }

    #[test]
    fn no_snapshots_is_not_tracked_and_the_latest_baseline_spends_nothing() {
        assert_eq!(spent_for_card(&[], None, None, date!(2026 - 01 - 01), date!(2026 - 01 - 20)), None);
        let one = [snap(date!(2025 - 12 - 28), 500, 500)];
        assert_eq!(spent_for_card(&one, Some((10, 25)), None, date!(2026 - 01 - 01), date!(2026 - 01 - 20)), Some((0, date!(2025 - 12 - 28))));
    }

    // ---------- card EMIs are savings, never card spending (S6-R1) ----------

    /// Main Card (statement on the 23rd, due the 13th) with the AC EMI of ₹3,815 on it, from
    /// November to January.
    fn main_card(snaps: Vec<Snap>) -> CardSnaps {
        let mut emi = crate::rules::money::test_fixtures::commitment("AC EMI", 3_815, 13, None, crate::rules::money::input::Bucket::Savings);
        emi.card_id = Some("main".into());
        emi.start_month = Some(crate::rules::money::calendar::month_index(date!(2026 - 11 - 01)));
        emi.end_month = Some(crate::rules::money::calendar::month_index(date!(2027 - 01 - 01)));
        CardSnaps { snaps, cycle: Some((23, 13)), created: None, emis: vec![emi] }
    }

    #[test]
    fn card_spend_seen_as_text_is_not_counted_twice() {
        let card = main_card(vec![
            snap(date!(2026 - 11 - 29), 0, 0),
            // A ₹49 card text moves the card forward on 5 Dec.
            snap(date!(2026 - 12 - 05), 0, 4_900),
            // The 23 Dec statement: the ₹49 and the EMI.
            snap(date!(2026 - 12 - 24), 4_900 + 381_500, 4_900 + 381_500),
        ]);
        assert_eq!(card.spent(date!(2026 - 11 - 30), date!(2026 - 12 - 24)), Some((4_900, date!(2026 - 11 - 29))), "the ₹49 once, the EMI never");
        assert_eq!(card.spent_on(date!(2026 - 11 - 30), date!(2026 - 12 - 24)), 4_900);
    }

    #[test]
    fn unseen_card_spending_lowers_myself_once() {
        let card = main_card(vec![snap(date!(2026 - 11 - 29), 0, 0), snap(date!(2026 - 12 - 24), 100_000 + 381_500, 100_000 + 381_500)]);
        assert_eq!(card.spent(date!(2026 - 11 - 30), date!(2026 - 12 - 24)).map(|s| s.0), Some(100_000), "the statement's ₹1,000 nobody saw");
        assert_eq!(card.spent(date!(2026 - 12 - 30), date!(2027 - 01 - 05)).map(|s| s.0), Some(0), "in that pay period only");
        // In the plan it comes off Myself once.
        let mut i = crate::rules::money::test_fixtures::fixture();
        let before = crate::rules::money::plan(&i).spending.personal_left_paise;
        i.cards[0].spent_this_period = Some(100_000);
        assert_eq!(crate::rules::money::plan(&i).spending.personal_left_paise, before - 100_000);
    }

    #[test]
    fn an_emi_is_taken_off_only_when_a_statement_billed_it() {
        // Read before the statement: nothing billed yet, nothing taken off.
        let card = main_card(vec![snap(date!(2026 - 11 - 29), 0, 0), snap(date!(2026 - 12 - 20), 0, 50_000)]);
        assert_eq!(card.spent(date!(2026 - 11 - 30), date!(2026 - 12 - 20)).map(|s| s.0), Some(50_000));
        // Never below nothing, and a card without days takes nothing off (it can't tell when).
        let lone = main_card(vec![snap(date!(2026 - 11 - 29), 0, 0), snap(date!(2026 - 12 - 24), 100, 100)]);
        assert_eq!(lone.spent(date!(2026 - 11 - 30), date!(2026 - 12 - 24)).map(|s| s.0), Some(0));
        let no_days = CardSnaps { cycle: None, ..main_card(vec![snap(date!(2026 - 11 - 29), 0, 0), snap(date!(2026 - 12 - 24), 381_500, 381_500)]) };
        assert_eq!(no_days.spent(date!(2026 - 11 - 30), date!(2026 - 12 - 24)).map(|s| s.0), Some(381_500));
    }
}

#[cfg(test)]
mod ledger_tests {
    use super::*;
    use crate::rules::money::input::CardRow;
    use time::macros::date;

    #[test]
    fn purchases_and_refunds_are_separate_from_bills_and_other_cards() {
        let row = |id: &str, debit, category: &str, amount| CardRow {
            card_id: id.into(), on: date!(2026-12-19), txn_id: String::new(), debit, category: category.into(), amount,
        };
        let rows = [
            row("a", true, "food", 41900), row("a", true, "dates", 119800), row("a", true, "dates", 338410),
            row("a", true, "food", 36700), row("a", false, "transfer", 5824900), row("a", true, "emi", 381500),
            row("a", true, "emi_purchase", 3202782), row("b", true, "food", 49019), row("b", false, "refund", 9019),
        ];
        let mut a = CardEvidence::default();
        a.count(&rows, "a");
        assert_eq!((a.transaction_count, a.net()), (4, Some(536810)));
        let mut b = CardEvidence::default();
        b.count(&rows, "b");
        assert_eq!(b.net(), Some(40000));
        assert_eq!(CardEvidence::default().net(), None);
        // A refund alone says nothing of what was bought: the readings answer.
        let mut back = CardEvidence::default();
        back.count(&[row("c", false, "refund", 50_000)], "c");
        assert_eq!((back.refunds_paise, back.net()), (50_000, None));
        // More came back than was bought: nothing spent, still from the rows.
        let mut more = CardEvidence::default();
        more.count(&[row("c", false, "refund", 50_000), row("c", true, "food", 20_000)], "c");
        assert_eq!(more.net(), Some(0));
    }

    #[test]
    fn prior_bill_credit_does_not_hide_outstanding_or_double_count_an_emi() {
        use crate::rules::money::cards::{card_amounts, CardNumbers};
        let bill = card_amounts(CardNumbers { total_due: 0, outstanding: 1570728, unbilled_net: Some(787493 - 5824900),
            emi_remaining: 747582, emi_monthly: 381500, pending_charges: 0 });
        assert_eq!((bill.due_now_paise, bill.next_bill_est_paise), (0, 823146 + 381500));
    }
}

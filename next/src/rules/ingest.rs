//! The statement import's pure rules, ported from the old `handlers/ingest/statement.rs`: a row's
//! identity (the dedupe key), the balance chain check, the holder-name suggestion, and the category
//! a row gets from its structure. No IO.

use std::collections::BTreeMap;

use crate::rules::{
    alerts::{Direction, normalize},
    statement::StatementRow,
};

/// A payee with a debit and a credit this large, and no holder names saved, is offered as the user.
pub const HOLDER_SUGGESTION_PAISE: i64 = 500_000;
/// Balances may differ by a paisa from rounding.
pub const CHAIN_TOLERANCE_PAISE: i64 = 1;

/// The identity of a statement row. It deliberately leaves out the card or account the file is
/// imported to, so re-importing the same file against a different target is still a duplicate.
pub fn statement_key(row: &StatementRow) -> String {
    format!("stmt:{}:{}:{}:{}", row.date, row.direction.as_str(), row.amount_paise, normalize(&row.narration))
}

/// Checks that each balance follows from the one before it: prev - debit + credit == balance.
/// Tries file order first, then reversed (some exports list newest first). Returns
/// (chain_ok, opening, closing), opening and closing in chronological order. Without a balance on
/// every row there is nothing to check: (false, None, None).
pub fn balance_chain(rows: &[StatementRow]) -> (bool, Option<i64>, Option<i64>) {
    if rows.is_empty() || rows.iter().any(|r| r.balance_paise.is_none()) {
        return (false, None, None);
    }
    let forward: Vec<&StatementRow> = rows.iter().collect();
    let reversed: Vec<&StatementRow> = rows.iter().rev().collect();
    let holds = |seq: &[&StatementRow]| {
        seq.windows(2).all(|w| {
            let prev = w[0].balance_paise.unwrap_or_default();
            let step = if w[1].direction == Direction::Credit { w[1].amount_paise } else { -w[1].amount_paise };
            (prev + step - w[1].balance_paise.unwrap_or_default()).abs() <= CHAIN_TOLERANCE_PAISE
        })
    };
    let opening_of = |seq: &[&StatementRow]| {
        let first = seq[0];
        let signed = if first.direction == Direction::Debit { first.amount_paise } else { -first.amount_paise };
        first.balance_paise.unwrap_or_default() + signed
    };
    for seq in [&forward, &reversed] {
        if holds(seq) {
            return (true, Some(opening_of(seq)), seq.last().and_then(|r| r.balance_paise));
        }
    }
    (false, Some(opening_of(&forward)), forward.last().and_then(|r| r.balance_paise))
}

/// The payee with a debit and a credit of at least the threshold and the largest total. Offered as
/// the user's own name, since they move money to and from themselves.
pub fn holder_suggestion(rows: &[StatementRow]) -> Option<String> {
    let mut by_payee: BTreeMap<String, (bool, bool, i64)> = BTreeMap::new();
    for r in rows {
        let Some(payee) = crate::rules::narration::parse(&r.narration).payee else { continue };
        let entry = by_payee.entry(payee).or_insert((false, false, 0));
        if r.amount_paise >= HOLDER_SUGGESTION_PAISE {
            match r.direction {
                Direction::Debit => entry.0 = true,
                Direction::Credit => entry.1 = true,
            }
        }
        entry.2 += r.amount_paise;
    }
    by_payee
        .into_iter()
        .filter(|(_, (debit, credit, _))| *debit && *credit)
        .max_by_key(|(_, (_, _, total))| *total)
        .map(|(name, _)| name)
}

/// Phrases that mark a credit on a card as a payment in. Anything else is a refund, reversal or cashback.
pub const CARD_PAYMENT_PHRASES: &[&str] = &["PAYMENT", "THANK YOU", "BBPS", "NEFT", "IMPS", "UPI"];
/// Bill payments to a card from a bank account. A bank's name alone does not make one.
pub const CARD_BILL_PHRASES: &[&str] = &["CRED CLUB", "CREDIT CARD", "CC PAYMENT"];
pub const CARD_ISSUERS: &[&str] = &["HDFC", "ICICI", "SBI", "AXIS", "KOTAK", "CITI", "AMEX", "HSBC", "RBL", "INDUSIND", "IDFC", "YES BANK", "STANDARD CHARTERED"];

/// Whether `phrase` appears in `upper` as whole words: "UPI" is not part of "SUPIN".
pub fn has_phrase(upper: &str, phrase: &str) -> bool {
    upper.match_indices(phrase).any(|(i, _)| {
        let before = upper[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric());
        let after = upper[i + phrase.len()..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
        !before && !after
    })
}

/// A credit on a card is never income: a payment in is a transfer (a bill paid), anything else a refund.
pub fn card_credit_category(narration: &str) -> &'static str {
    let upper = narration.to_ascii_uppercase();
    if CARD_PAYMENT_PHRASES.iter().any(|p| has_phrase(&upper, p)) {
        "transfer"
    } else {
        "refund"
    }
}

/// A debit from a bank account that pays a credit card's bill. Not spending.
pub fn is_card_bill_payment(narration: &str) -> bool {
    let upper = narration.to_ascii_uppercase();
    CARD_BILL_PHRASES.iter().any(|p| has_phrase(&upper, p))
        || (has_phrase(&upper, "BILLDESK") && has_phrase(&upper, "CARD"))
        || (has_phrase(&upper, "CARDS") && CARD_ISSUERS.iter().any(|b| has_phrase(&upper, b)))
}

/// The category a statement row gets from its structure: a card's credits and a bank's card bill
/// payments first, then the narration rules (own accounts, salary, fees...). `None` leaves the row
/// to the payee rules. Shared by the import and by recategorising, so both agree.
pub fn statement_structure(
    narration: &str,
    credit: bool,
    on_card: bool,
    parts: &crate::rules::narration::Narration,
    owner: &crate::rules::narration::Owner,
) -> Option<&'static str> {
    if on_card && credit {
        return Some(card_credit_category(narration));
    }
    if !on_card && !credit && is_card_bill_payment(narration) {
        return Some("transfer");
    }
    crate::rules::narration::structural_category(parts, credit, owner)
}

// ---------- words for the phone ----------

/// A card buy this big may become an EMI.
pub const BIG_CARD_BUY_PAISE: i64 = 1_000_000;

/// ₹1,23,456 (Indian grouping); paise shown only when non-zero.
pub fn format_inr(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let abs = paise.unsigned_abs();
    let (rupees, rem) = (abs / 100, abs % 100);
    let digits = rupees.to_string();
    let grouped = if digits.len() <= 3 {
        digits
    } else {
        let (head, tail) = digits.split_at(digits.len() - 3);
        let mut parts: Vec<String> = Vec::new();
        let hb = head.as_bytes();
        let mut i = hb.len();
        while i > 0 {
            let start = i.saturating_sub(2);
            parts.push(head[start..i].to_string());
            i = start;
        }
        parts.reverse();
        format!("{},{}", parts.join(","), tail)
    };
    if rem == 0 {
        format!("{sign}₹{grouped}")
    } else {
        format!("{sign}₹{grouped}.{rem:02}")
    }
}

/// A word for the phone about a new debit: a big card buy may become an EMI; a balance below
/// zero means something coming in was missed.
pub fn debit_hint(on_card: bool, amount: i64, category: &str, balance: Option<(&str, i64)>) -> Option<String> {
    if let Some((name, bal)) = balance.filter(|(_, b)| *b < 0) {
        return Some(format!(
            "{name} now reads {}: money that came in was probably missed. Set the balance from your bank app.",
            format_inr(bal)
        ));
    }
    (on_card && amount >= BIG_CARD_BUY_PAISE && !matches!(category, "emi" | "emi_purchase")).then(|| {
        format!(
            "A big card buy ({}). If you turn it into an EMI, forward the bank's EMI text and joy will count it monthly.",
            format_inr(amount)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statement_row(amount_paise: i64) -> StatementRow {
        use time::macros::date;
        StatementRow {
            date: date!(2026 - 11 - 01),
            direction: Direction::Debit,
            amount_paise,
            narration: "UPI-SWIGGY-swiggy@icici-4305".into(),
            reference: None,
            balance_paise: None,
        }
    }

    #[test]
    fn statement_key_has_no_target_so_reimports_match_across_targets() {
        // The key is built from the row alone: the same row from the same file gets the same key
        // whichever card or account the file is imported to.
        let row = statement_row(145_000);
        assert_eq!(statement_key(&row), statement_key(&row.clone()));
        assert_eq!(statement_key(&row), "stmt:2026-11-01:debit:145000:upi swiggy swiggy icici 4305");
        // Different day, direction or amount is a different row.
        assert_ne!(statement_key(&row), statement_key(&statement_row(145_001)));
        let credit = StatementRow { direction: Direction::Credit, ..row.clone() };
        assert_ne!(statement_key(&row), statement_key(&credit));
    }

    #[test]
    fn holder_suggestion_needs_a_large_debit_and_a_large_credit() {
        use time::macros::date;
        let row = |direction, amount_paise| StatementRow {
            date: date!(2026 - 11 - 05),
            direction,
            amount_paise,
            narration: "UPI-ASHA RAO-98XXXXXX12@YESCRED-KKBK0001234-612345678904-PAID VIA CRED".into(),
            reference: None,
            balance_paise: None,
        };
        assert_eq!(holder_suggestion(&[row(Direction::Debit, 600_000), row(Direction::Credit, 800_000)]).as_deref(), Some("ASHA RAO"));
        assert_eq!(holder_suggestion(&[row(Direction::Debit, 600_000), row(Direction::Credit, 1_000)]), None);
    }

    #[test]
    fn rupees_use_indian_grouping() {
        assert_eq!(format_inr(12_345_600), "₹1,23,456");
        assert_eq!(format_inr(-5_050), "-₹50.50");
        assert_eq!(format_inr(99_900), "₹999");
    }

    #[test]
    fn a_debit_hint_names_a_negative_balance_then_a_big_card_buy() {
        assert!(debit_hint(false, 100, "food", Some(("HDFC", -100))).unwrap().starts_with("HDFC now reads -₹1"));
        assert!(debit_hint(true, BIG_CARD_BUY_PAISE, "shopping", None).unwrap().contains("₹10,000"));
        assert_eq!(debit_hint(true, BIG_CARD_BUY_PAISE, "emi", None), None);
        assert_eq!(debit_hint(false, BIG_CARD_BUY_PAISE, "shopping", Some(("HDFC", 5))), None);
    }
}

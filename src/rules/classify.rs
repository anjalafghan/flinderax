//! Each structural fact about a bank row, decided once, at ingest (simplify review 1.2). Pure: no
//! DB, no clock.
//!
//! A bank text (SMS, email, paste) and a statement line are both read here, by [`structure`]: what
//! the wording alone says the row is (a card bill paid, a SIP, cash from an ATM, a fee, a refund,
//! money to the holder's own name...), before the user's rules and the payee keywords. The two
//! orchestrators (`http/ingest/text.rs`, `http/ingest/statement/notes.rs`) keep their own order:
//! a statement's structure wins over the payee rules, a bank text's only fills what they leave.
//!
//! The facts money code reads later are stored on the row as its [`Rail`] (`transactions.rail`),
//! so nothing downstream reads `raw_text` again.

use std::sync::OnceLock;

use regex::Regex;

use crate::rules::{
    alerts::Direction,
    narration::{self, Narration, Owner},
};

/// The one structural fact money code reads back from a stored row (`transactions.rail`; NULL is
/// none). Decided from the row's own text, by these rules in this order (the first that holds):
/// - `Atm`: a debit whose text says cash came out of an ATM. Never half of a transfer.
/// - `Interest`: the text says INTEREST (anywhere). Never money the person moved.
/// - `CredPassThrough`: a credit whose payee or text ends "PAID VIA CRE(D)": a card bill paid
///   through CRED coming back, never income.
/// - `SelfTransfer`: the text names the payee as SELF (a whole word).
///
/// The order is what keeps one value enough: ATM is only asked of debits, SELF only of debits that
/// are not cash and not interest, CRED only of credits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rail {
    Atm,
    Interest,
    CredPassThrough,
    SelfTransfer,
}

impl Rail {
    pub const ALL: [Rail; 4] = [Rail::Atm, Rail::Interest, Rail::CredPassThrough, Rail::SelfTransfer];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            Rail::Atm => "atm",
            Rail::Interest => "interest",
            Rail::CredPassThrough => "cred",
            Rail::SelfTransfer => "self",
        }
    }

    /// The stored value read back; `None` for NULL or anything else.
    pub fn parse(s: Option<&str>) -> Option<Self> {
        s.and_then(|s| Self::ALL.into_iter().find(|r| r.as_str() == s))
    }
}

/// The rail of a row from its direction, its text (`raw_text`: the bank text or the statement's
/// narration) and its payee (`merchant`). See [`Rail`].
pub fn rail_of(direction: Direction, raw: Option<&str>, merchant: Option<&str>) -> Option<Rail> {
    let text = raw.unwrap_or_default();
    let credit = direction == Direction::Credit;
    if !credit && is_atm_text(text) {
        Some(Rail::Atm)
    } else if text.to_ascii_uppercase().contains("INTEREST") {
        Some(Rail::Interest)
    } else if credit && [merchant, raw].into_iter().flatten().any(ends_with_cred_tag) {
        Some(Rail::CredPassThrough)
    } else if text.to_ascii_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "SELF") {
        Some(Rail::SelfTransfer)
    } else {
        None
    }
}

/// What kind of wording a row has.
#[derive(Debug, Clone, Copy)]
pub enum Wording<'a> {
    /// A bank text; `merchant` is the payee the parser read from it.
    Alert { merchant: Option<&'a str> },
    /// A statement line; `parts` is its narration as [`narration::parse`] reads it.
    Statement { parts: &'a Narration },
}

/// One row to read.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// The bank text, or the statement's narration.
    pub text: &'a str,
    pub direction: Direction,
    /// On a credit card (not a bank account).
    pub on_card: bool,
    pub wording: Wording<'a>,
    pub owner: &'a Owner<'a>,
}

/// What a row's structure says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Structure {
    /// Stored on the row (`transactions.rail`).
    pub rail: Option<Rail>,
    /// The category its structure gives.
    /// - A statement line: a card's credits (a payment in is `transfer`, anything else `refund`),
    ///   a bank's card bill payments (`transfer`), then the narration's own rules
    ///   ([`narration::structural_category`]: own accounts, SIPs, salary, fees, refunds...). It wins
    ///   over the payee rules.
    /// - A bank text: a debit's wording, used only where the payee rules leave it uncategorised:
    ///   with no payee, a card's own charge (`fees`, `emi`); then a card bill paid from the bank
    ///   (`transfer`), a SIP or mutual fund buy (`investments`), cash from an ATM (`cash`).
    pub category: Option<&'static str>,
    /// The text says money came back (a refund, reversal or cashback). A bank text's credit with
    /// it is never income.
    pub refund: bool,
    /// The payee is one of the holder's own names: a move between their own accounts.
    pub own_name: bool,
}

/// Reads one row. See [`Structure`].
pub fn structure(i: &Input) -> Structure {
    let credit = i.direction == Direction::Credit;
    let (merchant, category) = match i.wording {
        Wording::Alert { merchant } => {
            let category = if credit {
                None
            } else if merchant.is_none() {
                charge_category(i.text).or_else(|| debit_wording(i.text))
            } else {
                debit_wording(i.text)
            };
            (merchant, category)
        }
        Wording::Statement { parts } => (parts.payee.as_deref(), statement_category(i.text, credit, i.on_card, parts, i.owner)),
    };
    Structure {
        rail: rail_of(i.direction, Some(i.text), merchant),
        category,
        refund: is_refund_text(i.text),
        own_name: merchant.is_some_and(|p| i.owner.holder_names.iter().any(|h| narration::same_person(p, h))),
    }
}

/// A debit's words say it pays a credit card's bill (a statement's phrases, or a bank text's).
pub fn pays_card_bill(text: &str) -> bool {
    is_card_bill_payment(text) || card_bill_wording(text)
}

// ---- the statement's structure --------------------------------------------------------------

/// A credit on a card that came by one of these is a payment in, whatever else it says.
/// "BPPY PYMT …" is how HDFC's card statement writes a bill paid through Bharat Bill Pay.
const CARD_PAYMENT_RAILS: &[&str] = &["BBPS", "BPPY", "NEFT", "IMPS", "UPI"];
/// Words that mark one too, unless it names a charge ([`CHARGE_WORDS`]). Anything else is a refund,
/// reversal or cashback.
const CARD_PAYMENT_WORDS: &[&str] = &["PAYMENT", "PYMT", "THANK YOU"];
/// Words of a card's own charges: "LATE PYMT FEE WAIVER" is a charge given back, not a payment.
const CHARGE_WORDS: &[&str] = &["FEE", "FEES", "CHARGE", "CHARGES", "WAIVER", "WAIVED", "INTEREST"];
/// Bill payments to a card from a bank account. A bank's name alone does not make one.
const CARD_BILL_PHRASES: &[&str] = &["CRED CLUB", "CREDIT CARD", "CC PAYMENT"];
const CARD_ISSUERS: &[&str] = &["HDFC", "ICICI", "SBI", "AXIS", "KOTAK", "CITI", "AMEX", "HSBC", "RBL", "INDUSIND", "IDFC", "YES BANK", "STANDARD CHARTERED"];

/// Whether `phrase` appears in `upper` as whole words: "UPI" is not part of "SUPIN".
fn has_phrase(upper: &str, phrase: &str) -> bool {
    upper.match_indices(phrase).any(|(i, _)| {
        let before = upper[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric());
        let after = upper[i + phrase.len()..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
        !before && !after
    })
}

/// A credit on a card is never income: a payment in is a transfer (a bill paid), anything else a
/// refund. One that says it is a refund, reversal or cashback is one, however the money came back.
fn card_credit_category(narration: &str) -> &'static str {
    let upper = narration.to_ascii_uppercase();
    let says = |words: &[&str]| words.iter().any(|w| has_phrase(&upper, w));
    let paid = says(CARD_PAYMENT_RAILS) || (says(CARD_PAYMENT_WORDS) && !says(CHARGE_WORDS));
    if paid && !is_refund_text(narration) { "transfer" } else { "refund" }
}

/// A statement's debit from a bank account that pays a credit card's bill. Not spending.
fn is_card_bill_payment(narration: &str) -> bool {
    let upper = narration.to_ascii_uppercase();
    CARD_BILL_PHRASES.iter().any(|p| has_phrase(&upper, p))
        || (has_phrase(&upper, "BILLDESK") && has_phrase(&upper, "CARD"))
        || (has_phrase(&upper, "CARDS") && CARD_ISSUERS.iter().any(|b| has_phrase(&upper, b)))
}

/// A card's credits and a bank's card bill payments first, then the narration's rules.
fn statement_category(narration: &str, credit: bool, on_card: bool, parts: &Narration, owner: &Owner) -> Option<&'static str> {
    if on_card && credit {
        return Some(card_credit_category(narration));
    }
    if !on_card && !credit && is_card_bill_payment(narration) {
        return Some("transfer");
    }
    narration::structural_category(parts, credit, owner)
}

// ---- a bank text's wording ------------------------------------------------------------------

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

macro_rules! regex {
    ($p:expr) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        re(&CELL, $p)
    }};
}

/// The text says this money is coming back (a refund, reversal or cashback).
fn is_refund_text(text: &str) -> bool {
    regex!(r"(?i)\b(refund(ed)?|reversed|reversal|cashback)\b").is_match(text)
}

/// What a card charge with no merchant is: an EMI instalment or a fee.
fn charge_category(text: &str) -> Option<&'static str> {
    if regex!(r"(?i)\bfee\b|\bcharges?\b|\bgst\b|late payment|finance charge").is_match(text) {
        Some("fees")
    } else if regex!(r"(?i)\bemi\b").is_match(text) {
        Some("emi")
    } else {
        None
    }
}

/// A bank text paying a credit card's bill.
fn card_bill_wording(text: &str) -> bool {
    regex!(r"(?i)(towards|for)\s+(the\s+)?(payment\s+of\s+)?.{0,40}credit\s*card|credit\s*card\s+(bill|payment|dues)|\bcards?\s+(and|&)\s+payment\s+services|\bcc\s+(bill|payment)\b")
        .is_match(text)
}

/// What a bank debit is from its wording alone: a credit card bill paid from the account, a SIP or
/// mutual fund buy, or cash from an ATM.
fn debit_wording(text: &str) -> Option<&'static str> {
    if card_bill_wording(text) {
        Some("transfer")
    } else if regex!(r"(?i)\bsip\b|mutual\s*fund|\biccl\b|\bbse\s*star|\bnse\s*clearing|\bcams\b|kfintech|indian\s+clearing\s+corp").is_match(text) {
        Some("investments")
    } else if is_atm_text(text) {
        Some("cash")
    } else {
        None
    }
}

/// Cash taken out at an ATM.
fn is_atm_text(text: &str) -> bool {
    // "ATM" alone is not enough: some banks' footers say "block your card via ATM / NetBanking".
    regex!(r"(?i)cash\s+withdrawal|\bwithdrawn\b.{0,40}\batm\b|\batm\b.{0,20}\b(wdl|withdrawal|withdrawn|cash)\b|\bat\s+(an?\s+)?atm\b|\bnwd\b")
        .is_match(text)
}

/// True when a payee or narration ends `PAID VIA CRE` or `PAID VIA CRED` (any case, trailing
/// spaces ignored). A bank statement's trailing `(VALUE DATE: …)` note is ignored too.
fn ends_with_cred_tag(text: &str) -> bool {
    let upper = text.trim_end().to_ascii_uppercase();
    let mut body = upper.as_str();
    // "…PAID VIA CRE(VALUE DATE: 02-09-2026)": the statement's value date is not part of the narration.
    if let Some(open) = body.rfind('(')
        && body.ends_with(')')
        && body[open + 1..].trim_start().starts_with("VALUE DATE")
    {
        body = body[..open].trim_end();
    }
    body.ends_with("PAID VIA CRE") || body.ends_with("PAID VIA CRED")
}

#[cfg(test)]
#[path = "classify_tests.rs"]
mod tests;

//! What counts as income. A credit card bill paid through CRED from the reserve comes back to it
//! as a credit tagged "PAID VIA CRE(D)": money passing through, never income (filed `transfer`).

/// True when a credit's merchant or narration ends `PAID VIA CRE` or `PAID VIA CRED`
/// (case-insensitive, trailing spaces ignored). A bank statement's trailing
/// `(VALUE DATE: …)` note is ignored too.
pub fn is_card_payment_credit(direction: &str, merchant: Option<&str>, raw: Option<&str>) -> bool {
    direction == "credit" && [merchant, raw].into_iter().flatten().any(ends_with_cred_tag)
}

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
mod tests {
    use super::is_card_payment_credit as cred;

    #[test]
    fn cred_credit_is_never_income() {
        assert!(cred("credit", Some("ACME PAID VIA CRE"), None));
        assert!(cred("credit", None, Some("UPI-X-…-PAID VIA CRED  ")));
        assert!(!cred("debit", Some("… PAID VIA CRED"), None));
        assert!(!cred("credit", Some("SALARY"), None));
    }

    #[test]
    fn case_value_date_and_lookalikes() {
        assert!(cred("credit", Some("upi-acme-1-paid via cred"), None));
        // Statement rows carry the value date after the narration.
        assert!(cred("credit", Some("UPI-ACME-1-PAID VIA CRE(VALUE DATE: 02-09-2026)"), None));
        assert!(cred("credit", Some("UPI-ACME-1-PAID VIA CRED (Value Date: 12-01-2026) "), None));
        // Only at the end, and only those two spellings.
        assert!(!cred("credit", Some("PAID VIA CRED REFUND OF ORDER"), None));
        assert!(!cred("credit", Some("UPI-ACME-1-PAID VIA CREDIT"), None));
        assert!(!cred("credit", Some("ACME (VALUE DATE: 02-09-2026)"), None));
        assert!(!cred("credit", None, None));
    }
}

//! Shared input bounds. Every money amount and time span that comes from a client goes through
//! here, so huge values can't overflow SQLite `SUM()`, wrap in Rust arithmetic, or push a date
//! past year 9999.

/// Largest money amount accepted from a client: ₹10^12 (stored in paise, so 10^14).
/// Far above any real balance, far below where `i64` sums can overflow.
pub const MAX_AMOUNT_PAISE: i64 = 100_000_000_000_000;

/// An amount as a person types it ("1200", "₹1,200", "1 200.50") in integer paise: no more than two
/// decimals, not negative, within the cap. Money is paise everywhere in the software; this is the
/// one place rupees typed into a form become paise.
pub fn paise_from_text(text: &str) -> Result<i64, String> {
    let wrong = || "That amount didn't look right.".to_string();
    let t: String = text.trim().trim_start_matches('₹').chars().filter(|c| !matches!(c, ',' | ' ')).collect();
    if t.starts_with('-') {
        return Err("Amount can't be negative.".into());
    }
    if t.is_empty() {
        return Err(wrong());
    }
    let (whole, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && frac.is_empty()) || !digits(whole) || !digits(frac) || frac.len() > 2 {
        return Err(wrong());
    }
    let rupees: i64 = if whole.is_empty() { 0 } else { whole.parse().map_err(|_| "That amount is too large.".to_string())? };
    let paise: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().map_err(|_| wrong())? * 10,
        _ => frac.parse::<i64>().map_err(|_| wrong())?,
    };
    let total = rupees.checked_mul(100).and_then(|r| r.checked_add(paise)).ok_or_else(|| "That amount is too large.".to_string())?;
    if total > MAX_AMOUNT_PAISE {
        return Err("That amount is too large.".into());
    }
    Ok(total)
}

/// One amount sent either as typed rupees (`text`, read by [`paise_from_text`]) or as integer paise
/// (older clients), never both; `Ok(None)` when neither came.
pub fn text_or_paise(text: Option<&str>, paise: Option<i64>) -> Result<Option<i64>, String> {
    match (text, paise) {
        (Some(_), Some(_)) => Err("Give the amount once: as typed, or in paise.".into()),
        (Some(t), None) => paise_from_text(t).map(Some),
        (None, p) => Ok(p),
    }
}

/// [`text_or_paise`] for an amount that must be given: `what` names it in the refusal.
pub fn required_amount(text: Option<&str>, paise: Option<i64>, what: &str) -> Result<i64, String> {
    text_or_paise(text, paise)?.ok_or_else(|| format!("Type {what} in rupees."))
}

/// A typed amount that may be negative ("-500" takes money out): a leading minus, then
/// [`paise_from_text`].
pub fn signed_paise_from_text(text: &str) -> Result<i64, String> {
    let t = text.trim();
    // "₹-500" as well as "-₹500": a minus right after the rupee sign is the same minus.
    let t = match t.strip_prefix('₹').map(str::trim_start) {
        Some(rest) if rest.starts_with(['-', '−']) => rest,
        _ => t,
    };
    match t.strip_prefix('-').or_else(|| t.strip_prefix('−')) {
        Some(rest) if !rest.trim_start().starts_with('-') => paise_from_text(rest).map(|p| -p),
        Some(_) => Err("That amount didn't look right.".into()),
        None => paise_from_text(t),
    }
}

/// An allowance typed as an amount ("18,875") or a share of pay ("25%", "22.5 %"): `Ok(Ok(paise))`
/// or `Ok(Err(basis points))` (2500 = 25%, at most 100%). Works on the digits, never on a float.
pub fn amount_or_share_from_text(text: &str) -> Result<Result<i64, i64>, String> {
    let t = text.trim();
    let Some(num) = t.strip_suffix('%') else { return paise_from_text(t).map(Ok) };
    let wrong = || "A share is a percentage like 25% (at most 100%).".to_string();
    let num = num.trim();
    let (whole, frac) = num.split_once('.').unwrap_or((num, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || whole.len() > 3 || frac.len() > 2 || !digits(whole) || !digits(frac) {
        return Err(wrong());
    }
    let bps = whole.parse::<i64>().map_err(|_| wrong())? * 100 + format!("{frac:0<2}").parse::<i64>().map_err(|_| wrong())?;
    if bps > 10_000 {
        return Err(wrong());
    }
    Ok(Err(bps))
}

/// Paise as the plain text an input field holds: "1200" or "1200.50" (no symbol, no commas).
pub fn plain_rupees(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let (r, p) = ((paise / 100).unsigned_abs(), (paise % 100).unsigned_abs());
    if p == 0 { format!("{sign}{r}") } else { format!("{sign}{r}.{p:02}") }
}

/// Longest tenure / horizon in months that any planner input may span (100 years).
pub const MAX_MONTHS: i64 = 1200;

/// `Ok(v)` when `0 < v <= MAX_AMOUNT_PAISE`.
pub fn positive_amount(v: i64) -> Result<i64, String> {
    if v <= 0 {
        Err("Amount must be more than zero.".into())
    } else if v > MAX_AMOUNT_PAISE {
        Err("That amount is too large.".into())
    } else {
        Ok(v)
    }
}

/// `Ok(v)` when `0 <= v <= MAX_AMOUNT_PAISE`.
pub fn non_negative_amount(v: i64) -> Result<i64, String> {
    if v < 0 {
        Err("Amount can't be negative.".into())
    } else if v > MAX_AMOUNT_PAISE {
        Err("That amount is too large.".into())
    } else {
        Ok(v)
    }
}

/// `Ok(v)` when `|v| <= MAX_AMOUNT_PAISE` (signed values such as balances).
pub fn bounded_amount(v: i64) -> Result<i64, String> {
    if v.checked_abs().is_none_or(|a| a > MAX_AMOUNT_PAISE) {
        Err("That amount is too large.".into())
    } else {
        Ok(v)
    }
}

/// `Ok(m)` when `0 <= m <= MAX_MONTHS`.
pub fn months(m: i64) -> Result<i64, String> {
    if (0..=MAX_MONTHS).contains(&m) {
        Ok(m)
    } else {
        Err(format!("Months must be between 0 and {MAX_MONTHS}."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_amounts() {
        assert_eq!(text_or_paise(Some("1,234.5"), None), Ok(Some(123_450)));
        assert_eq!(text_or_paise(None, Some(7)), Ok(Some(7)));
        assert_eq!(text_or_paise(None, None), Ok(None));
        assert!(text_or_paise(Some("1"), Some(100)).is_err());
        assert_eq!(required_amount(None, None, "the amount"), Err("Type the amount in rupees.".into()));
        assert_eq!(signed_paise_from_text("-₹1,500.25"), Ok(-150_025));
        assert_eq!(signed_paise_from_text(" 250 "), Ok(25_000));
        assert!(signed_paise_from_text("--5").is_err());
        // A minus after the rupee sign too (review m5).
        assert_eq!(signed_paise_from_text("₹-500"), Ok(-50_000));
        assert_eq!(signed_paise_from_text(" ₹ −1,500.5"), Ok(-150_050));
        assert!(signed_paise_from_text("₹--5").is_err());
        assert!(signed_paise_from_text("-₹-5").is_err());
        assert!(signed_paise_from_text("-").is_err());
        assert_eq!(amount_or_share_from_text("18,875"), Ok(Ok(1_887_500)));
        assert_eq!(amount_or_share_from_text("25%"), Ok(Err(2_500)));
        assert_eq!(amount_or_share_from_text("22.5 %"), Ok(Err(2_250)));
        assert_eq!(amount_or_share_from_text("0.07%"), Ok(Err(7)));
        assert_eq!(amount_or_share_from_text("100%"), Ok(Err(10_000)));
        for bad in ["100.01%", "%", "1.234%", "abc%", "-5%", "1000%"] {
            assert!(amount_or_share_from_text(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn bounds() {
        assert!(positive_amount(0).is_err());
        assert!(positive_amount(-5).is_err());
        assert!(positive_amount(1).is_ok());
        assert!(positive_amount(MAX_AMOUNT_PAISE).is_ok());
        assert!(positive_amount(MAX_AMOUNT_PAISE + 1).is_err());
        assert!(non_negative_amount(0).is_ok());
        assert!(bounded_amount(i64::MIN).is_err());
        assert!(bounded_amount(-MAX_AMOUNT_PAISE).is_ok());
        assert!(months(1201).is_err());
        assert!(months(-1).is_err());
        assert!(months(360).is_ok());
    }

    #[test]
    fn typed_amounts_become_paise() {
        for (typed, paise) in [("1200", 120_000), ("₹1,200", 120_000), ("1 200.5", 120_050), ("1200.50", 120_050), ("0.07", 7), (".5", 50), ("0", 0), ("  42  ", 4_200)] {
            assert_eq!(paise_from_text(typed), Ok(paise), "{typed}");
        }
    }

    #[test]
    fn odd_amounts_are_refused_with_a_reason() {
        for bad in ["", "abc", "12.345", "1.2.3", "1e5", "₹", "."] {
            assert_eq!(paise_from_text(bad).unwrap_err(), "That amount didn't look right.", "{bad:?}");
        }
        assert_eq!(paise_from_text("-5").unwrap_err(), "Amount can't be negative.");
        assert_eq!(paise_from_text("99999999999999999999").unwrap_err(), "That amount is too large.");
        assert_eq!(paise_from_text("1000000000001").unwrap_err(), "That amount is too large.");
        assert!(paise_from_text("1000000000000").is_ok(), "the cap itself is fine");
    }

    #[test]
    fn plain_text_for_a_field_round_trips() {
        for paise in [0, 7, 50, 100, 120_050, 99_999_999] {
            assert_eq!(paise_from_text(&plain_rupees(paise)), Ok(paise));
        }
        assert_eq!(plain_rupees(120_000), "1200");
        assert_eq!(plain_rupees(120_050), "1200.50");
        assert_eq!(plain_rupees(-50), "-0.50", "a sign is never lost under one rupee");
        assert_eq!(plain_rupees(-150), "-1.50");
        assert_eq!(plain_rupees(-200), "-2");
    }
}

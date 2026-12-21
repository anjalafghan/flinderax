//! "How" lines: every headline figure carries the sum that made it, in rupees, built where the
//! figure is computed so the explanation can't drift from the number.
//! `₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals = ₹5,397 Personal`.

use serde::Serialize;

pub use crate::rules::ingest::format_inr;

/// One term of a how line. Signed: what is added is positive, what is taken off negative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Term {
    pub label: String,
    pub paise: i64,
}

impl Term {
    pub fn new(label: impl Into<String>, paise: i64) -> Term {
        Term { label: label.into(), paise }
    }
}

/// A sum in words: terms in order, then what they come to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct How {
    pub terms: Vec<Term>,
    /// What the terms come to, once [`How::equals`] has closed it.
    pub result_paise: i64,
    /// The figure's name ("Personal"), once closed.
    pub result_label: String,
}

impl How {
    pub fn new(first: Term) -> How {
        How { terms: vec![first], result_paise: 0, result_label: String::new() }
    }

    /// Takes `paise` off (pass it as a positive amount).
    pub fn minus(mut self, label: impl Into<String>, paise: i64) -> How {
        self.terms.push(Term::new(label, paise.saturating_neg()));
        self
    }

    /// Adds `paise`.
    pub fn plus(mut self, label: impl Into<String>, paise: i64) -> How {
        self.terms.push(Term::new(label, paise));
        self
    }

    /// Closes the line: the result is the sum of the terms.
    pub fn equals(mut self, label: impl Into<String>) -> How {
        self.result_paise = self.terms.iter().map(|t| t.paise).fold(0i64, i64::saturating_add);
        self.result_label = label.into();
        self
    }

    /// Whether the terms add up to the result exactly (no saturation hiding a wrong sum).
    pub fn sums(&self) -> bool {
        self.terms.iter().map(|t| i128::from(t.paise)).sum::<i128>() == i128::from(self.result_paise)
    }

    /// The line in words: `₹28,460 Wants − ₹16,000 Dates = ₹12,460 Personal`.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (i, t) in self.terms.iter().enumerate() {
            if i == 0 {
                out.push_str(&format_inr(t.paise));
            } else {
                let sign = if t.paise < 0 { '−' } else { '+' };
                out.push_str(&format!(" {sign} {}", format_inr_abs(t.paise)));
            }
            out.push(' ');
            out.push_str(&t.label);
        }
        out.push_str(&format!(" = {} {}", format_inr(self.result_paise), self.result_label));
        out
    }
}

/// `format_inr` of the size of `paise` (no sign).
fn format_inr_abs(paise: i64) -> String {
    let s = format_inr(paise);
    s.strip_prefix('-').map(str::to_string).unwrap_or(s)
}

/// A figure and the line that makes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Figure {
    pub paise: i64,
    pub how: How,
}

impl Figure {
    /// The figure a closed how line comes to.
    pub fn of(how: How) -> Figure {
        Figure { paise: how.result_paise, how }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_closes_on_its_own_sum() {
        let how = How::new(Term::new("Wants", 2_846_000))
            .minus("Dates", 1_600_000)
            .minus("Want goals", 506_400)
            .minus("Wants paid as fixed payments", 199_900)
            .equals("Personal");
        assert_eq!(how.result_paise, 539_700);
        assert!(how.sums());
        assert_eq!(
            how.text(),
            "₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals − ₹1,999 Wants paid as fixed payments = ₹5,397 Personal"
        );
    }

    #[test]
    fn plus_terms_negative_starts_and_an_unclosed_line() {
        let how = How::new(Term::new("Balance", -5_000)).plus("Refund", 150).equals("Free");
        assert_eq!((how.result_paise, how.text().as_str()), (-4_850, "-₹50 Balance + ₹1.50 Refund = -₹48.50 Free"));
        assert!(!How::new(Term::new("Balance", 100)).sums(), "not closed yet");
        assert_eq!(Figure::of(how.clone()).paise, -4_850);
    }

    #[test]
    fn a_saturated_sum_does_not_pass_for_a_true_one() {
        let how = How::new(Term::new("A", i64::MAX)).plus("B", 1).equals("C");
        assert!(!how.sums());
    }

    #[test]
    fn rupee_formatting_uses_indian_grouping() {
        assert_eq!(format_inr(0), "₹0");
        assert_eq!(format_inr(99_900), "₹999");
        assert_eq!(format_inr(100_000), "₹1,000");
        assert_eq!(format_inr(12_345_600), "₹1,23,456");
        assert_eq!(format_inr(754_990_000), "₹75,49,900");
        assert_eq!(format_inr(-150), "-₹1.50");
        assert_eq!(format_inr(-100), "-₹1");
        assert_eq!(format_inr(5), "₹0.05");
        assert_eq!(format_inr(i64::MAX), "₹92,23,37,20,36,85,47,758.07");
        assert_eq!(format_inr(i64::MIN), "-₹92,23,37,20,36,85,47,758.08");
    }
}

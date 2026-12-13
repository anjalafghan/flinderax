//! The person's own UPI note ("DATE FOOD") and the rules that file a payment by it (money-first
//! cutover, D3/D4). Pure: no IO.
//!
//! A note rule is the person's own statement of purpose, so it may re-file an automatic category.
//! It may only ever move everyday spending, though (preflight F-C3): never a row the statement's
//! structure reads as cash, fees, investments, income, a refund or a transfer, never money the plan
//! holds on its own line (bills, rent, EMIs, fees, the donation), never a row that paid a fixed
//! payment and never a payment into a Dates RD. [`note_may_refile`] decides the categories; whether
//! a row paid a fixed payment or a Dates RD is a fact about the data that the caller (the statement
//! importer, Task 2) checks before asking.

use crate::rules::money::spending::against_allowance;

/// The longest note kept, in characters.
pub const NOTE_MAX_CHARS: usize = 120;

/// One rule: a note whose first word is one of `first_words` (any case) files a debit as `category`.
#[derive(Debug)]
pub struct NoteRule {
    pub first_words: &'static [&'static str],
    pub category: &'static str,
}

/// Every note rule, first match wins. Adding a prefix is one line.
pub const NOTE_RULES: &[NoteRule] = &[NoteRule { first_words: &["DATE", "DATES"], category: "dates" }];

/// Categories a note never re-files, whatever it says: what the statement's structure reads
/// (`narration::structural_category`), what is not spending at all, and Dates travel (already Dates,
/// D4). `against_allowance` already keeps out the plan's own lines (`PLAN_HELD`).
pub const NEVER_REFILED: &[&str] = &["cash", "fees", "investments", "income", "refund", "transfer", "emi_purchase", "lent", "date_travel"];

/// The category a note files a debit as, by its first word, if a rule matches.
pub fn note_category(note: &str) -> Option<&'static str> {
    let first = note.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| !w.is_empty())?;
    NOTE_RULES.iter().find(|r| r.first_words.iter().any(|w| w.eq_ignore_ascii_case(first))).map(|r| r.category)
}

/// Whether a note rule may move a debit out of `current` (F-C3): only everyday spending (an
/// allowance category) or a row nobody has filed yet. The caller still refuses a hand-locked row,
/// a credit, a row linked to a date, a row that paid a fixed payment and a payment into a Dates RD.
pub fn note_may_refile(current: &str) -> bool {
    matches!(current, "uncategorized" | "other") || (against_allowance(current) && !NEVER_REFILED.contains(&current))
}

/// A remark made fit to keep: trimmed, runs of spaces made one, cut to [`NOTE_MAX_CHARS`]; `None`
/// when nothing is left.
pub fn clean_note(remark: &str) -> Option<String> {
    let collapsed = remark.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = collapsed.chars().take(NOTE_MAX_CHARS).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::money::spending::PLAN_HELD;

    #[test]
    fn date_notes_are_dates() {
        for n in ["DATE TRAVEL", "date food", "DATES", "  DATE-CAB  ", "Date"] {
            assert_eq!(note_category(n), Some("dates"), "{n}");
        }
        for n in ["DATED", "UPDATE", "DINNER DATE", "CAB RIDE TO METRO", ""] {
            assert_eq!(note_category(n), None, "{n}");
        }
    }

    #[test]
    fn clean_note_trims_and_caps() {
        assert_eq!(clean_note("  DATE   FOOD "), Some("DATE FOOD".into()));
        assert_eq!(clean_note("   "), None);
        assert_eq!(clean_note(&"X".repeat(200)).unwrap().chars().count(), NOTE_MAX_CHARS);
    }

    #[test]
    fn a_cut_note_keeps_whole_characters() {
        let long = "₹".repeat(150);
        assert_eq!(clean_note(&long).unwrap(), "₹".repeat(NOTE_MAX_CHARS));
    }

    #[test]
    fn a_note_moves_only_everyday_spending() {
        for c in ["food", "groceries", "transport", "shopping", "entertainment", "people", "uncategorized", "other", "dates"] {
            assert!(note_may_refile(c), "{c}");
        }
        // Structure, money that is not spending, Dates travel, and every line the plan holds.
        for c in NEVER_REFILED.iter().chain(PLAN_HELD.iter()) {
            assert!(!note_may_refile(c), "{c}");
        }
    }

    #[test]
    fn every_rule_files_somewhere_a_note_may_file() {
        for r in NOTE_RULES {
            assert!(!r.first_words.is_empty());
            assert!(against_allowance(r.category), "{}: a note files everyday spending only", r.category);
            assert!(r.first_words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphanumeric())), "a first word is one word");
        }
    }
}

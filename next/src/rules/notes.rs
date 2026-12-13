//! The person's own UPI note ("DATE FOOD") and the rules that file a payment by it (money-first
//! cutover, D3/D4). Pure: no IO.
//!
//! A note rule is the person's own statement of purpose, so it may re-file an automatic category.
//! It may only ever move everyday spending, though (preflight F-C3): never a row the statement's
//! structure reads as cash, fees, investments, income, a refund or a transfer, never money the plan
//! holds on its own line (bills, rent, EMIs, fees, the donation), never a row that paid a fixed
//! payment and never a payment into a Dates RD. [`note_may_refile`] decides the categories and
//! [`note_refiles`] / [`refile_allowed`] the whole rule; whether a row is locked, linked to a date,
//! paid a fixed payment or went into a Dates RD are facts ([`RowFacts`]) the statement importer
//! reads from the data (`http/ingest/statement/notes.rs`).

use crate::rules::{
    alerts::CATEGORIES,
    money::spending::{against_allowance, is_emergency},
    narration::remark_category,
};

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

/// Whether a note rule may move a debit out of `current` (F-C3, M-T1a): only a category joy knows
/// that is everyday spending (an allowance category; `uncategorized` and `other` are among them).
/// [`note_refiles`] adds what the data says about the row.
pub fn note_may_refile(current: &str) -> bool {
    CATEGORIES.contains(&current) && against_allowance(current) && !NEVER_REFILED.contains(&current)
}

/// What the data says about one row, which its category alone can't tell (F-C3, M-T1a).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RowFacts {
    pub debit: bool,
    pub amount_paise: i64,
    /// The statement's structure read the row (own accounts, card bills, fees, cash...): it wins.
    pub structural: bool,
    /// The person fixed its category by hand.
    pub locked: bool,
    /// Already linked to a kept or planned date.
    pub linked_to_date: bool,
    /// It paid, or may have paid, a fixed payment (a spread one included).
    pub pays_fixed: bool,
    /// A payment into an account kept for Dates (a trips RD): Dates saving, not spending.
    pub into_dates_rd: bool,
}

/// The category a row's `note` files it as, moving it out of `current`; `None` when no rule
/// matches, the row is already there, or anything refuses: a credit, the statement's structure, a
/// hand-locked category, a date link, a fixed payment, a Dates RD, an emergency health bill, or a
/// category that is not everyday spending.
pub fn note_refiles(note: &str, current: &str, f: &RowFacts) -> Option<&'static str> {
    note_category(note).filter(|target| refile_allowed(target, current, f))
}

/// Whether a row may move from `current` to `target` by what its note says (the note rule, or a
/// word in it such as "DINNER DATE"): the refusals of [`note_refiles`].
pub fn refile_allowed(target: &str, current: &str, f: &RowFacts) -> bool {
    let refused = !f.debit || f.structural || f.locked || f.linked_to_date || f.pays_fixed || f.into_dates_rd;
    target != current && !refused && !is_emergency(current, f.amount_paise) && note_may_refile(current)
}

/// A note without its Dates words ("DATE FOOD" → "FOOD"), so its other words can still name the
/// spending while the note rule decides about Dates.
pub fn without_dates_words(note: &str) -> String {
    note.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && remark_category(w) != Some("dates"))
        .collect::<Vec<_>>()
        .join(" ")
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
    fn a_note_without_its_dates_words() {
        assert_eq!(without_dates_words("DATE FOOD"), "FOOD");
        assert_eq!(without_dates_words("dinner date - cab"), "dinner cab");
        assert_eq!(without_dates_words("DATES"), "");
        assert_eq!(remark_category(&without_dates_words("DATE CAB")), Some("transport"));
    }

    #[test]
    fn an_unknown_category_is_never_moved() {
        assert!(!note_may_refile("mystery"));
        assert!(!note_may_refile(""));
    }

    #[test]
    fn note_refiles_only_an_everyday_debit_nothing_holds() {
        let ok = RowFacts { debit: true, amount_paise: 45_000, ..RowFacts::default() };
        assert_eq!(note_refiles("DATE FOOD", "food", &ok), Some("dates"));
        assert_eq!(note_refiles("DATE FOOD", "uncategorized", &ok), Some("dates"));
        assert_eq!(note_refiles("LUNCH", "food", &ok), None, "no rule");
        assert_eq!(note_refiles("DATE", "dates", &ok), None, "already there");
        assert_eq!(note_refiles("DATE", "investments", &ok), None);
        assert_eq!(note_refiles("DATE", "mystery", &ok), None);
        for refused in [
            RowFacts { debit: false, ..ok },
            RowFacts { structural: true, ..ok },
            RowFacts { locked: true, ..ok },
            RowFacts { linked_to_date: true, ..ok },
            RowFacts { pays_fixed: true, ..ok },
            RowFacts { into_dates_rd: true, ..ok },
        ] {
            assert_eq!(note_refiles("DATE", "food", &refused), None, "{refused:?}");
        }
        // A medical bill this big is an emergency; a small one is everyday spending.
        assert_eq!(note_refiles("DATE", "health", &RowFacts { amount_paise: 1_000_000, ..ok }), None);
        assert_eq!(note_refiles("DATE", "health", &ok), Some("dates"));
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

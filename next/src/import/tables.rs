//! What the importer does with every table of the old database: one `TableMap` per table the new
//! schema keeps (each of its columns copied, converted or dropped with a reason), and the names of
//! the tables whose rows go to the archive instead. A table in none of these lists stops the import.

/// How one old value becomes the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conv {
    /// As stored, type and all.
    Copy,
    /// Old `CURRENT_TIMESTAMP` text (`YYYY-MM-DD HH:MM:SS`, UTC) to `YYYY-MM-DDTHH:MM:SSZ`.
    OldTs,
    /// Unix seconds (an INTEGER) to `YYYY-MM-DDTHH:MM:SSZ`.
    UnixTs,
}

/// One column of a new table and where it comes from.
#[derive(Clone, Copy, Debug)]
pub struct Col {
    /// The old column of the same row, or (when `derived`) an SQL expression over the old row.
    pub old: &'static str,
    pub new: &'static str,
    pub conv: Conv,
    /// `old` is an expression, not a column, so it accounts for no old column by itself.
    pub derived: bool,
    /// The old column only exists in newer copies of the old database; when it is missing the new
    /// column keeps its default.
    pub optional: bool,
}

pub(super) const fn col(old: &'static str, new: &'static str, conv: Conv, derived: bool, optional: bool) -> Col {
    Col { old, new, conv, derived, optional }
}
/// Copied as stored.
pub(super) const fn c(name: &'static str) -> Col {
    col(name, name, Conv::Copy, false, false)
}
/// An old `CURRENT_TIMESTAMP` instant, made `…Z`.
pub(super) const fn ts(name: &'static str) -> Col {
    col(name, name, Conv::OldTs, false, false)
}
/// Unix seconds, made `…Z`.
pub(super) const fn unix(name: &'static str) -> Col {
    col(name, name, Conv::UnixTs, false, false)
}

pub struct TableMap {
    pub old: &'static str,
    pub new: &'static str,
    pub columns: &'static [Col],
    /// Old columns with no new home, and why. Their values are written to the archive.
    pub dropped: &'static [(&'static str, &'static str)],
}

pub(super) const fn copy_all(name: &'static str, columns: &'static [Col]) -> TableMap {
    TableMap { old: name, new: name, columns, dropped: &[] }
}

/// Every table of the new schema, parent before child (in `kept.rs`).
pub use super::kept::KEPT;

/// Tables the migrations fill with starter data (the Jar's starter slips). The old database is
/// authoritative: the import deletes the target's rows and copies the old ones, and a target that
/// holds only these rows still counts as empty.
pub const REPLACED: &[&str] = &["joy_seed_activities"];

/// Tables new in this app that start empty on import, each with why nothing fills them.
pub const NEW_EMPTY: &[(&str, &str)] = &[
    (
        "balance_moves",
        "amount-only moves since each account's real figure; the old app folded its moves into the balance, which becomes the base",
    ),
    ("reserve_answers", "the reserve's questions are new: the old app never asked what a withdrawal was"),
    ("reserve_before_answers", "the reserve's questions are new: nothing about money from before was ever answered"),
    ("grocery_choices", "household reimbursement tracking starts with the reviewed calendar"),
    ("personal_rollovers", "reviewed personal rollover decisions start at calendar cutover"),
    ("calendar_cutover", "calendar months start only after opening review"),
    ("verified_income_only", "salary confirmation is a new opt-in setting"),
    ("personal_extras", "per-payment funding choices begin in the new app"),
    ("savings_spends", "per-payment funding choices begin in the new app"),
    ("dates_credit_rules", "verified partner credit rules begin in the new app"),
    ("dates_funding", "monthly contribution confirmations begin in the new app"),
    ("balance_checks", "the bank texts' checks of the engine are new: the old app kept no expected balance to check against"),
    ("take_backs", "taking money back out of an envelope is new: the old app's \"Bought\" stays a goal contribution"),
    // Stage 4: the jar starts at the first pay period after the import, and weeks are decided by
    // the new app.
    ("week_results", "decided weeks are frozen by the new app"),
    ("treat_claims", "the jar starts at the first pay period after the import"),
    ("treat_months", "the jar starts at the first pay period after the import"),
    ("treat_jar", "the jar starts at the first pay period after the import"),
    ("push_sent", "which digests went out today: the new app's runs record their own"),
    // Money-first cutover (D7).
    ("date_group_skips", "new: nobody has answered \"Was this one date?\" yet"),
];

/// Tables new in this app that the import fills from the kept ones once they are copied, each with
/// how.
pub const DERIVED: &[(&str, &str)] = &[
    ("balance_figures", "one row per account with a real figure: its base at balance_as_of (the old app kept no earlier figures)"),
    ("week_ticks", "the diet's workout and healthy habits (a week's count on its first days) and a gym discipline's days (convert.rs)"),
    ("treats", "unclaimed treat rewards and the star menu's perks (convert.rs)"),
];

/// Old tables that `convert.rs` turns into rows of new tables (old table, what it becomes). Their
/// rows are also written whole to the removed archive, so what does not convert (a week's feel and
/// note, a habit that is neither gym nor healthy, a partner reward) is kept there.
pub const CONVERTED: &[(&str, &str)] = &[
    ("diet_habits", "the gym and healthy targets (user_settings.gym_days, healthy_days)"),
    ("diet_weeks", "nothing by itself: its habits' counts become ticks; feel and note are archived"),
    ("diet_week_habits", "week_ticks on each week's first days, never after the import day"),
    ("disciplines", "a gym discipline's target when there is no workout habit"),
    ("discipline_checks", "a gym discipline's days become gym week_ticks"),
    ("discipline_rewards", "unclaimed, unarchived treat rewards become treats"),
    ("discipline_perks", "unarchived perks become free treats unlocked by their stars"),
];

/// Removed features: their rows go to `removed-<day>.json` and nowhere else. The old reward fund and
/// the rest of the disciplines (`discipline_skips`, `discipline_fund`, `discipline_fund_months`,
/// `discipline_perk_spends`, by the prefix) are replaced by the treat jar: archived only.
pub const REMOVED: &[&str] = &[
    "education_plan",
    "job_leads",
    "joy_savings",
    "joy_wants",
    "joy_vetoes",
    "goal_items",
    "goal_milestones",
    "couple_goals",
    "couple_goal_contributions",
    "life_profiles",
    "life_choices",
    "whatif_scenarios",
    "reward_months",
    "reward_claims",
    "reward_settings",
    "rewards",
    "activity_log",
    "tax_entries",
    "planned_outflows",
    "gifts",
    "gift_seasons",
    "checkins",
];
pub const REMOVED_PREFIXES: &[&str] = &["discipline"];

/// Tables later stages import from the old database again; `pending-<day>.json` is only a record.
/// `card_events` and `card_running_state` wait for Stage 5's Cards page (P11). `analyses` (the
/// MCP's saved analyses) is not named in the plan; it is kept as pending so nothing is lost before
/// a later stage decides. (`dismissed_recurring` is copied since the Bills page spots repeating
/// payments again.)
pub const PENDING: &[&str] = &["card_events", "card_running_state", "analyses", "settings"];
pub const PENDING_PREFIXES: &[&str] = &[];

/// SQLite's and sqlx's own tables, never data.
pub fn is_internal(name: &str) -> bool {
    name == "_sqlx_migrations" || name == "sqlite_sequence" || name.starts_with("sqlite_stat")
}

/// Where the old table `name` goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Fate {
    Kept,
    /// Converted into new tables by `convert.rs`, and archived whole in the removed archive.
    Converted,
    Removed,
    Pending,
    Internal,
    Unknown,
}

pub fn fate(name: &str) -> Fate {
    let listed = |names: &[&str], prefixes: &[&str]| names.contains(&name) || prefixes.iter().any(|p| name.starts_with(p));
    if KEPT.iter().any(|m| m.old == name) {
        Fate::Kept
    } else if CONVERTED.iter().any(|(t, _)| *t == name) {
        Fate::Converted
    } else if is_internal(name) {
        Fate::Internal
    } else if listed(REMOVED, REMOVED_PREFIXES) {
        Fate::Removed
    } else if listed(PENDING, PENDING_PREFIXES) {
        Fate::Pending
    } else {
        Fate::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_do_not_overlap() {
        for m in KEPT {
            assert!(!REMOVED.contains(&m.old) && !PENDING.contains(&m.old), "{} is listed twice", m.old);
            assert!(!REMOVED_PREFIXES.iter().chain(PENDING_PREFIXES).any(|p| m.old.starts_with(p)), "{} matches an archive prefix", m.old);
        }
        for r in REMOVED {
            assert!(!PENDING.contains(r) && !PENDING_PREFIXES.iter().any(|p| r.starts_with(p)), "{r} is both removed and pending");
        }
        // A converted table may match a removed prefix ("discipline"): `fate` checks CONVERTED first.
        for (t, _) in CONVERTED {
            assert!(!KEPT.iter().any(|m| m.old == *t) && !REMOVED.contains(t) && !PENDING.contains(t), "{t} is converted and listed elsewhere");
            assert!(!PENDING_PREFIXES.iter().any(|p| t.starts_with(p)), "{t} is converted and pending");
        }
    }

    #[test]
    fn each_new_column_is_filled_once() {
        for m in KEPT {
            let mut seen = std::collections::HashSet::new();
            for c in m.columns {
                assert!(seen.insert(c.new), "{}.{} is filled twice", m.new, c.new);
                assert!(!m.dropped.iter().any(|(d, _)| *d == c.old && !c.derived), "{}.{} is both copied and dropped", m.old, c.old);
            }
        }
    }

    #[test]
    fn fates() {
        assert_eq!(fate("cards"), Fate::Kept);
        assert_eq!(fate("card_events"), Fate::Pending);
        assert_eq!(fate("card_running_state"), Fate::Pending);
        assert_eq!(fate("card_emis"), Fate::Kept);
        assert_eq!(fate("commitments"), Fate::Kept);
        assert_eq!(fate("card_something_new"), Fate::Unknown);
        assert_eq!(fate("people"), Fate::Kept);
        assert_eq!(fate("person_facts"), Fate::Kept);
        assert_eq!(fate("touches"), Fate::Kept);
        assert_eq!(fate("health_marks"), Fate::Kept);
        assert_eq!(fate("diet_habits"), Fate::Converted);
        assert_eq!(fate("diet_week_habits"), Fate::Converted);
        assert_eq!(fate("discipline_rewards"), Fate::Converted);
        assert_eq!(fate("discipline_perks"), Fate::Converted);
        assert_eq!(fate("discipline_fund"), Fate::Removed);
        assert_eq!(fate("discipline_skips"), Fate::Removed);
        assert_eq!(fate("reward_months"), Fate::Removed);
        assert_eq!(fate("diet_something_new"), Fate::Unknown);
        assert_eq!(fate("joy_wants"), Fate::Removed);
        assert_eq!(fate("sqlite_stat4"), Fate::Internal);
        assert_eq!(fate("sqlite_sequence"), Fate::Internal);
        assert_eq!(fate("brand_new_feature"), Fate::Unknown);
    }
}

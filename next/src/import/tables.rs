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

const fn col(old: &'static str, new: &'static str, conv: Conv, derived: bool, optional: bool) -> Col {
    Col { old, new, conv, derived, optional }
}
/// Copied as stored.
const fn c(name: &'static str) -> Col {
    col(name, name, Conv::Copy, false, false)
}
/// An old `CURRENT_TIMESTAMP` instant, made `…Z`.
const fn ts(name: &'static str) -> Col {
    col(name, name, Conv::OldTs, false, false)
}
/// Unix seconds, made `…Z`.
const fn unix(name: &'static str) -> Col {
    col(name, name, Conv::UnixTs, false, false)
}

pub struct TableMap {
    pub old: &'static str,
    pub new: &'static str,
    pub columns: &'static [Col],
    /// Old columns with no new home, and why. Their values are written to the archive.
    pub dropped: &'static [(&'static str, &'static str)],
}

const fn copy_all(name: &'static str, columns: &'static [Col]) -> TableMap {
    TableMap { old: name, new: name, columns, dropped: &[] }
}

// An account's freshness comes from its latest balance snapshot: newest `created_at`, then the last
// one written. Its source maps typed -> typed, statement -> statement, anything else -> estimate. With
// no snapshot it is the account's `updated_at`, as an estimate.
const ACCOUNT_BALANCE_AS_OF: &str = concat!(
    "COALESCE((SELECT s.created_at ",
    "FROM balance_snapshots s WHERE s.account_id = accounts.account_id ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1",
    "), accounts.updated_at)"
);
const ACCOUNT_BALANCE_SOURCE: &str = concat!(
    "CASE WHEN EXISTS (SELECT 1 FROM balance_snapshots s WHERE s.account_id = accounts.account_id) THEN ",
    "(SELECT CASE s.source WHEN 'typed' THEN 'typed' WHEN 'statement' THEN 'statement' ELSE 'estimate' END ",
    "FROM balance_snapshots s WHERE s.account_id = accounts.account_id ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1",
    ") WHEN accounts.updated_at IS NOT NULL THEN 'estimate' END"
);

/// Every table of the new schema, parent before child.
pub const KEPT: &[TableMap] = &[
    copy_all("users", &[c("user_id"), c("user_name"), c("user_password"), c("user_role"), ts("created_at"), c("token_version")]),
    copy_all("couples", &[c("couple_id"), c("user_0"), c("user_1"), c("created_at")]),
    copy_all("couple_invites", &[c("code_hash"), c("couple_id"), c("expires_at"), c("used_at")]),
    copy_all(
        "api_tokens",
        &[c("id"), c("user_id"), c("name"), c("token_hash"), c("scopes"), unix("created_at"), unix("last_used_at"), unix("expires_at"), unix("revoked_at")],
    ),
    copy_all("audit_log", &[c("id"), c("token_id"), c("user_id"), c("method"), c("route"), c("status"), unix("created_at")]),
    copy_all("push_subscriptions", &[c("id"), c("user_id"), c("endpoint"), c("p256dh"), c("auth"), ts("created_at")]),
    copy_all("idempotency_keys", &[c("user_id"), c("key"), c("status"), c("body"), ts("created_at")]),
    copy_all("server_errors", &[c("day"), c("route"), c("status"), c("count")]),
    copy_all("ingest_keys", &[c("user_id"), c("key_hash"), ts("created_at"), ts("last_used_at")]),
    TableMap {
        old: "accounts",
        new: "accounts",
        columns: &[
            c("account_id"),
            c("user_id"),
            c("name"),
            c("kind"),
            c("balance_paise"),
            c("locked"),
            c("interest_bps"),
            c("maturity_date"),
            c("role"),
            c("institution"),
            c("renewal"),
            c("payout_account_id"),
            c("last_4_digits"),
            // Old migration 20261127000013; older copies have no such column.
            col("purpose", "purpose", Conv::Copy, false, true),
            col(ACCOUNT_BALANCE_AS_OF, "balance_as_of", Conv::OldTs, true, false),
            col(ACCOUNT_BALANCE_SOURCE, "balance_source", Conv::Copy, true, false),
            // The old balance is the real figure the new one starts from: no moves come over.
            col("balance_paise", "base_paise", Conv::Copy, true, false),
        ],
        dropped: &[
            ("updated_at", "replaced by balance_as_of: the latest balance snapshot's created_at, or updated_at when there is none"),
            ("balance_set_on", "a bare day; replaced by balance_as_of, an instant"),
        ],
    },
    copy_all("balance_history", &[c("history_id"), c("account_id"), c("balance_paise"), ts("recorded_at")]),
    copy_all(
        "cards",
        &[
            c("card_id"),
            c("user_id"),
            c("card_name"),
            c("card_bank"),
            c("card_primary_color"),
            c("card_secondary_color"),
            c("last_4_digits"),
            ts("created_at"),
            c("statement_day"),
            c("due_day"),
            c("credit_limit_paise"),
            c("pay_from_account_id"),
        ],
    ),
    copy_all(
        "transactions",
        &[
            c("txn_id"),
            c("user_id"),
            c("occurred_on"),
            c("direction"),
            c("amount_paise"),
            c("merchant"),
            c("category"),
            c("card_id"),
            c("account_id"),
            c("last4"),
            c("source"),
            c("raw_text"),
            c("dedupe_key"),
            ts("created_at"),
            c("category_locked"),
            c("rrn"),
            c("on_statement"),
            unix("transfer_confirmed_at"),
            c("occurred_time"),
        ],
    ),
    copy_all("merchant_rules", &[c("user_id"), c("pattern"), c("category"), ts("created_at"), ts("updated_at"), c("hits")]),
    copy_all("unrecognized_alerts", &[c("alert_id"), c("user_id"), c("text"), c("source"), ts("received_at")]),
    copy_all(
        "statement_imports",
        &[
            c("import_id"),
            c("user_id"),
            c("account_id"),
            c("card_id"),
            c("first_date"),
            c("last_date"),
            c("rows"),
            c("opening_paise"),
            c("closing_paise"),
            c("chain_ok"),
            ts("imported_at"),
        ],
    ),
    copy_all("statement_profiles", &[c("user_id"), c("signature"), c("mapping_json"), c("label"), ts("created_at")]),
    copy_all("balance_snapshots", &[c("snapshot_id"), c("user_id"), c("account_id"), c("as_of"), c("balance_paise"), c("source"), ts("created_at")]),
    // Money (Stage 2): every old column, instants made `…Z`; days and months as stored.
    copy_all("income_sources", &[c("income_id"), c("user_id"), c("label"), c("amount_paise"), c("day_of_month"), c("account_id"), ts("created_at")]),
    TableMap {
        old: "commitments",
        new: "commitments",
        columns: &[
            c("commitment_id"),
            c("user_id"),
            c("label"),
            c("amount_paise"),
            c("day_of_month"),
            c("account_id"),
            c("category"),
            c("active"),
            c("start_month"),
            c("end_month"),
            ts("created_at"),
            c("bucket"),
            c("frequency"),
            c("due_month"),
            c("to_account_id"),
            c("every_months"),
            c("first_month"),
            c("waiting_from"),
            c("spread"),
        ],
        dropped: &[("tax_section", "tax removed")],
    },
    copy_all("bill_set_asides", &[c("set_aside_id"), c("user_id"), c("commitment_id"), c("due_on"), c("amount_paise"), ts("created_at")]),
    copy_all(
        "goals",
        &[
            c("goal_id"),
            c("user_id"),
            c("name"),
            c("kind"),
            c("target_paise"),
            c("target_date"),
            c("priority"),
            c("account_id"),
            c("archived"),
            ts("created_at"),
            c("from_spending"),
            c("bucket"),
            c("repeat_months"),
            c("hold"),
            // Stage 3: every want goal arrives as an envelope that follows its date (the Stage 2
            // pace); the old app had no monthly amount.
            col("NULL", "monthly_paise", Conv::Copy, true, false),
            // S3-R34: the old app kept no time a goal was put away: NULL, so a goal put away there
            // stays put away in every replay, as it always was.
            col("NULL", "archived_at", Conv::Copy, true, false),
            // Stage 4: no goal is part of the safety net until the conversion (Task 1) says so.
            col("0", "safety_net", Conv::Copy, true, false),
        ],
    ),
    copy_all(
        "goal_contributions",
        &[
            c("id"),
            c("goal_id"),
            c("amount_paise"),
            c("on_day"),
            c("note"),
            ts("created_at"),
            c("period_key"),
            // Stage 4 (S3-R37): the old app kept one row per goal and period; it arrives as a
            // whole-period row (''), split over its moves as before until the next settle in its
            // period writes one row per move.
            col("''", "move_ref", Conv::Copy, true, false),
        ],
    ),
    copy_all("goal_skips", &[c("goal_id"), c("period_key"), ts("created_at")]),
    copy_all(
        "moves",
        &[
            c("move_id"),
            c("user_id"),
            c("kind"),
            c("move_key"),
            c("amount_paise"),
            c("mode"),
            c("from_account_id"),
            c("to_account_id"),
            ts("created_at"),
            c("idempotency_key"),
            c("source"),
            c("to_txn_id"),
            c("from_txn_id"),
            c("tap_id"),
            // The old app had no shares (S3-R4): every cover row claims its whole row.
            col("NULL", "covered_paise", Conv::Copy, true, false),
        ],
    ),
    copy_all("auto_postings", &[c("user_id"), c("source_kind"), c("source_id"), c("account_id"), c("occurs_on"), c("label"), c("amount_paise"), ts("created_at")]),
    copy_all(
        "card_snapshots",
        &[
            c("snapshot_id"),
            c("card_id"),
            c("total_due_paise"),
            c("outstanding_paise"),
            c("unbilled_spent_paise"),
            c("unbilled_credit_paise"),
            ts("created_at"),
            c("is_starting"),
            c("statement_on"),
        ],
    ),
    copy_all("card_emis", &[c("emi_id"), c("card_id"), c("label"), c("monthly_paise"), c("remaining_principal_paise"), c("months_left"), ts("created_at"), c("as_of_month")]),
    copy_all("pending_charges", &[c("charge_id"), c("card_id"), c("label"), c("amount_paise"), ts("created_at"), ts("cleared_at")]),
    copy_all(
        "user_settings",
        &[
            c("user_id"),
            c("week_start"),
            c("recovery_months"),
            c("spending_paise"),
            c("allocation_day"),
            c("savings_floor_paise"),
            c("spending_bps"),
            c("auto_post"),
            c("holder_names"),
            c("eating_out_cap_paise"),
            c("feed_names"),
            c("green_per_week_paise"),
            c("pays_next_month_from_day"),
            // Stage 4: the weekly check's and the treat jar's defaults until the conversion (Task 1)
            // fills them; no jar yet.
            col("3", "gym_days", Conv::Copy, true, false),
            col("5", "healthy_days", Conv::Copy, true, false),
            col("100000", "treat_budget_paise", Conv::Copy, true, false),
            col("NULL", "treat_since", Conv::Copy, true, false),
            col("NULL", "treat_answered_period", Conv::Copy, true, false),
        ],
    ),
    copy_all("reminder_feeds", &[c("user_id"), c("token"), ts("created_at")]),
    // The Date Jar: verbatim, its own timestamps (DATETIME text, unix seconds) included.
    copy_all(
        "joy_seed_activities",
        &[
            c("id"),
            c("title"),
            c("notes"),
            c("est_cost"),
            c("setting"),
            c("area"),
            c("venue"),
            c("lat"),
            c("lng"),
            c("duration"),
            c("tags"),
            c("energy"),
            c("added_by"),
            c("generated"),
            c("closed_days"),
            c("season_from"),
            c("season_to"),
            c("hours"),
            c("best_time"),
            c("minutes"),
            c("booking"),
            c("book_ahead_days"),
            c("cover"),
            c("bring"),
            c("station"),
            c("station_walk_min"),
            c("pack"),
        ],
    ),
    copy_all("joy_settings", &[c("couple_id"), c("key"), c("value")]),
    copy_all(
        "joy_activities",
        &[
            c("id"),
            c("couple_id"),
            c("title"),
            c("notes"),
            c("est_cost"),
            c("setting"),
            c("area"),
            c("venue"),
            c("lat"),
            c("lng"),
            c("duration"),
            c("tags"),
            c("energy"),
            c("added_by"),
            c("archived"),
            c("times_done"),
            c("last_done_at"),
            c("last_skipped_at"),
            c("created_at"),
            c("generated"),
            c("closed_days"),
            c("season_from"),
            c("season_to"),
            c("est_from_actual"),
            c("hours"),
            c("best_time"),
            c("minutes"),
            c("booking"),
            c("book_ahead_days"),
            c("cover"),
            c("bring"),
            c("station"),
            c("station_walk_min"),
            c("share_token"),
            c("custom"),
            c("share_expires_at"),
            c("url"),
            c("verified_at"),
            c("starter"),
        ],
    ),
    copy_all("joy_pairs", &[c("a_id"), c("b_id")]),
    TableMap {
        old: "joy_history",
        new: "joy_history",
        columns: &[
            c("id"),
            c("couple_id"),
            c("activity_id"),
            c("picked_at"),
            c("outcome"),
            c("rating"),
            c("note"),
            c("drawn_by"),
            c("planned_at"),
            c("surprise"),
            c("revealed"),
            c("has_photo"),
            c("est_cost"),
            c("actual_cost"),
            c("cab_fare_0"),
            c("cab_est_0"),
            c("cab_fare_1"),
            c("cab_est_1"),
            c("plan_b"),
            c("day_kind"),
            c("share_token"),
            c("confirmed_at"),
            c("share_expires_at"),
            c("hero_photo_id"),
        ],
        dropped: &[("from_savings", "the Dates savings jar is removed (joy_savings goes to the archive)")],
    },
    copy_all("joy_history_photos", &[c("id"), c("history_id"), c("file"), c("added_at")]),
    copy_all("joy_history_txns", &[c("history_id"), c("txn_id"), c("linked_at")]),
    copy_all("joy_memories", &[c("history_id"), c("who"), c("line"), c("at")]),
    copy_all("joy_month_budget", &[c("couple_id"), c("month"), c("base"), c("carry")]),
    // "Meet in the middle" answers (migration 20270101000002 puts the table back).
    copy_all("joy_checkins", &[c("couple_id"), c("who"), c("day"), c("energy"), c("budget"), c("max_duration"), c("reach"), c("vibe"), c("at")]),
    copy_all("joy_other_spending", &[c("id"), c("couple_id"), c("amount"), c("note"), c("spent_on")]),
    copy_all("joy_peeks", &[c("id"), c("couple_id"), c("activity_id"), c("who"), c("reason"), c("at")]),
    copy_all("joy_draws", &[c("id"), c("couple_id"), c("activity_id"), c("who"), c("probability"), c("pool_size"), c("at")]),
    copy_all("joy_regulars", &[c("id"), c("couple_id"), c("title"), c("place"), c("maps_url"), c("weekdays"), c("usual_cost"), c("active"), c("since")]),
    copy_all("joy_regular_visits", &[c("id"), c("regular_id"), c("day"), c("status"), c("place"), c("amount"), c("has_photo"), c("history_id")]),
    copy_all("joy_settlements", &[c("id"), c("couple_id"), c("payer"), c("amount_paise"), c("on_day"), c("note"), c("created_at")]),
    copy_all("joy_tasks", &[c("id"), c("history_id"), c("who"), c("task"), c("due"), c("done_at")]),
];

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
    ("balance_checks", "the bank texts' checks of the engine are new: the old app kept no expected balance to check against"),
    ("take_backs", "taking money back out of an envelope is new: the old app's \"Bought\" stays a goal contribution"),
    // Stage 4 (F-I7): filled from Stage 4's conversion (Task 1); empty until then.
    ("week_ticks", "filled from Stage 4's conversion (diet and disciplines)"),
    ("week_results", "filled from Stage 4's conversion: weeks are decided by the new app"),
    ("treats", "filled from Stage 4's conversion (rewards)"),
    ("treat_claims", "filled from Stage 4's conversion (reward claims)"),
    ("treat_months", "filled from Stage 4's conversion: the treat jar is new"),
    ("treat_jar", "filled from Stage 4's conversion: the treat jar is new"),
    ("people", "filled from Stage 4's conversion (people)"),
    ("person_dates", "filled from Stage 4's conversion (people)"),
    ("person_facts", "filled from Stage 4's conversion (people)"),
    ("followups", "filled from Stage 4's conversion (people)"),
    ("catch_ups", "filled from Stage 4's conversion (people)"),
    ("health_marks", "filled from Stage 4's conversion (health)"),
];

/// Tables new in this app that the import fills from the kept ones once they are copied, each with
/// how.
pub const DERIVED: &[(&str, &str)] = &[(
    "balance_figures",
    "one row per account with a real figure: its base at balance_as_of (the old app kept no earlier figures)",
)];

/// Removed features: their rows go to `removed-<day>.json` and nowhere else.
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
/// MCP's saved analyses) and `dismissed_recurring` are not named in the plan; they are kept as
/// pending so nothing is lost before a later stage decides.
pub const PENDING: &[&str] = &["card_events", "card_running_state", "dismissed_recurring", "analyses", "touches", "followups", "health_marks", "settings"];
pub const PENDING_PREFIXES: &[&str] = &["people", "person_", "diet_"];

/// SQLite's and sqlx's own tables, never data.
pub fn is_internal(name: &str) -> bool {
    name == "_sqlx_migrations" || name == "sqlite_sequence" || name.starts_with("sqlite_stat")
}

/// Where the old table `name` goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Fate {
    Kept,
    Removed,
    Pending,
    Internal,
    Unknown,
}

pub fn fate(name: &str) -> Fate {
    let listed = |names: &[&str], prefixes: &[&str]| names.contains(&name) || prefixes.iter().any(|p| name.starts_with(p));
    if KEPT.iter().any(|m| m.old == name) {
        Fate::Kept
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
        assert_eq!(fate("people"), Fate::Pending);
        assert_eq!(fate("person_facts"), Fate::Pending);
        assert_eq!(fate("discipline_perks"), Fate::Removed);
        assert_eq!(fate("joy_wants"), Fate::Removed);
        assert_eq!(fate("sqlite_stat4"), Fate::Internal);
        assert_eq!(fate("sqlite_sequence"), Fate::Internal);
        assert_eq!(fate("brand_new_feature"), Fate::Unknown);
    }
}

//! The one list of categories (S7-T4): 31 tags became 18 spending tags in 7 groups.

use super::*;

fn keys_in(g: Group) -> Vec<&'static str> {
    ALL.iter().filter(|c| c.group == Some(g)).map(|c| c.key).collect()
}

#[test]
fn the_groups_and_their_tags() {
    assert_eq!(keys_in(Group::Food), ["food", "groceries"]);
    assert_eq!(keys_in(Group::Travel), ["office_travel", "travel"]);
    assert_eq!(keys_in(Group::Dates), ["dates", "date_travel"]);
    assert_eq!(keys_in(Group::Home), ["bills", "rent", "household"]);
    assert_eq!(keys_in(Group::Me), ["shopping", "personal_care", "entertainment", "health"]);
    assert_eq!(keys_in(Group::People), ["people", "gifts", "donation"]);
    assert_eq!(keys_in(Group::Other), ["other", "fees", "cash"]);
    let ungrouped: Vec<&str> = ALL.iter().filter(|c| c.group.is_none()).map(|c| c.key).collect();
    assert_eq!(ungrouped, ["transfer", "income", "investments", "refund", "emi", "emi_purchase", "lent", "money_in_save", "money_in_spend", "uncategorized"]);
    assert_eq!(Group::ALL.map(Group::label), ["Food", "Travel", "Dates", "Home & bills", "Me", "People & giving", "Other"]);
}

#[test]
fn the_labels_the_owner_asked_for() {
    assert_eq!(label("food"), "Eating out");
    assert_eq!(label("travel"), "My travel");
    assert_eq!(label("office_travel"), "Office travel");
    assert_eq!(label("date_travel"), "Date travel");
    assert_eq!(label("entertainment"), "Fun");
    assert_eq!(label("unknown_word"), "unknown_word");
}

#[test]
fn the_merged_keys_are_gone_and_say_where_they_went() {
    for (old, new) in MERGED {
        assert!(!is_category(old), "{old}");
        assert!(is_category(new), "{new}");
    }
    assert_eq!(MERGED, [("transport", "travel"), ("fuel", "travel"), ("subscriptions", "bills"), ("education", "other")]);
    assert_eq!(ALL.len(), 29);
    let mut keys: Vec<&str> = ALL.iter().map(|c| c.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), ALL.len(), "each key once");
}

#[test]
fn spending_is_what_the_money_rules_always_said() {
    for c in ALL {
        let not = matches!(c.key, "transfer" | "income" | "investments" | "refund" | "emi_purchase" | "lent" | "money_in_save" | "money_in_spend");
        assert_eq!(c.spending, !not, "{}", c.key);
        assert_eq!(crate::rules::alerts::is_spending(c.key), c.spending);
    }
    // A grouped tag is always spending.
    assert!(ALL.iter().filter(|c| c.group.is_some()).all(|c| c.spending));
}

/// The migration that merged the old keys runs exactly this SQL (the importer runs it too).
#[test]
fn the_migration_is_the_merge_sql() {
    let migration = include_str!("../../migrations/20270101000053_simpler_tags.sql");
    assert!(migration.contains(MERGE_SQL.trim()), "the migration and MERGE_SQL differ");
}

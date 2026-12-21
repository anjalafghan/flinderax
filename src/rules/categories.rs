//! The categories a transaction, a payee, a payment or a wallet is filed under: the one list
//! (S7-T4). Each has a key (stored), a label (shown), the group it is shown under in Money ›
//! Spending and the pickers, and whether it is spending at all. The web reads this list from
//! `web/src/services/generated.ts` (written by `ts_bindings`); the connector's enum is tested
//! against it.

use serde::Serialize;

/// The umbrella a spending tag is shown under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Food,
    Travel,
    Dates,
    Home,
    Me,
    People,
    Other,
}

impl Group {
    pub const ALL: [Group; 7] = [Group::Food, Group::Travel, Group::Dates, Group::Home, Group::Me, Group::People, Group::Other];

    pub fn key(self) -> &'static str {
        match self {
            Group::Food => "food",
            Group::Travel => "travel",
            Group::Dates => "dates",
            Group::Home => "home",
            Group::Me => "me",
            Group::People => "people",
            Group::Other => "other",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::Food => "Food",
            Group::Travel => "Travel",
            Group::Dates => "Dates",
            Group::Home => "Home & bills",
            Group::Me => "Me",
            Group::People => "People & giving",
            Group::Other => "Other",
        }
    }
}

/// One category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Category {
    pub key: &'static str,
    pub label: &'static str,
    /// Its umbrella; `None` for money that is not spending, for EMIs (held on their own line) and for
    /// a row not filed yet.
    pub group: Option<Group>,
    /// Spending at all (`alerts::is_spending`): not a transfer, income, investment, refund, a buy put
    /// on EMI or money lent.
    pub spending: bool,
}

const fn spend(key: &'static str, label: &'static str, group: Group) -> Category {
    Category { key, label, group: Some(group), spending: true }
}

const fn not_spending(key: &'static str, label: &'static str) -> Category {
    Category { key, label, group: None, spending: false }
}

/// Every category, in the order the pickers show them (group by group, then the rest).
pub const ALL: &[Category] = &[
    spend("food", "Eating out", Group::Food),
    spend("groceries", "Groceries", Group::Food),
    spend("office_travel", "Office travel", Group::Travel),
    spend("travel", "My travel", Group::Travel),
    spend("dates", "Dates", Group::Dates),
    spend("date_travel", "Date travel", Group::Dates),
    spend("bills", "Bills", Group::Home),
    spend("rent", "Rent", Group::Home),
    spend("household", "Household", Group::Home),
    spend("shopping", "Shopping", Group::Me),
    spend("personal_care", "Personal care", Group::Me),
    spend("entertainment", "Fun", Group::Me),
    spend("health", "Health", Group::Me),
    spend("people", "People", Group::People),
    spend("gifts", "Gifts", Group::People),
    spend("donation", "Donation", Group::People),
    spend("other", "Other", Group::Other),
    spend("fees", "Fees", Group::Other),
    spend("cash", "Cash", Group::Other),
    not_spending("transfer", "Transfer"),
    not_spending("income", "Income"),
    not_spending("investments", "Investments"),
    not_spending("refund", "Refund"),
    // An EMI is spending held on its own line (`spending::PLAN_HELD`), shown under no group.
    Category { key: "emi", label: "EMI", group: None, spending: true },
    not_spending("emi_purchase", "Bought on EMI"),
    not_spending("lent", "Lent"),
    // Money that came into the spending account, said what it was ("What was it?", S7-T13): kept
    // as savings (it joins this month's savings move), or yours to spend this pay period.
    not_spending("money_in_save", "Money in, saved"),
    not_spending("money_in_spend", "Money in, to spend"),
    Category { key: "uncategorized", label: "Uncategorised", group: None, spending: true },
];

/// The keys merged away by migration `20270101000053_simpler_tags.sql`, and where they went. The
/// API refuses them (422); the pickers never offer them.
pub const MERGED: [(&str, &str); 4] = [("transport", "travel"), ("fuel", "travel"), ("subscriptions", "bills"), ("education", "other")];

/// The merge, as the migration runs it and the importer runs it again on a copy of the old app's
/// data. A spread "transport" payment is the office commute: it becomes office travel, not travel.
pub const MERGE_SQL: &str = "
UPDATE commitments SET category = 'office_travel' WHERE category = 'transport' AND spread = 1;
UPDATE transactions SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE transactions SET category = 'bills' WHERE category = 'subscriptions';
UPDATE transactions SET category = 'other' WHERE category = 'education';
UPDATE merchant_rules SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE merchant_rules SET category = 'bills' WHERE category = 'subscriptions';
UPDATE merchant_rules SET category = 'other' WHERE category = 'education';
UPDATE commitments SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE commitments SET category = 'bills' WHERE category = 'subscriptions';
UPDATE commitments SET category = 'other' WHERE category = 'education';
UPDATE accounts SET default_category = 'travel' WHERE default_category IN ('transport', 'fuel');
UPDATE accounts SET default_category = 'bills' WHERE default_category = 'subscriptions';
UPDATE accounts SET default_category = 'other' WHERE default_category = 'education';
UPDATE reserve_answers SET filed_from = 'travel' WHERE filed_from IN ('transport', 'fuel');
UPDATE reserve_answers SET filed_from = 'bills' WHERE filed_from = 'subscriptions';
UPDATE reserve_answers SET filed_from = 'other' WHERE filed_from = 'education';
";

pub fn find(key: &str) -> Option<&'static Category> {
    ALL.iter().find(|c| c.key == key)
}

/// A key the app files under.
pub fn is_category(key: &str) -> bool {
    find(key).is_some()
}

/// Its label; an unknown key as it is.
pub fn label(key: &str) -> &str {
    find(key).map_or(key, |c| c.label)
}

pub fn group_of(key: &str) -> Option<Group> {
    find(key).and_then(|c| c.group)
}

#[cfg(test)]
#[path = "categories_tests.rs"]
mod tests;

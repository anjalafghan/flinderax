//! Tests for `input.rs` (split out to keep it under its size).

use super::*;

#[test]
fn categories_map_to_default_buckets() {
    assert_eq!(default_bucket("sip"), Bucket::Savings);
    assert_eq!(default_bucket("rd"), Bucket::Savings);
    assert_eq!(default_bucket("subscription"), Bucket::Wants);
    assert_eq!(default_bucket("bills"), Bucket::Needs);
    assert_eq!(default_bucket("gym"), Bucket::Needs);
    for c in ["emi", "rent", "family", "phone", "internet", "transport", "car", "insurance", "health", "fees"] {
        assert_eq!(default_bucket(c), Bucket::Needs, "{c}");
    }
    for c in ["shopping", "dates", "gifts", "travel"] {
        assert_eq!(default_bucket(c), Bucket::Wants, "{c}");
    }
    assert_eq!(default_bucket("investment"), Bucket::Savings);
    assert_eq!(Bucket::parse("wants"), Some(Bucket::Wants));
    assert_eq!(Bucket::parse("nope"), None);
    assert_eq!(GoalBucket::parse("wants"), Some(GoalBucket::Wants));
    assert_eq!(Role::parse("reserve"), Role::Reserve);
    assert_eq!(Role::parse("savings"), Role::Other);
}

/// Section 2: an unlocked wallet is spending money beside the spending account (a top-up moves
/// money within the pool; a fare then spends it once), never the reserve.
#[test]
fn a_wallet_joins_the_spend_pool() {
    use crate::rules::money::test_fixtures::acct;
    let wallet = AccountIn { kind: Kind::Wallet, ..acct("rwallet", "RWallet", 22_188, false, Role::Other) };
    let accounts = vec![acct("hdfc", "HDFC", 100_000, false, Role::Spending), acct("kotak", "Kotak", 50_000, false, Role::Reserve), acct("fd", "FD", 9_000, true, Role::Other), wallet.clone()];
    let a = Accounts::of(&accounts);
    assert_eq!(a.spend.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["hdfc", "rwallet"]);
    assert_eq!(a.spend_balance(), 122_188);
    assert_eq!(a.reserve.len(), 1);
    // With no spending account, every unlocked account without a role is spending money, as before.
    let bare = vec![acct("sbi", "SBI", 10_000, false, Role::Other), wallet];
    assert_eq!(Accounts::of(&bare).spend.len(), 2);
}

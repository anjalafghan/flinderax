-- An opt-in reference payment, never a second ledger posting. Keep the confirmed
-- identity fixed so editing a historical payee cannot silently retrain the rule.
CREATE TABLE dates_credit_rules (
    user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    couple_id TEXT NOT NULL REFERENCES couples(couple_id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL UNIQUE REFERENCES transactions(txn_id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts(account_id) ON DELETE CASCADE,
    merchant TEXT NOT NULL CHECK(length(trim(merchant)) > 0),
    amount_paise INTEGER NOT NULL CHECK(amount_paise > 0),
    month TEXT NOT NULL CHECK(length(month)=7 AND date(month||'-01') IS NOT NULL)
);

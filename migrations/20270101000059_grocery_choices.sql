-- A choice annotates the existing ledger. A repayment never creates another credit.
CREATE TABLE grocery_choices (
    txn_id TEXT PRIMARY KEY REFERENCES transactions(txn_id) ON DELETE CASCADE,
    choice TEXT NOT NULL CHECK(choice IN ('personal','repaid')),
    amount_paise INTEGER NOT NULL CHECK(amount_paise > 0)
);

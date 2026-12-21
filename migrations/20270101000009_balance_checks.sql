-- Stage 2, Task 7. A bank text's "Avl Bal" checks the engine: the balance joy expected just
-- before the text (its real figure plus the moves since, plus the text's own amount) is kept with
-- the bank's figure, which joy then uses. The latest check of an account that disagrees is shown on
-- it; a later one that agrees clears it. A text older than the account's real figure, or at its
-- instant, checks nothing.
CREATE TABLE balance_checks (
    check_id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- The text that carried the bank's figure, while it exists.
    txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    -- The instant the bank's figure speaks for.
    at TEXT NOT NULL CHECK (at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    expected_paise INTEGER NOT NULL,
    bank_paise INTEGER NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_balance_checks_account ON balance_checks (account_id, at);
CREATE INDEX idx_balance_checks_txn ON balance_checks (txn_id);

-- S2-R18: an answer about a reserve's money that went before the questions' window covers money
-- gone with no withdrawal to show for it (an "Avl Bal" correction down) only up to what of that it
-- saw when it was given. Later such shortfall is asked again.
ALTER TABLE reserve_before_answers ADD COLUMN undated_paise INTEGER NOT NULL DEFAULT 0 CHECK (undated_paise >= 0);

-- How a balance is known (controller ruling R17). A *real* figure (the bank's "Avl Bal" in a text,
-- a statement's closing balance, a balance typed in) is the truth at its instant: `base_paise` at
-- `balance_as_of`, of kind `balance_source`. Amount-only moves (a text without "Avl Bal", a hand
-- entry, cash taken out into the wallet) are kept in `balance_moves` with the instant they speak
-- for. The balance shown, `balance_paise`, is the real figure plus every move dated after it (all
-- moves when there is none yet). A newer real figure supersedes the older one and only moves
-- dated after it still count; an older one is refused; a move never changes `balance_as_of`.
--
-- `balance_source = 'estimate'` is only ever a base carried over from the old app (its own
-- reckoning); this app no longer writes it.

ALTER TABLE accounts ADD COLUMN base_paise INTEGER NOT NULL DEFAULT 0;
UPDATE accounts SET base_paise = balance_paise;

CREATE TABLE balance_moves (
    move_id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- The instant the move speaks for (RFC 3339 UTC).
    at TEXT NOT NULL CHECK (at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    -- Signed: money in is positive.
    amount_paise INTEGER NOT NULL,
    -- The transaction that made it, while it exists.
    txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE INDEX idx_balance_moves_account ON balance_moves (account_id, at);
CREATE INDEX idx_balance_moves_txn ON balance_moves (txn_id);

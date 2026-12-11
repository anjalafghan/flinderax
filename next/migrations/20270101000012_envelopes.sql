-- Stage 3 (wants as envelopes), Task 1.
--
-- 1. An envelope (a want goal) may ask a set amount a month. NULL: follow its date, the Stage 2
--    pace. Every want goal starts NULL, so nothing it asks changes.
ALTER TABLE goals ADD COLUMN monthly_paise INTEGER CHECK (monthly_paise IS NULL OR monthly_paise >= 0);

-- 2. "I moved it" for a take back is a move of its own kind (F-C4): the tap ledger's matching,
--    partial cover and undo then hold for it too. SQLite can't widen a CHECK in place, so `moves`
--    is rebuilt (the 12 steps, inside the migration's transaction): every column, rowid, index and
--    key is kept; only the kind check widens. Its tap key names the new table, which the rename
--    turns into `moves`, so no row of the copy is touched when the old table goes. Keys are checked
--    at commit: a cover row may come before its tap in rowid order.
PRAGMA defer_foreign_keys = ON;

CREATE TABLE moves_new (
    move_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('card_bill', 'allocation', 'take_back')),
    -- card_bill: '<card_id>:<bill due date>'; allocation: the pay period's start date;
    -- take_back: the take back's id
    move_key TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise >= 0),
    mode TEXT NOT NULL CHECK (mode IN ('moved', 'already_covered', 'skipped')),
    from_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    to_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    idempotency_key TEXT,
    -- 'tap': "I moved"; 'bank': an untapped own-money credit (never adjusts balances).
    source TEXT NOT NULL DEFAULT 'tap' CHECK (source IN ('tap', 'bank')),
    to_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    from_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    -- A cover row (zero amount) of the tap it covers.
    tap_id TEXT REFERENCES moves_new (move_id) ON DELETE CASCADE,
    -- A cover row's share of its bank row (S3-R4); NULL: the whole row.
    covered_paise INTEGER CHECK (covered_paise IS NULL OR covered_paise >= 0),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
INSERT INTO moves_new (rowid, move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at,
                       idempotency_key, source, to_txn_id, from_txn_id, tap_id, covered_paise)
SELECT rowid, move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at,
       idempotency_key, source, to_txn_id, from_txn_id, tap_id, covered_paise
  FROM moves ORDER BY rowid;
DROP TABLE moves;
ALTER TABLE moves_new RENAME TO moves;
CREATE INDEX idx_moves_user_key ON moves (user_id, move_key);
CREATE UNIQUE INDEX moves_idempotency ON moves (user_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE INDEX idx_moves_to_txn ON moves (to_txn_id);
CREATE INDEX idx_moves_from_txn ON moves (from_txn_id);
CREATE INDEX idx_moves_tap ON moves (tap_id);

-- 3. Money taken back out of an envelope (or a treat from personal money, which names none).
--    Labels only: the take back's −amount is a goal contribution (`contribution_id`). The money
--    moves only when "I moved it" records a `moves` row of kind 'take_back' (`move_id`); undoing
--    that move un-moves the take back. `to_spending = 0`: left in savings, never moved.
CREATE TABLE take_backs (
    take_back_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE CASCADE,
    reason TEXT NOT NULL CHECK (reason IN ('take_back', 'pause', 'bought', 'treat')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    contribution_id INTEGER REFERENCES goal_contributions (id) ON DELETE SET NULL,
    to_spending INTEGER NOT NULL CHECK (to_spending IN (0, 1)),
    -- The local day it was taken back.
    on_day TEXT NOT NULL CHECK (on_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    move_id TEXT REFERENCES moves (move_id) ON DELETE SET NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    CHECK ((reason = 'treat') = (goal_id IS NULL))
);
CREATE INDEX idx_take_backs_user ON take_backs (user_id, move_id);
CREATE INDEX idx_take_backs_goal ON take_backs (goal_id);
CREATE INDEX idx_take_backs_contribution ON take_backs (contribution_id);
CREATE INDEX idx_take_backs_move ON take_backs (move_id);

-- A move is matched to the bank rows that show it happened: the credit into the account it went to
-- (to_txn_id) and the debit from the one it left (from_txn_id). source = 'bank' when joy made the
-- move itself from a credit nobody tapped "I moved" for; such a move never adjusts a balance, the
-- bank rows already did. A bank move whose credit is deleted stops counting (see handlers::moves).
ALTER TABLE moves ADD COLUMN source TEXT NOT NULL DEFAULT 'tap' CHECK (source IN ('tap', 'bank'));
ALTER TABLE moves ADD COLUMN to_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL;
ALTER TABLE moves ADD COLUMN from_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL;
CREATE INDEX idx_moves_to_txn ON moves (to_txn_id);
CREATE INDEX idx_moves_from_txn ON moves (from_txn_id);

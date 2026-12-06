-- A kept date can be paid for by more than one bank payment (an advance, then the dinner). Each link
-- is a row here; one transaction still pays for at most one date. The date's real cost is the sum of
-- its linked payments. Replaces joy_history.txn_id (one payment per date), whose links move here.
CREATE TABLE joy_history_txns (
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL UNIQUE REFERENCES transactions (txn_id) ON DELETE CASCADE,
    linked_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (history_id, txn_id)
);
INSERT INTO joy_history_txns (history_id, txn_id)
    SELECT h.id, h.txn_id FROM joy_history h JOIN transactions t ON t.txn_id = h.txn_id WHERE h.txn_id IS NOT NULL;
DROP INDEX joy_history_txn;
ALTER TABLE joy_history DROP COLUMN txn_id;

-- Pre-cutover round 2, Task 2.
--
-- 1. S5-R1: on a Kotak withdrawal, "Just spending" is the Myself pot, stored as its own kind,
--    `myself`. SQLite can't widen a CHECK in place, so `reserve_answers` is rebuilt (inside the
--    migration's transaction): every live column is kept, `landed_txn_id` included (migration 8,
--    S2-R15, PF-I3), with every rowid, and its index. No key points at `reserve_answers` (the
--    `answer_draws` table went in migration 6), so dropping the old table touches nothing else.
-- 2. Minor 1 (PF-I4): `filed_from` is the category an answer's "Dates" filing replaced, kept on the
--    answer's first part, so clearing it or answering something else puts the row back. NULL when
--    the answer filed nothing (rows filed before this have none, and are not put back).
-- `reserve_before_answers` is unchanged: `myself` is never an answer about money from before.
PRAGMA defer_foreign_keys = ON;

CREATE TABLE reserve_answers_new (
    answer_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL REFERENCES transactions (txn_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('want', 'want_from_savings', 'need', 'invested', 'moved_to_spending', 'myself')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE SET NULL,
    commitment_id TEXT REFERENCES commitments (commitment_id) ON DELETE SET NULL,
    -- The part's place in the split, from 0.
    position INTEGER NOT NULL CHECK (position >= 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    landed_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    filed_from TEXT,
    UNIQUE (txn_id, position)
);
INSERT INTO reserve_answers_new (rowid, answer_id, user_id, txn_id, kind, amount_paise, goal_id, commitment_id, position, created_at, landed_txn_id)
SELECT rowid, answer_id, user_id, txn_id, kind, amount_paise, goal_id, commitment_id, position, created_at, landed_txn_id
  FROM reserve_answers ORDER BY rowid;
DROP TABLE reserve_answers;
ALTER TABLE reserve_answers_new RENAME TO reserve_answers;
CREATE INDEX idx_reserve_answers_user ON reserve_answers (user_id, txn_id);

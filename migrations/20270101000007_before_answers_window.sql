-- Stage 2, Task 5 fix (S2-R17). An answer about a reserve's money that went before the questions'
-- window explains only money that left before that window's first day, so it keeps the day.
-- The table is rebuilt (SQLite can't add a NOT NULL column without a default); a row from before
-- this has the window of the day it was made (45 days back, as the window is).

CREATE TABLE reserve_before_answers_new (
    answer_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- One answer; its parts share it.
    batch_id TEXT NOT NULL,
    -- The first day of the questions' window when it was given: it explains money gone before it.
    window_start TEXT NOT NULL CHECK (window_start GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    kind TEXT NOT NULL CHECK (kind IN ('want', 'want_from_savings', 'need', 'invested', 'moved_to_spending')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE SET NULL,
    commitment_id TEXT REFERENCES commitments (commitment_id) ON DELETE SET NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    UNIQUE (batch_id, position)
);
INSERT INTO reserve_before_answers_new (answer_id, user_id, account_id, batch_id, window_start, kind, amount_paise, goal_id, commitment_id, position, created_at)
SELECT answer_id, user_id, account_id, batch_id, date(substr(created_at, 1, 10), '-44 days'), kind, amount_paise, goal_id, commitment_id, position, created_at
  FROM reserve_before_answers;
DROP TABLE reserve_before_answers;
ALTER TABLE reserve_before_answers_new RENAME TO reserve_before_answers;
CREATE INDEX idx_reserve_before_answers_user ON reserve_before_answers (user_id, account_id, created_at);

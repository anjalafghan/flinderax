-- Stage 2, Task 5: money leaving the reserve gets one question ("₹2,450 left Kotak on 8 Dec. What
-- was it?"). An answer is one or more parts (a split) that add up to the withdrawal; each part may
-- name the want goal or the bill / need goal it was for. Its draws say which earmarks the money came
-- out of: a goal's saved money, or a bill's set-aside for one due date. Answering, re-answering or
-- clearing moves no paise: only what the reserve's money is earmarked for changes.
--
-- Instants are TEXT RFC 3339 UTC `…Z` (GLOB-checked), `created_at` has no default (the app binds it
-- from its own clock, R19), days are 'YYYY-MM-DD'.

CREATE TABLE reserve_answers (
    answer_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL REFERENCES transactions (txn_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('want', 'want_from_savings', 'need', 'invested', 'moved_to_spending')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE SET NULL,
    commitment_id TEXT REFERENCES commitments (commitment_id) ON DELETE SET NULL,
    -- The part's place in the split, from 0.
    position INTEGER NOT NULL CHECK (position >= 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    UNIQUE (txn_id, position)
);
CREATE INDEX idx_reserve_answers_user ON reserve_answers (user_id, txn_id);

CREATE TABLE answer_draws (
    draw_id TEXT PRIMARY KEY,
    answer_id TEXT NOT NULL REFERENCES reserve_answers (answer_id) ON DELETE CASCADE,
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE CASCADE,
    commitment_id TEXT REFERENCES commitments (commitment_id) ON DELETE CASCADE,
    -- The due date whose set-aside it came out of (a bill's draws only).
    due_on TEXT CHECK (due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    -- The goal's monthly amount when it was answered: it refills at this pace (0 for a set-aside).
    refill_monthly_paise INTEGER NOT NULL CHECK (refill_monthly_paise >= 0),
    -- The withdrawal's day.
    on_day TEXT NOT NULL CHECK (on_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    CHECK ((goal_id IS NULL) <> (commitment_id IS NULL)),
    CHECK ((commitment_id IS NULL) = (due_on IS NULL))
);
CREATE INDEX idx_answer_draws_answer ON answer_draws (answer_id);
CREATE INDEX idx_answer_draws_goal ON answer_draws (goal_id);
CREATE INDEX idx_answer_draws_commitment ON answer_draws (commitment_id);

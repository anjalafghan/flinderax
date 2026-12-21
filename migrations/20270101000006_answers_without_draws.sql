-- Stage 2, Task 5 fix (S2-R13, S2-R12). An answer to a reserve question stores only its parts: the
-- engine works out the draws on every plan, replaying the answers oldest withdrawal first, so they
-- never depend on the order the answers were given. The stored draws go.
--
-- A reserve's gap that no question in the window explains is asked once as money that went before
-- the window ("₹X of Kotak money went before 27 Oct without an answer"). Its answers are kept per
-- account: each answer (a batch, one part) records how much of that money it was and what. As the
-- window slides only what is not yet answered is asked.
--
-- Instants are TEXT RFC 3339 UTC `…Z` (GLOB-checked), `created_at` has no default (R19).

DROP TABLE answer_draws;

CREATE TABLE reserve_before_answers (
    answer_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- One answer; its parts share it.
    batch_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('want', 'want_from_savings', 'need', 'invested', 'moved_to_spending')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE SET NULL,
    commitment_id TEXT REFERENCES commitments (commitment_id) ON DELETE SET NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    UNIQUE (batch_id, position)
);
CREATE INDEX idx_reserve_before_answers_user ON reserve_before_answers (user_id, account_id, created_at);

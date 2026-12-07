-- An account kept for Dates (a trips RD): payments into it come out of the Dates pot, not savings.
-- It replaces the partner's "straight to savings" part (COVERS_SAVINGS_<slot>), which goes.
ALTER TABLE accounts ADD COLUMN purpose TEXT CHECK (purpose IN ('dates'));
DELETE FROM joy_settings WHERE key LIKE 'COVERS_SAVINGS_%';

-- Goals that come round again (a perfume every 4 months, a yearly subscription): once bought, the
-- money saved is spent and the date moves on by repeat_months.
ALTER TABLE goals ADD COLUMN repeat_months INTEGER CHECK (repeat_months BETWEEN 1 AND 24);
-- move: this month's share goes to the reserve with the payday move; keep: it stays in the
-- spending account, set aside there, and you move it yourself if you like.
ALTER TABLE goals ADD COLUMN hold TEXT NOT NULL DEFAULT 'move' CHECK (hold IN ('move', 'keep'));

-- A goal skipped for one pay period (period_key = the period's first day): nothing is put in that
-- month, its date moved a month later, and its share is yours to spend.
CREATE TABLE goal_skips (
    goal_id TEXT NOT NULL REFERENCES goals (goal_id) ON DELETE CASCADE,
    period_key TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (goal_id, period_key)
);

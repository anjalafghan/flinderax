-- Goals are needs or wants. A needs goal (an emergency fund, insurance) is filled from savings by
-- priority; a wants goal (shoes) takes a monthly amount out of the spending allowance. Both reach
-- Kotak in the one monthly move. The "paid from spending" goals become wants goals.
ALTER TABLE goals ADD COLUMN bucket TEXT NOT NULL DEFAULT 'needs' CHECK (bucket IN ('needs', 'wants'));
UPDATE goals SET bucket = 'wants', from_spending = 0 WHERE from_spending = 1;

-- What the monthly move put into a goal: one row per goal per pay period, kept in step with the
-- move (an undone move takes its share back out). NULL for money put in by hand.
ALTER TABLE goal_contributions ADD COLUMN period_key TEXT;
CREATE UNIQUE INDEX idx_goal_contributions_period ON goal_contributions (goal_id, period_key) WHERE period_key IS NOT NULL;

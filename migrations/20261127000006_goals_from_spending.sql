-- A goal paid from Safe to Spend (a bag, a weekend), not from savings: it takes no share of the
-- monthly savings and is said beside Safe to Spend as already planned, never taken off it.
ALTER TABLE goals ADD COLUMN from_spending INTEGER NOT NULL DEFAULT 0 CHECK (from_spending IN (0, 1));

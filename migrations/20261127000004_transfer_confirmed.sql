-- When the person said what a credit into the reserve was for (POST /api/moves/purpose). A confirmed
-- transfer drops off the "Money moved" card; joy's own guesses stay on it until someone confirms them.
ALTER TABLE transactions ADD COLUMN transfer_confirmed_at INTEGER;

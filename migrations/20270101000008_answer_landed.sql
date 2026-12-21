-- A reserve withdrawal answered "Moved to HDFC" is paired with the one spending-account credit
-- that is that money arriving (Task 6, S2-R15): one to one, so a second credit of the same amount
-- (someone else's money) stays as it was filed. Kept on the answer's first part.
ALTER TABLE reserve_answers ADD COLUMN landed_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL;

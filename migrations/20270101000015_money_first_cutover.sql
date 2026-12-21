-- The person's own UPI note ("DATE FOOD"), filled from a statement only while blank (money-first cutover, D1).
ALTER TABLE transactions ADD COLUMN note TEXT;

-- "Not one date": Dates payments the person said were not one date, so the question stops (D7).
CREATE TABLE date_group_skips (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL REFERENCES transactions (txn_id) ON DELETE CASCADE,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, txn_id)
);

-- "Not a subscription": a repeating payment the Bills page stops offering as a fixed payment (the
-- old app's `dismissed_recurring`, restored). The merchant is normalised (`rules::alerts::normalize`).
-- Only a new table is added.
CREATE TABLE dismissed_recurring (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    merchant TEXT NOT NULL,
    dismissed_at TEXT NOT NULL CHECK (dismissed_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, merchant)
);

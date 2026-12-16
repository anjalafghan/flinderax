-- One row per person, digest slot and local day once that digest has gone out, so a second
-- scheduled call (a retry, a double cron) sends nothing. Claimed before sending and given back
-- when no device took it. Kept 14 days, pruned by the run.
CREATE TABLE push_sent (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    slot TEXT NOT NULL CHECK (slot IN ('morning', 'evening', 'weekly')),
    day TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    sent_at TEXT NOT NULL CHECK (sent_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, slot, day)
);

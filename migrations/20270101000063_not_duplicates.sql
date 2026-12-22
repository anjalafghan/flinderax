-- "Both are real": two records joy took for the same thing entered twice, which the person says are
-- two (`rules::money::duplicates`). `pair_key` is the two ids, the smaller first. Only a new table is
-- added.
CREATE TABLE not_duplicates (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    pair_key TEXT NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, pair_key)
);

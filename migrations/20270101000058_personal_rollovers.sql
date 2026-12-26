CREATE TABLE personal_rollovers (
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    total INTEGER NOT NULL CHECK(total>0),
    keep INTEGER NOT NULL CHECK(keep>=0 AND keep<=total),
    PRIMARY KEY(user_id, month)
);

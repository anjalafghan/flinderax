-- A planning review records assumptions, never a cash posting.
CREATE TABLE financial_profiles (
 user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
 revision INTEGER NOT NULL, profile TEXT NOT NULL
);
CREATE TABLE wealth_history (
 user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
 month TEXT NOT NULL, snapshot TEXT NOT NULL,
 PRIMARY KEY(user_id,month)
);

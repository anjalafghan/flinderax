-- Stage 3 fix wave (S3-R34): when a goal was put away. An answered withdrawal's draws are worked
-- out from the reserve as it stood just before it (S2-R45); a goal put away after that instant was
-- live then, so the replay counts it as live. NULL: live, or put away before this column (from the
-- old app), when nothing says when: such a goal stays put away in every replay, as before.
ALTER TABLE goals ADD COLUMN archived_at TEXT CHECK (archived_at IS NULL OR archived_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z');

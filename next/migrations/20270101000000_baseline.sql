-- Placeholder baseline so the migrator and the test harness have something to run.
-- Task 2 replaces this file with the real schema (nothing has been deployed yet).
CREATE TABLE IF NOT EXISTS app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

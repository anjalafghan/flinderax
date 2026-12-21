-- Stage 3 Task 0 (S2-R50, S3-PF-T0 F-I9). The figure history keeps the conventions of every other
-- table: `created_at` is when joy kept the figure, bound by the app from its clock (no default), and
-- both instants are RFC 3339 UTC (`…Z`). Triggers can't read the app clock, so they go: the app
-- writes each figure where it sets one (`db::ledger::set_balance`, which account create, typed
-- balances, bank texts and statements go through; the importer). The rows kept so far were written
-- by triggers with no record of when; each takes the instant it speaks for.
DROP TRIGGER trg_accounts_figure_insert;
DROP TRIGGER trg_accounts_figure_update;

CREATE TABLE balance_figures_new (
    figure_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- The instant the figure speaks for (RFC 3339 UTC), as `accounts.balance_as_of`.
    at TEXT NOT NULL CHECK (at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    paise INTEGER NOT NULL,
    source TEXT,
    -- When joy kept it (the app clock).
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
INSERT INTO balance_figures_new (figure_id, account_id, at, paise, source, created_at)
SELECT figure_id, account_id, at, paise, source, at FROM balance_figures ORDER BY figure_id;
DROP TABLE balance_figures;
ALTER TABLE balance_figures_new RENAME TO balance_figures;
CREATE INDEX idx_balance_figures_account ON balance_figures (account_id, at);

-- S3-R4 (fix round 3): a cover row (a ₹0 move tying a bank row to an "I moved" tap, `tap_id`)
-- records the tap's own share of that row. A transfer bigger than what the tap still had to see is
-- covered only in part; the rest is its own allocation (or, with no debit yet, an unclaimed
-- credit, S3-R5). NULL: the whole row (rows written before this, and rows that fit in full).
ALTER TABLE moves ADD COLUMN covered_paise INTEGER CHECK (covered_paise IS NULL OR covered_paise >= 0);

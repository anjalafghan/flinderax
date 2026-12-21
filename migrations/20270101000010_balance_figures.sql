-- Stage 2 final review (S2-R45). Every real figure an account has had (R17: the bank's "Avl Bal",
-- a statement's closing balance, a typed balance), kept when a newer one supersedes it, so an
-- answered reserve withdrawal is worked out from the balance as it stood just before it: the last
-- real figure at or before it plus the moves since. Written by the triggers below whenever an
-- account gets a real figure (`base_paise` at `balance_as_of`); never edited by the app.
CREATE TABLE balance_figures (
    figure_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    -- The instant the figure speaks for (RFC 3339 UTC), as `accounts.balance_as_of`.
    at TEXT NOT NULL,
    paise INTEGER NOT NULL,
    source TEXT
);
CREATE INDEX idx_balance_figures_account ON balance_figures (account_id, at);

INSERT INTO balance_figures (account_id, at, paise, source)
SELECT account_id, balance_as_of, base_paise, balance_source FROM accounts WHERE balance_as_of IS NOT NULL ORDER BY rowid;

CREATE TRIGGER trg_accounts_figure_insert AFTER INSERT ON accounts
WHEN NEW.balance_as_of IS NOT NULL
BEGIN
    INSERT INTO balance_figures (account_id, at, paise, source) VALUES (NEW.account_id, NEW.balance_as_of, NEW.base_paise, NEW.balance_source);
END;

CREATE TRIGGER trg_accounts_figure_update AFTER UPDATE OF base_paise, balance_as_of, balance_source ON accounts
WHEN NEW.balance_as_of IS NOT NULL
 AND (OLD.balance_as_of IS NOT NEW.balance_as_of OR OLD.base_paise IS NOT NEW.base_paise OR OLD.balance_source IS NOT NEW.balance_source)
BEGIN
    INSERT INTO balance_figures (account_id, at, paise, source) VALUES (NEW.account_id, NEW.balance_as_of, NEW.base_paise, NEW.balance_source);
END;

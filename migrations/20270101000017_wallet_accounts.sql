-- no-transaction
-- Simplify review, section 2: a wallet is an ordinary account.
--
-- 1. `kind` takes 'wallet' (money kept with a payee to spend there, a railway wallet). SQLite can't
--    widen a CHECK in place, so `accounts` is rebuilt (the 12 steps): every column, rowid, index
--    and trigger is kept. Twenty tables point at `accounts`, many ON DELETE CASCADE, and dropping a
--    table with keys on deletes what points at it; so keys are off for the rebuild. That can't be
--    changed inside a transaction, hence `no-transaction` and the explicit BEGIN / COMMIT here.
--    Nothing else changes, so every key still holds (checked before the commit).
-- 2. `text_names`: the words an issuer's texts call the account by when they print no digits
--    ("RWallet, IRCTC eWallet"; comma-separated, whole words, any case). NULL: none.
-- 3. `default_category`: the category its debits take when nothing else names one (a railway
--    wallet's fares: `office_travel`). NULL: none.
PRAGMA foreign_keys = OFF;

BEGIN;

CREATE TABLE accounts_new (
    account_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('bank', 'fd', 'rd', 'cash', 'wallet')),
    balance_paise INTEGER NOT NULL DEFAULT 0,
    locked INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1)),
    interest_bps INTEGER,          -- annual rate in basis points (FD / RD), informational
    maturity_date TEXT,            -- YYYY-MM-DD (FD / RD), informational
    role TEXT NOT NULL DEFAULT 'other' CHECK (role IN ('spending', 'reserve', 'other')),
    institution TEXT,
    renewal TEXT NOT NULL DEFAULT 'payout' CHECK (renewal IN ('payout', 'renew_principal', 'renew_all')),
    payout_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    last_4_digits TEXT,
    -- An RD / FD kept for Dates: payments into it come out of the Dates pot, not savings.
    purpose TEXT CHECK (purpose IN ('dates')),
    -- When the balance was last known, and how. Both empty until a balance is first set;
    -- 'estimate' is a balance moved by the app (an alert without "Avl Bal", an auto-posting).
    balance_as_of TEXT CHECK (balance_as_of IS NULL OR balance_as_of GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    balance_source TEXT CHECK (balance_source IN ('bank_text', 'statement', 'typed', 'estimate')),
    base_paise INTEGER NOT NULL DEFAULT 0,
    text_names TEXT,
    default_category TEXT,
    CHECK ((balance_as_of IS NULL) = (balance_source IS NULL)),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

INSERT INTO accounts_new (rowid, account_id, user_id, name, kind, balance_paise, locked, interest_bps, maturity_date, role, institution, renewal,
                          payout_account_id, last_4_digits, purpose, balance_as_of, balance_source, base_paise)
SELECT rowid, account_id, user_id, name, kind, balance_paise, locked, interest_bps, maturity_date, role, institution, renewal,
       payout_account_id, last_4_digits, purpose, balance_as_of, balance_source, base_paise
  FROM accounts ORDER BY rowid;

DROP TABLE accounts;
ALTER TABLE accounts_new RENAME TO accounts;

CREATE INDEX idx_accounts_user ON accounts (user_id);

CREATE TRIGGER trg_accounts_balance_insert AFTER INSERT ON accounts
BEGIN
    INSERT INTO balance_history (account_id, balance_paise) VALUES (NEW.account_id, NEW.balance_paise);
END;

CREATE TRIGGER trg_accounts_balance_update AFTER UPDATE OF balance_paise ON accounts
WHEN NEW.balance_paise <> OLD.balance_paise
BEGIN
    INSERT INTO balance_history (account_id, balance_paise) VALUES (NEW.account_id, NEW.balance_paise);
END;

-- Every key still holds: a row here stops the migration (a NULL is not a number).
CREATE TEMP TABLE wallet_fk_check (n INTEGER NOT NULL);
INSERT INTO wallet_fk_check SELECT CASE WHEN EXISTS (SELECT 1 FROM pragma_foreign_key_check) THEN NULL ELSE 0 END;
DROP TABLE wallet_fk_check;

COMMIT;

PRAGMA foreign_keys = ON;

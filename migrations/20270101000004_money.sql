-- Stage 2: the money tables the engine reads, taken from the old app's schema (as the production
-- copy has it) with every column and CHECK kept, except:
--   * instants are TEXT RFC 3339 UTC `…Z`, GLOB-checked; the importer converts the old ones;
--   * `created_at` is NOT NULL with no default: this app binds it from its own clock (R19);
--   * `commitments.tax_section` is gone (tax is removed; its values are in the import archive).
-- Days stay 'YYYY-MM-DD' and months 'YYYY-MM'. A commitment every few months is
-- `frequency = 'monthly'` with `every_months` 2-11 and a `first_month`; the frequency CHECK is not
-- widened (read it through `Freq::from_columns`).

-- ---------------------------------------------------------------------------------------------
-- Income and fixed payments
-- ---------------------------------------------------------------------------------------------

CREATE TABLE income_sources (
    income_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    day_of_month INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 31),
    account_id TEXT,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE SET NULL
);
CREATE INDEX idx_income_user ON income_sources (user_id);

CREATE TABLE commitments (
    commitment_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    day_of_month INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 31),
    -- The account it is paid from.
    account_id TEXT,
    category TEXT NOT NULL DEFAULT 'other',
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    start_month TEXT,              -- 'YYYY-MM', first month it applies
    end_month TEXT,                -- 'YYYY-MM', last month it applies (e.g. RD final instalment)
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    bucket TEXT NOT NULL DEFAULT 'needs' CHECK (bucket IN ('needs', 'savings', 'wants')),
    frequency TEXT NOT NULL DEFAULT 'monthly' CHECK (frequency IN ('monthly', 'yearly')),
    due_month INTEGER CHECK (due_month BETWEEN 1 AND 12),
    -- Where the money goes when it is one of your own accounts (an RD, a savings account).
    to_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    every_months INTEGER NOT NULL DEFAULT 1 CHECK (every_months BETWEEN 1 AND 11),
    first_month TEXT,              -- 'YYYY-MM', the first month of an every-few-months cadence
    waiting_from TEXT,             -- 'YYYY-MM', a payment put off: the cadence restarts here
    -- Paid in bits through the month by the spending account's debits of its category.
    spread INTEGER NOT NULL DEFAULT 0 CHECK (spread IN (0, 1)),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE SET NULL
);
CREATE INDEX idx_commitments_user ON commitments (user_id);

-- Money set aside in the reserve for one due date of a yearly bill (spare money applied).
CREATE TABLE bill_set_asides (
    set_aside_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    commitment_id TEXT NOT NULL REFERENCES commitments (commitment_id) ON DELETE CASCADE,
    due_on TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_bill_set_asides_user ON bill_set_asides (user_id, commitment_id);

-- ---------------------------------------------------------------------------------------------
-- Goals
-- ---------------------------------------------------------------------------------------------

CREATE TABLE goals (
    goal_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'custom' CHECK (kind IN ('emergency', 'custom')),
    target_paise INTEGER NOT NULL CHECK (target_paise > 0),
    target_date TEXT,                    -- 'YYYY-MM-DD'; NULL = no deadline
    priority INTEGER NOT NULL DEFAULT 1,
    account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,  -- where it's kept
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    from_spending INTEGER NOT NULL DEFAULT 0 CHECK (from_spending IN (0, 1)),
    bucket TEXT NOT NULL DEFAULT 'needs' CHECK (bucket IN ('needs', 'wants')),
    repeat_months INTEGER CHECK (repeat_months BETWEEN 1 AND 24),
    hold TEXT NOT NULL DEFAULT 'move' CHECK (hold IN ('move', 'keep'))
);
CREATE INDEX idx_goals_user ON goals (user_id, archived);

CREATE TABLE goal_contributions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    goal_id TEXT NOT NULL REFERENCES goals (goal_id) ON DELETE CASCADE,
    amount_paise INTEGER NOT NULL CHECK (amount_paise <> 0),  -- negative = taken back out
    on_day TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    period_key TEXT
);
CREATE INDEX idx_goal_contributions_goal ON goal_contributions (goal_id);
CREATE UNIQUE INDEX idx_goal_contributions_period ON goal_contributions (goal_id, period_key) WHERE period_key IS NOT NULL;

CREATE TABLE goal_skips (
    goal_id TEXT NOT NULL REFERENCES goals (goal_id) ON DELETE CASCADE,
    period_key TEXT NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (goal_id, period_key)
);

-- ---------------------------------------------------------------------------------------------
-- Moves between accounts and auto-postings
-- ---------------------------------------------------------------------------------------------

CREATE TABLE moves (
    move_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('card_bill', 'allocation')),
    -- card_bill: '<card_id>:<bill due date>'; allocation: the pay period's start date
    move_key TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise >= 0),
    mode TEXT NOT NULL CHECK (mode IN ('moved', 'already_covered', 'skipped')),
    from_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    to_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    idempotency_key TEXT,
    -- 'tap': "I moved"; 'bank': an untapped own-money credit (never adjusts balances).
    source TEXT NOT NULL DEFAULT 'tap' CHECK (source IN ('tap', 'bank')),
    to_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    from_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    -- A cover row (zero amount) of the tap it covers.
    tap_id TEXT REFERENCES moves (move_id) ON DELETE CASCADE,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_moves_user_key ON moves (user_id, move_key);
CREATE UNIQUE INDEX moves_idempotency ON moves (user_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE INDEX idx_moves_to_txn ON moves (to_txn_id);
CREATE INDEX idx_moves_from_txn ON moves (from_txn_id);
CREATE INDEX idx_moves_tap ON moves (tap_id);

CREATE TABLE auto_postings (
    user_id TEXT NOT NULL,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('income', 'commitment')),
    source_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    occurs_on TEXT NOT NULL,
    label TEXT NOT NULL,
    -- signed: + credit, - debit
    amount_paise INTEGER NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (source_id, occurs_on, account_id),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE CASCADE
);
CREATE INDEX idx_auto_postings_user ON auto_postings (user_id, occurs_on DESC, created_at DESC);

-- ---------------------------------------------------------------------------------------------
-- Cards
-- ---------------------------------------------------------------------------------------------

CREATE TABLE card_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    total_due_paise INTEGER NOT NULL,
    outstanding_paise INTEGER NOT NULL,
    unbilled_spent_paise INTEGER,
    unbilled_credit_paise INTEGER,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    is_starting INTEGER NOT NULL DEFAULT 0 CHECK (is_starting IN (0, 1)),
    statement_on TEXT,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE INDEX idx_card_snapshots_card ON card_snapshots (card_id, created_at DESC);

CREATE TABLE card_emis (
    emi_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    label TEXT NOT NULL,
    monthly_paise INTEGER NOT NULL,
    remaining_principal_paise INTEGER NOT NULL,
    months_left INTEGER NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    as_of_month TEXT,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE INDEX idx_card_emis_card ON card_emis (card_id);

CREATE TABLE pending_charges (
    charge_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    cleared_at TEXT CHECK (cleared_at IS NULL OR cleared_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE INDEX idx_pending_charges_card ON pending_charges (card_id);

-- ---------------------------------------------------------------------------------------------
-- Settings and the reminders feed
-- ---------------------------------------------------------------------------------------------

-- One row per person, rewritten in place (no created_at, as in the old app).
CREATE TABLE user_settings (
    user_id TEXT PRIMARY KEY,
    week_start INTEGER NOT NULL DEFAULT 1 CHECK (week_start BETWEEN 0 AND 6),
    recovery_months INTEGER NOT NULL DEFAULT 3 CHECK (recovery_months BETWEEN 1 AND 24),
    spending_paise INTEGER,
    allocation_day INTEGER NOT NULL DEFAULT 10 CHECK (allocation_day BETWEEN 1 AND 31),
    savings_floor_paise INTEGER,
    spending_bps INTEGER CHECK (spending_bps BETWEEN 0 AND 10000),
    auto_post INTEGER NOT NULL DEFAULT 1 CHECK (auto_post IN (0, 1)),
    -- Comma-separated names on the holder's own accounts: money to or from them is a transfer.
    holder_names TEXT NOT NULL DEFAULT '',
    eating_out_cap_paise INTEGER,
    feed_names INTEGER NOT NULL DEFAULT 0 CHECK (feed_names IN (0, 1)),
    green_per_week_paise INTEGER CHECK (green_per_week_paise > 0),
    pays_next_month_from_day INTEGER CHECK (pays_next_month_from_day BETWEEN 1 AND 31),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

-- The bills calendar feed: `token` is the secret in the subscribed link.
CREATE TABLE reminder_feeds (
    user_id TEXT PRIMARY KEY,
    token TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

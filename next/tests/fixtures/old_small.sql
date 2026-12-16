-- A small old (pre-rebuild) joy database for the importer tests.
-- Schema: the production schema (sqlite3 .schema of local-data/joy.db, applied up to old migration
-- 20261127000012), then the DDL of old migrations 13, 16, 17 and 18. Rows: written by hand below.
-- Lines marked 'newer-schema' are dropped by the tests that want a copy older than migration 13.

CREATE TABLE users (
    user_id TEXT PRIMARY KEY,
    user_name TEXT NOT NULL UNIQUE,
    user_password TEXT NOT NULL,
    user_role TEXT NOT NULL CHECK (user_role IN ('admin', 'user')),
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
, token_version INTEGER NOT NULL DEFAULT 0);
CREATE TABLE cards (
    card_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    card_name TEXT NOT NULL,
    card_bank TEXT NOT NULL,
    card_primary_color INTEGER NOT NULL,
    card_secondary_color INTEGER NOT NULL,
    last_4_digits TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP, statement_day INTEGER CHECK (statement_day BETWEEN 1 AND 31), due_day INTEGER CHECK (due_day BETWEEN 1 AND 31), credit_limit_paise INTEGER, pay_from_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_cards_user_id ON cards (user_id);
CREATE TABLE card_events (
    transaction_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    timestamp DATETIME DEFAULT CURRENT_TIMESTAMP, total_due_input_paise INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE TABLE card_running_state (
    card_id TEXT PRIMARY KEY,
    last_total_due_paise INTEGER NOT NULL DEFAULT 0, last_delta_paise INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE TABLE card_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    total_due_paise INTEGER NOT NULL,
    outstanding_paise INTEGER NOT NULL,
    unbilled_spent_paise INTEGER,
    unbilled_credit_paise INTEGER,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, is_starting INTEGER NOT NULL DEFAULT 0 CHECK (is_starting IN (0, 1)), statement_on TEXT,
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
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, as_of_month TEXT,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE INDEX idx_card_emis_card ON card_emis (card_id);
CREATE TABLE pending_charges (
    charge_id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    cleared_at DATETIME,
    FOREIGN KEY (card_id) REFERENCES cards (card_id) ON DELETE CASCADE
);
CREATE INDEX idx_pending_charges_card ON pending_charges (card_id);
CREATE TABLE accounts (
    account_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('bank', 'fd', 'rd', 'cash')),
    balance_paise INTEGER NOT NULL DEFAULT 0,
    locked INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0, 1)),
    interest_bps INTEGER,          -- annual rate in basis points (FD / RD), informational
    maturity_date TEXT,            -- YYYY-MM-DD (FD / RD), informational
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, role TEXT NOT NULL DEFAULT 'other' CHECK (role IN ('spending', 'reserve', 'other')), institution TEXT, renewal TEXT NOT NULL DEFAULT 'payout' CHECK (renewal IN ('payout', 'renew_principal', 'renew_all')), payout_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL, balance_set_on TEXT, last_4_digits TEXT,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_accounts_user ON accounts (user_id);
CREATE TABLE commitments (
    commitment_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    day_of_month INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 31),
    account_id TEXT,
    category TEXT NOT NULL DEFAULT 'other',
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    start_month TEXT,              -- 'YYYY-MM', first month it applies
    end_month TEXT,                -- 'YYYY-MM', last month it applies (e.g. RD final instalment)
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, bucket TEXT NOT NULL DEFAULT 'needs'
    CHECK (bucket IN ('needs', 'savings', 'wants')), frequency TEXT NOT NULL DEFAULT 'monthly' CHECK (frequency IN ('monthly', 'yearly')), due_month INTEGER CHECK (due_month BETWEEN 1 AND 12), to_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL, tax_section TEXT
    CHECK (tax_section IS NULL OR tax_section IN ('80C', '80CCD1B', '80D', 'HRA', '24B', 'other')), every_months INTEGER NOT NULL DEFAULT 1 CHECK (every_months BETWEEN 1 AND 11), first_month TEXT, waiting_from TEXT, spread INTEGER NOT NULL DEFAULT 0 CHECK (spread IN (0, 1)),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE SET NULL
);
CREATE INDEX idx_commitments_user ON commitments (user_id);
CREATE TABLE income_sources (
    income_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL,
    day_of_month INTEGER NOT NULL CHECK (day_of_month BETWEEN 1 AND 31),
    account_id TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE SET NULL
);
CREATE INDEX idx_income_user ON income_sources (user_id);
CREATE TABLE user_settings (
    user_id TEXT PRIMARY KEY,
    week_start INTEGER NOT NULL DEFAULT 1 CHECK (week_start BETWEEN 0 AND 6), recovery_months INTEGER NOT NULL DEFAULT 3
    CHECK (recovery_months BETWEEN 1 AND 24), spending_paise INTEGER, allocation_day INTEGER NOT NULL DEFAULT 10 CHECK (allocation_day BETWEEN 1 AND 31), savings_floor_paise INTEGER, spending_bps INTEGER CHECK (spending_bps BETWEEN 0 AND 10000), auto_post INTEGER NOT NULL DEFAULT 1 CHECK (auto_post IN (0, 1)), holder_names TEXT NOT NULL DEFAULT '', eating_out_cap_paise INTEGER, feed_names INTEGER NOT NULL DEFAULT 0 CHECK (feed_names IN (0, 1)),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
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
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, idempotency_key TEXT, source TEXT NOT NULL DEFAULT 'tap' CHECK (source IN ('tap', 'bank')), to_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL, from_txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL, tap_id TEXT REFERENCES moves (move_id) ON DELETE CASCADE,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_moves_user_key ON moves (user_id, move_key);
CREATE TABLE balance_history (
    history_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL,
    balance_paise INTEGER NOT NULL,
    recorded_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE CASCADE
);
CREATE INDEX idx_balance_history_account ON balance_history (account_id, recorded_at);
CREATE TRIGGER trg_accounts_balance_insert AFTER INSERT ON accounts
BEGIN
    INSERT INTO balance_history (account_id, balance_paise) VALUES (NEW.account_id, NEW.balance_paise);
END;
CREATE TRIGGER trg_accounts_balance_update AFTER UPDATE OF balance_paise ON accounts
WHEN NEW.balance_paise <> OLD.balance_paise
BEGIN
    INSERT INTO balance_history (account_id, balance_paise) VALUES (NEW.account_id, NEW.balance_paise);
END;
CREATE TABLE auto_postings (
    user_id TEXT NOT NULL,
    -- 'income' or 'commitment'
    source_kind TEXT NOT NULL CHECK (source_kind IN ('income', 'commitment')),
    source_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    occurs_on TEXT NOT NULL,
    label TEXT NOT NULL,
    -- signed: + credit, - debit
    amount_paise INTEGER NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (source_id, occurs_on, account_id),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    FOREIGN KEY (account_id) REFERENCES accounts (account_id) ON DELETE CASCADE
);
CREATE TABLE transactions (
    txn_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    occurred_on TEXT NOT NULL,                       -- 'YYYY-MM-DD'
    direction TEXT NOT NULL CHECK (direction IN ('debit', 'credit')),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    merchant TEXT,
    category TEXT NOT NULL DEFAULT 'uncategorized',
    card_id TEXT REFERENCES cards (card_id) ON DELETE SET NULL,
    account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    last4 TEXT,
    source TEXT NOT NULL CHECK (source IN ('sms', 'email', 'paste', 'manual')),
    raw_text TEXT,
    -- The bank reference when there is one, otherwise date/amount/last4/merchant: the same alert
    -- arriving twice (SMS and email) is stored once.
    dedupe_key TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, category_locked INTEGER NOT NULL DEFAULT 0 CHECK (category_locked IN (0, 1)), rrn TEXT, on_statement INTEGER NOT NULL DEFAULT 0 CHECK (on_statement IN (0, 1)), transfer_confirmed_at INTEGER, occurred_time TEXT,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    UNIQUE (user_id, dedupe_key)
);
CREATE INDEX idx_transactions_user_date ON transactions (user_id, occurred_on DESC);
CREATE TABLE merchant_rules (
    user_id TEXT NOT NULL,
    pattern TEXT NOT NULL,                           -- normalised: lower-case words
    category TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME, hits INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (user_id, pattern),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE TABLE ingest_keys (
    user_id TEXT PRIMARY KEY,
    key_hash TEXT NOT NULL UNIQUE,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_used_at DATETIME,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE TABLE couples (
    couple_id TEXT PRIMARY KEY,
    user_0 TEXT UNIQUE REFERENCES users (user_id) ON DELETE SET NULL,
    user_1 TEXT UNIQUE REFERENCES users (user_id) ON DELETE SET NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (user_1 IS NULL OR user_0 IS NULL OR user_1 <> user_0)
);
CREATE TABLE couple_invites (
    code_hash TEXT PRIMARY KEY,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    expires_at DATETIME NOT NULL,
    used_at DATETIME
);
CREATE TABLE joy_settings (
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (couple_id, key)
);
CREATE TABLE joy_activities (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id       TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    title           TEXT    NOT NULL,
    notes           TEXT    NOT NULL DEFAULT '',
    est_cost        INTEGER NOT NULL DEFAULT 0,
    setting         TEXT    NOT NULL,
    area            TEXT    NOT NULL DEFAULT '',
    venue           TEXT    NOT NULL DEFAULT '',
    lat             REAL,
    lng             REAL,
    duration        TEXT    NOT NULL,
    tags            TEXT    NOT NULL DEFAULT '',
    energy          TEXT    NOT NULL DEFAULT 'med',
    added_by        TEXT    NOT NULL DEFAULT '',
    archived        INTEGER NOT NULL DEFAULT 0,
    times_done      INTEGER NOT NULL DEFAULT 0,
    last_done_at    INTEGER,
    last_skipped_at INTEGER,
    created_at      INTEGER NOT NULL DEFAULT (unixepoch()),
    generated       INTEGER NOT NULL DEFAULT 0,
    closed_days     TEXT    NOT NULL DEFAULT '',
    season_from     INTEGER,
    season_to       INTEGER,
    est_from_actual INTEGER NOT NULL DEFAULT 0,
    hours           TEXT    NOT NULL DEFAULT '',
    best_time       TEXT    NOT NULL DEFAULT '',
    minutes         INTEGER,
    booking         TEXT    NOT NULL DEFAULT '',
    book_ahead_days INTEGER,
    cover           TEXT    NOT NULL DEFAULT '',
    bring           TEXT    NOT NULL DEFAULT '',
    station         TEXT    NOT NULL DEFAULT '',
    station_walk_min INTEGER,
    share_token     TEXT
, custom INTEGER NOT NULL DEFAULT 0, share_expires_at INTEGER, url TEXT NOT NULL DEFAULT '', verified_at INTEGER, starter INTEGER NOT NULL DEFAULT 0);
CREATE INDEX joy_activities_couple ON joy_activities (couple_id, archived);
CREATE UNIQUE INDEX joy_activities_share_token ON joy_activities (share_token) WHERE share_token IS NOT NULL;
CREATE TABLE joy_history (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id    TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    activity_id  INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    picked_at    INTEGER NOT NULL DEFAULT (unixepoch()),
    outcome      TEXT    NOT NULL,
    rating       INTEGER,
    note         TEXT    NOT NULL DEFAULT '',
    drawn_by     INTEGER,
    planned_at   INTEGER,
    surprise     INTEGER NOT NULL DEFAULT 0,
    revealed     INTEGER NOT NULL DEFAULT 0,
    has_photo    INTEGER NOT NULL DEFAULT 0,
    est_cost     INTEGER,
    actual_cost  INTEGER,
    cab_fare_0   INTEGER,
    cab_est_0    INTEGER,
    cab_fare_1   INTEGER,
    cab_est_1    INTEGER,
    from_savings INTEGER,
    plan_b       INTEGER REFERENCES joy_activities (id) ON DELETE SET NULL,
    day_kind     TEXT    NOT NULL DEFAULT '',
    share_token  TEXT
, confirmed_at INTEGER, share_expires_at INTEGER, hero_photo_id INTEGER);
CREATE INDEX joy_history_couple ON joy_history (couple_id, picked_at DESC);
CREATE UNIQUE INDEX joy_history_share_token ON joy_history (share_token) WHERE share_token IS NOT NULL;
CREATE TABLE joy_pairs (
    a_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    b_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    PRIMARY KEY (a_id, b_id),
    CHECK (a_id < b_id)
);
CREATE TABLE joy_vetoes (
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    person      INTEGER NOT NULL CHECK (person IN (0, 1)),
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (activity_id, person)
);
CREATE TABLE joy_checkins (
    couple_id    TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    who          INTEGER NOT NULL CHECK (who IN (0, 1)),
    day          TEXT    NOT NULL,
    energy       TEXT    NOT NULL,
    budget       INTEGER,
    max_duration TEXT    NOT NULL DEFAULT '',
    reach        TEXT    NOT NULL DEFAULT 'far',
    vibe         TEXT    NOT NULL DEFAULT '',
    at           INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (couple_id, who, day)
);
CREATE TABLE joy_other_spending (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    amount    INTEGER NOT NULL CHECK (amount > 0),
    note      TEXT    NOT NULL DEFAULT '',
    spent_on  TEXT    NOT NULL DEFAULT (date('now', 'localtime'))
);
CREATE TABLE joy_month_budget (
    couple_id TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    month     TEXT    NOT NULL,
    base      INTEGER NOT NULL,
    carry     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (couple_id, month)
);
CREATE TABLE joy_memories (
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    who        INTEGER NOT NULL CHECK (who IN (0, 1)),
    line       TEXT    NOT NULL,
    at         INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (history_id, who)
);
CREATE TABLE joy_savings (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    amount    INTEGER NOT NULL CHECK (amount != 0),
    kind      TEXT    NOT NULL DEFAULT 'add',
    note      TEXT    NOT NULL DEFAULT '',
    on_day    TEXT    NOT NULL DEFAULT (date('now', 'localtime'))
);
CREATE TABLE joy_tasks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    who        INTEGER NOT NULL CHECK (who IN (0, 1)),
    task       TEXT    NOT NULL,
    due        TEXT    NOT NULL DEFAULT '',
    done_at    INTEGER
);
CREATE INDEX joy_tasks_history ON joy_tasks (history_id);
CREATE TABLE joy_regulars (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id  TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    title      TEXT    NOT NULL,
    place      TEXT    NOT NULL DEFAULT '',
    maps_url   TEXT    NOT NULL DEFAULT '',
    weekdays   TEXT    NOT NULL,
    usual_cost INTEGER NOT NULL DEFAULT 0 CHECK (usual_cost >= 0),
    active     INTEGER NOT NULL DEFAULT 1,
    since      TEXT    NOT NULL DEFAULT (date('now', 'localtime'))
);
CREATE TABLE joy_regular_visits (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    regular_id INTEGER NOT NULL REFERENCES joy_regulars (id) ON DELETE CASCADE,
    day        TEXT    NOT NULL,
    status     TEXT    NOT NULL CHECK (status IN ('went', 'skipped')),
    place      TEXT    NOT NULL DEFAULT '',
    amount     INTEGER NOT NULL DEFAULT 0 CHECK (amount >= 0),
    has_photo  INTEGER NOT NULL DEFAULT 0, history_id INTEGER REFERENCES joy_history (id) ON DELETE SET NULL,
    UNIQUE (regular_id, day)
);
CREATE INDEX joy_regular_visits_day ON joy_regular_visits (day);
CREATE TABLE joy_seed_activities (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', est_cost INTEGER NOT NULL DEFAULT 0, setting TEXT NOT NULL,
    area TEXT NOT NULL DEFAULT '', venue TEXT NOT NULL DEFAULT '', lat REAL, lng REAL, duration TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '', energy TEXT NOT NULL DEFAULT 'med', added_by TEXT NOT NULL DEFAULT '',
    generated INTEGER NOT NULL DEFAULT 0, closed_days TEXT NOT NULL DEFAULT '', season_from INTEGER, season_to INTEGER,
    hours TEXT NOT NULL DEFAULT '', best_time TEXT NOT NULL DEFAULT '', minutes INTEGER, booking TEXT NOT NULL DEFAULT '',
    book_ahead_days INTEGER, cover TEXT NOT NULL DEFAULT '', bring TEXT NOT NULL DEFAULT '', station TEXT NOT NULL DEFAULT '',
    station_walk_min INTEGER
, pack TEXT NOT NULL DEFAULT 'mumbai');
CREATE TABLE dismissed_recurring (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    merchant TEXT NOT NULL,              -- normalised, as alerts::normalize gives it
    dismissed_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, merchant)
);
CREATE TABLE goals (
    goal_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- emergency | custom
    kind TEXT NOT NULL DEFAULT 'custom' CHECK (kind IN ('emergency', 'custom')),
    target_paise INTEGER NOT NULL CHECK (target_paise > 0),
    target_date TEXT,                    -- 'YYYY-MM-DD'; NULL = no deadline
    priority INTEGER NOT NULL DEFAULT 1,
    account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,  -- where it's kept
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
, from_spending INTEGER NOT NULL DEFAULT 0 CHECK (from_spending IN (0, 1)), bucket TEXT NOT NULL DEFAULT 'needs' CHECK (bucket IN ('needs', 'wants')));
CREATE INDEX idx_goals_user ON goals (user_id, archived);
CREATE TABLE goal_contributions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    goal_id TEXT NOT NULL REFERENCES goals (goal_id) ON DELETE CASCADE,
    amount_paise INTEGER NOT NULL CHECK (amount_paise <> 0),  -- negative = taken back out
    on_day TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
, period_key TEXT);
CREATE INDEX idx_goal_contributions_goal ON goal_contributions (goal_id);
CREATE TABLE tax_entries (
    entry_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    fy TEXT NOT NULL,                                -- '2026-27' (April to March)
    section TEXT NOT NULL CHECK (section IN ('80C', '80CCD1B', '80D', 'HRA', '24B', 'other')),
    label TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise >= 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_tax_entries_user_fy ON tax_entries (user_id, fy);
CREATE TABLE joy_settlements (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    payer INTEGER NOT NULL CHECK (payer IN (0, 1)),   -- who paid the other back
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    on_day TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_joy_settlements_couple ON joy_settlements (couple_id);
CREATE TABLE life_profiles (
    user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    profile_json TEXT NOT NULL,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_transactions_user_rrn ON transactions (user_id, rrn);
CREATE TABLE statement_imports (
    import_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    card_id TEXT REFERENCES cards (card_id) ON DELETE SET NULL,
    first_date TEXT,                                 -- 'YYYY-MM-DD'
    last_date TEXT,                                  -- 'YYYY-MM-DD'
    rows INTEGER NOT NULL,
    opening_paise INTEGER,                           -- NULL when the file has no balance column
    closing_paise INTEGER,
    chain_ok INTEGER NOT NULL DEFAULT 0 CHECK (chain_ok IN (0, 1)),
    imported_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_statement_imports_user ON statement_imports (user_id, imported_at DESC);
CREATE INDEX idx_card_events_card_time ON card_events (card_id, timestamp);
CREATE INDEX joy_history_activity ON joy_history (activity_id, outcome);
CREATE INDEX joy_history_plan_b ON joy_history (plan_b);
CREATE INDEX joy_pairs_b ON joy_pairs (b_id);
CREATE INDEX idx_transactions_user_category ON transactions (user_id, category);
CREATE INDEX idx_transactions_card ON transactions (card_id);
CREATE INDEX idx_transactions_account ON transactions (account_id);
CREATE INDEX idx_auto_postings_user ON auto_postings (user_id, occurs_on DESC, created_at DESC);
CREATE INDEX joy_regulars_couple ON joy_regulars (couple_id);
CREATE INDEX joy_savings_couple ON joy_savings (couple_id);
CREATE INDEX joy_other_spending_couple ON joy_other_spending (couple_id);
CREATE INDEX couple_invites_couple ON couple_invites (couple_id);
CREATE TABLE statement_profiles (
    user_id TEXT NOT NULL,
    signature TEXT NOT NULL,
    mapping_json TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, signature),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE TABLE checkins (
    checkin_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    done_on TEXT NOT NULL,          -- 'YYYY-MM-DD'
    period_start TEXT NOT NULL,     -- 'YYYY-MM-DD'
    period_end TEXT NOT NULL,       -- 'YYYY-MM-DD'
    summary_json TEXT NOT NULL,     -- the QuarterReport at the time
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, forecast_json TEXT,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_checkins_user ON checkins (user_id, done_on DESC);
CREATE TABLE reminder_feeds (
    user_id TEXT PRIMARY KEY,
    token TEXT NOT NULL UNIQUE,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE TABLE joy_history_photos (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    history_id INTEGER NOT NULL REFERENCES joy_history(id) ON DELETE CASCADE,
    file       TEXT    NOT NULL,
    added_at   INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_history_photos_by_history ON joy_history_photos (history_id, id);
CREATE TABLE diet_habits (
    habit_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    preset_key TEXT,
    target_days INTEGER NOT NULL CHECK (target_days BETWEEN 1 AND 7),
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    sort INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_diet_habits_user ON diet_habits (user_id, active);
CREATE TABLE diet_weeks (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    week_start TEXT NOT NULL,
    feel INTEGER CHECK (feel BETWEEN 1 AND 5),
    note TEXT NOT NULL DEFAULT '',
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, prep_hours_x10 INTEGER CHECK (prep_hours_x10 BETWEEN 0 AND 1680),
    PRIMARY KEY (user_id, week_start)
);
CREATE TABLE diet_week_habits (
    user_id TEXT NOT NULL,
    week_start TEXT NOT NULL,
    habit_id TEXT NOT NULL REFERENCES diet_habits (habit_id) ON DELETE CASCADE,
    days_hit INTEGER NOT NULL CHECK (days_hit BETWEEN 0 AND 7),
    PRIMARY KEY (user_id, week_start, habit_id),
    FOREIGN KEY (user_id, week_start) REFERENCES diet_weeks (user_id, week_start) ON DELETE CASCADE
);
CREATE TABLE health_marks (
    mark_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('weight', 'waist', 'checkup')),
    measured_on TEXT NOT NULL,
    value_x10 INTEGER,
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_health_marks_user ON health_marks (user_id, kind, measured_on DESC);
CREATE TABLE people (
    person_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    circle TEXT NOT NULL CHECK (circle IN ('family', 'close', 'friend', 'work', 'other')),
    every_days INTEGER CHECK (every_days BETWEEN 7 AND 365),
    last_contact_on TEXT,
    note TEXT NOT NULL DEFAULT '',
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_people_user ON people (user_id, archived);
CREATE TABLE person_dates (
    date_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('birthday', 'anniversary', 'remembrance', 'other')),
    label TEXT NOT NULL DEFAULT '',
    month INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12),
    day INTEGER NOT NULL CHECK (day BETWEEN 1 AND 31),
    year INTEGER,
    remind_days INTEGER NOT NULL DEFAULT 7 CHECK (remind_days BETWEEN 0 AND 60),
    gift_budget_paise INTEGER CHECK (gift_budget_paise > 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_person_dates_user ON person_dates (user_id, month, day);
CREATE TABLE touches (
    touch_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    on_day TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('call', 'visit', 'message', 'met')),
    cost_paise INTEGER CHECK (cost_paise > 0),
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_touches_person ON touches (person_id, on_day DESC);
CREATE INDEX idx_touches_user ON touches (user_id, on_day);
CREATE TABLE gifts (
    gift_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    date_id TEXT REFERENCES person_dates (date_id) ON DELETE SET NULL,
    for_year INTEGER,
    status TEXT NOT NULL DEFAULT 'idea' CHECK (status IN ('idea', 'bought', 'given')),
    title TEXT NOT NULL,
    amount_paise INTEGER CHECK (amount_paise > 0),
    on_day TEXT,
    txn_id TEXT REFERENCES transactions (txn_id) ON DELETE SET NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_gifts_user ON gifts (user_id, status);
CREATE INDEX idx_gifts_person ON gifts (person_id);
CREATE TABLE gift_seasons (
    season_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    month INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12),
    budget_paise INTEGER NOT NULL CHECK (budget_paise > 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_gift_seasons_user ON gift_seasons (user_id);
CREATE TABLE life_choices (
    choice_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    choice_json TEXT NOT NULL,
    in_plan INTEGER NOT NULL DEFAULT 0 CHECK (in_plan IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_life_choices_user ON life_choices (user_id);
CREATE TABLE job_leads (
    lead_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    company TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT '',
    stage TEXT NOT NULL DEFAULT 'idea' CHECK (stage IN ('idea', 'applied', 'interview', 'offer', 'closed')),
    take_home_paise INTEGER CHECK (take_home_paise > 0),   -- monthly, expected or offered
    next_step TEXT NOT NULL DEFAULT '',
    next_on TEXT,                                          -- 'YYYY-MM-DD'
    note TEXT NOT NULL DEFAULT '',
    updated_on TEXT NOT NULL,                              -- 'YYYY-MM-DD'
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_job_leads_user ON job_leads (user_id, stage);
CREATE TABLE reward_settings (
    user_id TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    monthly_cap_paise INTEGER CHECK (monthly_cap_paise IS NULL OR monthly_cap_paise >= 0)
, fund_since TEXT);
CREATE INDEX joy_regular_visits_history ON joy_regular_visits (history_id);
CREATE TABLE followups (
    followup_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 400),
    due_on TEXT,
    done_on TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_followups_user ON followups (user_id, done_on, due_on);
CREATE INDEX idx_followups_person ON followups (person_id);
CREATE TABLE person_facts (
    fact_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 400),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_person_facts_person ON person_facts (person_id);
CREATE INDEX idx_person_facts_user ON person_facts (user_id);
CREATE TABLE joy_peeks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    who INTEGER CHECK (who IN (0, 1)),
    reason TEXT NOT NULL DEFAULT '' CHECK (reason IN ('', 'not_tonight', 'too_far', 'too_pricey', 'not_my_thing')),
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_peeks_couple ON joy_peeks (couple_id, at DESC);
CREATE INDEX joy_peeks_activity ON joy_peeks (activity_id);
CREATE UNIQUE INDEX moves_idempotency ON moves (user_id, idempotency_key) WHERE idempotency_key IS NOT NULL;
CREATE TABLE unrecognized_alerts (
    alert_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'sms',
    received_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (user_id, text)
);
CREATE INDEX unrecognized_alerts_user ON unrecognized_alerts (user_id, received_at DESC);
CREATE TABLE whatif_scenarios (
    user_id TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    drafts_json TEXT NOT NULL DEFAULT '[]',
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE joy_wants (
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    person INTEGER NOT NULL CHECK (person IN (0, 1)),
    level TEXT NOT NULL CHECK (level IN ('want', 'fine', 'no')),
    PRIMARY KEY (activity_id, person)
);
CREATE TABLE couple_goals (
    goal_id TEXT PRIMARY KEY,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    target_paise INTEGER NOT NULL CHECK (target_paise > 0),
    target_date TEXT,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_by TEXT REFERENCES users (user_id) ON DELETE SET NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX couple_goals_couple ON couple_goals (couple_id, archived);
CREATE TABLE couple_goal_contributions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    goal_id TEXT NOT NULL REFERENCES couple_goals (goal_id) ON DELETE CASCADE,
    user_id TEXT REFERENCES users (user_id) ON DELETE SET NULL,
    -- Their name when they paid, so a deleted account's payments still read as theirs.
    name TEXT NOT NULL DEFAULT '',
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    on_day TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX couple_goal_contributions_goal ON couple_goal_contributions (goal_id);
CREATE TABLE idempotency_keys (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    -- 0 while the first request is still running
    status INTEGER NOT NULL DEFAULT 0,
    body TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, key)
);
CREATE INDEX idempotency_keys_age ON idempotency_keys (created_at);
CREATE TABLE push_subscriptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    endpoint TEXT NOT NULL UNIQUE,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX push_subscriptions_user ON push_subscriptions (user_id);
CREATE TABLE joy_draws (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    who INTEGER CHECK (who IN (0, 1)),
    probability REAL NOT NULL CHECK (probability > 0 AND probability <= 1),
    pool_size INTEGER NOT NULL CHECK (pool_size >= 1),
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_draws_couple ON joy_draws (couple_id, at DESC);
CREATE INDEX joy_draws_activity ON joy_draws (activity_id);
CREATE TABLE goal_items (
    item_id TEXT PRIMARY KEY,
    goal_id TEXT NOT NULL REFERENCES couple_goals (goal_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    category TEXT NOT NULL DEFAULT 'misc' CHECK (category IN ('venue', 'catering', 'clothes', 'jewellery', 'photography', 'travel', 'misc')),
    estimate_paise INTEGER NOT NULL DEFAULT 0 CHECK (estimate_paise >= 0),
    quote_paise INTEGER CHECK (quote_paise IS NULL OR quote_paise >= 0),
    vendor TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX goal_items_goal ON goal_items (goal_id, archived);
CREATE TABLE goal_milestones (
    milestone_id TEXT PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES goal_items (item_id) ON DELETE CASCADE,
    due_on TEXT,
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    paid_on TEXT,
    paid_by TEXT REFERENCES users (user_id) ON DELETE SET NULL,
    -- A bank text this payment was matched to, when one was linked.
    transaction_id TEXT,
    -- The contribution recorded when it was paid; taking the payment back removes it.
    contribution_id INTEGER,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX goal_milestones_item ON goal_milestones (item_id);
CREATE INDEX goal_milestones_due ON goal_milestones (paid_on, due_on);
CREATE TABLE education_plan (
    user_id TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    child_birth_year INTEGER NOT NULL,
    stages_json TEXT NOT NULL,
    inflation_bps INTEGER NOT NULL CHECK (inflation_bps BETWEEN 0 AND 2000),
    return_bps INTEGER NOT NULL CHECK (return_bps BETWEEN 0 AND 3000),
    corpus_paise INTEGER NOT NULL DEFAULT 0 CHECK (corpus_paise >= 0),
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE planned_outflows (
    outflow_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    label TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80),
    on_day TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    direction TEXT NOT NULL DEFAULT 'out' CHECK (direction IN ('out', 'in')),
    kind TEXT NOT NULL DEFAULT 'other' CHECK (kind IN ('premium', 'tax', 'fee', 'maturity', 'wedding', 'other')),
    yearly INTEGER NOT NULL DEFAULT 0 CHECK (yearly IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX planned_outflows_user ON planned_outflows (user_id, on_day);
CREATE TABLE activity_log (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('statement', 'txn', 'checkin')),
    day TEXT NOT NULL,
    ref_id TEXT NOT NULL,
    points INTEGER NOT NULL CHECK (points >= 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, kind, day, ref_id)
);
CREATE INDEX idx_activity_log_user_day ON activity_log (user_id, day);
CREATE TABLE analyses (
    analysis_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'connector',
    created_on TEXT NOT NULL
);
CREATE INDEX idx_analyses_user_created ON analyses (user_id, created_on);
CREATE TABLE rewards (
    reward_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    cost_paise INTEGER NOT NULL DEFAULT 0 CHECK (cost_paise >= 0),
    trigger_kind TEXT NOT NULL CHECK (trigger_kind IN ('goal', 'streak', 'wish')),
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE CASCADE,
    goal_pct INTEGER CHECK (goal_pct IN (25, 50, 75, 100)),
    streak_kind TEXT CHECK (streak_kind IN ('logging', 'saved', 'dates', 'activity')),
    streak_target INTEGER CHECK (streak_target BETWEEN 1 AND 3650),
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK (
        (trigger_kind = 'goal' AND goal_id IS NOT NULL AND goal_pct IS NOT NULL AND streak_kind IS NULL AND streak_target IS NULL)
        OR (trigger_kind = 'streak' AND streak_kind IS NOT NULL AND streak_target IS NOT NULL AND goal_id IS NULL AND goal_pct IS NULL)
        OR (trigger_kind = 'wish' AND goal_id IS NULL AND goal_pct IS NULL AND streak_kind IS NULL AND streak_target IS NULL)
    )
);
CREATE INDEX idx_rewards_user ON rewards (user_id, archived);
CREATE TABLE reward_claims (
    reward_id TEXT PRIMARY KEY REFERENCES rewards (reward_id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    cost_paise INTEGER NOT NULL CHECK (cost_paise >= 0),
    claimed_on TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    from_wallet INTEGER NOT NULL DEFAULT 0 CHECK (from_wallet IN (0, 1))
);
CREATE INDEX idx_reward_claims_user ON reward_claims (user_id, claimed_on);
CREATE TABLE reward_months (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    score_bps INTEGER NOT NULL CHECK (score_bps BETWEEN 0 AND 10000),
    earned_paise INTEGER NOT NULL CHECK (earned_paise >= 0),
    saved_paise INTEGER NOT NULL CHECK (saved_paise >= 0),
    payout_paise INTEGER NOT NULL CHECK (payout_paise BETWEEN 0 AND 200000),
    detail_json TEXT NOT NULL DEFAULT '{}',
    settled_on TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, month)
);
CREATE TABLE balance_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    as_of TEXT NOT NULL,                                  -- 'YYYY-MM-DD', the bank's date
    balance_paise INTEGER NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('alert', 'statement', 'typed')),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (account_id, as_of, source, balance_paise)
);
CREATE INDEX idx_balance_snapshots_account ON balance_snapshots (account_id, as_of);
CREATE INDEX idx_balance_snapshots_user ON balance_snapshots (user_id);
CREATE TABLE api_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    last_used_at INTEGER,
    expires_at INTEGER,
    revoked_at INTEGER
);
CREATE INDEX api_tokens_user_created ON api_tokens(user_id, created_at DESC);
CREATE TABLE audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    token_id TEXT NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    method TEXT NOT NULL,
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX audit_log_user_created ON audit_log(user_id, created_at DESC);
CREATE TABLE server_errors (
    day TEXT NOT NULL,
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, route, status)
);
CREATE INDEX idx_moves_to_txn ON moves (to_txn_id);
CREATE INDEX idx_moves_from_txn ON moves (from_txn_id);
CREATE TABLE joy_history_txns (
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL UNIQUE REFERENCES transactions (txn_id) ON DELETE CASCADE,
    linked_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (history_id, txn_id)
);
CREATE UNIQUE INDEX idx_goal_contributions_period ON goal_contributions (goal_id, period_key) WHERE period_key IS NOT NULL;
CREATE INDEX idx_moves_tap ON moves (tap_id);
CREATE TABLE bill_set_asides (
    set_aside_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    commitment_id TEXT NOT NULL REFERENCES commitments (commitment_id) ON DELETE CASCADE,
    due_on TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_bill_set_asides_user ON bill_set_asides (user_id, commitment_id);

-- Old migration 13 (newer-schema).
ALTER TABLE accounts ADD COLUMN purpose TEXT CHECK (purpose IN ('dates')); -- newer-schema
ALTER TABLE goals ADD COLUMN repeat_months INTEGER CHECK (repeat_months BETWEEN 1 AND 24);
ALTER TABLE goals ADD COLUMN hold TEXT NOT NULL DEFAULT 'move' CHECK (hold IN ('move', 'keep'));

CREATE TABLE goal_skips (
    goal_id TEXT NOT NULL REFERENCES goals (goal_id) ON DELETE CASCADE,
    period_key TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (goal_id, period_key)
);
-- Old migrations 16 and 17.
CREATE TABLE disciplines (
    discipline_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    per_week INTEGER NOT NULL CHECK (per_week BETWEEN 1 AND 7),
    kind TEXT NOT NULL DEFAULT 'days' CHECK (kind IN ('days', 'abstain')),
    watch_words TEXT NOT NULL DEFAULT '',
    watch_category TEXT,
    -- The day it was added ('YYYY-MM-DD'): weeks before it are not counted.
    started_on TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    stars_banked INTEGER NOT NULL DEFAULT 0 CHECK (stars_banked >= 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_disciplines_user ON disciplines (user_id, archived);
CREATE TABLE discipline_checks (
    discipline_id TEXT NOT NULL REFERENCES disciplines (discipline_id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    day TEXT NOT NULL,
    -- An optional line about it ("upper body + 20 min incline").
    note TEXT NOT NULL DEFAULT '',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (discipline_id, day)
);
CREATE INDEX idx_discipline_checks_user ON discipline_checks (user_id, day);
CREATE TABLE discipline_skips (
    discipline_id TEXT NOT NULL REFERENCES disciplines (discipline_id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    week_start TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (discipline_id, week_start)
);
CREATE TABLE discipline_rewards (
    reward_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    discipline_id TEXT REFERENCES disciplines (discipline_id) ON DELETE CASCADE,
    kind TEXT NOT NULL DEFAULT 'treat' CHECK (kind IN ('treat', 'wildcard', 'partner')),
    name TEXT NOT NULL,
    weeks_target INTEGER NOT NULL CHECK (weeks_target BETWEEN 1 AND 104),
    cost_paise INTEGER NOT NULL DEFAULT 0 CHECK (cost_paise >= 0),
    set_on TEXT NOT NULL,
    claimed_on TEXT,
    claimed_cost_paise INTEGER CHECK (claimed_cost_paise >= 0),
    done_on TEXT,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CHECK ((claimed_on IS NULL) = (claimed_cost_paise IS NULL)),
    CHECK (kind = 'treat' OR cost_paise = 0),
    CHECK (done_on IS NULL OR claimed_on IS NOT NULL)
);
CREATE INDEX idx_discipline_rewards_user ON discipline_rewards (user_id, archived);
CREATE TABLE discipline_fund (
    user_id TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    monthly_paise INTEGER NOT NULL CHECK (monthly_paise >= 0),
    since TEXT NOT NULL,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE discipline_fund_months (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    paid_in_paise INTEGER NOT NULL CHECK (paid_in_paise >= 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, month)
);
CREATE TABLE discipline_perks (
    perk_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    stars INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 50),
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_discipline_perks_user ON discipline_perks (user_id, archived);
CREATE TABLE discipline_perk_spends (
    spend_id TEXT PRIMARY KEY,
    perk_id TEXT NOT NULL REFERENCES discipline_perks (perk_id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    stars INTEGER NOT NULL CHECK (stars >= 1),
    spent_on TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_discipline_perk_spends_user ON discipline_perk_spends (user_id, spent_on);
ALTER TABLE disciplines ADD COLUMN stopped_on TEXT;
-- Old migration 18.
ALTER TABLE user_settings ADD COLUMN green_per_week_paise INTEGER CHECK (green_per_week_paise > 0);
ALTER TABLE user_settings ADD COLUMN pays_next_month_from_day INTEGER CHECK (pays_next_month_from_day BETWEEN 1 AND 31);

-- ---------------------------------------------------------------------------------------------
-- Rows, by hand. Names, hashes and amounts are made up.
-- ---------------------------------------------------------------------------------------------

INSERT INTO users (user_id, user_name, user_password, user_role, created_at, token_version) VALUES
  ('u1', 'asha', '$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA', 'admin', '2026-11-01 09:00:00', 2),
  ('u2', 'ravi', '$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaB', 'user', '2026-11-02 10:30:00', 0),
  ('u3', 'mira', '$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaC', 'user', '2026-11-03 23:59:59', 1);

INSERT INTO couples (couple_id, user_0, user_1, created_at) VALUES ('c1', 'u1', 'u2', '2026-11-04 08:15:00');
INSERT INTO couple_invites (code_hash, couple_id, expires_at, used_at) VALUES ('invitehash1', 'c1', '2026-11-05 08:15:00', '2026-11-04 09:00:00');

INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at, last_used_at, expires_at, revoked_at) VALUES
  ('tok1', 'u1', 'Claude', 'tokhash1', 'read,money', 1764000000, 1764600000, 1767000000, NULL),
  ('tok2', 'u1', 'Old', 'tokhash2', 'read', 1763000000, NULL, NULL, 1765000000);
INSERT INTO audit_log (id, token_id, user_id, method, route, status, created_at) VALUES (1, 'tok1', 'u1', 'GET', '/api/summary', 200, 1764600000);

-- id 2 is deleted, so the next id is 3, not 2.
INSERT INTO push_subscriptions (id, user_id, endpoint, p256dh, auth, created_at) VALUES
  (1, 'u1', 'https://push.example/1', 'p256', 'auth1', '2026-11-06 07:00:00'),
  (2, 'u1', 'https://push.example/2', 'p256', 'auth2', '2026-11-06 07:01:00');
DELETE FROM push_subscriptions WHERE id = 2;

INSERT INTO idempotency_keys (user_id, key, status, body, created_at) VALUES ('u1', 'k-1', 200, '{"ok":true}', '2026-12-08 18:00:00');
INSERT INTO server_errors (day, route, status, count) VALUES ('2026-12-08', '/api/summary', 500, 3);
INSERT INTO ingest_keys (user_id, key_hash, created_at, last_used_at) VALUES ('u1', 'ingesthash1', '2026-11-07 06:00:00', '2026-12-08 21:45:10');

-- Accounts (the old trigger writes a balance_history row for each). a_hdfc names a_rd as its payout
-- account before a_rd exists in insertion order, as a self-reference can.
INSERT INTO accounts (account_id, user_id, name, kind, balance_paise, locked, interest_bps, maturity_date, updated_at, role, institution, renewal, payout_account_id, balance_set_on, last_4_digits) VALUES
  ('a_hdfc', 'u1', 'HDFC', 'bank', 1234567, 0, NULL, NULL, '2026-12-05 08:00:00', 'spending', 'HDFC', 'payout', 'a_rd', '2026-12-05', '1234'),
  ('a_kotak', 'u1', 'Kotak', 'bank', 50000000, 0, NULL, NULL, '2026-12-02 06:00:00', 'reserve', 'Kotak', 'payout', NULL, '2026-12-02', '9876'),
  ('a_rd', 'u1', 'Trips RD', 'rd', 400000, 1, 650, '2027-11-01', '2026-12-03 12:00:00', 'other', 'HDFC', 'renew_all', NULL, '2026-12-03', NULL),
  ('a_cash', 'u2', 'Wallet', 'cash', 250000, 0, NULL, NULL, '2026-11-15 10:20:30', 'other', NULL, 'payout', NULL, NULL, NULL);
UPDATE accounts SET balance_paise = 1200000 WHERE account_id = 'a_hdfc';
DELETE FROM balance_history WHERE history_id = (SELECT MAX(history_id) FROM balance_history);
UPDATE accounts SET balance_paise = 1234567 WHERE account_id = 'a_hdfc';
UPDATE accounts SET purpose = 'dates' WHERE account_id = 'a_rd'; -- newer-schema

-- Latest per account: a_hdfc typed, a_kotak statement, a_rd alert; a_cash has none.
INSERT INTO balance_snapshots (snapshot_id, user_id, account_id, as_of, balance_paise, source, created_at) VALUES
  ('s1', 'u1', 'a_hdfc', '2026-11-30', 1100000, 'statement', '2026-12-01 09:00:00'),
  ('s2', 'u1', 'a_hdfc', '2026-12-04', 1234567, 'typed', '2026-12-04 07:30:00'),
  ('s3', 'u1', 'a_kotak', '2026-11-20', 49000000, 'typed', '2026-11-20 05:00:00'),
  ('s4', 'u1', 'a_kotak', '2026-12-01', 50000000, 'statement', '2026-12-02 06:00:00'),
  ('s5', 'u1', 'a_rd', '2026-12-03', 400000, 'alert', '2026-12-03 12:00:00');

INSERT INTO cards (card_id, user_id, card_name, card_bank, card_primary_color, card_secondary_color, last_4_digits, created_at, statement_day, due_day, credit_limit_paise, pay_from_account_id) VALUES
  ('card1', 'u1', 'Millennia', 'HDFC', 16711680, 255, '4321', '2026-11-08 11:11:11', 12, 2, 30000000, 'a_hdfc');

INSERT INTO transactions (txn_id, user_id, occurred_on, direction, amount_paise, merchant, category, card_id, account_id, last4, source, raw_text, dedupe_key, created_at, category_locked, rrn, on_statement, transfer_confirmed_at, occurred_time) VALUES
  ('t1', 'u1', '2026-12-09', 'debit', 45000, 'Cafe', 'food', 'card1', NULL, '4321', 'sms', 'Spent Rs 450 at Cafe', 'd1', '2026-12-09 04:34:25', 0, NULL, 0, NULL, '10:04'),
  ('t2', 'u1', '2026-12-01', 'credit', 2000000, 'Self', 'transfer', NULL, 'a_kotak', '9876', 'paste', NULL, 'd2', '2026-12-01 13:00:00', 1, 'RRN123', 1, 1764594000, NULL),
  ('t3', 'u2', '2026-12-02', 'debit', 1, NULL, 'uncategorized', NULL, 'a_cash', NULL, 'manual', NULL, 'd3', '2026-12-02 00:00:00', 0, NULL, 0, NULL, NULL),
  -- Card bills paid through CRED come back to the reserve as credits: money passing through, not
  -- income. t4 was filed income by the old app (re-filed on import); t5 was locked income by hand
  -- (left alone); t6 is a real salary.
  ('t4', 'u1', '2026-12-03', 'credit', 500000, 'ACME', 'income', NULL, 'a_kotak', '9876', 'paste', 'UPI-ACME-ACME@OKAXIS-SBIN0001234-612345678907-PAID VIA CRE', 'd4', '2026-12-03 07:00:00', 0, NULL, 1, NULL, NULL),
  ('t5', 'u1', '2026-12-04', 'credit', 300000, 'UPI-ACME-612345678908-PAID VIA CRED', 'income', NULL, 'a_kotak', '9876', 'paste', NULL, 'd5', '2026-12-04 07:00:00', 1, NULL, 1, NULL, NULL),
  ('t6', 'u1', '2026-12-01', 'credit', 15000000, 'SALARY', 'income', NULL, 'a_hdfc', '1234', 'sms', 'Salary credited', 'd6', '2026-12-01 05:00:00', 0, NULL, 0, NULL, NULL);

INSERT INTO merchant_rules (user_id, pattern, category, created_at, updated_at, hits) VALUES
  ('u1', 'cafe', 'food', '2026-11-09 10:00:00', '2026-12-09 04:34:25', 4),
  ('u1', 'uber', 'transport', '2026-11-09 10:05:00', NULL, 1);
INSERT INTO dismissed_recurring (user_id, merchant, dismissed_at) VALUES ('u1', 'gym monthly', '2026-11-20 09:00:00');
INSERT INTO unrecognized_alerts (alert_id, user_id, text, source, received_at) VALUES ('al1', 'u1', 'Your OTP is 0000', 'sms', '2026-12-08 08:08:08');
INSERT INTO statement_imports (import_id, user_id, account_id, card_id, first_date, last_date, rows, opening_paise, closing_paise, chain_ok, imported_at) VALUES
  ('imp1', 'u1', 'a_kotak', NULL, '2026-11-01', '2026-11-30', 12, 48000000, 50000000, 1, '2026-12-02 06:00:00');
INSERT INTO statement_profiles (user_id, signature, mapping_json, label, created_at) VALUES ('u1', 'sig1', '{"date":0}', 'Kotak CSV', '2026-12-02 05:59:00');

INSERT INTO joy_seed_activities (id, title, notes, est_cost, setting, duration, pack) VALUES
  (1, 'Sunset walk', '', 0, 'outdoor', 'short', 'mumbai'),
  (2, 'Pottery class', 'book ahead', 250000, 'indoor', 'long', 'mumbai');
INSERT INTO joy_settings (couple_id, key, value) VALUES ('c1', 'monthly_budget', '1600000'), ('c1', 'PERSON_0', 'Asha');
INSERT INTO joy_activities (id, couple_id, title, notes, est_cost, setting, lat, lng, duration, created_at, share_token, custom, starter) VALUES
  (1, 'c1', 'Sunset walk', '', 0, 'outdoor', 19.0176, 72.8562, 'short', 1764000000, NULL, 0, 1),
  (2, 'c1', 'Pottery class', 'book ahead', 250000, 'indoor', NULL, NULL, 'long', 1764000100, 'share1', 0, 1),
  (3, 'c1', 'Surprise dinner', '', 300000, 'indoor', NULL, NULL, 'med', 1764000200, NULL, 1, 0);
INSERT INTO joy_pairs (a_id, b_id) VALUES (1, 2);
-- id 3 is deleted, so the jar's next date is 4.
INSERT INTO joy_history (id, couple_id, activity_id, picked_at, outcome, rating, note, drawn_by, planned_at, surprise, revealed, est_cost, actual_cost, from_savings, plan_b, day_kind) VALUES
  (1, 'c1', 1, 1764100000, 'did_it', 5, 'lovely', 0, 1764150000, 0, 0, 0, 0, NULL, NULL, 'weekend'),
  (2, 'c1', 3, 1764200000, 'did_it', NULL, '', 1, 1765500000, 1, 0, 300000, NULL, 300000, 2, ''),
  (3, 'c1', 2, 1764300000, 'cancelled', NULL, '', 0, NULL, 0, 0, NULL, NULL, NULL, NULL, '');
DELETE FROM joy_history WHERE id = 3;
INSERT INTO joy_history_photos (id, history_id, file, added_at) VALUES (1, 1, 'p1.jpg', 1764160000);
INSERT INTO joy_history_txns (history_id, txn_id, linked_at) VALUES (1, 't1', 1764160001);
INSERT INTO joy_memories (history_id, who, line, at) VALUES (1, 0, 'the sky', 1764160002);
INSERT INTO joy_month_budget (couple_id, month, base, carry) VALUES ('c1', '2026-12', 1600000, -5000);
INSERT INTO joy_other_spending (id, couple_id, amount, note, spent_on) VALUES (1, 'c1', 12000, 'flowers', '2026-12-03');
INSERT INTO joy_peeks (id, couple_id, activity_id, who, reason, at) VALUES (1, 'c1', 2, 1, 'not_my_thing', 1764170000);
INSERT INTO joy_draws (id, couple_id, activity_id, who, probability, pool_size, at) VALUES (1, 'c1', 1, 0, 0.25, 4, 1764090000);
INSERT INTO joy_regulars (id, couple_id, title, weekdays, usual_cost, since) VALUES (1, 'c1', 'Chai on the corner', '6', 6000, '2026-11-01');
INSERT INTO joy_regular_visits (id, regular_id, day, status, amount, history_id) VALUES (1, 1, '2026-11-29', 'went', 6000, 1);
INSERT INTO joy_settlements (id, couple_id, payer, amount_paise, on_day, note, created_at) VALUES (1, 'c1', 1, 150000, '2026-12-05', 'half of dinner', '2026-12-05 15:00:00');
INSERT INTO joy_tasks (id, history_id, who, task, due, done_at) VALUES (1, 2, 0, 'book a table', '2026-12-10', NULL);

-- Removed features (archived, not imported).
INSERT INTO joy_savings (id, couple_id, amount, kind, note, on_day) VALUES (1, 'c1', 500000, 'add', 'trip', '2026-11-10');
INSERT INTO joy_wants (activity_id, person, level) VALUES (1, 0, 'want'), (2, 1, 'no');
INSERT INTO joy_vetoes (activity_id, person, created_at) VALUES (3, 1, 1764000300);
INSERT INTO joy_checkins (couple_id, who, day, energy) VALUES ('c1', 0, '2026-12-01', 'low');
INSERT INTO education_plan (user_id, child_birth_year, stages_json, inflation_bps, return_bps, corpus_paise, updated_at) VALUES ('u1', 2030, '[]', 800, 1100, 0, '2026-11-11 11:00:00');
INSERT INTO reward_months (user_id, month, score_bps, earned_paise, saved_paise, payout_paise, detail_json, settled_on) VALUES ('u1', '2026-11', 6200, 0, 0, 0, '{}', '2026-12-01');
-- A BLOB, which the archive writes as base64.
INSERT INTO activity_log (user_id, kind, day, ref_id, points) VALUES ('u1', 'txn', '2026-12-09', X'00FF10', 1);
INSERT INTO disciplines (discipline_id, user_id, name, per_week, started_on) VALUES ('dis1', 'u1', 'Gym', 4, '2026-12-01');
-- 2 Dec is also a diet workout day (ticked once); 4 and 6 Dec only here.
INSERT INTO discipline_checks (discipline_id, user_id, day) VALUES ('dis1', 'u1', '2026-12-02'), ('dis1', 'u1', '2026-12-04'), ('dis1', 'u1', '2026-12-06');

-- Stage 4: the diet habits and the rewards become the weekly check and treats.
INSERT INTO diet_habits (habit_id, user_id, label, preset_key, target_days, active, sort, created_at) VALUES
  ('dh1', 'u1', 'Workout', 'workout', 3, 1, 0, '2026-11-20 09:00:00'),
  ('dh2', 'u1', 'Home-cooked dinner', 'home_dinner', 5, 1, 1, '2026-11-20 09:00:01'),
  ('dh3', 'u1', 'Eight glasses of water', 'water', 5, 1, 2, '2026-11-20 09:00:02');
INSERT INTO diet_weeks (user_id, week_start, feel, note, updated_at) VALUES
  ('u1', '2026-11-23', 4, 'a fine week', '2026-11-29 20:00:00'),
  ('u1', '2026-11-30', 3, '', '2026-12-06 20:00:00'),
  ('u1', '2026-12-07', NULL, '', '2026-12-09 08:00:00');
-- Week 3's five workouts run past the import day (9 Dec): only 7-9 Dec are ticked.
INSERT INTO diet_week_habits (user_id, week_start, habit_id, days_hit) VALUES
  ('u1', '2026-11-23', 'dh1', 2), ('u1', '2026-11-23', 'dh2', 4), ('u1', '2026-11-23', 'dh3', 5),
  ('u1', '2026-11-30', 'dh1', 3), ('u1', '2026-11-30', 'dh2', 5), ('u1', '2026-11-30', 'dh3', 6),
  ('u1', '2026-12-07', 'dh1', 5);
INSERT INTO discipline_rewards (reward_id, user_id, discipline_id, kind, name, weeks_target, cost_paise, set_on, claimed_on, claimed_cost_paise, created_at) VALUES
  ('rw1', 'u1', 'dis1', 'treat', 'Treat A', 4, 50000, '2026-12-01', NULL, NULL, '2026-12-01 09:00:00'),
  ('rw2', 'u1', 'dis1', 'partner', 'Partner treat', 2, 0, '2026-12-01', NULL, NULL, '2026-12-01 09:01:00'),
  ('rw3', 'u1', 'dis1', 'treat', 'Treat B', 1, 50000, '2026-11-01', '2026-11-20', 50000, '2026-11-01 09:00:00');
INSERT INTO discipline_perks (perk_id, user_id, name, note, stars, created_at) VALUES ('pk1', 'u1', 'Perk A', '', 3, '2026-12-01 09:02:00');
INSERT INTO discipline_fund (user_id, monthly_paise, since, updated_at) VALUES ('u1', 100000, '2026-11', '2026-11-01 09:00:00');
INSERT INTO discipline_fund_months (user_id, month, paid_in_paise, created_at) VALUES ('u1', '2026-11', 100000, '2026-11-20 09:00:00');

-- Money tables (Stage 2): imported one for one.
INSERT INTO income_sources (income_id, user_id, label, amount_paise, day_of_month, account_id, created_at) VALUES
  ('inc1', 'u1', 'Salary', 15000000, 1, 'a_hdfc', '2026-11-10 09:00:00'),
  ('inc2', 'u2', 'Side work', 2000000, 15, NULL, '2026-11-11 09:30:00');
INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, active, start_month, end_month, created_at, bucket, frequency, due_month, to_account_id, tax_section, every_months, first_month, waiting_from, spread) VALUES
  ('com1', 'u1', 'Rent', 2500000, 1, 'a_hdfc', 'rent', 1, NULL, NULL, '2026-11-12 08:00:00', 'needs', 'monthly', NULL, NULL, NULL, 1, NULL, NULL, 0),
  ('com2', 'u1', 'Want A', 450000, 20, 'a_hdfc', 'shopping', 1, NULL, NULL, '2026-11-12 08:01:00', 'wants', 'monthly', NULL, NULL, NULL, 4, '2026-10', '2027-02', 0),
  ('com3', 'u1', 'Office travel', 300000, 1, 'a_hdfc', 'transport', 1, NULL, NULL, '2026-11-12 08:02:00', 'needs', 'monthly', NULL, NULL, NULL, 1, NULL, NULL, 1),
  ('com4', 'u1', 'Trips RD', 200000, 5, 'a_hdfc', 'investments', 1, '2026-01', '2027-10', '2026-11-12 08:03:00', 'savings', 'monthly', NULL, 'a_rd', '80C', 1, NULL, NULL, 0),
  ('com5', 'u1', 'Insurance', 2400000, 15, 'a_kotak', 'insurance', 0, NULL, NULL, '2026-11-12 08:04:00', 'needs', 'yearly', 3, NULL, '80D', 1, NULL, NULL, 0);
INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, account_id, archived, created_at, from_spending, bucket, repeat_months, hold) VALUES
  ('g1', 'u1', 'Emergency fund', 'emergency', 30000000, NULL, 1, 'a_kotak', 0, '2026-11-13 09:00:00', 0, 'needs', NULL, 'move'),
  ('g2', 'u1', 'Want B', 'custom', 1200000, '2027-06-30', 2, 'a_hdfc', 0, '2026-11-13 09:05:00', 1, 'wants', 12, 'keep'),
  ('g3', 'u1', 'Want C', 'custom', 400000, '2027-02-01', 3, NULL, 0, '2026-11-13 09:10:00', 1, 'wants', 4, 'move'),
  ('g4', 'u1', 'Backup fund', 'custom', 5000000, '2027-12-01', 4, 'a_kotak', 0, '2026-11-13 09:15:00', 0, 'needs', NULL, 'move'),
  ('g5', 'u1', 'Old backup', 'custom', 1000000, NULL, 5, 'a_kotak', 1, '2026-11-13 09:20:00', 0, 'needs', NULL, 'move');
-- id 3 is deleted, so the next contribution is 6.
INSERT INTO goal_contributions (id, goal_id, amount_paise, on_day, note, created_at, period_key) VALUES
  (1, 'g1', 1000000, '2026-11-10', '', '2026-11-14 10:00:00', '2026-11-10'),
  (2, 'g2', -100000, '2026-12-01', 'Bought', '2026-12-01 10:00:00', NULL),
  (3, 'g1', 500, '2026-12-02', 'oops', '2026-12-02 10:00:00', NULL),
  (4, 'g3', 100000, '2026-11-01', 'Moved to the reserve', '2026-11-01 10:00:00', '2026-11-01'),
  (5, 'g3', 50000, '2026-11-20', '', '2026-11-20 10:00:00', NULL);
DELETE FROM goal_contributions WHERE id = 3;
INSERT INTO goal_skips (goal_id, period_key, created_at) VALUES ('g1', '2026-12-01', '2026-12-02 11:00:00'), ('g2', '2026-11-01', '2026-11-02 11:00:00'), ('g3', '2026-12-01', '2026-12-02 11:05:00');
INSERT INTO bill_set_asides (set_aside_id, user_id, commitment_id, due_on, amount_paise, created_at) VALUES
  ('bsa1', 'u1', 'com5', '2027-03-15', 600000, '2026-12-01 12:00:00'),
  ('bsa2', 'u1', 'com5', '2027-03-15', 400000, '2026-12-05 12:00:00');
-- m2 is a cover row of tap m1 (zero amount, linked to the bank credit).
INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, idempotency_key, source, to_txn_id, from_txn_id, tap_id) VALUES
  ('m1', 'u1', 'allocation', '2026-12-01', 2000000, 'moved', 'a_hdfc', 'a_kotak', '2026-12-01 13:05:00', 'idem-1', 'tap', 't2', NULL, NULL),
  ('m2', 'u1', 'card_bill', 'card1:2027-01-02', 0, 'already_covered', 'a_hdfc', NULL, '2026-12-01 13:06:00', NULL, 'bank', NULL, 't1', 'm1');
INSERT INTO auto_postings (user_id, source_kind, source_id, account_id, occurs_on, label, amount_paise, created_at) VALUES
  ('u1', 'income', 'inc1', 'a_hdfc', '2026-12-01', 'Salary', 15000000, '2026-12-01 00:30:00'),
  ('u1', 'commitment', 'com1', 'a_hdfc', '2026-12-01', 'Rent', -2500000, '2026-12-01 00:30:01');
INSERT INTO card_snapshots (snapshot_id, card_id, total_due_paise, outstanding_paise, unbilled_spent_paise, unbilled_credit_paise, created_at, is_starting, statement_on) VALUES
  ('cs1', 'card1', 1500000, 1800000, NULL, NULL, '2026-11-12 18:00:00', 1, '2026-11-12'),
  ('cs2', 'card1', 1500000, 2100000, 300000, 0, '2026-12-08 18:00:00', 0, NULL);
INSERT INTO card_emis (emi_id, card_id, label, monthly_paise, remaining_principal_paise, months_left, created_at, as_of_month) VALUES
  ('emi1', 'card1', 'Phone', 250000, 1500000, 6, '2026-11-15 10:00:00', '2026-11'),
  ('emi2', 'card1', 'Laptop', 500000, 4500000, 9, '2026-11-16 10:00:00', NULL);
INSERT INTO pending_charges (charge_id, card_id, label, amount_paise, created_at, cleared_at) VALUES
  ('pc1', 'card1', 'Hotel hold', 800000, '2026-12-06 09:00:00', NULL),
  ('pc2', 'card1', 'Fuel hold', 10000, '2026-11-20 09:00:00', '2026-11-22 09:00:00');
INSERT INTO user_settings (user_id, week_start, recovery_months, spending_paise, allocation_day, savings_floor_paise, spending_bps, auto_post, holder_names, eating_out_cap_paise, feed_names, green_per_week_paise, pays_next_month_from_day) VALUES
  ('u1', 1, 3, 4000000, 1, 5000000, NULL, 1, 'A KUMAR', 600000, 1, 150000, 25),
  ('u2', 0, 6, NULL, 10, NULL, 2500, 0, '', NULL, 0, NULL, NULL);
INSERT INTO reminder_feeds (user_id, token, created_at) VALUES ('u1', 'feedtoken1', '2026-11-20 08:00:00'), ('u2', 'feedtoken2', '2026-11-21 08:00:00');

-- Money tables that wait for later stages (recorded, not imported).
INSERT INTO card_events (transaction_id, card_id, timestamp, total_due_input_paise) VALUES ('ce1', 'card1', '2026-12-02 10:00:00', 1500000);
INSERT INTO card_running_state (card_id, last_total_due_paise, last_delta_paise) VALUES ('card1', 1500000, 300000);

-- People and Health (Stage 4): imported.
INSERT INTO people (person_id, user_id, name, circle, every_days, last_contact_on, note, created_at) VALUES
  ('p1', 'u1', 'Friend B', 'close', NULL, NULL, '', '2026-11-05 09:00:00'),
  ('p2', 'u1', 'Friend A', 'friend', 30, '2026-12-03', 'Likes tea', '2026-11-05 09:01:00'),
  ('p3', 'u1', 'Friend C', 'work', 30, '2026-11-20', '', '2026-11-05 09:04:00');
INSERT INTO person_dates (date_id, user_id, person_id, kind, label, month, day, year, remind_days, gift_budget_paise, created_at) VALUES
  ('pd1', 'u1', 'p2', 'birthday', '', 4, 12, 1995, 7, 200000, '2026-11-05 09:02:00');
INSERT INTO touches (touch_id, user_id, person_id, on_day, kind, cost_paise, note, created_at) VALUES
  ('tc1', 'u1', 'p2', '2026-12-03', 'met', 80000, 'coffee', '2026-12-03 15:00:00');
INSERT INTO followups (followup_id, user_id, person_id, text, due_on, done_on, created_at) VALUES
  ('fu1', 'u1', 'p2', 'Send the photos', '2026-12-10', NULL, '2026-12-03 15:01:00');
INSERT INTO person_facts (fact_id, user_id, person_id, text, created_at) VALUES ('pf1', 'u1', 'p2', 'Has a dog', '2026-11-05 09:03:00');
INSERT INTO health_marks (mark_id, user_id, kind, measured_on, value_x10, note, created_at) VALUES
  ('hm1', 'u1', 'weight', '2026-11-15', 725, '', '2026-11-15 08:00:00'),
  ('hm2', 'u1', 'waist', '2026-11-15', 840, '', '2026-11-15 08:01:00'),
  ('hm3', 'u1', 'checkup', '2026-10-01', NULL, 'yearly', '2026-10-01 12:00:00');
INSERT INTO analyses (analysis_id, user_id, title, body, created_on) VALUES ('an1', 'u1', 'November', 'text', '2026-12-01');

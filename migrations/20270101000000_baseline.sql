-- The baseline of the rebuilt app: the tables Stage 1 needs, taken from the old app's schema
-- (as it stood after its migration 20261127000018) and cleaned.
--
-- Instants are TEXT holding an RFC 3339 UTC instant ending in `Z`, defaulting to
-- strftime('%Y-%m-%dT%H:%M:%SZ','now'). Calendar days stay 'YYYY-MM-DD'. The exception is the
-- Date Jar section at the end, copied verbatim (see the note there).
--
-- Left out (features removed or moved to later stages): joy_checkins, joy_savings, joy_wants,
-- joy_vetoes, goal_items, goal_milestones, and every money table not below (commitments, goals,
-- card snapshots/events/EMIs, pending charges, settings, people, diet, health, reminder feeds...).

-- ---------------------------------------------------------------------------------------------
-- People and sign-in
-- ---------------------------------------------------------------------------------------------

CREATE TABLE users (
    user_id TEXT PRIMARY KEY,
    user_name TEXT NOT NULL UNIQUE,
    user_password TEXT NOT NULL,
    user_role TEXT NOT NULL CHECK (user_role IN ('admin', 'user')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    -- Bumped to sign out every session at once.
    token_version INTEGER NOT NULL DEFAULT 0
);

-- Scoped API tokens (used by the MCP). Every use is a row in audit_log.
CREATE TABLE api_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    last_used_at TEXT,
    expires_at TEXT,
    revoked_at TEXT
);
CREATE INDEX api_tokens_user_created ON api_tokens(user_id, created_at DESC);

CREATE TABLE audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    token_id TEXT NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    method TEXT NOT NULL,
    -- The route template, never the real path.
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE INDEX audit_log_user_created ON audit_log(user_id, created_at DESC);

CREATE TABLE push_subscriptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    endpoint TEXT NOT NULL UNIQUE,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE INDEX push_subscriptions_user ON push_subscriptions (user_id);

-- Every authenticated POST with an Idempotency-Key is done once (src/http/idempotency.rs).
CREATE TABLE idempotency_keys (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    -- 0 while the first request is still running
    status INTEGER NOT NULL DEFAULT 0,
    body TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    PRIMARY KEY (user_id, key)
);
CREATE INDEX idempotency_keys_age ON idempotency_keys (created_at);

-- 5xx counts per day and route template.
CREATE TABLE server_errors (
    day TEXT NOT NULL,
    route TEXT NOT NULL,
    status INTEGER NOT NULL,
    count INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (day, route, status)
);

-- The key a phone's SMS forwarder uses to post bank texts.
CREATE TABLE ingest_keys (
    user_id TEXT PRIMARY KEY,
    key_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    last_used_at TEXT,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

-- ---------------------------------------------------------------------------------------------
-- The ledger
-- ---------------------------------------------------------------------------------------------

CREATE TABLE accounts (
    account_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('bank', 'fd', 'rd', 'cash')),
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
    CHECK ((balance_as_of IS NULL) = (balance_source IS NULL)),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_accounts_user ON accounts (user_id);

-- Every balance an account has had, written by the triggers below.
CREATE TABLE balance_history (
    history_id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL,
    balance_paise INTEGER NOT NULL,
    recorded_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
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

CREATE TABLE cards (
    card_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    card_name TEXT NOT NULL,
    card_bank TEXT NOT NULL,
    card_primary_color INTEGER NOT NULL,
    card_secondary_color INTEGER NOT NULL,
    last_4_digits TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    statement_day INTEGER CHECK (statement_day BETWEEN 1 AND 31),
    due_day INTEGER CHECK (due_day BETWEEN 1 AND 31),
    credit_limit_paise INTEGER,
    pay_from_account_id TEXT REFERENCES accounts (account_id) ON DELETE SET NULL,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_cards_user_id ON cards (user_id);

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
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    category_locked INTEGER NOT NULL DEFAULT 0 CHECK (category_locked IN (0, 1)),
    rrn TEXT,
    on_statement INTEGER NOT NULL DEFAULT 0 CHECK (on_statement IN (0, 1)),
    transfer_confirmed_at TEXT,
    occurred_time TEXT,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE,
    UNIQUE (user_id, dedupe_key)
);
CREATE INDEX idx_transactions_account ON transactions (account_id);
CREATE INDEX idx_transactions_card ON transactions (card_id);
CREATE INDEX idx_transactions_user_category ON transactions (user_id, category);
CREATE INDEX idx_transactions_user_date ON transactions (user_id, occurred_on DESC);
CREATE INDEX idx_transactions_user_rrn ON transactions (user_id, rrn);

CREATE TABLE merchant_rules (
    user_id TEXT NOT NULL,
    pattern TEXT NOT NULL,                           -- normalised: lower-case words
    category TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    updated_at TEXT,
    hits INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (user_id, pattern),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

-- Bank texts the parser could not read, kept 30 days.
CREATE TABLE unrecognized_alerts (
    alert_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'sms',
    received_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    UNIQUE (user_id, text)
);
CREATE INDEX unrecognized_alerts_user ON unrecognized_alerts (user_id, received_at DESC);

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
    imported_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_statement_imports_user ON statement_imports (user_id, imported_at DESC);

-- A statement file's column layout, remembered by its header signature.
CREATE TABLE statement_profiles (
    user_id TEXT NOT NULL,
    signature TEXT NOT NULL,
    mapping_json TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    PRIMARY KEY (user_id, signature),
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);

CREATE TABLE balance_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    account_id TEXT NOT NULL REFERENCES accounts (account_id) ON DELETE CASCADE,
    as_of TEXT NOT NULL,                                  -- 'YYYY-MM-DD', the bank's date
    balance_paise INTEGER NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('alert', 'statement', 'typed')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now')),
    UNIQUE (account_id, as_of, source, balance_paise)
);
CREATE INDEX idx_balance_snapshots_account ON balance_snapshots (account_id, as_of);
CREATE INDEX idx_balance_snapshots_user ON balance_snapshots (user_id);

-- ---------------------------------------------------------------------------------------------
-- The Date Jar, and the couple it belongs to
--
-- Copied VERBATIM from the old schema (columns added later by ALTER TABLE are folded in, their
-- definitions unchanged). Its `DATETIME DEFAULT CURRENT_TIMESTAMP` columns keep SQLite's
-- 'YYYY-MM-DD HH:MM:SS' text and its unix-second INTEGER columns stay integers, because the
-- ported Jar SQL compares them with datetime('now', ...) / unixepoch() and would silently break
-- if the format changed. Only joy_history.from_savings is gone (the savings jar is removed).
-- ---------------------------------------------------------------------------------------------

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
CREATE INDEX couple_invites_couple ON couple_invites (couple_id);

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
    share_token     TEXT,
    custom INTEGER NOT NULL DEFAULT 0,
    share_expires_at INTEGER,
    url TEXT NOT NULL DEFAULT '',
    verified_at INTEGER,
    starter INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX joy_activities_couple ON joy_activities (couple_id, archived);
CREATE UNIQUE INDEX joy_activities_share_token ON joy_activities (share_token) WHERE share_token IS NOT NULL;

CREATE TABLE joy_draws (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    who INTEGER CHECK (who IN (0, 1)),
    probability REAL NOT NULL CHECK (probability > 0 AND probability <= 1),
    pool_size INTEGER NOT NULL CHECK (pool_size >= 1),
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_draws_activity ON joy_draws (activity_id);
CREATE INDEX joy_draws_couple ON joy_draws (couple_id, at DESC);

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
    plan_b       INTEGER REFERENCES joy_activities (id) ON DELETE SET NULL,
    day_kind     TEXT    NOT NULL DEFAULT '',
    share_token  TEXT,
    confirmed_at INTEGER,
    share_expires_at INTEGER,
    hero_photo_id INTEGER
);
CREATE INDEX joy_history_activity ON joy_history (activity_id, outcome);
CREATE INDEX joy_history_couple ON joy_history (couple_id, picked_at DESC);
CREATE INDEX joy_history_plan_b ON joy_history (plan_b);
CREATE UNIQUE INDEX joy_history_share_token ON joy_history (share_token) WHERE share_token IS NOT NULL;

CREATE TABLE joy_history_photos (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    history_id INTEGER NOT NULL REFERENCES joy_history(id) ON DELETE CASCADE,
    file       TEXT    NOT NULL,
    added_at   INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_history_photos_by_history ON joy_history_photos (history_id, id);

CREATE TABLE joy_history_txns (
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL UNIQUE REFERENCES transactions (txn_id) ON DELETE CASCADE,
    linked_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (history_id, txn_id)
);

CREATE TABLE joy_memories (
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    who        INTEGER NOT NULL CHECK (who IN (0, 1)),
    line       TEXT    NOT NULL,
    at         INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (history_id, who)
);

CREATE TABLE joy_month_budget (
    couple_id TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    month     TEXT    NOT NULL,
    base      INTEGER NOT NULL,
    carry     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (couple_id, month)
);

CREATE TABLE joy_other_spending (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT    NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    amount    INTEGER NOT NULL CHECK (amount > 0),
    note      TEXT    NOT NULL DEFAULT '',
    spent_on  TEXT    NOT NULL DEFAULT (date('now', 'localtime'))
);
CREATE INDEX joy_other_spending_couple ON joy_other_spending (couple_id);

CREATE TABLE joy_pairs (
    a_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    b_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    PRIMARY KEY (a_id, b_id),
    CHECK (a_id < b_id)
);
CREATE INDEX joy_pairs_b ON joy_pairs (b_id);

CREATE TABLE joy_peeks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    activity_id INTEGER NOT NULL REFERENCES joy_activities (id) ON DELETE CASCADE,
    who INTEGER CHECK (who IN (0, 1)),
    reason TEXT NOT NULL DEFAULT '' CHECK (reason IN ('', 'not_tonight', 'too_far', 'too_pricey', 'not_my_thing')),
    at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX joy_peeks_activity ON joy_peeks (activity_id);
CREATE INDEX joy_peeks_couple ON joy_peeks (couple_id, at DESC);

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
CREATE INDEX joy_regulars_couple ON joy_regulars (couple_id);

CREATE TABLE joy_regular_visits (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    regular_id INTEGER NOT NULL REFERENCES joy_regulars (id) ON DELETE CASCADE,
    day        TEXT    NOT NULL,
    status     TEXT    NOT NULL CHECK (status IN ('went', 'skipped')),
    place      TEXT    NOT NULL DEFAULT '',
    amount     INTEGER NOT NULL DEFAULT 0 CHECK (amount >= 0),
    has_photo  INTEGER NOT NULL DEFAULT 0,
    history_id INTEGER REFERENCES joy_history (id) ON DELETE SET NULL,
    UNIQUE (regular_id, day)
);
CREATE INDEX joy_regular_visits_day ON joy_regular_visits (day);
CREATE INDEX joy_regular_visits_history ON joy_regular_visits (history_id);

CREATE TABLE joy_seed_activities (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '', est_cost INTEGER NOT NULL DEFAULT 0, setting TEXT NOT NULL,
    area TEXT NOT NULL DEFAULT '', venue TEXT NOT NULL DEFAULT '', lat REAL, lng REAL, duration TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '', energy TEXT NOT NULL DEFAULT 'med', added_by TEXT NOT NULL DEFAULT '',
    generated INTEGER NOT NULL DEFAULT 0, closed_days TEXT NOT NULL DEFAULT '', season_from INTEGER, season_to INTEGER,
    hours TEXT NOT NULL DEFAULT '', best_time TEXT NOT NULL DEFAULT '', minutes INTEGER, booking TEXT NOT NULL DEFAULT '',
    book_ahead_days INTEGER, cover TEXT NOT NULL DEFAULT '', bring TEXT NOT NULL DEFAULT '', station TEXT NOT NULL DEFAULT '',
    station_walk_min INTEGER,
    pack TEXT NOT NULL DEFAULT 'mumbai'
);

CREATE TABLE joy_settings (
    couple_id TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (couple_id, key)
);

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

CREATE TABLE joy_tasks (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    history_id INTEGER NOT NULL REFERENCES joy_history (id) ON DELETE CASCADE,
    who        INTEGER NOT NULL CHECK (who IN (0, 1)),
    task       TEXT    NOT NULL,
    due        TEXT    NOT NULL DEFAULT '',
    done_at    INTEGER
);
CREATE INDEX joy_tasks_history ON joy_tasks (history_id);

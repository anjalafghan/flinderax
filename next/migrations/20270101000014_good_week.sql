-- Stage 4 (the good week, treats, people, health): every DDL change of the stage, written whole in
-- Task 0. Every new table carries `user_id` (a person's own; another person's id answers 404) and a
-- `created_at` bound from the app clock (no default, `…Z`); every day column is `YYYY-MM-DD`.

-- 1. One goal-contribution row per monthly move (S3-R37). '' = a row from before this column (a
--    whole period's row, still split over its moves by amount), 'keep' = the share of a goal kept in
--    the spending account, 'tap:<move_id>' / 'txn:<to_txn_id>' = the move that brought it.
ALTER TABLE goal_contributions ADD COLUMN move_ref TEXT NOT NULL DEFAULT '';
DROP INDEX idx_goal_contributions_period;
CREATE UNIQUE INDEX idx_goal_contributions_period ON goal_contributions (goal_id, period_key, move_ref) WHERE period_key IS NOT NULL;

-- 2. A need goal that is part of the safety net: the treat line comes out of savings only after
--    these goals' monthly minimums.
ALTER TABLE goals ADD COLUMN safety_net INTEGER NOT NULL DEFAULT 0 CHECK (safety_net IN (0, 1));

-- 3. The weekly check's targets and the treat jar's settings.
ALTER TABLE user_settings ADD COLUMN gym_days INTEGER NOT NULL DEFAULT 3 CHECK (gym_days BETWEEN 1 AND 7);
ALTER TABLE user_settings ADD COLUMN healthy_days INTEGER NOT NULL DEFAULT 5 CHECK (healthy_days BETWEEN 1 AND 7);
ALTER TABLE user_settings ADD COLUMN treat_budget_paise INTEGER NOT NULL DEFAULT 100000
  CHECK (treat_budget_paise = 0 OR treat_budget_paise BETWEEN 100000 AND 500000);
-- A pay period start; NULL: no jar yet.
ALTER TABLE user_settings ADD COLUMN treat_since TEXT
  CHECK (treat_since IS NULL OR treat_since GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]');
-- The period whose proposal was answered.
ALTER TABLE user_settings ADD COLUMN treat_answered_period TEXT
  CHECK (treat_answered_period IS NULL OR treat_answered_period GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]');

-- 4. The weekly check: one tick per habit and day, and each decided week as it was frozen.
CREATE TABLE week_ticks (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    day TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    habit TEXT NOT NULL CHECK (habit IN ('gym', 'healthy')),
    done INTEGER NOT NULL CHECK (done IN (0, 1)),
    source TEXT NOT NULL CHECK (source IN ('tap', 'food', 'import')),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, habit, day)
);
CREATE INDEX idx_week_ticks_user_day ON week_ticks (user_id, day);

CREATE TABLE week_results (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    week_start TEXT NOT NULL CHECK (week_start GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    gym_days INTEGER NOT NULL CHECK (gym_days BETWEEN 0 AND 7),
    healthy_days INTEGER NOT NULL CHECK (healthy_days BETWEEN 0 AND 7),
    gym_target INTEGER NOT NULL CHECK (gym_target BETWEEN 1 AND 7),
    healthy_target INTEGER NOT NULL CHECK (healthy_target BETWEEN 1 AND 7),
    spent_paise INTEGER NOT NULL,
    share_paise INTEGER NOT NULL,
    good INTEGER NOT NULL CHECK (good IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, week_start)
);

-- 5. Treats: a money treat costs paise (spent as a take back, `take_backs.reason = 'treat'`); a free
--    one unlocks after good weeks or once the jar holds enough.
CREATE TABLE treats (
    treat_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    kind TEXT NOT NULL CHECK (kind IN ('money', 'free')),
    cost_paise INTEGER CHECK (cost_paise IS NULL OR cost_paise > 0),
    unlock_weeks INTEGER CHECK (unlock_weeks IS NULL OR unlock_weeks BETWEEN 1 AND 52),
    unlock_jar_paise INTEGER CHECK (unlock_jar_paise IS NULL OR unlock_jar_paise > 0),
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    CHECK ((kind = 'money') = (cost_paise IS NOT NULL)),
    CHECK (kind = 'free' OR unlock_jar_paise IS NULL),
    CHECK (kind = 'money' OR unlock_weeks IS NOT NULL OR unlock_jar_paise IS NOT NULL)
);
CREATE INDEX idx_treats_user ON treats (user_id, archived);

-- A treat enjoyed. A money treat's claim goes with its take back (deleting the take back deletes
-- the claim, F-I6).
CREATE TABLE treat_claims (
    claim_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    treat_id TEXT NOT NULL REFERENCES treats (treat_id) ON DELETE CASCADE,
    on_day TEXT NOT NULL CHECK (on_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    take_back_id TEXT REFERENCES take_backs (take_back_id) ON DELETE CASCADE,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_treat_claims_treat ON treat_claims (treat_id);
CREATE INDEX idx_treat_claims_take_back ON treat_claims (take_back_id);

-- The treat line of one pay period, frozen once its money first moved.
CREATE TABLE treat_months (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    period_key TEXT NOT NULL CHECK (period_key GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    budget_paise INTEGER NOT NULL CHECK (budget_paise >= 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, period_key)
);

-- The jar's ledger: a fill per move that brought treat money ('tap:…' / 'txn:…'), a sweep per
-- month-end sweep to a need goal ('sweep:<n>', with the contribution it wrote).
CREATE TABLE treat_jar (
    entry_id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('fill', 'sweep')),
    period_key TEXT NOT NULL CHECK (period_key GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    move_ref TEXT NOT NULL,
    goal_id TEXT REFERENCES goals (goal_id) ON DELETE SET NULL,
    contribution_id INTEGER REFERENCES goal_contributions (id) ON DELETE SET NULL,
    on_day TEXT NOT NULL CHECK (on_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    UNIQUE (user_id, period_key, kind, move_ref)
);
CREATE INDEX idx_treat_jar_user_period ON treat_jar (user_id, period_key);
CREATE INDEX idx_treat_jar_contribution ON treat_jar (contribution_id);

-- 6. People: catch-ups, their dates, what to remember and what to follow up.
CREATE TABLE people (
    person_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    every_days INTEGER CHECK (every_days IS NULL OR every_days BETWEEN 7 AND 365),
    last_contact_on TEXT CHECK (last_contact_on IS NULL OR last_contact_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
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
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_person_dates_person ON person_dates (person_id);

CREATE TABLE person_facts (
    fact_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 400),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_person_facts_person ON person_facts (person_id);

CREATE TABLE followups (
    followup_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (length(text) BETWEEN 1 AND 400),
    due_on TEXT CHECK (due_on IS NULL OR due_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    done_on TEXT CHECK (done_on IS NULL OR done_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_followups_person ON followups (person_id);

CREATE TABLE catch_ups (
    catch_up_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people (person_id) ON DELETE CASCADE,
    on_day TEXT NOT NULL CHECK (on_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_catch_ups_person ON catch_ups (person_id);

-- 7. Health: quarterly weight and waist (tenths), and check-ups.
CREATE TABLE health_marks (
    mark_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('weight', 'waist', 'checkup')),
    measured_on TEXT NOT NULL CHECK (measured_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    value_x10 INTEGER CHECK (value_x10 IS NULL OR value_x10 > 0),
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX idx_health_marks_user ON health_marks (user_id, kind, measured_on);

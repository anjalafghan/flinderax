-- Discipline: things you do every week (the gym four times, reading daily), the rewards you
-- promise yourself for keeping them, and a fund of its own, set aside from savings, that pays for
-- the rewards that cost money. All private to one user.

-- A discipline is kept in a week when it is done on `per_week` days of it (or the week is skipped).
-- `kind` 'days' is ticked by hand; 'abstain' is read from the bank feed: a day counts once it is over
-- with no debit whose merchant holds one of `watch_words` (comma-separated, any case) or whose
-- category is `watch_category`.
-- Removing one archives it, so past weeks and the rewards hung on it keep their meaning; the stars
-- its weeks earned are kept in `stars_banked` then, as it stops being counted.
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

-- One row per day it was done.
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

-- A week let off (ill, travelling): it counts as kept. One a month for each discipline.
CREATE TABLE discipline_skips (
    discipline_id TEXT NOT NULL REFERENCES disciplines (discipline_id) ON DELETE CASCADE,
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    week_start TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (discipline_id, week_start)
);

-- A reward unlocks after `weeks_target` kept weeks of one discipline, counted from the week it was
-- set; with no discipline, after that many weeks in which every discipline was kept. A cost, if
-- any, comes out of the discipline fund when it is claimed (`claimed_cost_paise` keeps what it took).
-- `kind`: 'treat' (anything, free or from the fund), 'wildcard' (pick a slip from the date jar
-- instead of drawing one), 'partner' (the partner owes it; claimed, it waits for `done_on`, which
-- either of you can mark).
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

-- The discipline fund: `monthly_paise` is set aside from savings each month from `since` ('YYYY-MM').
-- It is held in the reserve, so the reserve's spare money leaves it alone.
CREATE TABLE discipline_fund (
    user_id TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    monthly_paise INTEGER NOT NULL CHECK (monthly_paise >= 0),
    since TEXT NOT NULL,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- What each month put in, written once when the month is first seen, so changing the monthly
-- amount never rewrites months already paid.
CREATE TABLE discipline_fund_months (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    paid_in_paise INTEGER NOT NULL CHECK (paid_in_paise >= 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (user_id, month)
);

-- The star menu: one star for each week a discipline was kept by doing it (a let-off week earns
-- none), spent on privileges you wrote yourself.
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

-- "Meet in the middle": each partner's private answer for tonight (energy, budget, how long, how
-- far, vibe), one row per person per day. The baseline left this table out by mistake: the plan
-- keeps every joy_* table but the savings jar, quiet marks and vetoes, and /api/dates/middle reads
-- and writes it. Verbatim from the old schema, with the budget in paise as the old app left it.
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

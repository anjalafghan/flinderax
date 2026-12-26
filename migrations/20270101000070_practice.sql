-- Keep the actual partial reward when targets or money tracking later change.
ALTER TABLE week_results ADD COLUMN reward_units INTEGER CHECK (reward_units IN (0,1,3,5));

-- A private monthly experiment. The chosen cue and reward stay with the month.
CREATE TABLE practice_months (
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    focus TEXT NOT NULL,
    cue TEXT NOT NULL CHECK(length(cue) BETWEEN 1 AND 100),
    reward TEXT NOT NULL CHECK(length(reward) BETWEEN 1 AND 100),
    enjoyed INTEGER NOT NULL DEFAULT 0 CHECK(enjoyed BETWEEN 0 AND 7),
    paused INTEGER NOT NULL DEFAULT 0 CHECK(paused IN (0,1)),
    created_at TEXT NOT NULL,
    PRIMARY KEY(user_id,month)
);
CREATE TABLE practice_days (
    user_id TEXT NOT NULL,
    month TEXT NOT NULL,
    day TEXT NOT NULL CHECK(substr(day,1,7)=month),
    small INTEGER NOT NULL CHECK(small IN (0,1)),
    created_at TEXT NOT NULL,
    PRIMARY KEY(user_id,day),
    FOREIGN KEY(user_id,month) REFERENCES practice_months(user_id,month) ON DELETE CASCADE
);

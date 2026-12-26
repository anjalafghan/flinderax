CREATE TABLE personal_habits (
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    habit_id TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    name TEXT NOT NULL COLLATE NOCASE CHECK(length(name) BETWEEN 1 AND 60),
    target INTEGER NOT NULL CHECK(target BETWEEN 1 AND 7),
    from_dates INTEGER NOT NULL CHECK(from_dates IN (0,1)),
    paused INTEGER NOT NULL DEFAULT 0 CHECK(paused IN (0,1)),
    PRIMARY KEY(user_id, habit_id),
    UNIQUE(user_id, name)
);
CREATE UNIQUE INDEX one_dates_habit ON personal_habits(user_id) WHERE from_dates = 1;

CREATE TABLE personal_habit_days (
    user_id TEXT NOT NULL,
    habit_id TEXT NOT NULL,
    day TEXT NOT NULL,
    PRIMARY KEY(user_id, habit_id, day),
    FOREIGN KEY(user_id, habit_id) REFERENCES personal_habits(user_id, habit_id) ON DELETE CASCADE
);

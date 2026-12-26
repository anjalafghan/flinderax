-- Weekday masks use Sunday as bit zero. Times are minutes after local midnight.
ALTER TABLE personal_habits ADD COLUMN preferred INTEGER NOT NULL DEFAULT 0;
ALTER TABLE personal_habits ADD COLUMN at_min INTEGER NOT NULL DEFAULT 1200;
ALTER TABLE personal_habits ADD COLUMN minutes INTEGER NOT NULL DEFAULT 30;
ALTER TABLE personal_habits ADD COLUMN minimum TEXT NOT NULL DEFAULT '';

CREATE TABLE habit_versions (
    user_id TEXT NOT NULL, habit_id TEXT NOT NULL, since TEXT NOT NULL,
    name TEXT NOT NULL, target INTEGER NOT NULL, paused INTEGER NOT NULL,
    PRIMARY KEY(user_id,habit_id,since),
    FOREIGN KEY(user_id,habit_id) REFERENCES personal_habits(user_id,habit_id) ON DELETE CASCADE
);
CREATE TABLE habit_outings (
    user_id TEXT NOT NULL, habit_id TEXT NOT NULL,
    history_id INTEGER NOT NULL REFERENCES joy_history(id) ON DELETE CASCADE,
    PRIMARY KEY(user_id,habit_id,history_id),
    FOREIGN KEY(user_id,habit_id) REFERENCES personal_habits(user_id,habit_id) ON DELETE CASCADE
);
CREATE TABLE habit_choices (
    user_id TEXT NOT NULL, habit_id TEXT NOT NULL, day TEXT NOT NULL,
    kind TEXT NOT NULL CHECK(kind IN ('small','rest','move')),
    destination TEXT,
    PRIMARY KEY(user_id,habit_id,day),
    FOREIGN KEY(user_id,habit_id) REFERENCES personal_habits(user_id,habit_id) ON DELETE CASCADE
);
CREATE TABLE habit_hours (
    user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    weekdays INTEGER NOT NULL, office INTEGER NOT NULL, start_min INTEGER NOT NULL,
    end_min INTEGER NOT NULL, commute INTEGER NOT NULL
);
CREATE TABLE habit_energy (
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    day TEXT NOT NULL, low INTEGER NOT NULL, PRIMARY KEY(user_id,day)
);

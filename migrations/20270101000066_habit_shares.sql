-- "Show the days we both did it": a person's yes, for the couple they are in now (leaving the couple
-- ends it). Days are only ever shown when both partners have said yes, and only the days both ticked.
CREATE TABLE habit_shares (
    user_id    TEXT PRIMARY KEY REFERENCES users (user_id) ON DELETE CASCADE,
    couple_id  TEXT NOT NULL REFERENCES couples (couple_id) ON DELETE CASCADE,
    created_at TEXT NOT NULL
);

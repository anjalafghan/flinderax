-- A kept date's own 3D keepsake: made on the owner's Mac (tools/keepsakes3d) and put here by `joy keepsake`.
-- The pictures are two files in the couple's photos folder, <file>.webp (at rest) and <file>.pack (every
-- frame of its moment and one whole turn). A new version gets a new name, so nothing cached is ever stale.
CREATE TABLE joy_keepsakes (
    history_id INTEGER PRIMARY KEY REFERENCES joy_history (id) ON DELETE CASCADE,
    file       TEXT    NOT NULL,
    name       TEXT    NOT NULL,
    open       TEXT    NOT NULL,
    close      TEXT    NOT NULL,
    width      INTEGER NOT NULL CHECK (width > 0),
    height     INTEGER NOT NULL CHECK (height > 0),
    moment     INTEGER NOT NULL CHECK (moment > 0),
    turn       INTEGER NOT NULL CHECK (turn > 0),
    made_at    INTEGER NOT NULL DEFAULT (unixepoch())
);

-- A card's own 3D pictures: made on the owner's Mac (tools/keepsakes3d) and put here by `joy card-art`.
-- Two files in card-art/ in the photos folder, <file>.webp (at rest) and <file>.pack (picking it up and one
-- whole turn). A new version gets a new name, so nothing cached is ever stale.
CREATE TABLE card_art (
    card_id TEXT    PRIMARY KEY REFERENCES cards (card_id) ON DELETE CASCADE,
    file    TEXT    NOT NULL,
    name    TEXT    NOT NULL,
    width   INTEGER NOT NULL CHECK (width > 0),
    height  INTEGER NOT NULL CHECK (height > 0),
    moment  INTEGER NOT NULL CHECK (moment > 0),
    turn    INTEGER NOT NULL CHECK (turn > 0),
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);

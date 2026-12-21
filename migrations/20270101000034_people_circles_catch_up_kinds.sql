-- Restored from the old app (lost in the rebuild): a person's circle and note, and how a catch-up
-- happened, what it cost and a note. Existing people are "other"; existing catch-ups say no kind.
ALTER TABLE people ADD COLUMN circle TEXT NOT NULL DEFAULT 'other' CHECK (circle IN ('family', 'close', 'friend', 'work', 'other'));
ALTER TABLE people ADD COLUMN note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 400);
ALTER TABLE catch_ups ADD COLUMN kind TEXT CHECK (kind IS NULL OR kind IN ('call', 'message', 'met', 'visit', 'meal', 'other'));
ALTER TABLE catch_ups ADD COLUMN cost_paise INTEGER CHECK (cost_paise IS NULL OR cost_paise > 0);

-- Budget months that start on the 1st (`calendar_cutover`) are now a setting. Claiming groceries back
-- from the household came with them; it is its own choice, off unless asked for.
ALTER TABLE calendar_cutover ADD COLUMN grocery_claims INTEGER NOT NULL DEFAULT 0 CHECK (grocery_claims IN (0, 1));

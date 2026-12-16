-- A move dated at its account's real figure's own instant (instants are whole seconds) is in that
-- figure only when it was recorded before it. `after_figure = 1` marks one recorded after the figure
-- of the same instant (a payment typed in the same second as the balance): it counts on top of it.
-- Setting a new figure clears the mark on the moves of its instant (they came before it).
ALTER TABLE balance_moves ADD COLUMN after_figure INTEGER NOT NULL DEFAULT 0 CHECK (after_figure IN (0, 1));

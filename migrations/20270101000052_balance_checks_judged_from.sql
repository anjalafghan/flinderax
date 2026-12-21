-- A check judged again from an older statement figure that arrived late (S6-T16) keeps that
-- figure's instant, so an even older statement never undoes the verdict (re-review n2).
ALTER TABLE balance_checks ADD COLUMN judged_from TEXT;

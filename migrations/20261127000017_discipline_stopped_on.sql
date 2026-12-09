-- The day a discipline was stopped. Full weeks (every discipline kept) still count its weeks up to
-- then, so stopping one you kept missing can't turn those weeks full after the fact. Ones stopped
-- before this column existed stay out, as they were.
ALTER TABLE disciplines ADD COLUMN stopped_on TEXT;

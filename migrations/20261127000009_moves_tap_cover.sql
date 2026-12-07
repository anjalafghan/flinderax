-- One "I moved" tap can be paid as several bank credits, or as more than was tapped. The taps keep
-- one of those credits as their own to_txn_id; every credit a tap took this way also gets a cover
-- row: source = 'bank', amount 0, tap_id = the tap. A cover row only marks its bank rows (to_txn_id,
-- from_txn_id) as accounted for: it never counts as money moved and never adjusts a balance. Undoing
-- the tap takes its cover rows with it.
ALTER TABLE moves ADD COLUMN tap_id TEXT REFERENCES moves (move_id) ON DELETE CASCADE;
CREATE INDEX idx_moves_tap ON moves (tap_id);

-- Money in the reserve put toward a yearly bill ahead of its calendar: the set-aside for the bill
-- due on `due_on` counts this much more saved (never more than the bill). It is tied to that one
-- due date, so once the bill is paid the next round saves from the calendar again.
CREATE TABLE bill_set_asides (
    set_aside_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    commitment_id TEXT NOT NULL REFERENCES commitments (commitment_id) ON DELETE CASCADE,
    due_on TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK (amount_paise > 0),
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (user_id) REFERENCES users (user_id) ON DELETE CASCADE
);
CREATE INDEX idx_bill_set_asides_user ON bill_set_asides (user_id, commitment_id);

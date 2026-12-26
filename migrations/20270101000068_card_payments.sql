-- "Which card was this for?": a payment to a card app (CRED) leaves the bank naming no card, so the
-- person says which. One answer per payment; a NULL card is "not one of my cards" (or a card since
-- deleted), so it is not asked again. The card's own figures are never rewritten.
CREATE TABLE card_payments (
    txn_id     TEXT PRIMARY KEY REFERENCES transactions (txn_id) ON DELETE CASCADE,
    user_id    TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    card_id    TEXT REFERENCES cards (card_id) ON DELETE SET NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z')
);
CREATE INDEX card_payments_card ON card_payments (card_id);
CREATE INDEX card_payments_user ON card_payments (user_id);

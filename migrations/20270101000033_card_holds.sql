-- Card money for an envelope bought on a card (S6-R1, fix round 2): the take back that marks the
-- purchase names the card. Its money stays in the reserve as that card's money until the bill
-- that carries the purchase is paid. Only a column is added.
ALTER TABLE take_backs ADD COLUMN card_id TEXT REFERENCES cards (card_id) ON DELETE SET NULL;

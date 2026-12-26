CREATE TABLE personal_extras (
    txn_id TEXT PRIMARY KEY REFERENCES transactions(txn_id) ON DELETE CASCADE,
    category TEXT NOT NULL
);
-- A new category needs a fresh decision.
CREATE TRIGGER clear_personal_extra AFTER UPDATE OF category ON transactions
WHEN NEW.category <> OLD.category
BEGIN
    DELETE FROM personal_extras WHERE txn_id = NEW.txn_id;
END;

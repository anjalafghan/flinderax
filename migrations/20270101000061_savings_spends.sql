-- Funding only. The debit still owns its original category and balance movement.
CREATE TABLE savings_spends (
    txn_id TEXT PRIMARY KEY REFERENCES transactions(txn_id) ON DELETE CASCADE,
    category TEXT NOT NULL
);
CREATE TRIGGER clear_savings_spend AFTER UPDATE OF category,amount_paise,account_id,direction ON transactions
WHEN NEW.category <> OLD.category OR NEW.amount_paise <> OLD.amount_paise
  OR NEW.account_id IS NOT OLD.account_id OR NEW.direction <> OLD.direction
BEGIN
    DELETE FROM savings_spends WHERE txn_id = NEW.txn_id;
END;

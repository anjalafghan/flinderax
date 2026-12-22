-- A remembered payee can hold only up to an amount ("autopays of Rs 200 or less are donations"): past
-- it the rule says nothing. NULL is any amount, as every rule was before. A rule whose category is
-- 'uncategorized' means "ask me each time".
ALTER TABLE merchant_rules ADD COLUMN max_paise INTEGER CHECK (max_paise IS NULL OR max_paise > 0);

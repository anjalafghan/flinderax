-- The household's own rules where it sets them (K1). NULL keeps the built-in default:
-- "green" from ₹2,000 a week, and pay from the 20th counting as next month's money.
ALTER TABLE user_settings ADD COLUMN green_per_week_paise INTEGER CHECK (green_per_week_paise > 0);
ALTER TABLE user_settings ADD COLUMN pays_next_month_from_day INTEGER CHECK (pays_next_month_from_day BETWEEN 1 AND 31);

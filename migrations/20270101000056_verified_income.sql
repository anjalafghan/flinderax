-- Existing users can enable this independently of scheduled fixed payments.
CREATE TABLE verified_income_only (
    user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE
);

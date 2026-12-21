-- A personal decision about a shared allowance. Never a bank posting.
CREATE TABLE dates_funding (
    user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    couple_id TEXT NOT NULL REFERENCES couples(couple_id) ON DELETE CASCADE,
    month TEXT NOT NULL,
    amount_paise INTEGER NOT NULL CHECK(amount_paise > 0),
    decision TEXT NOT NULL CHECK(decision IN ('fronted', 'received', 'waiting')),
    PRIMARY KEY(user_id, couple_id, month)
);

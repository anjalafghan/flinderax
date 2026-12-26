-- Deliberately empty until a reviewed opening is approved. Store the last legacy key
-- so no past allocation, goal contribution or payment needs to be re-keyed.
CREATE TABLE calendar_cutover (
    user_id TEXT PRIMARY KEY REFERENCES users(user_id) ON DELETE CASCADE,
    bridge_start TEXT NOT NULL,
    first_month TEXT NOT NULL,
    CHECK(date(bridge_start) IS NOT NULL AND date(bridge_start) = bridge_start),
    CHECK(date(first_month, 'start of month') IS NOT NULL AND date(first_month, 'start of month') = first_month),
    CHECK(bridge_start < first_month)
);

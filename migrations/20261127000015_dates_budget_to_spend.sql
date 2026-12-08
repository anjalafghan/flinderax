-- The Dates budget is the money to spend on dates; what goes into a trips RD kept for Dates is
-- left out of it (and out of what the partner covers). One couple's ₹18,000, ₹2,000 of it to the
-- RD, becomes ₹16,000 to spend, December included: December's ₹2,000 went into the RD on the 1st.
-- The RD's baseline is 8 Dec, so counting December's payment posts nothing twice.
UPDATE joy_settings SET value = '1600000' WHERE couple_id = 'K_CN1hjLGf2b0qf3a34qF' AND key = 'monthly_budget' AND value = '1800000';
UPDATE joy_month_budget SET base = 1600000 WHERE couple_id = 'K_CN1hjLGf2b0qf3a34qF' AND month = '2026-12' AND base = 1800000;
UPDATE commitments SET start_month = '2026-12' WHERE commitment_id = 'rd-trips-dec26' AND start_month = '2027-01';

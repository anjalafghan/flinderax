-- A fixed payment paid in small bits through the month rather than once: a donation by daily
-- autopay, office travel in fares. The spending-account debits of its category pay it down; what
-- they have not paid yet is held back until payday, and it is never late. See planner::spend.
ALTER TABLE commitments ADD COLUMN spread INTEGER NOT NULL DEFAULT 0 CHECK (spread IN (0, 1));

-- One-off, for the one household this runs for (a no-op anywhere else): the Ketto donation is
-- daily autopays filed under donation, office travel is metro and bus fares filed under transport.
UPDATE commitments SET spread = 1 WHERE commitment_id = 'ouHiNVHKXcPNPeaMz9vxd' AND category = 'donation';
UPDATE commitments SET spread = 1, category = 'transport' WHERE commitment_id = '0eLdCqcJkoDsosI30lrRt' AND label = 'office travel';

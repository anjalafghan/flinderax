-- The time of day a transaction happened, "HH:MM" local, when known: from the bank's text, else
-- when a phone forwarded the text the moment it came. It tells two ₹20 chais at 09:10 and 16:40
-- apart, and lets a date's own spends (after it starts) be told from the morning's.
ALTER TABLE transactions ADD COLUMN occurred_time TEXT;

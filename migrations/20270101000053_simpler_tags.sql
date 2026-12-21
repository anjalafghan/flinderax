-- Simpler tags (S7-T4): 31 categories became 18 spending tags in 7 groups. transport and fuel
-- merge into travel ("My travel"), subscriptions into bills, education into other, in every table
-- that stores a category. The office commute, a spread "transport" payment, becomes office travel
-- first. No CHECK lists categories, so no table is rebuilt. `rules::categories::MERGE_SQL` is this
-- SQL (a test keeps them equal); the importer runs it again on the old app's data.

UPDATE commitments SET category = 'office_travel' WHERE category = 'transport' AND spread = 1;
UPDATE transactions SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE transactions SET category = 'bills' WHERE category = 'subscriptions';
UPDATE transactions SET category = 'other' WHERE category = 'education';
UPDATE merchant_rules SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE merchant_rules SET category = 'bills' WHERE category = 'subscriptions';
UPDATE merchant_rules SET category = 'other' WHERE category = 'education';
UPDATE commitments SET category = 'travel' WHERE category IN ('transport', 'fuel');
UPDATE commitments SET category = 'bills' WHERE category = 'subscriptions';
UPDATE commitments SET category = 'other' WHERE category = 'education';
UPDATE accounts SET default_category = 'travel' WHERE default_category IN ('transport', 'fuel');
UPDATE accounts SET default_category = 'bills' WHERE default_category = 'subscriptions';
UPDATE accounts SET default_category = 'other' WHERE default_category = 'education';
UPDATE reserve_answers SET filed_from = 'travel' WHERE filed_from IN ('transport', 'fuel');
UPDATE reserve_answers SET filed_from = 'bills' WHERE filed_from = 'subscriptions';
UPDATE reserve_answers SET filed_from = 'other' WHERE filed_from = 'education';

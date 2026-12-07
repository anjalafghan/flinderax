-- One household's month plan as agreed on 8 Dec 2026. Every statement names its own rows, so this
-- does nothing on any other database.

-- Salary ₹74,867; wants are 30% of it (Dia's share joins Dates on top, all of it).
UPDATE income_sources SET amount_paise = 7486700 WHERE income_id = 'N08neSagKzPeRcxtkZ8JG' AND amount_paise = 7485900;
UPDATE user_settings SET spending_paise = NULL, spending_bps = 3000 WHERE user_id = 'uul87QsuchBJEpvyv4O1P';

-- The trips RD at HDFC is kept for Dates: ₹2,000 of the Dates pot (₹12,000 yours + ₹6,000 Dia's)
-- goes into it on the 1st, from January (December's is already in it).
UPDATE accounts SET purpose = 'dates' WHERE account_id = 'bbZtlNozRSTXwUQQY6qNw' AND kind = 'rd';
UPDATE joy_settings SET value = '1800000' WHERE couple_id = 'K_CN1hjLGf2b0qf3a34qF' AND key = 'monthly_budget';
INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, to_account_id, category, bucket, frequency, start_month)
SELECT 'rd-trips-dec26', a.user_id, 'RD for trips', 200000, 1, 'GNp-fX3TW42OQvPOu7FTo', a.account_id, 'rd', 'savings', 'monthly', '2027-01'
  FROM accounts a
 WHERE a.account_id = 'bbZtlNozRSTXwUQQY6qNw' AND a.kind = 'rd'
   AND EXISTS (SELECT 1 FROM accounts h WHERE h.account_id = 'GNp-fX3TW42OQvPOu7FTo' AND h.user_id = a.user_id);

-- Wants become goals that can be skipped: the bag, and the four wants that were fixed payments.
UPDATE goals SET bucket = 'wants' WHERE goal_id = 'qfzPMF2N68CJbqduc1-P3';
INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, bucket, repeat_months)
SELECT 'want-claude-dec26', user_id, 'Claude subscription', 'custom', 2400000, '2027-08-01', 1, 'wants', 12
  FROM commitments WHERE commitment_id = 'IBGKiE85XNIbPa-Bt_K_j' AND active = 1;
INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, bucket, repeat_months)
SELECT 'want-birthday-dec26', user_id, 'Birthday', 'custom', 2000000, '2027-06-23', 2, 'wants', 12
  FROM commitments WHERE commitment_id = 'NUS7zLq6mdGLLhevzft55' AND active = 1;
INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, bucket, repeat_months)
SELECT 'want-perfume-dec26', user_id, 'Perfume', 'custom', 400000, '2027-05-10', 3, 'wants', 4
  FROM commitments WHERE commitment_id = 'dKxZ48x_UFM_qWzhWHGYp' AND active = 1;
INSERT INTO goals (goal_id, user_id, name, kind, target_paise, target_date, priority, bucket, repeat_months)
SELECT 'want-clothes-dec26', user_id, 'New clothes', 'custom', 220000, '2027-06-10', 4, 'wants', 5
  FROM commitments WHERE commitment_id = 'tNBKu6mtpXBmOMxWgEj9F' AND active = 1;

-- What the yearly set-asides already put by for them carries over.
INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note)
SELECT goal_id, 200000, '2026-12-08', 'Set aside before it was a goal' FROM goals WHERE goal_id = 'want-claude-dec26';
INSERT INTO goal_contributions (goal_id, amount_paise, on_day, note)
SELECT goal_id, 166666, '2026-12-08', 'Set aside before it was a goal' FROM goals WHERE goal_id = 'want-birthday-dec26';

UPDATE commitments SET active = 0
 WHERE commitment_id IN ('IBGKiE85XNIbPa-Bt_K_j', 'NUS7zLq6mdGLLhevzft55', 'dKxZ48x_UFM_qWzhWHGYp', 'tNBKu6mtpXBmOMxWgEj9F');

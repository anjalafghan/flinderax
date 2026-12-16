-- The joined-up payments model (S6-R1): bills, EMIs and envelopes are one list, `commitments`.
--
-- Only columns are added and rows copied: no table is rebuilt, nothing is dropped.
--   `card_id`       the card that pays it. Its money is billed on the card, so no bank debit is
--                   ever its payment. On the savings side it is a card EMI: counted first in the
--                   savings, moved to the card's pay-from account at payday and held there as card
--                   money until the bill.
--   `paused_until`  'YYYY-MM': it costs nothing and falls due nowhere up to and including that
--                   month (needs too). A paused card EMI is still billed: that month it is paid
--                   from savings.
ALTER TABLE commitments ADD COLUMN card_id TEXT REFERENCES cards (card_id) ON DELETE SET NULL;
ALTER TABLE commitments ADD COLUMN paused_until TEXT CHECK (paused_until GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]');

-- Every card EMI becomes a savings payment paid by its card, under the EMI's own id (so the card
-- form's EMI writes can follow it): its monthly amount, from the month its figures speak for (its
-- `as_of_month`, else the month it was added) to its last instalment, on the card's due day (else
-- the 1st), from the card's pay-from account. `card_emis` stays until a later cleanup; the plan no
-- longer reads it. The importer runs this same statement after copying an old database
-- (`db::money::commitments::CARD_EMIS_TO_COMMITMENTS`; a test keeps the two the same).
INSERT INTO commitments (commitment_id, user_id, label, amount_paise, day_of_month, account_id, category, active, start_month, end_month, created_at, bucket, frequency, card_id)
SELECT e.emi_id, c.user_id, e.label, e.monthly_paise, COALESCE(c.due_day, 1), c.pay_from_account_id, 'emi', 1,
       COALESCE(e.as_of_month, substr(e.created_at, 1, 7)),
       printf('%04d-%02d',
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) / 12,
              (CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 1, 4) AS INTEGER) * 12 + CAST(substr(COALESCE(e.as_of_month, substr(e.created_at, 1, 7)), 6, 2) AS INTEGER) - 1 + e.months_left - 1) % 12 + 1),
       e.created_at, 'savings', 'monthly', e.card_id
  FROM card_emis e JOIN cards c ON c.card_id = e.card_id
 WHERE NOT EXISTS (SELECT 1 FROM commitments x WHERE x.commitment_id = e.emi_id);

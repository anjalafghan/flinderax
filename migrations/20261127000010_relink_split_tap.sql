-- One-off repair. On 5 Dec 2026 one "I moved" (Rs 27,659 savings and Rs 119 card, tapped together)
-- was paid as two transfers, Rs 27,780 and Rs 27,000. Matching then needed one credit of the tap's
-- amount, so the taps stayed unlinked and both credits became bank allocations, counting the money
-- twice. Link the taps to both credits, as the new matching would, and drop the two bank allocations.
-- It names those rows only and changes nothing unless they are still as found, so it is a no-op on
-- every other database.

-- A cover row for each credit (with the debit its bank allocation was paired with).
INSERT INTO moves (move_id, user_id, kind, move_key, amount_paise, mode, from_account_id, to_account_id, created_at, source, to_txn_id, from_txn_id, tap_id)
SELECT 'cover-' || b.move_id, t.user_id, t.kind, t.move_key, 0, 'moved', t.from_account_id, t.to_account_id, t.created_at,
       'bank', b.to_txn_id, b.from_txn_id, t.move_id
  FROM moves b, moves t
 WHERE b.move_id IN ('yAycLHMNVhbmaAqf8Hoa_', 's7cb7uirp70GqWkFGgeyg') AND b.source = 'bank' AND b.tap_id IS NULL
   AND b.to_txn_id IS NOT NULL AND b.user_id = t.user_id AND b.to_account_id = t.to_account_id
   AND t.move_id = 'WbffTp5AGk9HAOKd_RkB1' AND t.source = 'tap' AND t.to_txn_id IS NULL;

-- Both taps of that "I moved" are the Rs 27,780 transfer (the closer amount) on both sides.
UPDATE moves
   SET to_txn_id = (SELECT to_txn_id FROM moves WHERE move_id = 'yAycLHMNVhbmaAqf8Hoa_'),
       from_txn_id = (SELECT from_txn_id FROM moves WHERE move_id = 'yAycLHMNVhbmaAqf8Hoa_')
 WHERE move_id IN ('WbffTp5AGk9HAOKd_RkB1', 'GCRTL8_su3x1nvEAZUpdN') AND source = 'tap' AND to_txn_id IS NULL
   AND EXISTS (SELECT 1 FROM moves WHERE move_id = 'cover-yAycLHMNVhbmaAqf8Hoa_');

-- The two bank allocations no longer count: the tap is the record of that money.
DELETE FROM moves
 WHERE move_id IN ('yAycLHMNVhbmaAqf8Hoa_', 's7cb7uirp70GqWkFGgeyg') AND source = 'bank' AND tap_id IS NULL
   AND EXISTS (SELECT 1 FROM moves c WHERE c.move_id = 'cover-' || moves.move_id);

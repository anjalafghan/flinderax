# Goal and fixed-payment tools in the connector, and skipping a later month (21 Dec 2026)

The owner asked for their goal setup to be changed through the connector, and for the connector to
gain what that needed.

- **Skip a later month.** `POST /api/goals/skip` takes an optional `month` (`2027-06`): the pay
  period whose money is that month's (`period_start_of`: the period holding the 15th, the 1st or the
  last day of the month whose `money_month_for` is that month). A later period only gets its skip
  row and moves a dated goal a month later (put back: the row goes and the date moves back), as the
  skip of this period does; no money has gone anywhere for it, so there is no take back and no 409.
  A passed month or a bad one is 422 (`field: month`); this month's own month is the ordinary skip.
  The planner already read future skips (`future_goal_skips`, `ahead.rs`); only writing one was new.
- **Connector tools.** `money_payment_save` takes `active` (switch a payment off or on).
  `money_payment_delete` deletes one (destructive; `money_payment_end` stays the way to end one that
  is over). `money_goal_save` changes a goal, sending it back whole with only the named fields
  changed; `money_goal_put_away` archives one; `money_goal_skip` skips this or a later period. The
  connector still never creates, brings back, buys or pays into a goal, and never creates or deletes
  a card (`client.test.ts`).
- **"Delete a goal" is put away.** There is no hard delete: a goal's contributions and the draws of
  answered withdrawals on it are the record of what happened to real money, so the goal is archived
  and its history kept.

# Stage 2 notes

## Decisions

- **Old money answered as a bill (Task 5, S2-R17).** An answer to a reserve's "money that went
  before the window" question that names a bill pays no due date and pushes no answered bill: no
  spread credit, no due marked paid. The money left before the window, the due it would have paid
  cannot be told from it, and a spread payment is paid down only by the withdrawals it is answered
  from. It dips like any other part (free money first, then need goals, lowest priority first).
  This is also written in `src/rules/money/replay.rs`.
- **"Moved to HDFC" (S2-R15, Task 6).** An answer creates no move. When the money lands, one
  spending-account credit (the sum of the answer's "Moved to HDFC" parts, within 3 days, that could
  be own money) is paired with it one to one (`reserve_answers.landed_txn_id`, migration 0008, kept
  across a re-answer), filed `transfer`, not income, and moves HDFC once as any bank row does. A
  second credit of that amount stays as it was filed. The loader keeps an answer whose withdrawal
  is linked to a move when every part of it is "Moved to HDFC", so the question stays answered.
- **No reserve → spending tap in Stage 2 (S2-R19).** `/api/moves/record` answers 422 for a `moved`
  tap from a reserve to a spending account (Stage 3's take-back gets its own kind), and
  `coverage()` counts only moves into a reserve (or with no destination: skipped, already covered).
- **A tap's own balance moves give way to the bank rows (Task 6, fix round 1).** A tap moves both
  balances when it is tapped (`<move_id>:from` / `:to`). Once bank rows are linked to it (before or
  after it, directly or through cover rows), each of its moves shrinks to what those rows have not
  shown (kept as a zero row when nothing is left) and the rows speak for the money at their own
  instant: a text's amount-only move or its "Avl Bal" figure; a statement row, which moves no
  balance itself, gets a move dated on its day for what the tap gave up (a later closing figure
  already holds it). So a real figure dated before the tap (a late "Avl Bal" text, a statement
  imported after the tap) never counts the money twice.
- **A tap after its bank rows (Task 6).** `/api/moves/record` links the rows already seen within 3
  days of the tap and not taken by another tap: the equal credit, else the credits that together
  reach the tap (one transfer paid as several), with the debits joy had paired with them; else an
  equal debit that could be money sent to oneself (SELF first, never an ATM withdrawal or a spend
  filed under another category), else such debits that together reach it.
- **Undoing a tap (Task 6).** Its own balance moves are deleted (the rows it took keep theirs: that
  money did move), and those rows are looked at again, so a transfer joy had split gets its split
  back. A tap carried over from the old app has no balance moves (its money is in the imported
  base): undo takes back a side no row has shown as of the tap's `created_at`.
- **For Task 11 (the checker).** A statement import runs `observe_range` over its rows, so it can
  create bank allocation moves for past pay periods (on the production copy, a full-history
  re-observe made 22 of them, with no balance change). The checker must expect past-period
  `source = 'bank'` allocation moves from statement imports.
- **Not ported (Task 6):** the old "you marked ₹X moved but Kotak doesn't show it" action
  (`unseen_taps`); it reads the process clock and belongs with the actions in Task 10.

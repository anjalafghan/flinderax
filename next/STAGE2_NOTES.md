# Stage 2 notes

## Decisions

- **Old money answered as a bill (Task 5, S2-R17).** An answer to a reserve's "money that went
  before the window" question that names a bill pays no due date and pushes no answered bill: no
  spread credit, no due marked paid. The money left before the window, the due it would have paid
  cannot be told from it, and a spread payment is paid down only by the withdrawals it is answered
  from. It dips like any other part (free money first, then need goals, lowest priority first).
  This is also written in `src/rules/money/replay.rs`.
- **"Moved to HDFC" (S2-R15, Task 6).** An answer creates no move. When the money lands, the
  spending-account credit (the sum of the answer's "Moved to HDFC" parts, within 3 days) is filed
  `transfer`, not income, and moves HDFC once as any bank row does. A tap from the reserve to the
  spending account is linked to the reserve debit (and the credit) like any tap, so neither moves a
  balance twice; the loader keeps an answer whose withdrawal is linked to a move when every part of
  it is "Moved to HDFC" (the move is that money), so the question stays answered.
- **A tap after its bank rows (Task 6).** The old app matched a tap only to bank rows that came
  after it, so a tap made after the HDFC text moved HDFC twice. `/api/moves/record` now links the
  rows already seen (same amount, within 3 days of the tap, not taken by another tap) and moves
  only the sides no bank row has shown. A credit joy had split itself gives way to the tap.
- **Undoing a tap (Task 6).** Its own balance moves (`<move_id>:from` / `:to`) are deleted, except a
  side a bank row has since shown: that money did move, so the tap's move is handed to the row. A
  tap carried over from the old app has no balance moves (its money is in the imported base): undo
  takes it back as of the tap's `created_at`, which counts only while no real figure is newer.
- **A tap that takes rows which already moved a balance** (one "I moved" paid as several transfers,
  seen in the bank before they added up): those rows' own balance moves are removed, so only the
  tap moves each balance.
- **Not ported (Task 6):** the old "you marked ₹X moved but Kotak doesn't show it" action
  (`unseen_taps`); it reads the process clock and belongs with the actions in Task 10.

# Stage 2 notes

## Decisions

- **Old money answered as a bill (Task 5, S2-R17).** An answer to a reserve's "money that went
  before the window" question that names a bill pays no due date and pushes no answered bill: no
  spread credit, no due marked paid. The money left before the window, the due it would have paid
  cannot be told from it, and a spread payment is paid down only by the withdrawals it is answered
  from. It dips like any other part (free money first, then need goals, lowest priority first).
  This is also written in `src/rules/money/replay.rs`.
- **"Moved to HDFC" (S2-R15).** It creates no move yet; Task 6 links it.

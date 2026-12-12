# Stage 3 notes

## Decisions

- **Afford asks EMIs of 1 to 24 months (M5, Task 4).** `afford::check` refuses months outside
  1..=24 with a 422 naming `months` (rate outside 0..=6000 bps: `rate_bps`; a fee below 0:
  `fee_paise`; a price of 0 or less: `price_paise`). The old app took up to 60 months and the old
  MCP still sends `emi_months` up to 60: from 25 to 60 months it now gets a 422 until Stage 5's
  MCP. `Pay` keeps the old serde shape (`mode`, with `rate_bps` and `fee_paise` defaulting to 0).
- **The walk's month and day (F-I4, Task 4).** Each walked pay period is budgeted as its money
  month (the month `money_label` names: the payday, plus one month from
  `pays_next_month_from_day`). Its `today` is the first day of that money month when that day falls
  inside the period (pay on the 30th: the period from 30 Dec is planned as of 1 Jan), else the
  payday. With the payday itself, a goal following its date counted the payday's calendar month as
  one of its months left and came up a month short at its date (`walk_carries_goal_state_forward`).
- **EMIs and card spending (F-I5, S3-R21, Task 4).** Card spending counts an instalment only once
  the bank bills it (it leaves the card's loan part, `outstanding − total due − unbilled spent +
  unbilled credit`, and enters unbilled spent). The loader sets each EMI's `billed` from how far its
  card's loan part dropped since the pay period began (snapshots with unbilled numbers only).
  Month 0 and afford "now" hold back each running EMI's instalment less what is billed; the months
  walked ahead take every running instalment off (none has card spending yet). On a copy of the
  production data: 1 EMI; this period's instalment billed: no (so it is held back today).
- **FitsLater's envelope (F-I8, S3-R24, Task 4).** `NewEnvelope` carries `monthly_paise`: the
  envelope is made with that set monthly amount, so it asks exactly X from next period (the date
  pace counts the current month and would ask less). With an envelope named it carries its
  `goal_id`, and the tap makes no new envelope: that envelope's monthly becomes X and its target the
  price. Task 4 owns no routes: `goals/create` accepting `monthly_paise` for wants, and applying a
  named answer, are Tasks 5 and 6's.
- **Repeating envelopes in the walk (S3-R22).** A repeating envelope full and past its date starts
  over as "Bought" does: it holds ₹0, its date moves on by its repeat (from that day when still
  behind), and it keeps taking its share.
- **A pause in afford (S3-R23).** Each pause is decided by planning again with it made; it counts
  for what personal money free really rises by, and one that frees nothing is not offered.
- **Afford's month words.** "Fits in {Month}" names the money month of the last walked period (pay
  of 30 Sep is October money: "Fits in October"); `month` is that period's payday. An EMI's first
  instalment is counted in the first walked month (the next statement's: the plan has no statement
  day), so it is kept until the first of the month `months − 1` after it.
- **Not within 12 months (F-I7, Minor 1).** Its how line is `Price − Room over 12 months = Short`,
  a positive shortfall; what 12 months would take is said in `say`. A month asked beyond the 12
  walked answers Not within 12 months.

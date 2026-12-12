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
- **EMIs already in card spending (F-I5, Task 4).** On a copy of the production data: 1 card has
  EMIs (1 EMI, `as_of_month` set); all 8 of its snapshots carry the bank's unbilled
  numbers, so its spend is `total due + unbilled spent − unbilled credit`, which leaves loan
  principal out and takes the instalment in once the bank posts it (in 2 of 7 consecutive
  snapshot pairs unbilled spent rose by at least the instalment); its `total_due` was 0 in every
  snapshot. So yes: this period's card spending already holds the month's instalment. The walk
  takes EMIs off personal money only in the months it walks ahead (none of them has card spending
  yet); month 0, the current period, takes none off, and afford's "now" reads the plan's personal
  money left, which already holds it.
- **FitsLater's envelope (F-I8, Task 4).** `NewEnvelope` carries `monthly_paise`: the envelope is
  made with that set monthly amount, so it asks exactly X from next period (the date pace counts the
  current month and would ask less). Task 4 owns no routes: `goals/create` accepting
  `monthly_paise` for wants is Task 5's.
- **Afford's month words.** "Fits in {Month}" names the money month of the last walked period (pay
  of 30 Sep is October money: "Fits in October"); `month` is that period's payday. An EMI's first
  instalment is counted in the first walked month (the next statement's: the plan has no statement
  day), so it is kept until the first of the month `months − 1` after it.
- **Not within 12 months (F-I7).** Its how line is `Room over 12 months − Price = Short` (the short
  shows as a negative figure); what 12 months would take is said in `say`.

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
- **EMIs and money free now (F-I5, S3-R25, Task 4).** Card spending counts an instalment only once
  the bank bills it, and no card snapshot tells reliably when that is: on a copy of the production
  data the card's loan part moved with ordinary card activity in 3 of 7 snapshot pairs. So month 0
  and afford "now" always hold back each running EMI's instalment for the current period (the how
  line shows it as "EMI instalment held back", never below ₹0); the months walked ahead take every
  running instalment off (none has card spending yet). After the bank bills it, afford "now" is
  cautious by one instalment until the period ends.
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
- **Not within 12 months (F-I7, Minor 1, S3-R26).** When 12 months of room fall short, its how line
  is `Price − Room over 12 months = Short`; when they would hold enough but one month is too lean
  for an even amount, it is that month's: `₹X a month − Room in {Month} (− Pauses in {Month}) =
  Short`. Short is always positive. What it would take is said in `say`. A month asked beyond the
  12 walked answers Not within 12 months; when 12 even months would cover it, its line is
  `Saved (12 × X) − Price = Left over`.

## Task 5: routes

- **Routes.** `GET /api/wants`; `POST /api/wants/{order,monthly,pause,resume,take-back,
  take-back/cancel,take-back/moved,bought}` (body: the matching `WantAction` fields; a typed amount
  may come as `amount` / `monthly` / `price` text, through `paise_from_text`), each answering
  `WantsDone` (the new section plus `say`); `POST /api/wants/take-back/preview`; `POST
  /api/plan/afford {amount_paise, pay?, when?: "now" | "YYYY-MM", envelope_id?}` (the old MCP body
  parses); `POST /api/wants/afford/apply {ask, steps, name?}` (`ask` is the same body as afford).
- **Afford apply.** FitsIf runs its steps (pause; take back to spending), settling again between
  them in the same write. FitsLater sets the named envelope (monthly X, target the price, S3-R24),
  or makes a new envelope called `name` (422 `name` without one). FitsLater's pauses are for later
  months: they are not made now. Any other verdict has nothing to apply (400).
- **No `Known.take_backs` (F-C4).** A Kotak debit that arrives before "I moved it" is asked about
  like any withdrawal until the tap; the tap then takes it (debit before tap) and the question goes.
- **Stage 2 goal routes on an envelope (S3-9).** `/api/goals/skip` is the envelope's pause (true)
  or resume (false); `/api/goals/bought` is the envelope's "Bought", paid from spending (what it
  holds is a `bought` take back to move back). `can_skip` is true for any envelope not done.
  `skip_after_the_move_is_refused` now holds for needs only. `goals/create` and `update` take a
  want's `monthly_paise` (0 to the target; 422 for a need).
- **Answered debits and take-back taps (S3-R19, S3-R27).** What an answer explains as anything but
  "moved to spending" is held from every tap (added to the row's `held` in `relink`), so it is never
  claimed. The part answered "moved to spending" a take-back tap may take: the same fact told
  twice. The loader then takes what the tap took off that part of the answer (`superseded`, worked
  out on every load from the stored answer, so undoing the tap gives the answer back whole).
- **Scoped tokens.** next/ honours no scoped API tokens yet (Stage 5), so there is no
  `required_scopes` / `TOKEN_DENIED` for the new prefix to join; Stage 5 must give `/api/wants`
  a scope decision.
- **Read-route sweep.** `tests/api/read_routes.rs` (new) calls every signed-in GET in the route
  files on a new account.

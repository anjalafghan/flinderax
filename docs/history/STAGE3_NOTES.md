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

## Task 7: proof on the production copy

- **The copy.** The production copy pulled on 9 Dec 2026 (`local-data/pulled-at`), read only
  through a fresh `sqlite3 .backup` into a scratch folder. No new `bun run pull-prod` was made: it
  reads the live app and rewrites `local-data/joy.db`, both off limits during the rebuild.
- **Checker** (`cd next/compare && SQLX_OFFLINE=true cargo run --release -- --old <backup> --work
  <scratch>`): exit 0, 2025-11-10..2026-12-12, 398 days × 6 users, UNEXPLAINED 0. Differences per
  code: R:S2-R29 6 (one day), R:S2-R40 12 (12 days), the Stage 2 baseline; E1 0, E2 0. No
  difference on any want goal's `this_month` or `saved` or on `budget.wants_goals`, on any day.
  `budget.personal` differs on one day only, 2026-11-30, by ₹200: one of the six R:S2-R29 lines
  (with `budget.allocation`, `budget.needs_goals`, one need goal's `this_month`, `spending.left`
  and `spending.personal_left`), the Stage 2 baseline. The allow list needed no new line: E1 and E2 are accepted codes
  (`metrics::valid_code`, test `stage3_codes_are_known`) with nothing yet to explain. Import report:
  `want_goals_as_envelopes` 4 (live ones; 5 with the archived one).
- **Conversion proof.** On a fresh import of the backup (`joy import --from <backup> --to <new>
  --archive <dir>`), run:

  ```
  sqlite3 -cmd ".parameter set :old '<backup>'" <new> <<'SQL'
  ATTACH :old AS o;
  SELECT 'want_goals', (SELECT count(*) FROM o.goals WHERE bucket='wants'), (SELECT count(*) FROM main.goals WHERE bucket='wants');
  SELECT 'want_goals_missing', count(*) FROM o.goals g WHERE g.bucket='wants'
    AND NOT EXISTS (SELECT 1 FROM main.goals n WHERE n.goal_id=g.goal_id AND n.bucket='wants');
  SELECT 'want_fields_differ', count(*) FROM o.goals g JOIN main.goals n USING (goal_id) WHERE g.bucket='wants'
    AND (g.target_paise<>n.target_paise OR g.target_date IS NOT n.target_date OR g.priority<>n.priority
      OR g.archived<>n.archived OR g.repeat_months IS NOT n.repeat_months);
  SELECT 'envelopes_with_monthly', count(*) FROM main.goals WHERE bucket='wants' AND monthly_paise IS NOT NULL;
  WITH ov AS (SELECT g.goal_id, count(c.id) n, coalesce(sum(c.amount_paise),0) s FROM o.goals g
                LEFT JOIN o.goal_contributions c USING (goal_id) WHERE g.bucket='wants' GROUP BY g.goal_id),
       nv AS (SELECT g.goal_id, count(c.id) n, coalesce(sum(c.amount_paise),0) s FROM main.goals g
                LEFT JOIN main.goal_contributions c USING (goal_id) WHERE g.bucket='wants' GROUP BY g.goal_id)
  SELECT 'want_contribution_sums_differ', count(*) FROM ov JOIN nv USING (goal_id) WHERE ov.n<>nv.n OR ov.s<>nv.s;
  SELECT 'want_skips', (SELECT count(*) FROM o.goal_skips s JOIN o.goals g USING (goal_id) WHERE g.bucket='wants'),
    (SELECT count(*) FROM main.goal_skips s JOIN main.goals g USING (goal_id) WHERE g.bucket='wants');
  SELECT 'account_balances_differ', count(*) FROM o.accounts a LEFT JOIN main.accounts n USING (account_id)
    WHERE n.account_id IS NULL OR a.balance_paise<>n.balance_paise;
  SELECT 'take_backs', count(*) FROM main.take_backs;
  SQL
  ```

  Result: 5 want goals on both sides (4 live, 1 archived), 0 missing, 0 with a different target,
  date, priority, archived flag or repeat, 0 with `monthly_paise` set; 5 contributions on both
  sides and 0 goals whose count or Σ differs; 10 skips on both sides; 4 accounts, 0 balances
  different (Σ difference 0); 0 take backs.
- **Hand check** (the imported copy served on a scratch port, signed in as the owner, driven
  through the API; scratch database discarded afterwards). The old side is the old engine as the
  checker runs it on the same copy (no difference today) and the old goals' dates, not a second
  `dev:prod` server:
  - Wants lines: 1 of 1 checks that Dates + envelopes + fixed wants + personal − back = the
    allowance; envelopes = `budget.wants_goals` and personal = `budget.personal` (both equal to the
    old app's today, per the checker); 4 of 4 envelopes' monthly = their goal's `this_month`.
  - Ready in: 4 of 4 envelopes are ready in the month of the old goal's date (0 late, 0 undated).
  - Can I afford: 15 prices from ₹500 to ₹50,00,000, small to large: 7 answer Fits if
    (1 or 2 steps), 6 Fits in {Month} (with pauses in later months), 2 Not within 12 months; ₹0
    and −₹1 answer 422. 15 of 15 how lines sum exactly, 15 of 15 not-yets have their
    `say`, and every step of all 15 names an envelope. No price fits now: personal money free is below the EMI instalment held back this period
    (S3-R25/R28), so even ₹500 needs a step. That is the ruling's cost, not a fault.
  - Take back ₹1,000: the preview writes nothing and reads "Take ₹1,000 from {name}? {name} is still
    ready in {Month}, at ₹X a month from {Month}, not ₹Y." (S3-R30 text for an envelope following its
    date). Confirm: one `to_move_back` earmark of exactly ₹1,000; the reserve's earmark total, its
    free money, both balances, Safe to Spend and personal unchanged. The same confirm again: 409.
    Cancel: the reserve's earmarks are back exactly (every kind, label, amount and ref), free money
    and Safe to Spend back, the envelope holds what it held, 0 take backs left.
- **Stage 3 in numbers** (since `18dd19a`, Tasks 0–7): 13 routes added (`POST /api/moves/less`,
  `GET /api/wants`, `POST /api/wants/{order,monthly,pause,resume,take-back,take-back/preview,
  take-back/cancel,take-back/moved,bought,afford/apply}`, `POST /api/plan/afford`); 2 migrations
  (`…0011_balance_figures_conventions`, `…0012_envelopes`); about 9,850 lines of Rust and 1,900 of
  TypeScript added (4,570 and 840 outside tests and generated types).

## Final fix wave (after the whole-branch review)

- **Replays by instant (C1).** An answered withdrawal's as-at replay counts, of its own day, a
  take back's move and the period's move (its goal money) only when made before the withdrawal's
  instant, as the balance just before it is by instant (R17). A real figure since the window began
  counts what was made at or before its instant. Things with no instant still count by day.
- **When a goal was put away (S3-R34).** `goals.archived_at` (migration `…0013_goal_archived_at`),
  set by `set_archived` (kept when archived again, cleared on unarchive). A replay as at an earlier
  instant counts the goal as live. Goals the import brings put away have none (the old app kept no
  time) and stay put away in every replay, as before.
- **Late take-back taps (S3-R33).** A take back's "I moved it" takes bank rows from the day the
  take back was made (no more than the question window before the tap) as well as within ±3 days
  of the tap. The take back is linked to its move before the links are worked.
- **"I moved less" on a take back (S3-R32)** shrinks the take back and its contribution to what
  moved; the rest is its envelope's again.
- **Afford (S3-R35).** Take backs still waiting to move are "Coming back from envelopes" in the how
  line and count as personal money; an answer that leans on them says to move them first. The owed
  sentence names a named envelope only when it gives more than ₹0. "Bought" for less than a one-off
  envelope holds says the rest stays in the reserve as savings.
- **M1 accepted (S3-R35).** A stranger's credit of exactly a take back's amount can be claimed first
  and stay labelled `transfer`; balances end right. Restoring its category needs its old category
  stored, so it was not cheap.
- **Fixtures.** The production figures the review found (afford's short shape, the card EMI) and
  the owner's and partner's names in Rust tests, bank-text fixtures and doc comments are synthetic
  now.
- **Checker** on a fresh backup of the same 9 Dec copy: exit 0, 2025-11-10..2026-12-13, 399 days ×
  6 users, UNEXPLAINED 0, R:S2-R29 6 (one day), R:S2-R40 12 (12 days): unchanged.

## For Stage 4

- The `treat` take-back reason (`take_backs.reason = 'treat'`, no goal) is reserved for spending a
  money treat. Nothing in Stage 3 writes it.

## For Stage 5

- Today must read `plan.wants` only as "not spendable": an envelope's balance is never shown as
  money to spend.
- The MCP gets `wants` (the `GET /api/wants` section) and `afford` (`POST /api/plan/afford`) tools,
  with a scope decision for `/api/wants` (above). From 25 to 60 EMI months the old MCP gets a 422
  until then (M5).

## Final fix wave, part 2 (after the scoped re-review)

- N1: an answered withdrawal's as-at replay counts, of its own day, card money moved, bill
  set-asides, contributions recorded on the day they are dated and take backs made only by its
  instant. Something joy recorded in the very second of the withdrawal's instant counts as before it
  (the withdrawal's instant is no earlier than its text reaching joy; the e2e seeds in one second).
- S2-R45 draw instability: the goal sync shares the month's move from the plan as it stood at the
  period's first move (`PlanInput::as_moved`, answers to later withdrawals left out; S3-R37, part 3
  changed latest to first after N3), so a later withdrawal never re-shares it and reads stay steady.
  A second move after such a withdrawal re-shares the period row once (it is split over the moves
  by amount); parked to Stage 4, which records one row per move.
- N2: the gold fixture's withdrawals and balance are synthetic (₹2,380, ₹31,870, Kotak ₹20,464;
  short ₹6,839), keeping ₹52,334 before the 9 Dec withdrawal. Migration 0005's comment is untouched.

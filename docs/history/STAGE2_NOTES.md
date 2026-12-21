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
- **The bank's "Avl Bal" checks the engine (Task 7).** A text whose figure is dated after the
  account's real figure keeps a `balance_checks` row: what joy expected just before it (the real
  figure plus the moves up to the text's instant, plus the text's own amount) and the bank's figure,
  which joy then uses. The text's hint says the difference ("Kotak says ₹19,500; joy expected
  ₹19,400: ₹100 more than joy knew. Using the bank's figure."). The latest check of an account goes
  into `PlanInput.balance_checks` (PF3) and is shown as `bank_check` while it differs; a later one
  that agrees clears it. A text at or before the real figure's instant, or on an account with no
  real figure, checks nothing. A text an auto-posting already moved is checked without its own
  amount (the posting is in what joy expected). S2-R21: any newer real figure supersedes an open
  check (`checks::latest` ignores checks older than `balance_as_of`). S2-R24: a statement's closing
  figure is checked too, with expected = `expected_at(as_of)` + the net of the rows this import
  added dated after the previous real figure (they moved no balance); agreeing clears the open
  check, a difference is recorded. S2-R26: an added row on the previous figure's own local day may
  be before or after it, so the figure agreeing with either reading (counted or not) agrees;
  otherwise the check is recorded with the row counted. A check is never superseded without a
  verdict. Typed balances (Task 10, S2-R32): see "The typed balance" below.
- **CRED pass-through at ingest (S2-R4, Task 7).** After a text or a statement is stored,
  `db::ingest::file_cred_pairs` runs the engine's `questions::cred_pairs` over the rows around it:
  a "PAID VIA CRE(D)" credit paired one to one with an equal debit from the same owner within 3 days
  is filed `transfer` (only from `income`/`uncategorized`, never a hand-set one), whichever came
  first. An unpaired one stays as filed. Re-checking older statement rows' categories no longer
  undoes such a transfer, nor one the transfer matching found (a tap, the other half, a "Moved to
  HDFC" landing); before this, every statement import put them back to `income`. Production copy:
  84 tagged credits, 62 paired (all already `transfer`), 22 unpaired but filed `transfer` by the
  import's plain rule. Those 22 Kotak credits stay `transfer` pending the owner's confirmation (the
  import keeps the plain rule; S2-R4 applies only to what comes in from now on).
- **Holder names (Task 7).** `user_settings.holder_names` is read one per line (as the old app
  saved them) or comma-separated (as the schema note and the brief say).
- **A transfer smaller than a tap is part of it (S2-R20, Task 7).** A spending→reserve pair within
  3 days of a tap the same way, no bigger than what the tap has not seen yet, becomes a zero-amount
  cover row of the tap, in either order (the tap first, or the pair
  first and the tap after it). Once the bank shows any of a tap, the tap stands for no more than it
  has shown on either side (`give_way`): ₹10,000 tapped, ₹6,000 seen in both banks → HDFC −₹6,000,
  Kotak +₹6,000, savings moved ₹10,000 (the tap), and `MoveRow.unseen_paise` ₹4,000 ("tapped, not
  seen yet", for Task 10). A tap with no bank row yet still moves both balances in full. A partly
  seen tap is no longer an anchor that takes any later credit: only a tap its credits already reach
  is (the Task 6 rule). Stage 3 Task 0 ends that anchor too (S3-R1: a tap shown in full takes no
  further row) and splits off what a tap's credits bring beyond it as untapped money (S3-R3:
  ₹10,000 tapped, ₹6,000 + ₹6,000 or one ₹12,000 seen → savings moved ₹12,000). S2-R23: once a tap has its exact transfer (a row of the tap's own amount
  linked to it) and the bank has shown more than was tapped, the parts taken before go back to
  being transfers of their own (cover row dropped, split as
  untapped): ₹10,000 tapped, ₹6,000 then ₹10,000 seen → savings moved ₹16,000. The rest of a tap
  arriving more than 3 days after it is not a part (outside the window): it becomes a separate
  allocation and `unseen_paise` stays; Task 10 offers "it arrived" / clear for that.
  **Stage 3 Task 0, S3-R6:** all of the above is now one pure function, `rules::money::tap_cover::
  cover(taps, rows)`, recomputed from the facts around every write (`db::money::tap_links::relink`:
  a text, a statement, a tap recorded, undone or shrunk, a purpose set). Taps in (day, created)
  order; rows in (day, stored) order; an exact row first (S2-R23), then each tap takes what it has
  not seen from the rows within ±3 days, each side on its own (a pair both sides by one share, a
  credit alone the reserve side, a SELF debit alone the spending side), then the 45-day late rest
  (S2-R50). A credit alone now shows part of a tap too, so the result does not depend on whether
  the pair or the credit came first. One cover row per tap × row with its share; a tap shown in
  full by one row is linked to it directly. Undo re-works the freed rows; the moves a tap handed to
  statement rows (`<tap>:<side>:<txn>`) go with it.
  **Fix round 5 (S3-R8…R11):** re-filing a row (`/api/ingest/transactions/update`), `recategorize`
  and a statement's catch-up of older rows relink the rows' days in the same write (S3-R8). A
  credit alone shows a tap's reserve side for its amount, as a pair does; only the spending side
  waits for its debit (S3-R9; a debit alone still counts only once the debits reach the tap).
  Ties in `cover` break by rowid (`order` is created_at then rowid), never by an id (S3-R10). What
  of an untapped own-money pair is past the period's savings and the open bills is extra savings
  moved (`allocation`), never card money on the last bill or a `:none` key; only a credit the
  person called card money goes on the newest bill (S3-R11). The importer relinks every imported
  spending → reserve tap once (`taps_relinked`), dating a pair's own moves when the pair arrived. On
  the production copy: 2 taps relinked, 0 cover rows left, the smaller pair and ₹2 of the larger transfer
  pair of 5 Dec are extra savings (2 allocation moves), 0 moves on a `:none` key; the checker's
  allow counts are unchanged.
- **S2-R18 (Task 7).** `reserve_before_answers.undated_paise` keeps what of the reserve's shortfall
  no withdrawal showed when the answer was given (`replay::undated_shortfall`); in the replay an
  answer counts no more of that kind of money than it saw. Rows from before migration 0009 read 0.
  S2-R22: settling (in its write transaction) lowers the stored amount to the reserve's undated
  shortfall now whenever that is smaller (`replay::undated_ratchet`), never raises it, so once the
  gap closes a later loss with no debit row is asked rather than taken by the old answer. S2-R25:
  the same ratchet (`settle::lower_undated_for`, a no-op without before-answers) runs inside every
  write that can close a reserve gap: text ingest, statement import (both routes) and, through
  `settle`, tap record and undo, and a hand entry's amount or day fix
  (`POST /api/ingest/transactions/update`); so a close and a new loss with no look at the plan
  between still ask. **Every future balance writer must call `lower_undated_for` in its
  transaction.** The ratchet also lowers when a withdrawal in the answer's window explains part of the
  undated shortfall: it errs toward asking again, which is safe.
- **EMI booking key (Task 7).** `card_emis` is booked once per card, principal, monthly amount and
  months (the old rule), not per month: a forward a month later books nothing, and two EMIs of the
  same principal stay two.
- **`transfers.rs` split (Task 7 fix).** The cover-row and give-way code is in
  `db/money/transfer_cover.rs`. Stage 3 Task 0 (S3-R6) replaced the incremental matching (cover_taps,
  transfer_parts) with the pure `rules/money/tap_cover.rs` and `db/money/tap_links.rs::relink`.
- **Goals, fixed payments, income, settings and spare (Task 8).** Old paths and bodies (amounts are
  integer paise, as the old bodies sent them). Values that can't be used answer 422 (the old app
  said 400); an account that isn't theirs stays 400; someone else's goal, payment or income is 404.
  A payment every few months can also be `spread` (the old app allowed it: only a yearly one is
  refused). Spare apply with nothing to apply stays 400 (the old answer); a stale `spare_paise` is
  409. `/api/goals/archived` shows what each goal holds as the plan counts it (contributions less
  answered draws, S2-R30). `/api/bills` is Task 9's: the "every four months" check reads the
  engine's bill calendar, and Task 9 repeats it through `/api/bills`.
- **Cards, EMIs, bills and the reminders link (Task 9).** Old paths and bodies; values that
  can't be used answer 422 (S2-R27), someone else's card, EMI or charge 404, a pay-from account
  that isn't theirs 400. Every write runs in `begin_write`/`finish_write`, so the settle and the
  S2-R25 ratchet run in its transaction. A card snapshot is the bank app's card figures, not an
  account balance: it records no bank check (no account balance is typed by these routes).
  - PF10 over the brief: `get_card`, `history`, `reset` and `delete_transaction` have callers in
    the old web, so they are kept. `card_events` wait for Stage 5 (P11), so the history is the
    card's snapshots (an entry's id is its snapshot's; the old app mirrored each snapshot's
    outstanding into it), reset forgets every snapshot (as the old reset did) and deleting an
    entry deletes that snapshot. `last_total_due_paise` / `last_delta_paise` come from the latest
    two snapshots. On the production copy the old history had 18 entries and the snapshots are
    12: the 6 typed by hand before snapshots existed are not shown until Stage 5 imports
    `card_events`.
  - S2-R34: the old app's `delete_transaction` never touched `card_snapshots`; here it deletes a
    snapshot, so it must never move the balance spending is counted from (that would count
    history, or everything owed, as this period's spending, or hide real spending). A card's only
    snapshot, its starting one and this pay period's base (the latest on or before the period
    start, by its UTC day as the spending reads it) are refused with 422 ("the balance the card's
    spending is counted from"); reset is the way to clear them. Any other snapshot can go; deleting
    the latest one steps the card back to the one before, so this period's card spending falls to
    what that one shows (correcting a wrong entry).
  - The kept PF10 routes' `last_total_due_paise` / `last_delta_paise` are the latest snapshot's
    outstanding and its change, not the plan's card money (the breakdown has that).
  - `POST /api/card/breakdown` is the plan's `CardOut` (so it is the summary's card, with what is
    covered and still to move) plus the old extras: next statement date, loan principal not due,
    unbilled net, when the snapshot was read, the EMIs aged to this month, the pending charges
    (stale ones listed, left out of the estimate) and their stale total.
  - An EMI typed by hand is stored as typed (the old route); only a text's booking is once per
    card, principal, monthly amount and months (Task 7).
  - `GET /api/bills?from&to` answers the engine's calendar (`Vec<Bill>`, not `Upcoming`, which
    only runs to the payday after next; the brief's `from`/`to` window needs the calendar). The old
    caller's `?days=` still works (1 to 400; the old app clamped to 120 silently, now 422); with
    nothing, the next 30 days. A due answered as paid stays listed with `covered_paise` equal to
    its amount, so a client sums `amount_paise − covered_paise` for what is still to pay. The old body's `total_paise` and `sinking_funds`, and `/api/bills/suggestions`
    (with dismiss and restore) are not ported: the suggestions need `dismissed_recurring`, which
    is pending. *Restored later (restore batch B):* `/api/bills/suggestions` (+ `/add`, `/dismiss`,
    `/restore`) over a new `dismissed_recurring` table the importer now copies, and
    `/api/bills/overview` for the Bills page's tiles and weeks. Production's table starts empty:
    the old dismissals wait in `pending-<day>.json` for D15's re-import (CUTOVER.md).
  - The reminders link (S2-R2, P23): `GET /api/reminders/link` makes the token on first use (a GET
    that writes, as before), reset replaces it, and the public feed answers a valid, empty
    `VCALENDAR` for a known token and 404 for anything else. The production copy's one feed token
    imports in the right shape, so its subscribed link keeps answering.
- **A goal put away and later dips (Task 8 carry).** A goal put away shows what it held before any
  dip from other goals' shortfalls (contributions less the answered draws named on it; it is never
  dipped while put away). Brought back, it is a live goal again, so a shortfall it would have been
  dipped for comes back on it then. The plan property tests now include goals put away with
  answers drawing on them (`plan_props.rs`), so earmarks plus free still equal every balance.
- **Final review fixes (S2-R45 to S2-R49).**
  - *An answered withdrawal is worked out as the account stood at it (S2-R45).* Its free-before is
    joy's balance just before it (R17: the last real figure at or before it plus the moves between;
    with no figure that early, the first one after it reckoned back through the bank rows between)
    less the earmarks as they stood then: goal money from contributions dated by then (a period's
    goal row is dated by the allocation moves that paid it, split in proportion), set-asides and
    card money put there by then, and that day's calendar. Things on the withdrawal's own day count
    as before it, except the balance, which is compared by instant. Anything dated after it never
    changes its draws; it lands in today's free money (a gap, or an undated before-question).
    Superseded real figures are now kept (`balance_figures`, migration 0010; since Stage 3 Task 0,
    migration 0011, written by `ledger::set_balance` with the app clock's `created_at`, no
    triggers; exported; the import starts it from each account's figure, as the old app kept no
    earlier ones). An input without dated data (tests, goldens) plans as before. `reroute_untaken` (S2-R5)
    is unchanged.
  - *Settling passes until it writes nothing (S2-R46)*, at most 4 passes; a 4th that still wrote
    stands and logs a warning naming only the route template.
  - *An unseen tap stays where it left (S2-R47).* What of an "I moved" tap the bank has not shown
    is a promise in the source account ("Tapped, not seen yet", `tapped_not_seen`), so Safe to
    Spend does not rise by it; in the account it went to it explains that much of any gap first
    (cause `tapped: true`) and is never taken from goals or asked about.
  - *Answer and clear settle like every write (S2-R48)*, and recategorizing statement rows runs the
    S2-R25 ratchet in its transaction.
  - *Left by the final review (S2-R49):*
    - M1: "Bought" frees a goal's earmark before its purchase debit lands, so that debit is asked
      again as a question that took no goal money (no money error, a duplicate question). Stage 3's
      bought flow links the two.
    - M2: `savings_split` adds up to savings less skipped; when the SIP is more than savings, the SIP
      line is more than savings. Display only.
    - M3: the engine still reads two Dates values on the process clock (`local_payload`,
      `spent_in_month`); a purity gap for the checker only, kept on the CUTOVER list.
    - M4: `next/` has no `/api/import` yet; Stage 5's import must cover `reserve_answers`,
      `reserve_before_answers` (with `undated_paise`), `balance_checks` and `balance_figures`.
    - `budget(month)` plans today's goals; Stage 3 Task 4 carries goal state forward month by month.

## Intended differences from the old app

- **D1 (S2-R28): "Bought" after this period's move.** The old app spent what the goal held, then
  its sync worked the period's row out again for the restarted goal, so a ₹4,000 perfume bought
  after the move showed ₹4,000 saved again (row ₹2,000 → ₹6,000) and "done". Now in the period of a
  Bought (a negative `Bought` contribution dated in the period) the goal's share is frozen at what
  was already moved for it, the sync leaves its row as it is, and the restarted cycle takes its
  first share next period: saved ₹0, not done, other goals' shares unchanged.
- **D2 (S2-R29): a skipped need gives no other goal more.** The old app moved a skipped goal's date
  a month later and worked its share out at the new date, so part of its share went to the next
  goal (₹71,666.66 → ₹72,857.14 in the probe). Now, in the period it is skipped, a goal is ordered
  and its share worked out at its date before the skip; that share is `skipped_paise`, and no other
  goal's share changes (property `skipping_never_changes_another_goals_share`). From the next period
  on, the moved date counts.
  The "date before the skip" is the stored date a month back, so a month-end date can come back up
  to 3 days early (31 Jan → 28 Feb → 28 Jan); shares count whole months, so no figure changes.
- **Bought, then the payday move undone (S2-R28).** The goal's period row stays frozen at what
  was moved before the Bought, even if the move is undone afterwards; the goal's saved money never
  goes below zero for it. A note reading "Bought" (any case or spacing) is refused on
  `/api/goals/contribute` (S2-R31: only `/api/goals/bought` writes it), and a "Bought" row counts
  only on a goal that comes round again (`repeat_months`), so an imported old row on a one-off goal
  freezes nothing.
- **Goals put away keep their answers (S2-R31).** An answer already given that drew on a goal
  still holds after the goal is put away: the replay keeps goals put away as valid targets for
  answers already given (`PlanInput.archived_goals`), at what they saved, never dipped and with no
  share or earmark; a new answer can name only live goals. So archiving never re-opens an answered
  withdrawal, and `/api/goals/archived` shows contributions less those draws.
- **The typed balance (Task 10, S2-R32, S2-R37).** `POST /api/account/update_balance` keeps the
  old path (the old web and the MCP's `money_set_balance` call it) and its body (`balance_paise`),
  and also takes `balance` as typed (through `validate::paise_from_text`); a negative figure is 422
  on either body. In one write transaction: the figure becomes the real figure now
  (`BalanceSource::Typed`); what joy expected at that instant is kept beside it as a bank check, so
  an agreeing figure clears an open check and a different one records one; then
  `settle::lower_undated_for` (S2-R25). A figure older than the stored real figure answers 409 and
  changes nothing. S2-R37: typed over a previous *typed* figure (a typo fixed, a minute or a week
  later), it is checked against what that figure was checked against, plus the moves since it; the
  earlier check is removed (the new one replaces it, so there is always a verdict). When the
  previous typed figure has no check (an account's first figure, or one carried over from the old
  app), the usual expectation (that figure plus the moves since) is used. The Money place has a
  "Set balance" control on each account.
- **A typed figure in the same second as a bank text (Task 10, minor).** A typed figure at the very
  instant of a bank text's figure takes the text's check's expectation and replaces that check (the
  same rule as a typed-over-typed fix): the bank text's own verdict is then superseded by the typed
  one's. A same-second clash is all but impossible by hand; noted, not handled further.
- **New accounts (Task 10).** `POST /api/account/create` (the old path and body: name, kind, role,
  institution, last 4 digits (3-4 digits, a few groups allowed), locked, interest_bps,
  maturity_date, renewal, payout_account_id, purpose, and a typed balance) so the gold fixture can be
  seeded through the API in the e2e. Checked as the old app did, as 422s (S2-R27): only an RD or FD
  can be kept for Dates (`purpose = 'dates'`, which the plan then counts as Dates); a payout account
  that isn't theirs is 400. A typed balance there is the account's first real figure (no check).
  Edit and delete of accounts wait for the Me place (Stage 5).
- **"Tapped, not seen yet" (Task 10, S2-R20).** The Money place shows each account's open taps'
  `unseen_paise` ("₹4,000 tapped, not seen yet") on the account the money went to. No route marks
  the rest as arrived or clears it, so the page offers neither; a tap's remainder that arrives after
  ±3 days stays shown until such a route exists (Stage 3 or 5).
- **The e2e's gold fixture (Task 10).** Seeded through the API, the true fixture: the ₹958
  Insurance set-aside is written by `POST /api/plan/spare/apply` while Kotak holds only ₹958 (its
  spare goes first to the yearly bill due within 90 days), then Kotak's balance is typed to ₹20,464.
- **Shade tokens (Task 10, S2-R36).** The four `shade-*` tokens are four clear lightness steps in
  each theme (light 4/20/32/44%, dark 100/84/70/56%), and the earmark bar draws a thin card-coloured
  line between segments; `web/src/money/shades.test.ts` parses `index.css` to keep them apart.

## The side-by-side checker (Task 11)

- **Command:** `bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare`
  (`next/compare/`, its own crate linking the old `joy` lib and `joy_next`; rules in
  `next/compare/allow.txt`, read by default). It copies the old database (and its WAL) into the work
  directory, imports the copy with `joy_next::import::run`, opens both read-only, and runs the old
  `dashboard::load_input` + `planner::compute` and the new `db::money::load_input` + `plan()` for
  every user and day. Neither side settles. Its unit tests run in `next/scripts/check.sh` (PF14).
- **Data:** the production copy pulled 2026-12-09 20:30 (S2-R39: not pulled again for this run).
  Compared 2025-11-10 (the first statement import) to 2026-12-11: **397 days x 6 users**. Exit 0.
- **The old loader's real clock (S2-R43, fix round 2).** The old loader reads the Dates month on
  the real clock (SQLite `'localtime'` for its six-month window in `joy::local_payload`,
  `today_local()` in `joy::dates_saving`), so on a past day it would see today's Dates. The checker
  corrects that: in `compare_one` the old engine is given the new loader's Dates month for the day
  compared (`metrics::old_dates`) for every day before the month the checker runs in
  (`metrics::corrects_dates`; fix round 3). In the run's own month the old read is that month, so the
  two Dates loaders are compared as they are (no difference on the copy's December days). Every figure built on Dates (Dates pot, Dates left, personal,
  left, overspend, cash free, Safe to Spend) is compared on every day. (Fix round 1 allowed these as
  D7 instead: 9 rules over 386 days; they are gone.)
- **Per code** (after fix round 2):
  - `R:S2-R29`: 6 differences on 1 day (2026-11-30, the payday a need goal was skipped), max one-day
    diff ₹200.00: the allocation, the need goals' total, the next goal's share, personal, personal
    left and left. The skipped goal's share is now worked out at its date before the skip, so no
    other goal's share changes, and the skipped share is yours to spend.
  - `R:S2-R40`: 12 differences on 12 days (one pay period in August 2026): one spread payment's paid
    amount. The import now drops the old app's phantom statement credits (below); one of them
    mirrored a reserve debit of the spread payment's category, which the new engine counts (D3) and
    the phantom had cancelled as a refund. The old engine counts the spending account only.
  - No other code was needed: every other figure (budget, Safe to Spend, statuses, goals, cards,
    spread payments, every account's balance, the reserve's free money before goals) agrees on every
    day for every user. `reserve.free_before_goals` is the new reserve's free + its goal earmarks −
    the card money still to move for the cards it pays (the brief wrote "+"; the old figure counted
    that money against the reserve, so it is taken off to compare like with like; the golden
    scenario `busy_mid_period` then agrees figure for figure, `metrics::same_fixture_same_keys`).
- **Phantom statement credits (S2-R40, fix round 1).** The old app's 10 Nov 2026 Kotak statement
  import (before old commit fe499c5, which fixed reading the Dr/Cr flag) left credits mirroring real
  debits: same account, day, amount and reference, both statement rows. The importer drops a credit
  that mirrors a debit that way when it was made before 2026-11-11T00:00:00Z, and reports only the
  count (`phantom_statement_credits_dropped`). On the copy: 60 dropped (43 filed income, 17
  transfer), the count the old-app query gives. They ran before the CRED re-filing, and all 40
  credits that re-filing used to touch were among them: it now re-files 0. With them gone, 10 more
  Kotak debits from late October are asked (their mirrors had paired them away); none takes goal
  money. The cutoff is compared as an instant (`datetime(created_at)`), so a row stamped exactly
  2026-11-11 00:00:00 is kept (fix round 2).
- **Bank moves linked to phantom credits (fix rounds 2-3, S2-R44).** The old transfer matching had
  linked 5 bank allocation moves (`source = 'bank'`) to phantom credits. The import drops every bank
  move linked to a phantom (reported as `phantom_bank_moves_dropped`: 5 on the copy). That includes
  the 2 also linked to a spending-account debit: those pairings were made against the phantom (no
  real reserve credit of the amount within ±3 days, no own-account marker), and keeping them would
  shield the debits from the transfer matching. A tap linked to a phantom would keep the tap and
  lose the link (`phantom_move_links_cleared`: 0 on the copy). After the import, the 2 debits are
  spending-account debits filed `transfer` with no move. No reserve credit pairs with them, so the
  matching leaves them unpaired. A bank move with no credit never counted toward a period's move
  (in either app), so the checker shows no difference from this.
- **Rows a later statement leaves out (S2-R41, fix round 1).** A statement import's
  `not_on_statement` also counts the statement rows (`on_statement = 1`) of the same account or
  card inside its dates that this import did not list (added, confirmed or already there). Counted
  only; nothing is deleted.
- **The allow-list's codes** are D1-D8, `removed:<feature>` (the spec's removed list) and, added for
  this task, `R:S2-R<n>` for a ruling that changes a figure on purpose. The notes' "Intended
  differences" headings "D1 (S2-R28)" and "D2 (S2-R29)" above are not the plan's D1/D2: the checker
  uses `R:S2-R28` / `R:S2-R29` for them.
- **Card snapshots by UTC day (parked from Task 9).** Not shown by the checker: both engines read a
  snapshot's day as its UTC day, so they agree. On the copy 1 of 12 snapshots falls between local
  midnight and 05:30 (its UTC day is the local day before): it is stamped `23:59:00Z` on a payday,
  which no code writes (set by hand as "end of that day"). Read by local day it would move to the day
  after the payday and stop being that period's base, changing this period's card spending; so the
  offset was not bound here. When the offset is bound (`spent_for_card` and the delete-base rule
  together), that one row needs its time looked at first.

### Hand check on the production copy (Step 3)

The next server on a scratch import of the copy (port 3301), signed in as the owner, through the
API (the browser pane was not used: it would need the password typed into a page); the copy was
deleted afterwards.

- Every account's earmarks plus free equal its balance: 4 of 4 accounts, before and after answering.
- **Engine fix found here:** the two December withdrawals each landed in the spending account the
  same day, so the rule "an equal credit in another own account is a transfer" (P7) treated them as
  known: they were not asked, and the reserve's gap was put down to "money that went before the
  45-day window" (wrong: it went in December). Money moved to the spending account has left the
  reserve's promises, which is what the spec's own example question (about the 8 Dec withdrawal)
  and its "Moved to HDFC" answer are for (and S2-R15 assumes). Now only a credit into an own account
  that is not a spending account (an RD, another reserve) makes a reserve debit known
  (`questions::classify`; tests `money_moved_to_the_spending_account_is_asked`, and the Task 5/6
  tests now pair with an RD for the "known" case). In the 45-day window this adds exactly those 2
  withdrawals.
- After the fix: 3 questions (the 2 December withdrawals, and 1 earlier small one that took no goal
  money; after S2-R40, 13: 11 earlier ones, none taking goal money); 1 gap (the reserve), shown as caused by 1 withdrawal (the 9 Dec one), the same amount as
  before the fix and as the spec's facts; 0 "from before" questions.
- Answering the 2 as the owner described (one as Invested; the other split into a want from savings
  and a need paid toward a spread payment): 0 gaps, 0 unexplained; both need goals that were dipped
  show "back on track by" (January 2027); the spread payment counts its part. The earlier ones stay
  open (none takes goal money): 1 before S2-R40, 11 after. Re-done after S2-R40 with the same result
  for the gap and the goals.

### Size of Stage 2

- Rust added in `next/` (engine, loader, routes, importer, tests; the golden JSON left out): about
  19,200 lines, plus 804 in `next/compare/`. TypeScript (the Money place and Today's card, the
  generated types left out): about 1,100 lines.
- Routes: 54 new paths (92 → 146 in `next/src`).

### Left for later stages

- Card snapshots read by UTC day (above): bind the offset with the hand-set row looked at first.
- Reserve → spending money is asked now; Stage 3's take-back (its own kind of move) should make such
  a tap known (S2-R19). A "Moved to HDFC" answer given after its credit has already landed was not
  exercised on the copy (the owner's answers are Invested / want / need); Stage 3 should test it.
- The checker compares today's database for each past day (P20): balances, goals and cards are
  today's on both sides; history is covered by the golden scenarios, not by it.
- The MCP still uses the old app (P13) until Stage 5 rebuilds it on `Plan`.

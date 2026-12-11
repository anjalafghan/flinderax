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
  cover row of the tap (`db::money::transfer_parts`), in either order (the tap first, or the pair
  first and the tap after it). Once the bank shows any of a tap, the tap stands for no more than it
  has shown on either side (`give_way`): ₹10,000 tapped, ₹6,000 seen in both banks → HDFC −₹6,000,
  Kotak +₹6,000, savings moved ₹10,000 (the tap), and `MoveRow.unseen_paise` ₹4,000 ("tapped, not
  seen yet", for Task 10). A tap with no bank row yet still moves both balances in full. A partly
  seen tap is no longer an anchor that takes any later credit: only a tap its credits already reach
  is (the Task 6 rule). S2-R23: once a tap has its exact transfer (a row of the tap's own amount
  linked to it) and the bank has shown more than was tapped, the parts taken before go back to
  being transfers of their own (`transfer_parts::release_parts`: cover row dropped, split as
  untapped): ₹10,000 tapped, ₹6,000 then ₹10,000 seen → savings moved ₹16,000. The rest of a tap
  arriving more than 3 days after it is not a part (outside the window): it becomes a separate
  allocation and `unseen_paise` stays; Task 10 offers "it arrived" / clear for that.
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
  `db/money/transfer_cover.rs`; the S2-R20/R23 parts in `db/money/transfer_parts.rs`.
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
    is pending.
  - The reminders link (S2-R2, P23): `GET /api/reminders/link` makes the token on first use (a GET
    that writes, as before), reset replaces it, and the public feed answers a valid, empty
    `VCALENDAR` for a known token and 404 for anything else. The production copy's one feed token
    imports in the right shape, so its subscribed link keeps answering.
- **A goal put away and later dips (Task 8 carry).** A goal put away shows what it held before any
  dip from other goals' shortfalls (contributions less the answered draws named on it; it is never
  dipped while put away). Brought back, it is a live goal again, so a shortfall it would have been
  dipped for comes back on it then. The plan property tests now include goals put away with
  answers drawing on them (`plan_props.rs`), so earmarks plus free still equal every balance.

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
  spare goes first to the yearly bill due within 90 days), then Kotak's balance is typed to ₹19,424.
- **Shade tokens (Task 10, S2-R36).** The four `shade-*` tokens are four clear lightness steps in
  each theme (light 4/20/32/44%, dark 100/84/70/56%), and the earmark bar draws a thin card-coloured
  line between segments; `web/src/money/shades.test.ts` parses `index.css` to keep them apart.

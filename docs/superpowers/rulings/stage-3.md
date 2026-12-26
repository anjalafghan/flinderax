# Stage 3 rulings (decisions made for wants as envelopes)

Each line: what was decided — why — what it costs if wrong. F-lines and the two S3-PF lines were made in the pre-flight scan, before Task 0; S3-R lines (and a few unnumbered ones) during the tasks and reviews; S3-1…S3-19 in the plan. The Stage 2 list (S2-R1…S2-R50) still binds. On 12 Dec 2026 the owner said to leave the live app as it is and focus on the new build (three railway wallet rows there are not removed). The owner also said Railway wallet texts are ignored, and set wallet accounts aside as an idea for later (`docs/superpowers/ideas.md`); S3-R20 stays until then.

## Pre-flight

- S3-PF: every ruling proposed in preflight sections 3 and 5 is adopted as written, with these picks where it offered options: F-I5 T4 checks on the production copy whether card spend already counts the billed instalment; F-I8 `goals/create` takes `monthly_paise` for wants (no new route); M2 T5 creates `tests/api/read_routes.rs` if next has no sweep; M4 `POST /api/moves/less {move_id}`; M11 envelopes stay out of spare money, tested; M14 "Leave it in savings" is final and the UI says so; M12 drop the `#` test, keep the lint rule. — cost if wrong: rework inside Stage 3 only.
- S3-PF-T0: Task 0 takes F-I9 (rebuild `balance_figures`, drop triggers, write from ledger, account create and importer with `state.now()`), M3 (real paths) and M4. — cost: none.
- F-C1: `saved_before` leaves out take-back contributions made this period; they count as before next period. — otherwise every take back moves Safe to Spend and personal the wrong way — cost if wrong: numbers jump on each take back.
- F-C2: `as_at` keeps only take backs dated on or before the withdrawal, counted moved only if moved by then; the S2-R45 property is extended. — cost if wrong: answered draws change when an envelope is taken back.
- F-C3: folded into F-I3 (kept as a number so cross-references hold).
- F-C4: "I moved it" is a `moves` row of kind `take_back` (the `moves` table is rebuilt in migration 12); `take_backs` links to it with `move_id`, and "moved" is derived from the move. — reuses the Stage 2 tap ledger instead of a second matcher — cost if wrong: one table rebuild; if skipped, a second matcher with its own double counts.
- F-I1: envelopes earmark in the reserve through `goal_plan` (`keep = false`, no account), so `goal_account` and every caller agree. — cost if wrong: screens disagree.
- F-I2: Bought(Reserve) also writes a `take_backs` row (reason `bought`), refuses 422 unless the price equals the question's open amount, and goes through Stage 2's own answer path. — cost if wrong: the S2-R28 freeze is skipped.
- F-I3: pause is an insert-only skip (never deletes the period row), and both kinds of pause move a dated target +1; Resume moves it −1. — cost if wrong: money subtracted twice.
- F-I4: the walk steps by money month, seeds goals from the plan's net-of-draws figures, and gets `walk_carries_goal_state_forward` (S2-R49). — cost if wrong: wrong month, overstated envelopes.
- F-I5: `EmiIn` carries remaining principal and `as_of_month`, built like `emi_sums`; the walk skips EMIs already in card spend. — cost if wrong: answers too careful by one instalment.
- F-I6: new `calendar::month_word`: full month name, a year only when 12 or more months away or in the past. — cost: none.
- F-I7: the NotWithin12 how line is `Σ room over 12 months − price = short` so it sums; the "per month" and "fails in" sentences go in a `say` string. — cost: none.
- F-I8: the FitsLater tap creates a real envelope at X a month through `goals/create` with `monthly_paise`, tested to ask X next period. — cost if wrong: the envelope runs at the date pace, not X.
- F-I9: `balance_figures` is rebuilt with `created_at` and a date GLOB, triggers dropped, written by the app. — cost: three writers kept in step.
- F-I10: every Task 5 POST uses `begin_write_settled` → decide → execute → `finish_write`; preview and afford use `plan_for`. — cost if wrong: stale 409 checks, settle loop skipped.
- F-I11: Bought(Reserve) refuses 409 ("Answer it in Questions") when the rest is more than the reserve's free money. — keeps "never takes from a need" true — cost: a rarer path goes through Questions.
- F-I12: Task 0 takes migration 11, Task 1 takes `20270101000012_envelopes.sql`; the stage has two migrations. — cost: none.
- F-I13: the plan's "Stage 2 rulings that bind" list gains R45–R50. — cost: none.
- M1: add `tests/api/money/goals.rs` to Task 5's files (the narrowed skip test). — cost: none.
- M2: no optional `read_routes`; Task 5 adds its routes to the sweep or creates it. — cost: none.
- M3: fix the file paths (`db/money/transfer_cover.rs`, `transfer_parts.rs`, `earmarks_gap.rs`). — cost: none.
- M4: `POST /api/moves/less {move_id}`, matching the body-id convention. — cost: none.
- M5: keep the old serde defaults on afford; STAGE3_NOTES says 25–60 month EMIs get 422 until Stage 5's MCP. — cost: old MCP calls fail until then.
- M6: `Action.kind` gains `"take_back"`. — cost: none.
- M7: add the new fields to the `GoalIn` fixtures builders and props. — cost: none.
- M8: rename `TakeBackPreview.saved_before_paise` to `saved_now_paise`. — cost: none.
- M9: an unlinked open take back excuses at most one debit; linked ids sit in `move_txns`. — cost: none.
- M10: test the state after `decide` (period row +m, Paused −m, unmoved take back m), not a state the DB never holds. — cost: none.
- M11: envelopes stay out of spare money, tested. — spec says envelopes are dipped only when picked — cost: none.
- M12: drop the `#` class test; keep the lint rule. — it asserted almost nothing — cost: none.
- M13: both EMI roundings are whole-rupee ceilings. — cost: none.
- M14: "Leave it in savings" is final; the UI copy says so. — cost: it cannot be cancelled.
- M15: one helper `back_from_envelopes(input, period_start)`; `WantsOut.personal` is `budget.personal`. — cost: none.
- M16: gate take-back effects on the pay period only, not the calendar month. — cost: none.
- M17: `take_backs.on_day` gets a `YYYY-MM-DD` GLOB. — cost: none.
- M18: reserve earmarks go in `earmarks_reserve.rs` to stay under the size limit (PF7). — cost: none.
- M19: `MarkMoved` becomes `RecordTap{take_back_id, amount}`; the executor records the move and `apply` moves the balances. — cost: none.

## During the build

- S3-R1: a tap the bank has shown in full takes no further pairs; a later pair is its own bank allocation. — cost: none.
- S3-R2: the "old" part of an undated shortfall is the lowest undated shortfall seen since the window began (the ratchet floor); once it has been 0 after the window began, nothing is called "before". A recent shortfall's red line says what to do (check the balance or import a statement). M-3 (a tap rest's debit before its credit lowering Safe to Spend briefly) is parked. — cost: none.
- S3-R3 (amended by S3-R5): a pair bigger than a tap's unseen rest covers the rest and the excess becomes its own bank allocation, but only when its debit is present; a credit's excess with no debit stays an unclaimed credit until its debit arrives. — cost: savings moved lags until the debit text arrives (pessimistic).
- S3-R4: a tap's cover is measured by its own share of each covered row (stored on the cover row), never the row's full amount. — cost: none.
- S3-R5: see S3-R3.
- S3-R6: the link between bank rows and open taps is one pure function, `rules/money/tap_cover.rs` `cover(taps, rows)`; the DB stores exactly its shares and recomputes the affected window on every write and undo; proptest invariants hold. — three rounds of patching found a new shape each time — cost if wrong: a rewrite inside Task 0.
- S3-R7: `covered_paise` lives in migration 11 (created in this task, never pushed); an unpushed migration made in the same task may be edited. — cost: scratch databases migrated to the old 11 must be discarded.
- S3-R8: ingest update and recategorize relink the row's window inside the write and settle. — cost: none.
- S3-R9: a lone credit shows the tap's Kotak side for its amount; only the debit side stays unseen (S2-R20 restored). — cost: none.
- S3-R10: cover ties break by rowid, never by nanoid. — cost: none.
- S3-R11: an untapped own-money pair when the period's savings are already covered is extra savings moved, never card money with no bill; the importer relinks every imported tap once, and CUTOVER.md says so. Owner told. — cost if wrong: one past day's savings-moved figure; balances unchanged.
- S3-R12: Task 0's parked minors: `covered_sql` counts only `mode='moved'` rows (Task 1, done), an API test for `recategorize` (Task 5, done), and a stored-time dating of one past day's extra savings (carried below). — cost: none.
- S3-R13: Task 1 minors fold into Task 2: `emi_rows` uses `load_emis`; the envelope count uses `archived=0`. — cost: none.
- S3-R14: `spending_of` adds the period's `back_from_envelopes` to personal, so personal left, Safe to Spend and afford see money moved back; `as_at` resets taken_back like saved; ToMoveBack wording is "money to move back". — cost: none.
- S3-R15: a take-back move's HDFC credit stays a transfer linked to its move, never a refund (refunds count as negative spend); Task 5 tests it. — cost: none.
- S3-R16: `dips_a_need` checks the Bought(Reserve) rest against free money with the envelope still live (no Archive or SetTargetDate writes in the check). The as-at question for archived goals was parked, then fixed by S3-R34. — cost: none.
- S3-R17: reserve→spending pairing takes a row only up to the tap's unseen rest; the excess stays a Kotak withdrawal to ask about. — cost: none.
- S3-R18: `back_from_envelopes` counts moved minus the tap's unseen rest, matching the Stage 2 earmark. — cost: none.
- S3-R19: a new take-back tap claims an already-answered debit only if it already holds a share (done as S3-R27); an answer that no longer fits after undo reopens the question with earlier parts pre-filled (Task 6, done). — cost: none.
- S3-R20 (superseded 15 Dec by the wallet account, simplify review section 2: a `wallet` account found by its `text_names` takes these texts; with none set up they wait in the unread inbox; the import still drops the old app's ones): RWallet/IRCTC eWallet texts with no masked bank digits are not transactions, and the import drops the old ones; top-ups from a bank still count. Owner request, 12 Dec. — cost if wrong: a wallet text naming a bank account would still be read.
- S3-R21: replaced by S3-R25.
- S3-R22: in the walk a repeating envelope that reaches its date starts over as "Bought" does (saved back to 0, date + repeat months) and keeps its share. — cost: none.
- S3-R23: FitsIf is decided by re-planning with the pauses applied; it answers FitsIf only if free money after the re-plan covers the price. — cost: none.
- S3-R24: NewEnvelope carries `goal_id` when an envelope was named; FitsLater on a named envelope sets that envelope's monthly = X and target = price (no new one). — cost: none.
- S3-R25: month 0 and afford "now" always hold back each running EMI's instalment for the current period, with no billed-detection from card snapshots; the How line shows "EMI instalment held back". — the signal was noisy both ways and a false release is the optimistic error — cost: afford "now" is cautious by one instalment after the bank bills it, until the period ends.
- S3-R26: when NotWithin12 comes from one lean month, the How line is for that month (₹X a month − room in {Month} = short, positive); the 12-month line is used only when the total falls short. — cost: none.
- S3-R27: a take-back tap may claim a Kotak debit (or part of it) answered "moved to spending"; that part of the answer is superseded by the tap and the rest stays. A debit answered any other way is never claimed. — cost: none.
- S3-R28: the afford walk has no "not below ₹0" floor; an EMI instalment held back is owed, any shortfall is part of what the steps must cover, and the verdict is Short by the remainder. The how line is "free − held for the instalment + take back − price = left" and sums. — cost: more answers say Short or ask for a bigger take back.
- S3-R29: "answer and tap disagree" is decided on the server (a flag on `TakeBackOut`); the web only shows it. — cost: none.
- S3-R30: the take-back preview names the envelope's new monthly from next period; a paused envelope reads "Paused this month · ₹X a month from <month> · ready in <month>" (server text); the Wants card drops the repeated mono how line. — cost: none.
- S3-R31 (amended twice): the EMI fee check applies only when there is a fee. Whenever personal money free is below ₹0, every verdict's `say` states the owed shortfall; for FitsIf it reads "₹X of what these steps free goes to the EMI instalment your personal money doesn't cover", and with an envelope named: "₹X of what {named} and these steps free goes to…" (the envelope is named only when it gives more than ₹0, final wave). — names every source that pays the owed part — cost: none.
- S3-R32: "I moved less" on a take back returns the unmoved rest to its envelope and the take back shrinks to what moved. — plain savings would silently drop the want money — cost: the owner must take back again if they meant to stop saving.
- S3-R33: a take-back tap matches bank texts from the day the take back was made, up to the 45-day window, not ±3 days of the tap. — cost: none.
- S3-R34: archiving a goal records `archived_at`; replays before that instant treat it as live. — an archive must not rewrite history (S2-R45) — cost: one new column (migration 13).
- S3-R35: afford counts take backs waiting to move as money already coming to personal, so asking again never proposes a second take back; "Bought" for less than the envelope holds says where the rest goes. A stranger's credit of exactly a tap's amount staying labelled as a transfer (M1) is accepted. — cost: that one label.
- Synthetic fixtures: all fixture names and figures from production are replaced by synthetic ones of the same shape. — cost: none.
- Migration 13: accepted beyond "one migration per stage". — S3-R34 needs it and nothing is released — cost: none.
- Done-when: met, with "fresh pull" read as a fresh import of the 9 Dec copy. — the live app is hands-off (owner, 12 Dec) — cost if wrong: data since 9 Dec is unproven until cutover.
- Second fix wave: N1 (same-day period moves counted by day), N2 (production figures in a fixture) and the draw instability are fixed in a second wave instead of parked. — N1 is a money error of the kind the owner fears — cost: one more round.
- S3-R36: a record made in the same second as a withdrawal's instant counts as before it. — instants have second resolution; seeds and fast taps land in one second — cost: a write in the same second after an answer is treated as before it.
- S3-R37: the month's move is shared from the plan as it stood at the period's first move. The one-time recompute of an earlier draw when a second move lands is parked: Stage 4's first task records one contribution row per move. — steady reads now, exact history next stage — cost: one recompute of an earlier draw when a second move arrives (sums hold).
- S3-R38: the ₹2,450 figure in migration 0005's comment stays, and so does `owner_shape` (the spec's own quoted figures, not raw rows). — migrations are checksummed and immutable — cost: one bare amount in a comment.

## Decided in the plan

- S3-1: envelopes stay rows in `goals` (`bucket = 'wants'`); no new table. — the spec names `goal_skips` and a negative goal contribution; one ledger, no conversion maths — cost: wants and needs share a table, every wants route filters by bucket (tested as 404).
- S3-2: conversion sets `monthly_paise` to NULL ("follow the date"), so no figure changes on import. — zero surprise, checker diff of zero — cost: an envelope with no date and no monthly shows "Waiting" (no live want is undated).
- S3-3 (E1): envelopes always earmark in the reserve. — the owner's rule is that want money stays in Kotak — cost: a want kept elsewhere would move its earmark (none live; the checker proves it).
- S3-4 (E2): pause after the move keeps the month's budget unchanged; a `pause` take back carries the money out (one negative contribution). — personal must not rise before the money is back in HDFC, nothing subtracted twice — cost: a paused envelope shows "Paused" while its this-month figure still shows the moved amount.
- S3-5: take backs live in one table `take_backs` linked to their negative contribution; the reason CHECK already includes `treat`. — Stage 4's treat needs no rebuild — cost: one reserved reason no Stage 3 code writes.
- S3-6: a take back is two-stage: confirm only re-labels (envelope → `to_move_back`, a promise earmark); personal rises only when the move is confirmed by tap or matched texts; "Leave it in savings" frees it at once. — reconciles "back to free savings" with the spec's Kotak → HDFC step — cost: an unmoved take back sits as `to_move_back` until tapped or matched.
- S3-7: the confirm step carries `expect_saved_paise` and answers 409 when the envelope moved. — the confirmation must show exactly what changes — cost: a rare retry after a sync.
- S3-8: "Bought it" from Kotak works by answering that Kotak withdrawal (Stage 2's `want` answer); from HDFC or a card it is a take back of reason `bought`; a non-repeating envelope is archived, a repeating one moves its date. — one money path per real debit — cost: buying from Kotak before the debit shows needs the question first (the UI says so).
- S3-9: `/api/goals/{skip,bought}` on a want goal run the same `wants::decide`. — one rule — cost: Stage 2's `skip_after_the_move_is_refused` is narrowed to need goals.
- S3-10: actions are pure decisions (`decide` → `Vec<WantWrite>`) run by the DB and applied to the model by `apply`; `writes_match_the_model` ties them. — the property proves "moves no paise" on the same writes the DB runs — cost: a write the DB runs differently from `apply` is caught only by the API test.
- S3-11: afford's free source is the personal money left this period, `min(personal_left, safe_to_spend)`; free reserve savings are never offered. — the spec lists only personal, pause and take back, and savings are an anti-goal — cost: a purchase free savings could cover is answered "later".
- S3-12: future months may use half of each month's personal money (after running card EMIs) towards a saving plan (`SAVE_UP_SHARE_BPS = 5_000`), pausing each envelope at most once. — an answer that spends all personal money is not honest — cost: the number is a guess, one constant to change.
- S3-13: card EMIs reduce each walked month's personal money until they end. — they are paid from the card out of the allowance — cost: if card spend already counts the EMI, answers are too careful until it ends (see F-I5).
- S3-14: an EMI answer only informs; the EMI is recorded when the bank's conversion text books `card_emis`. An EMI must fit in the room without pauses and the fee must fit in personal money now; the old "fits in savings beyond the SIP" rule is dropped. — it would take from need goals — cost: until the text arrives the new EMI is not in the plan.
- S3-15: EMI maths is integer: interest each month rounded up, smallest whole-rupee instalment by binary search. — reproduces the old float result on the old test — cost: can differ from a bank's figure by ₹1 (the booked EMI is what the plan uses).
- S3-16: the month walk steps by pay periods and names months by `money_label`. — the real calendar the owner lives by — cost: "in March" means the money paid on 28 Feb / 30 Mar per the setting.
- S3-17: the future answer offers a new envelope (target = price, monthly X, by = that month) as its one tap. — the same object the owner already rearranges — cost: an extra envelope per answered question (it can be archived).
- S3-18: `/api/plan/afford` keeps its path with a new body; `when` and `envelope_id` are optional so the old body still parses. — the old MCP calls it — cost: none.
- S3-19: reorder uses up/down buttons plus native `draggable`, no drag library. — design rules allow no animation or drag library, and arrows are accessible — cost: drag on touch screens is basic.

## Carried to Stage 4/5

- Stage 4, first task: record one contribution row per move, so a month's move split in two parts no longer recomputes an earlier draw when the second move lands (S3-R37).
- Stage 4/5: look at a past draw moving with the goal sync when a move is earlier in the day than a withdrawal that dips needs (S2-R45 says draws are fixed at the withdrawal); the one-move case is fixed, the across-days case was only noted by the final review.
- Stage 4/5: plan by money month inside `plan()`, so the days between payday and the 1st are not budgeted as the calendar month (1–2 days a month; Stage 2 behaviour the checker matches).
- Stage 4/5 (notes or `ideas.md`): the card statement day seam, where the EMI hold double-counts after the bank bills (S3-R25's cost; pessimistic).
- Stage 5: add a scope decision for `/api/wants` to the Stage 5 plan's checklist when scoped tokens land (listed in STAGE3_NOTES).
- Stage 5: the old MCP's 25–60 month EMIs answer 422 until the Stage 5 MCP (M5).
- Stage 5: a tap rest's debit that arrives before its credit lowers Safe to Spend briefly (S3-R2 M-3; pessimistic, transient).
- Stage 5 (moves list): the 5 Dec extra savings is dated by stored time, not the row's day (S3-R12; cosmetic).
- Stage 5 (with the Stage 2 skip undo): the day of a dated target can drift at month end (31 → 28) on pause and resume; no money moves.
- Stage 5 (tone): copy note that a pause step refilling the EMI hold says why it shows less than the share.
- Stage 5 (label only, if cheap): a stranger's credit of exactly a take back's amount stays labelled as a transfer, and the real credit as income; balances end right (final review M1, accepted).
- Stage 5 (cutover): re-run the checker on the cutover pull, since data since 9 Dec is unproven; CUTOVER.md also says the importer relinks every imported tap once (S3-R11).

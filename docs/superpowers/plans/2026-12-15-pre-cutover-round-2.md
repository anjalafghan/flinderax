# Pre-cutover round 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** This is the last round before `next/` replaces the live app. It gives the owner four pots with a Myself/Dates hero on Today, one "what was it?" picker everywhere, and the editors and daily flows from the old app that block the cutover: fixed payments, goals, income/settings, "Do this" with "I moved", paste a text, unread texts, category chips and month in order.

**Architecture:** The engine (`next/src/rules/money/`) gains one output, `Plan.pots`, built only from figures it already computes, plus one new answer kind, `myself` (S5-R1). Every other change is web work in `next/web/src` over server routes that already exist. Parallel web tasks each create their own components and tests only. One final task mounts them on `Money.tsx` and `App.tsx` and runs the checker, so no two parallel tasks touch the same file.

**Tech Stack:** Rust (axum 0.8, sqlx/SQLite, ts-rs), React 19, Tailwind and shadcn/ui primitives, Bun tests, Playwright e2e. Everything is in `next/`.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md` (Stage 2 "Show the working", "Money leaving Kotak gets one question"; Stage 5 "Today", "Freshness"). The owner's decisions of 15 Dec are in `.superpowers/sdd/2026-12-13-money-first-cutover/progress.md` (from "Owner test feedback" on) and bind over the spec. `borrow.md` (same folder) says what to port and from where. `ux-report.md` says what O-1 to O-5 already built, and `ux-review.md` lists the Minors folded in below.

## Global Constraints

- The look stays the black-and-white 7 Dec "Technical Grotesque" (`docs/design.md`, old repo). No visual redesign. Use Tailwind token names only (never hex), building blocks from `web/src/components/ui/panel.tsx`, plain CSS motion (180ms `ease-state`, `.surface-enter`) and no animation library. Colour appears only in data (a red gap).
- Design for the phone first (the owner uses an iPhone). Every new screen must work at 375 px wide with no sideways scroll, and every tap target must be at least 44 px.
- Money is integer paise. Typed rupees go through `paiseFromText`/`toPaise` (web) or `validate::paise_from_text` (server). Never use float money.
- Copy:
  - Never use the words "want" or "need" in the UI.
  - Write "₹X of ₹Y left", never a bare percentage.
  - Lead with what is going well. Never say "behind" without saying when it is fixed.
  - The pot names are exactly **Myself**, **Dates**, **Needs** and **Savings**.
- Every figure the web shows comes from the engine. The web never adds, subtracts or recomputes money; it formats only. A figure is tappable to its details.
- Undo toasts replace confirmations only where the server has an undo: `POST /api/moves/undo`, `/api/plan/commitment/put-off/undo`, `/api/money/questions/clear`, `/api/goals/unarchive` and re-filing a transaction back to its previous category. A delete with no undo keeps its confirmation (commitment, income, transaction typed by hand). Use `toast(…, { action: { label: "Undo", onClick } })` from `components/ui/toast.ts`.
- Every new POST sends `Idempotency-Key` (the web's `useWrite` does). No new server route, except as named in Task 1 and Task 2 (none are planned).
- The engine's figures do not change, except under S5-R1 and S5-R2 below. The checker baseline is **G1 ×4, R:S2-R29 ×6, R:S2-R40 ×24, UNEXPLAINED 0**. Any new difference needs an `next/compare/allow.txt` line naming its ruling.
- Shared API types come from ts-rs: derive `ts_rs::TS`, list the type in `src/ts_bindings.rs`, run `UPDATE_GOLDEN=1 cargo test ts_bindings`, and import from `@/services/generated`.
- New migrations are numbered after `20270101000015_money_first_cutover.sql`. Never edit an existing one. After SQL changes, run `cargo sqlx prepare` (see the old repo's CLAUDE.md for the scratch-database recipe) and commit `.sqlx/`.
- Each task is done only when `next/scripts/check.sh` is green in its worktree. Task 8 also requires `NEXT_E2E_PORT=3150 bun run next:e2e` and the checker run.
- Port from the old app (`/Users/anjalafghan/Documents/rust/flinderax/web/src`, file:line in `borrow.md`) by restyling to the new tokens and dropping what `borrow.md` section C names: no couple goals, no wedding branches, no EMI/start-saving panels, no PotsPanel, no SwipeSorter, no counters.

### Rulings made in this plan (S5-Rn)

Each ruling gives what was decided, why, and the cost if it is wrong. Copy them into `docs/superpowers/rulings/stage-5.md` (create it in Task 1, using the format of `stage-3.md`).

- **S5-R1 (engine change):** On a Kotak withdrawal, "Just spending" means the **Myself** pot (a new stored kind, `myself`). The rule:
  - It counts as personal spending in the pay period of the debit, so Myself left and Safe to spend go down.
  - On the Kotak side it draws only on Kotak's free money and never dips a goal. Anything beyond free is a gap, worded "your own money paid from Kotak; it goes back with this month's savings move".
  - The same amount joins this period's "Savings to move" (`alloc_remaining`, never `budget.allocation_paise`, so goal shares are unchanged). When that move lands, Kotak's free money (or the gap) is made whole.
  - It is not offered for money from before (`before:` questions).
  - **Why:** the owner said "spending from savings is different from just spending from my wants". Without this rule, Kotak spending would always be a savings dip.
  - **Cost if wrong:** Safe to spend is lower by that amount until payday, and one more rupee figure sits in "Savings to move".
  - **Checker:** no imported answer has this kind, so no checker difference is expected. If one appears, it is a bug and gets no allow line.
- **S5-R2:** On a Kotak row, "A date" keeps O-4's behaviour: stored as `want_from_savings`, the row filed `dates`, savings pays, and it is a dip past free. "Was this one date?" (`DateGroups`) offers only rows from spending accounts and cards, never reserve rows, so a Kotak date is never counted in both the Dates pot and Savings.
  - **Cost if wrong:** a Kotak-paid date shows as a savings dip, not as Dates spending (see the open question for the owner). If `date_groups` already takes reserve rows, excluding them is a figure change; it needs an allow line `R:S5-R2`.
- **S5-R3:** In the hero:
  - **Myself** is `safe_to_spend.paise` (the same figure as Money's "free to spend"), "of" `spending.personal_allowance_paise`.
  - **Dates** is `cash.for_dates`, "of" `spending.dates.allowance_paise`.
  - When the account holds less than the allowance left, the pot says so: `held_back_paise = personal_left − safe` (Dates: `dates.left − for_dates`). The line reads "₹X held back: HDFC holds less than your allowance", and tapping it opens the how line.
  - **Cost:** none to the figures; this is wording only.
- **S5-R4:** Per day is `left / days_left`, rounded down to whole paise, with `days_left` as `period.days_left`. With 0 days left, per day equals left.
- **S5-R5:** **Needs** is `plan.fixed` (the fixed payments the spending account pays this pay period, from O-2): left `Σ left_paise`, of `Σ amount_paise`. Yearly bills paid from the reserve are Savings set-asides, not Needs.
  - **Cost:** a reserve-paid bill isn't in the Needs line (it is in the Savings line's set-asides).
- **S5-R6:** **Savings** is:
  - `gap_paise`: the reserve's gap;
  - `dipped_paise`: Σ `drawn_paise` of goals with `back_on_track_by`;
  - `back_on_track_by`: the latest such date;
  - `refill`: one row per month from this month up to that date, each the sum, over dipped goals, of the refill pace `goals.rs` already uses for `back_on_track_by`, capped at what each goal still lacks.

  The web prints "back on track by March". With no dip and no gap, Savings is "On track".
- **S5-R7:** The picker's step 1 is the same component everywhere. The choices depend only on where the money left from:
  - **Kotak (reserve) questions:** From savings (default), Just spending, A date, A goal, A bill or fixed payment, Saved or invested, Split. "From savings" is stored as `want_from_savings` (the dip).
  - **HDFC and card rows:** Just spending (default), A date, A goal, A bill or fixed payment, Saved or invested. There is no Split, because a bank row has one category. There is no "From savings", because the money didn't leave savings.
  - **Cost:** an HDFC row can't be split. Work-around: add the second part by hand.
- **S5-R8:** On HDFC and card rows, each choice maps to a route that already exists:

  | Choice | Route and body |
  |---|---|
  | Just spending | `POST /api/ingest/transactions/update {category}`, with the category chips |
  | A date | the same route, `{category: "dates"}` |
  | A bill or fixed payment | the same route, `{category: <that payment's category>}`. A spread payment is paid down by its category; a whole one is still matched by amount and day |
  | Saved or invested | the same route, `{category: "investments"}` or `"transfer"` |
  | A goal | `POST /api/wants/bought {goal_id, price_paise, paid_from: spending}` for an envelope, or `POST /api/goals/bought {goal_id}` for a goal |

  **Cost:** a whole fixed payment paid at a different amount isn't marked paid. That is as today.
- **S5-R9:** The default is a guess. A note or merchant whose first word is "date" (case-insensitive, e.g. "DATE dinner") is **A date**. A reserve row is **From savings**. Any other row is **Just spending**. A choice the user taps always wins.
- **S5-R10:** The month status is one sentence built in the engine (`rules/money/pots.rs::month_line`), never in the web.
  - It leads with what is fine, then the first thing to fix with its date, e.g. "Spending is on track; savings are ₹7,876 short, back on track by March."
  - With nothing to fix: "On track: ₹X left for you and ₹Y for Dates until 30 Dec."
- **S5-R11:** The freshness pill reads "<account> from <source>, <time>", followed by "· Refreshed <relative>". The source comes from `accounts.balance_source` (`bank_text`, `statement`, `typed`, or anything else read as "estimate"), and `<time>` from `balance_as_of`. "Refreshed" comes from React Query's `dataUpdatedAt`. Both re-render every minute.
- **S5-R12:** Fixed payments, goals and income/settings get their own pages under Money: `/money/fixed`, `/money/goals` and `/money/plan`. They are linked from the Money nav pills and from the Needs and Savings lines. They are not sheets, so the phone has room for the forms.

### Minors from `ux-review.md` and where they go

| Minor | What | Task |
|---|---|---|
| 1 | Dates filing never undone on Clear or a non-Dates answer | Task 2 |
| 2 | "Not one in particular" (a `need` with no pick) can't be chosen | Task 4 |
| 3 | `row_categories` N+1 | Task 2 |
| 4 | Envelope wording flickers before `useWants` loads | Task 8 |
| 5 | "Office travel?" offered on rows before this pay period | Task 2 |
| 6 | "metro" matches "Metropolis" | Task 2 |
| 7 | Today still says "Safe to spend"; some held sheets only explain | Task 3 |
| 8 | No commitment editor | Task 5 |

The "which fixed payments" server field is already done by O-2 (`Plan.fixed`). It is not redone.

## Review Focus

1. **A Kotak withdrawal answered "Just spending" and then cleared.** Myself left, Safe to spend, "Savings to move" and the Kotak gap all return to exactly their earlier values. Task 2 test `myself_answer_cleared_restores_every_figure`.
2. **A Dates filing then Clear, or then "Just spending".** The row's category goes back to what it was if it is still unlocked and still `dates`, and the Dates pot figure never moves. Task 2 tests `dates_filing_undone_on_clear_or_other_answer` and `dates_filing_leaves_dates_pot_unchanged`.
3. **A pay period with 0 days left, no Dates (single user), or no reserve.** The hero still renders. Dates is absent (not ₹0 of ₹0), per day equals left, and Savings is "On track" or absent with no reserve. Task 1 test `pots_without_dates_or_reserve`; Task 3 test `hero renders without Dates`.
4. **A fixed payment edited from ₹2,000 transport to ₹1,000 office_travel.** The Needs line and the in-hand "for office travel" update after the save, with no stale number on Today. Task 5 test `editing amount and category refreshes the plan`.
5. **Double taps on "I moved ₹X" or a picker choice on a slow phone.** The write is done once (same Idempotency-Key while pending), and the button is disabled while pending. Task 7 test `I moved twice sends one key`; Task 4 test `a second tap while pending sends nothing`.

---

## Order and parallel work

| Wave | Tasks | Can run in parallel? | Depends on |
|---|---|---|---|
| 1 | Task 1 (engine: pots), Task 5 (fixed payments editor), Task 6 (goals + income/settings editors), Task 7 (Do this, paste, unread, month in order) | Yes, four worktrees. Task 1 is server and golden/generated; Tasks 5–7 are web-only new files. | HEAD 0f55e7b |
| 2 | Task 2 (picker server: `myself`, Minors 1/3/5/6), Task 3 (Today hero) | Yes, two worktrees. Task 2 is server; Task 3 is web, reading Task 1's types. | Task 1 merged |
| 3 | Task 4 (one picker, web) | Alone | Task 2 merged |
| 4 | Task 8 (mount, e2e, checker, notes) | Alone, last | All |

**Files no parallel task may touch:** `web/src/pages/Money.tsx`, `web/src/App.tsx`, `web/src/layout/*`, `web/src/services/generated.ts` (Tasks 1 and 2 regenerate it), `src/rules/money/golden*`, and `next/compare/allow.txt`. Task 3 owns `web/src/pages/Today.tsx`. Task 8 owns the rest.

---

### Task 1: The four pots in the engine

**Files:**
- Create: `next/src/rules/money/pots.rs` and `next/src/rules/money/pots_tests.rs`; `docs/superpowers/rulings/stage-5.md`
- Modify: `next/src/rules/money/mod.rs` (add `pub mod pots;` and `Plan.pots`, `Plan.month_line`); `next/src/rules/money/earmarks.rs` (`AccountEarmarks.balance_source`); `next/src/rules/money/input.rs` (`AccountIn.balance_source`); `next/src/db/money.rs:51` (select `balance_source`); `next/src/ts_bindings.rs`; `next/web/src/services/generated.ts` (regenerated); the golden JSON
- Test: `next/src/rules/money/pots_tests.rs`, `next/tests/api/money/` (one API test)

**Interfaces:**
- Produces (Rust, all `Serialize + ts_rs::TS`):
  ```rust
  pub struct PotOut { pub left_paise: i64, pub of_paise: i64, pub per_day_paise: i64, pub days_left: i64, pub held_back_paise: i64 }
  pub struct NeedsOut { pub left_paise: i64, pub of_paise: i64 }
  pub struct RefillMonth { pub month: String /* "2027-01" */, pub paise: i64 }
  pub struct SavingsOut { pub gap_paise: i64, pub dipped_paise: i64, #[ts(type="string | null")] pub back_on_track_by: Option<Date>, pub refill: Vec<RefillMonth>, pub account_id: Option<String> }
  pub struct Pots { pub myself: PotOut, pub dates: Option<PotOut>, pub needs: NeedsOut, pub savings: SavingsOut }
  pub fn pots(p: &Plan, goals: &[GoalPlan]) -> Pots;          // after the plan is built
  pub fn month_line(p: &Plan) -> String;                     // S5-R10
  ```
  `Plan.pots: Pots` and `Plan.month_line: String`. `AccountEarmarks.balance_source: Option<String>`.
- Consumes: `Plan.safe_to_spend`, `spending`, `cash.for_dates`, `fixed`, `period.days_left`, `accounts[].gap`, and `budget.goals[]` (`drawn_paise`, `back_on_track_by`, the refill pace from `goals.rs`, around line 283).

- [ ] **Step 1: Write the failing tests** in `pots_tests.rs`, using `test_fixtures`:
  - `myself_is_safe_to_spend_of_personal_allowance`:
    - `p.pots.myself.left_paise == p.safe_to_spend.paise`
    - `of_paise == p.spending.personal_allowance_paise`
    - `held_back_paise == p.spending.personal_left_paise - p.safe_to_spend.paise`
  - `dates_is_for_dates_of_dates_allowance`: `left == p.cash.for_dates` and `of == p.spending.dates.unwrap().allowance_paise`.
  - `per_day_floors_and_zero_days_is_left`: left 1_000_00 with 7 days gives 14_285; with 0 days, per day equals left.
  - `needs_sums_plan_fixed`: `left == Σ fixed.left_paise` and `of == Σ fixed.amount_paise`.
  - `savings_refill_matches_back_on_track_by`, using the owner fixture of a ₹32,910 withdrawal that dips goals:
    - `back_on_track_by` is the latest goal's date;
    - the last `refill` month is the month before it;
    - `Σ refill.paise == dipped_paise.min(what goals lack)`.
  - `pots_without_dates_or_reserve`: `dates.is_none()`, and savings has all zeros and an empty refill.
  - `month_line_leads_with_good_then_first_fix`: the exact strings from S5-R10 for one fine case and one gap case.
  - A proptest in `plan_props.rs`: `pots.myself.left_paise >= 0`, `held_back_paise >= 0`, and `needs.left <= needs.of`.
- [ ] **Step 2: Run** `cd next && cargo test pots`. Expected: FAIL (`pots` not found).
- [ ] **Step 3: Implement** `pots()` and `month_line()` in `pots.rs`. Call both at the end of `plan_once` (`mod.rs`) and fill `Plan.pots` and `Plan.month_line`. Load `balance_source` beside `balance_as_of` (`db/money.rs:51`) and copy it into `AccountEarmarks`. No existing field changes value.
- [ ] **Step 4: Run** `cargo test pots plan_props` and expect PASS. Then run `UPDATE_GOLDEN=1 cargo test golden ts_bindings` and confirm `git diff` on the golden JSON adds lines only (`git diff --numstat` shows 0 removed).
- [ ] **Step 5: Add an API test** `the_plan_has_four_pots_and_a_month_line` in `tests/api/money/`. `GET /api/dashboard/summary` (or whichever route returns `Plan`, as `money/questions.rs`'s O-1 test does) has `pots.myself.left_paise == safe_to_spend.paise` and a non-empty `month_line`.
- [ ] **Step 6:** Write `docs/superpowers/rulings/stage-5.md` with S5-R1 to S5-R12, copied from this plan.
- [ ] **Step 7: Run** `next/scripts/check.sh`. Expected: all green.
- [ ] **Step 8: Commit** `next: four pots and the month line in the plan (S5-R3..R6, R10, R11)`.

### Task 2: Picker server: "Just spending" from Kotak, and the question Minors

**Files:**
- Create: `next/migrations/20270101000016_myself_answers.sql`
- Modify:
  - `next/src/rules/money/questions.rs` (`AnswerKind::Myself`, its allocation);
  - `next/src/rules/money/replay.rs` (`validate` refuses `myself` for `before:`);
  - `next/src/rules/money/spending.rs` (`spend_seen` counts `myself` parts in the period);
  - `next/src/rules/money/cash.rs` (`alloc_remaining += myself_back`);
  - `next/src/http/money/questions.rs` (Minors 1 and 3);
  - `next/src/http/ingest/mod.rs:195-205` (Minor 5);
  - `next/src/rules/alerts.rs` `OFFICE_TRAVEL_WORDS` (Minor 6);
  - `next/src/rules/date_groups.rs` (S5-R2: reserve rows out, if they are in);
  - `.sqlx/`, `generated.ts`, the golden JSON
- Test: `next/src/rules/money/questions_tests.rs`, `questions_props.rs`, `next/tests/api/money/questions.rs`, `next/tests/api/ingest/office_travel.rs`

**Interfaces:**
- Consumes: Task 1's `Plan.pots`.
- Produces:
  - `AnswerKind::Myself`, serialised `"myself"`. It is in `Choices.kinds` for a dated question, never for `before:`.
  - `PlanInput` gains `myself_back: i64` (Σ `myself` parts whose debit is in this period), read by `Cash::of`.
  - No new route.

- [ ] **Step 1: Write the migration.** It rebuilds `reserve_answers` (from `20270101000005_reserve_answers.sql`; copy its columns, indexes and the GLOB check) with `kind IN ('want','want_from_savings','need','invested','moved_to_spending','myself')`. It copies the rows over, then drops the old table and renames the new one. `reserve_before_answers` is unchanged.
- [ ] **Step 2: Write the failing rule tests** in `questions_tests.rs`:
  - `myself_draws_free_only_and_never_dips_a_goal`: a ₹2,450 withdrawal with ₹1,000 free gives a draw on free of 1_000_00, no goal draws, and the reserve gap is 1_450_00 with a cause text containing "your own money paid from Kotak".
  - `myself_counts_as_personal_spending_this_period`: `spending.personal_left_paise` is lower by 2_450_00, and `cash.alloc_remaining` is higher by 2_450_00 (capped as `Cash::of` caps).
  - `myself_answer_cleared_restores_every_figure`: the plan with the answer, then cleared, equals the plan before for `safe_to_spend`, `spending`, `cash` and `accounts`.
  - `myself_is_refused_for_money_from_before`: `validate` gives `Err`.
  - A proptest in `questions_props.rs`: with `myself` answers, the reserve earmarks still sum to the balance and no goal's `drawn_paise` rises.
- [ ] **Step 3: Run** `cargo test myself`. Expected: FAIL.
- [ ] **Step 4: Implement** S5-R1 in `questions.rs` (`allocate`: a `myself` part takes free first and leaves the rest as gap, with no dip), `spending.rs`, `cash.rs` and `replay.rs`. Then `cargo sqlx prepare`.
- [ ] **Step 5: Run** `cargo test myself questions` and expect PASS.
- [ ] **Step 6: Write the failing API tests** in `tests/api/money/questions.rs`:
  - `dates_filing_undone_on_clear_or_other_answer` (Minor 1): answer `dates: true`, then `clear`, and the row's category is back to its earlier value. Again with a `want_from_savings` answer without `dates`: same result. A row locked by hand in between stays as it is.
  - `dates_filing_leaves_dates_pot_unchanged`: `dates_pot` and `pots.dates` are equal before and after a Dates answer (S5-R2).
  - `questions_list_reads_categories_in_one_query` (Minor 3): assert by behaviour that each question carries `category`. The fix is one `IN (…)` query in `row_categories` (`questions.rs:147`).
  - `myself_answer_round_trip`: POST `{parts:[{kind:"myself",…}]}` gives 200 and the plan's `pots.myself.left_paise` drops. `kind:"myself"` on a `before:` question gives 422 `field: "parts"`.
- [ ] **Step 7: Write the failing ingest tests** in `tests/api/ingest/office_travel.rs`:
  - `suggestion_only_in_this_pay_period` (Minor 5): a commute row dated before `period.start` has no `suggested_category`.
  - `metropolis_is_not_the_metro` (Minor 6): the match is whole-word, so "METRO" and "Mumbai Metro One" match, and "Metropolis labs" does not.
- [ ] **Step 8: Implement:**
  - Minor 1: on clear, or on an answer without `dates`, reset a row this answer filed if it is unlocked and still `dates`. Store the previous category when filing: add `filed_from TEXT` to the rebuilt table in Step 1's migration.
  - Minors 3, 5 and 6.
  - S5-R2: `date_groups` takes rows from spending accounts and cards only.
- [ ] **Step 9: Run** `next/scripts/check.sh`, then the checker on a fresh copy:
  `bun run next:compare -- --old ../../local-data/joy.db --work <scratch>`
  Expected: G1 ×4, R:S2-R29 ×6, R:S2-R40 ×24, UNEXPLAINED 0. If S5-R2 moved a figure, add `allow.txt` lines with the code `R:S5-R2` and the exact metric and dates, and say so in the report.
- [ ] **Step 10: Commit** `next: Just spending from Kotak is Myself (S5-R1); Dates filing undone; question minors`.

### Task 3: Today: the hero, the pots line, freshness, month status, the savings dip

**Files:**
- Create: `next/web/src/money/pots/Hero.tsx`, `PotsLine.tsx`, `Freshness.tsx`, `SavingsDip.tsx`, `words.ts` and their `*.test.tsx`
- Modify: `next/web/src/pages/Today.tsx`, `next/web/src/pages/Today.test.tsx`, `next/web/src/money/HeldSheet.tsx` (Minor 7: link the explain-only kinds to the pot details)

**Interfaces:**
- Consumes: `Plan.pots`, `Plan.month_line`, `AccountEarmarks.balance_source`/`balance_as_of`, `usePlan().dataUpdatedAt`.
- Produces (pure, `pots/words.ts`):
  - `potLine(p: PotOut): string` gives "₹X of ₹Y left".
  - `perDay(p: PotOut): string` gives "₹Z/day · N days left".
  - `freshness(a: AccountEarmarks, now: Date): string` gives "HDFC from bank text, 10:04 today".
  - `refreshed(ms: number, now: Date): string` gives "Refreshed 2 min ago".
  - `refillText(s: SavingsOut): string` gives "back on track by March".

- [ ] **Step 1: Write the failing tests:**
  - `words.test.ts`: the exact strings above for the owner's figures. Also: "₹0 of ₹5,397 left"; no "%" anywhere (`expect(all).not.toMatch(/%/)`); and the relative times "just now", "5 min ago", "2 h ago", "yesterday 18:40", "5 Dec".
  - `Hero.test.tsx`:
    - headings **Left to spend until payday**, **Myself** and **Dates**;
    - each pot has a `role="progressbar"` with `aria-valuenow = left` and `aria-valuemax = of`;
    - a held-back note shows only when `held_back_paise > 0`;
    - "hero renders without Dates" when `pots.dates` is null.
  - `PotsLine.test.tsx`: "Needs ₹X left · Savings ₹G short, back on track by March". Each figure is a link: Needs to `/money/fixed`, Savings to `/money#account-<id>`, Myself and Dates to sheets with the how line or Dates.
  - `SavingsDip.test.tsx`: renders only when `gap_paise > 0 || dipped_paise > 0`, with one row per refill month ("Jan ₹8,000") and the last line "back on track by March".
  - `Today.test.tsx`: the order is hero, pots line, month line, freshness pill, savings dip, gaps. The text "Safe to spend" is absent.
- [ ] **Step 2: Run** `bun run --cwd next/web test pots Today`. Expected: FAIL.
- [ ] **Step 3: Implement** the components with `Panel`, `Eyebrow` and the type scale.
  - The bars are a bordered track with a `bg-foreground` fill, not coloured.
  - Use the red accent only for a gap.
  - At 375 px, Myself and Dates sit side by side as two columns (`grid-cols-2`), and the hero amount uses `text-metric-xl`.
  - `Freshness` re-renders every 60 s (`setInterval` in a `useNow()` hook in `pots/`).
- [ ] **Step 4: Run** the tests and expect PASS. Then run `next/scripts/check.sh`.
- [ ] **Step 5: Commit** `next/web: Today hero split into Myself and Dates, pots line, freshness, month line, savings dip`.

### Task 4: One "what was it?" picker for Kotak questions, bank rows and card rows

**Files:**
- Create: `next/web/src/money/picker/Picker.tsx`, `picker/choices.ts`, `picker/CategoryChips.tsx` and their tests
- Modify: `next/web/src/money/words.ts` (keep only the earmark/in-hand helpers; move the choice logic to `picker/choices.ts`), `next/web/src/money/Questions.tsx`, `next/web/src/money/transactions/TxnRow.tsx`, `next/web/src/money/Questions.test.tsx`, `next/web/src/pages/Transactions.test.tsx`

**Interfaces:**
- Consumes: `AnswerKind` incl. `"myself"` (Task 2), `Choices`, `TxnRow`, `useAnswer`, `useClearAnswer`, `useUpdateTxn`, and the wants/goals `bought` writes (`money/wants/api.ts`).
- Produces:
  ```ts
  export type Source = "reserve" | "bank";                       // card rows are "bank"
  export type Pot = "savings" | "myself" | "date" | "goal" | "bill" | "saved" | "split";
  export function step1(source: Source, c: Choices | null): Pot[];   // S5-R7 order
  export function guess(source: Source, text: string | null): Pot;   // S5-R9
  export function step2(pot: Pot, c: Choices | null, goals: Choice[]): { value: string; label: string }[];
  export function toAnswer(pot: Pot, pick: string, amount_paise: number): AnswerPart;   // reserve
  export function toWrite(pot: Pot, pick: string, t: TxnRow): Write;                     // bank (S5-R8)
  export function potWords(pot: Pot): string;   // "From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split"
  ```
  `<Picker source payee amount guess onPick />` shows "₹2,450 to <payee> on 8 Dec. What was it?"

- [ ] **Step 1: Write the failing tests:**
  - `choices.test.ts`:
    - the `step1` orders from S5-R7 for each source;
    - `guess("bank","DATE dinner Bastian") === "date"`, `guess("reserve",null) === "savings"`, `guess("bank","Swiggy") === "myself"`;
    - `toAnswer("myself") → kind "myself"`, `toAnswer("savings") → "want_from_savings"`;
    - `step2("bill")` includes `{value:"need:", label:"Not one in particular"}` (Minor 2), and `toAnswer("bill","need:")` is `{kind:"need", goal_id:null, commitment_id:null}`;
    - no label matches `/\bwants?\b|\bneeds?\b/i`.
  - `Picker.test.tsx`:
    - the payee is in the question;
    - the guessed chip is inverted and `aria-pressed`;
    - one tap on a no-pick choice submits;
    - "a second tap while pending sends nothing";
    - after a submit, a toast with **Undo** calls `questions/clear` (reserve) or re-files the previous category (bank).
  - `CategoryChips.test.tsx` (borrow A10): the suggestion chip comes first, then 8 presets, then "More…" opening the full `CATEGORIES` select.
  - `Questions.test.tsx` and `Transactions.test.tsx`: both render `Picker`. A Kotak question defaults to "From savings". An HDFC row defaults to "Just spending" and shows the category chips. A card row behaves like HDFC.
- [ ] **Step 2: Run** `bun run --cwd next/web test picker Questions Transactions`. Expected: FAIL.
- [ ] **Step 3: Implement** `picker/*`, then swap `Questions.tsx` and `TxnRow.tsx` onto it.
  - Split stays as today for reserve questions (pre-filled parts on a reopened answer). Its rows use `step1("reserve")` minus Split and minus "A date".
  - The "Office travel?" pill becomes the first category chip.
- [ ] **Step 4: Run** the tests and expect PASS. Then run `next/scripts/check.sh`.
- [ ] **Step 5: Commit** `next/web: one what-was-it picker for Kotak, bank and card rows (S5-R7..R9)`.

### Task 5: Fixed payments editor

**Files:**
- Create: `next/web/src/money/fixed/FixedPage.tsx`, `fixed/PaymentForm.tsx`, `fixed/api.ts`, `fixed/words.ts` and their tests
- Port from: old `components/feature/fixed/FixedPayments.tsx:905-1072` (list), `:455-870` (AddPaymentDialog) and `fixed.ts`. Leave out the EMI and start-saving panels.

**Interfaces:**
- Consumes these routes:

  | Route | Body |
  |---|---|
  | `GET /api/plan/commitment/list` | |
  | `POST /api/plan/commitment/{create,update}` | `CommitmentPayload`: `label`, `amount_paise`, `day_of_month`, `account_id`, `category`, `frequency`, `due_month`, `every_months`, `first_month`, `to_account_id`, `active`, `spread` |
  | `POST /api/plan/commitment/delete` | `{id}` |
  | `POST /api/plan/commitment/put-off` and `/put-off/undo` | `{id}` |

  `CATEGORIES` comes from `transactions/categories.ts`.
- Produces: `export default function FixedPage()` (mounted at `/money/fixed` by Task 8) and `useCommitments()`.

- [ ] **Step 1: Write the failing tests** in `FixedPage.test.tsx`:
  - the list shows each payment: label, "₹2,000 a month · 5th", "Paid in bits" when `spread`, "Every 4 months" when `every_months > 1`, and "Paused" when `!active`;
  - "editing amount and category refreshes the plan": edit office travel to ₹1,000 and `office_travel`, the POST body has `amount_paise: 100000, category: "office_travel"`, and the `plan` and `commitments` queries are invalidated;
  - Add creates with `spread` only offered for monthly;
  - Put off shows a toast with Undo calling `/put-off/undo`;
  - Delete keeps a `ConfirmButton`;
  - a server 422 message is shown next to its field;
  - amounts are typed in rupees and sent through `toPaise`.
- [ ] **Step 2: Run** `bun run --cwd next/web test fixed`. Expected: FAIL.
- [ ] **Step 3: Implement.** One column at 375 px. Use the shadcn `Select` and `MoneyInput`. Use the word "fixed payment" (never "commitment" or "need").
- [ ] **Step 4: Run** the tests and expect PASS. Then run `next/scripts/check.sh`.
- [ ] **Step 5: Commit** `next/web: fixed payments editor (borrow B1)`.

### Task 6: Goals editor, and income and settings

**Files:**
- Create: `next/web/src/money/goals/GoalsPage.tsx`, `goals/GoalForm.tsx`, `goals/api.ts`, `next/web/src/money/plan/PlanPage.tsx`, `plan/IncomeSection.tsx`, `plan/SettingsSection.tsx`, `plan/api.ts` and their tests
- Port from: old `GoalsPanel.tsx:70-232` (GoalForm), `:234-280` (Contribute), `:293-476` (GoalItem), `:478-514` (Archived), without the couple/wedding branches. Also `pages/PlanPage.tsx:49-190` (Income) and `:192-460` (Settings), skipping the Guidance duplicates.

**Interfaces:**
- Consumes: `GET /api/goals`, `/api/goals/archived`; `POST /api/goals/{create,update,archive,unarchive,contribute,bought,skip}`; `GET /api/plan/income/list`; `POST /api/plan/income/{create,update,delete}` (`IncomePayload`); `GET /api/plan/settings/get`; `POST /api/plan/settings/{update,reset}`.
- Produces: `export default function GoalsPage()` (at `/money/goals`) and `export default function PlanPage()` (at `/money/plan`).

- [ ] **Step 1: Write the failing tests:**
  - `GoalsPage.test.tsx`:
    - each goal reads "₹X of ₹Y saved · ₹Z a month · ready by March". A dipped goal adds "back on track by March" (server `back_on_track_by`). Ready shows "Ready to buy".
    - create posts `{name, target_paise, by, bucket, priority, repeat_months}` with the bucket chosen as "Saving up for something" or "Safety money" (no want/need words);
    - Archive gives a toast with Undo calling `unarchive`;
    - Contribute takes rupees through `toPaise`.
  - `PlanPage.test.tsx`:
    - salary edit posts `amount_paise` and `day_of_month`;
    - every field from `settings/get` renders with its server label;
    - Reset keeps a confirmation;
    - an income delete keeps a confirmation.
- [ ] **Step 2: Run** `bun run --cwd next/web test goals plan`. Expected: FAIL.
- [ ] **Step 3: Implement.** Use one column at 375 px, and invalidate `plan` after every write.
- [ ] **Step 4: Run** the tests and expect PASS. Then run `next/scripts/check.sh`.
- [ ] **Step 5: Commit** `next/web: goals editor, income and settings (borrow B2, B3)`.

### Task 7: Do this with "I moved", paste a text, unread texts, month in order

**Files:**
- Create: `next/web/src/money/daily/DoThis.tsx`, `daily/PasteText.tsx`, `daily/UnreadTexts.tsx`, `daily/MonthOrder.tsx`, `daily/api.ts` and their tests
- Port from: old `ActionList.tsx:15-150`, `PasteAlert.tsx:12-96`, `UnrecognizedInbox.tsx:12-54`, `MonthOrder.tsx:1-69`

**Interfaces:**
- Consumes:
  - `Plan.actions` (`Action { text, severity, ledger: LedgerAction | null }`) and `Plan.order` (`Step`);
  - `POST /api/moves/record {kind, key, amount_paise, mode, from_account_id, to_account_id}` with `mode` `"moved"` or `"skipped"`, and `POST /api/moves/undo`;
  - `POST /api/ingest/parse` (`ParsePayload`), `GET /api/ingest/unrecognized`, `POST /api/ingest/unrecognized/dismiss`;
  - a take-back action posts `/api/wants/take-back/moved`, as `EarmarkBar` does.
- Produces: `<DoThis plan />`, `<PasteText />`, `<UnreadTexts />` and `<MonthOrder steps />`.

- [ ] **Step 1: Write the failing tests:**
  - `DoThis.test.tsx`:
    - each action's text;
    - a ledger action has "I moved ₹X", which posts `moves/record` with `mode:"moved"` and the action's exact `kind`, `key`, `amount_paise` and accounts;
    - a toast with Undo posts `moves/undo`;
    - "Skip this month" shows only when `skippable_paise > 0`;
    - "I moved twice sends one key" (the button is disabled while pending, and the same key is reused on retry).
  - `PasteText.test.tsx`: paste then Read posts `{text}`, the outcome sentence is shown for read, duplicate and not-understood, and an empty paste is refused.
  - `UnreadTexts.test.tsx`: the list shows the text and day; Dismiss posts and removes the item; with nothing unread, it renders nothing.
  - `MonthOrder.test.tsx`: numbered steps "1. Save", each with "Done" or "To do" as text (not colour), the amount, and `detail`.
- [ ] **Step 2: Run** `bun run --cwd next/web test daily`. Expected: FAIL.
- [ ] **Step 3: Implement.** Invalidate `plan`, `moves` and `transactions` after each write.
- [ ] **Step 4: Run** the tests and expect PASS. Then run `next/scripts/check.sh`.
- [ ] **Step 5: Commit** `next/web: Do this with I moved, paste a text, unread texts, month in order (borrow A8, A9, B4, B5)`.

### Task 8: Mount everything, e2e, the checker, and the notes

**Files:**
- Modify:
  - `next/web/src/App.tsx` (routes `/money/fixed`, `/money/goals`, `/money/plan`);
  - `next/web/src/pages/Money.tsx`:
    - nav pills for Fixed payments, Goals and Pay and settings;
    - `UnreadTexts` and `DoThis` at the top;
    - `PasteText` beside `StatementImport`;
    - `MonthOrder` after the accounts;
    - `Goals` links to `/money/goals`;
  - `next/web/src/money/EarmarkBar.tsx` and `Money.tsx` (Minor 4: pass `envelopes` only once `useWants` has data, and show envelope lines plainly ("Birthday ₹X") until then, never switching wording);
  - `next/e2e/*.spec.ts`;
  - `next/CUTOVER.md` (add the 7.5-revert line from final-review m-a, and the owner's first-day step: open Fixed payments and set office travel to ₹1,000 / Office travel);
  - `.superpowers/sdd/2026-12-13-money-first-cutover/progress.md`

**Interfaces:**
- Consumes: every component that Tasks 3 to 7 produce.

- [ ] **Step 1: Write the failing e2e tests** in `next/e2e/round2.spec.ts`, at the `mobile` viewport (375×812):
  - Today shows "Left to spend until payday", Myself and Dates.
  - Open Money, then Fixed payments, and edit a payment's amount. Back on Today, the Needs line shows the new figure.
  - Answer a Kotak question "Just spending", then press Undo on the toast, and the question is open again.
  - Re-file an HDFC row as "A date" from its picker.
  - Paste a known HDFC text and see the new row in Transactions.
  - `document.documentElement.scrollWidth <= 375` on Today, Money, Fixed payments, Goals and Pay and settings.
- [ ] **Step 2: Run** `NEXT_E2E_PORT=3150 bun run next:e2e`. Expected: the new spec FAILS and the old 11 pass.
- [ ] **Step 3: Mount** the components and add Minor 4's test in `EarmarkBar.test.tsx`: "envelope wording does not change once wants load".
- [ ] **Step 4: Run** `next/scripts/check.sh`, then `NEXT_E2E_PORT=3150 bun run next:e2e`. Expected: all green, 12+ specs.
- [ ] **Step 5: Re-run the checker baseline.** Use a fresh copy of `flinderax/local-data/joy.db` in a scratch dir: `bun run next:compare -- --old <copy> --work <scratch>`. Expected: G1 ×4, R:S2-R29 ×6, R:S2-R40 ×24, plus only the `R:S5-R2` lines Task 2 added (if any), and UNEXPLAINED 0. Paste the summary into `progress.md`.
- [ ] **Step 6: Look on the owner's copy.** Serve a read-only `.backup` of `flinderax/local-data/next.db` from scratch, as `ux-report.md` did. Do not touch :3300. Screenshot Today and Money at 375 px, and stop the server by its PID.
- [ ] **Step 7: Commit** `next: round 2 mounted; e2e, checker baseline, cutover notes`.

---

## Self-review notes

- **Coverage:**
  - Owner 1: hero (Task 3), freshness (Task 3), month line (Tasks 1 and 3), savings dip (Tasks 1 and 3), undo toasts (Global, Tasks 4, 5, 6, 7), phone first (Global, Task 8).
  - Owner 2: four pots (Task 1), pots line (Task 3), the Kotak Myself versus Savings rule (Task 2).
  - Owner 3: the picker (Tasks 2 and 4).
  - Owner 4: the editors (Tasks 5 and 6), Do this, paste and unread (Task 7), category chips (Task 4), month in order (Task 7). The "which fixed payments" field is already done (O-2).
  - Coordinator: Minors 1 to 8 are in the table above. The Dates-pot test is in Task 2, and the checker re-runs in Tasks 2 and 8.
- **Engine changes:** only S5-R1 (new kind; no checker difference expected) and S5-R2 (only if `date_groups` took reserve rows). Each is named with its cost.

### Open question for the owner (the only one)

- Do you ever pay for a date from Kotak? Today (S5-R2) such a date counts as a savings dip, not as Dates money. If Kotak dates happen, should they come out of the Dates pot (HDFC then moves the money back to Kotak, as S5-R1 does for Myself)? That would be one more engine change after the cutover.

# Rebuild, Stage 3: Wants as Envelopes, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Want goals become envelopes in Kotak that the owner can reorder, change, pause, resume, mark bought or take back without doing sums. Needs and savings can never be touched from these flows. "Can I afford it?" answers over the next 12 months, EMIs included, from the same engine.

**Architecture:** Envelopes stay rows in `goals` (`bucket = 'wants'`), so the spec's "existing `goal_skips`" and "negative goal contribution" hold literally. One new column (`monthly_paise`) and one new table (`take_backs`) are added. The pure engine (`next/src/rules/money/`) gains three things. `envelopes.rs` builds `Plan.wants`. `wants.rs` decides every action as a list of `WantWrite`s, which the DB executes and the property test applies to the input. `ahead.rs` + `afford.rs` walk up to 12 pay periods ahead and answer. HTTP lives in `next/src/http/money/wants.rs`. The web gets a Wants section and an afford sheet on the Money page.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9.1 (SQLite), time, proptest (dev), ts-rs; Bun, React 19, TanStack Query 5, Tailwind 4, shadcn/ui; Playwright.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md`. The Stage 3 section is binding. Stage 2 is what this builds on, and Stages 4 and 5 are seams this plan must not block. Also read:
- `docs/superpowers/plans/2026-12-10-rebuild-stage-2-money-engine.md` (its Tasks 6 to 11 are assumed to have landed as written)
- `.superpowers/sdd/2026-12-10-rebuild-stage-2-money-engine/{constraints.md,progress.md}` (rulings S2-R1..R17)
- `docs/superpowers/rulings/stage-1.md`
- `docs/design.md`

**Authority for ported behaviour:** the old app, read-only. Wants and afford come from `src/planner/{goals,afford}.rs` and `src/handlers/{goals,projection}.rs` (`afford_handler`, `skip`, `bought`). Port the rules, not the shapes. The old 12-month projection is not ported.

## Global Constraints

Everything in the Stage 2 plan's Global Constraints, plus its pre-flight rulings PF1 to PF14, still holds. In particular:
- Integer paise only, with no float even in EMI maths.
- `rules/money/**` is pure and has no clock.
- New tables bind `created_at` with no default and store `…Z` instants.
- Every POST accepts `Idempotency-Key`.
- The export or deny-list rule applies.
- `ts_rs` bindings are regenerated.
- Design tokens only, never hex.
- No personal content in fixtures or notes.

Stage 3 adds the following:

**Migration and engine rules**
- **Migration:** exactly one new migration, numbered after the newest file in `next/migrations/` at the time this stage starts (today that is `20270101000006_answers_without_draws.sql`; the next number is taken whatever it is then). Never edit an earlier one.
- **Stage 2 rulings that bind here:**
  - S2-R5/R8: a draw never takes a goal below 0. The dip order is free savings, then need goals from the lowest priority up. Envelopes are dipped only when picked.
  - S2-R6: promises are never cut to hide a gap.
  - S2-R13: answers store parts, and draws are derived on every plan.
  - S2-R14/R16: a need answer marks a due as paid only when part + set-aside draws ≥ the due.
  - S2-R17: before-answers explain only money before their stored window start.
  - Nothing in this stage changes them.

**What envelope actions may and may not do**
- **Actions move no paise.** Rearrange, monthly, pause, resume, take back, cancel and bought only change labels: skips, priorities, contributions and `take_backs` rows. The only thing that moves paise is "I moved it" on a take back. That records a real Kotak → HDFC move and leaves Σ balances unchanged.
- **Never a need:** no Stage 3 route or function may name, pause, take from or offer a need goal, the emergency fund, backup savings, the SIP, a fixed payment or the Dates pot.
  - A need goal id given to any `/api/wants/*` route answers **404**, exactly as an unknown id does.
  - `afford` never returns a step whose goal is not `bucket = Wants`.

**Copy**
- Tone (spec Stage 5 tone rules, applied now): lead with what fits. A "not yet" always says when and how it becomes yes, or, for "not within 12 months", what it would take. Numbers are exact via `format_inr`.
- Fixed copy, used verbatim:
  - `"Take {amount} from {name}? {name} is ready in {Month}, not {Month}."`
  - `"Fits from your personal money"`
  - `"Fits if you pause {name}"`
  - `"Fits in {Month} if you put {amount} a month"`
  - `"Not within 12 months"`
  - `"Kept as a fixed payment: {amount} a month on your card until {Month}"`
- `{Month}` is the full month name, plus the year when it is not this year or next January (`calendar::money_label` style: `"March"`, `"March 2028"`).

**Scope limits**
- Today is not changed. Want envelope balances are never shown as spendable anywhere.
- The old app (`/src`, `/web`) is not modified.

## Review Focus

1. **Pause after the monthly move.** Pausing an envelope whose money already reached Kotak this period must not raise personal money until the money is really back in HDFC. It must not double-subtract either (sync deleting the row *and* a negative contribution). Tested in Task 2 (`paused_after_the_move_keeps_the_budget`) and Task 3 (`pause_after_move_is_one_take_back`).
2. **A take back must not be swallowed by spare money or the dip order while it waits to be moved.** Its money is a promise-class `to_move_back` earmark in the reserve, so it is not part of reserve free money. Tested in Task 2 (`to_move_back_is_not_spare`).
3. **The take-back bank move counted twice.** A tap ("I moved it") followed by the Kotak debit and HDFC credit texts must move each balance once, and the Kotak debit must not become a question. Tested in Task 5 (`take_back_tap_then_texts_move_once`, `take_back_debit_is_not_a_question`).
4. **A stale confirmation.** The take-back screen shows "ready in March, not January". If the envelope changed in between (a sync, another tab), confirming must answer 409, not apply different numbers. Tested in Task 5 (`stale_take_back_is_409`).
5. **Price edge cases in afford:**
   - price 0 or negative → 422;
   - a price above every source and 12 months → "Not within 12 months" with its how line, never a month 13;
   - an EMI of 1 month equals paying now plus fee.

   Tested in Task 4 (`nothing_fits_says_what_it_would_take`, `one_month_emi_is_the_price_plus_fee`) and Task 5 (`afford_rejects_zero`).

---

## File Structure

```
next/
  migrations/<next>_envelopes.sql      goals.monthly_paise; take_backs (Task 1)
  src/rules/money/input.rs             GoalIn.monthly, .repeat_months; TakeBackIn; PlanInput.take_backs, .emis
  src/rules/money/goals.rs             wants use the stored monthly; paused-after-move rule
  src/rules/money/envelopes.rs         WantsOut, EnvelopeOut, ready months (Task 2)
  src/rules/money/wants.rs             WantAction, WantWrite, decide(), preview (Task 3)
  src/rules/money/ahead.rs             the month walk (Task 4)
  src/rules/money/afford.rs            AffordAsk, AffordAnswer, emi_monthly (Task 4)
  src/rules/money/{earmarks,budget,questions,actions,mod}.rs   modified
  src/db/money/wants.rs                load take_backs, execute WantWrite (Tasks 1, 5)
  src/db/money/transfers.rs            observe links take-back moves (Task 5)
  src/http/money/wants.rs              /api/wants/*, /api/plan/afford (Task 5)
  tests/api/money/wants.rs
  web/src/money/wants/{Wants,EnvelopeRow,TakeBackSheet,AffordSheet,api}.tsx(+ tests)
  e2e/wants.spec.ts
  compare/allow.txt, compare/src/main.rs (codes E1, E2)
  STAGE3_NOTES.md
```

---

### Task 0: Stage 2 carry-over (before any envelope work)

The Stage 2 final re-review left two money items that take-backs build on (ruling S2-R50, `docs/superpowers/rulings/stage-2.md`). They are fixed first, reviewed like any task.

**Files:**
- Modify: `next/src/rules/money/{replay.rs,input_dated.rs}`, `next/src/db/money/dated.rs`, `next/src/http/money/{moves.rs,transfer_cover.rs,transfer_parts.rs}` (or their current homes), `next/src/rules/money/earmarks.rs` (gap wording), `next/src/db/money/settle.rs` (cap test)
- Create: `next/migrations/<next number>_balance_figures_conventions.sql`
- Test: `next/src/rules/money/*_tests.rs`, `next/tests/api/money/{questions,moves}.rs`

**Interfaces:**
- Consumes `withdrawal_at` from `db/money/dated.rs`; `input_dated::as_at`.
- Produces `POST /api/moves/{id}/less` (the tap's unseen part was never moved: shrink the tap to what the bank showed). Idempotency-Key; `begin_write`/`finish_write`.

- [ ] **Step 1: Write failing tests:**
  - `same_day_answers_do_not_depend_on_ids`: Kotak ₹1,000 all in Emergency; ₹300 at 10:00 and ₹200 at 11:00 the same day, both answered "invested", with ids in both orders → Emergency ₹500, no gap, no `before:` question either way.
  - `a_taps_rest_after_three_days_links_to_the_tap`: tap ₹20,000; ₹12,000 pair on day 0; the ₹8,000 pair on day 5 → `unseen_paise` 0, the "Tapped, not seen yet" earmark gone, savings moved ₹20,000 (no separate ₹8,000 bank allocation), goal sync unchanged.
  - `moved_less_shrinks_the_tap`: tap ₹20,000, ₹12,000 seen, `POST /api/moves/{id}/less` → tap ₹12,000, earmark gone, Safe to Spend as if ₹12,000 had been tapped.
  - `a_recent_shortfall_is_not_called_before`: goals promised ₹1,000 more than Kotak holds with nothing withdrawn after the window start → the gap text reads "Kotak holds ₹1,000 less than its goals are promised", and no question offers to count it as money that went before.
  - `settle_cap_commits_the_last_pass`: a settle that would never converge (test hook) stops after 4 passes, commits, and the returned plan matches the database.
  - `balance_figures` rows carry `created_at` from the app clock and an `at` passing the GLOB check.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement:**
  - Answers replay in the order of their withdrawal's instant (`withdrawal_at`; `txn_id` only to break exact ties); `as_at` keeps only the draws of answers replayed before this one.
  - A bank pair equal to an open tap's unseen part, same direction, links to that tap within the 45-day question window (±3 days stays the rule for the first part).
  - The undated shortfall that appeared after a before-answer's window start gets the "holds less than promised" wording; the `before:` question covers only shortfall older than its window (S2-R17/R18 unchanged).
  - The migration adds `created_at` (bound from `state.now()`, no default) and a GLOB check on `at`.
- [ ] **Step 4: Run** `next/scripts/check.sh`, `bun run next:e2e`, and the checker on the production copy → clean, exit 0. **Commit** `next: Stage 2 carry-over (same-day answers, a tap's late rest, moved less)`.

---

### Task 1: Envelope schema, loader and export

**Files:**
- Create: `next/migrations/<next>_envelopes.sql`, `next/src/db/money/wants.rs`
- Modify:
  - `next/src/rules/money/input.rs`, `next/src/db/money.rs`, `next/src/db/money/goals.rs`, `next/src/db/money/cards.rs`
  - `next/src/import/mod.rs`, `next/src/http/export.rs`
  - `next/tests/api/{import,lifecycle,schema}.rs`, `next/tests/fixtures/old_small.sql`

**Interfaces:**
- Migration:
  - `ALTER TABLE goals ADD COLUMN monthly_paise INTEGER CHECK (monthly_paise IS NULL OR monthly_paise >= 0)`. NULL means "follow the date", which is the Stage 2 pace. Every converted want goal starts NULL.
  - The `take_backs` table:
    ```sql
    take_backs (take_back_id TEXT PK,
      user_id → users CASCADE,
      goal_id → goals CASCADE NULL,
      reason TEXT NOT NULL CHECK IN ('take_back','pause','bought','treat'),
      amount_paise INTEGER NOT NULL CHECK > 0,
      contribution_id INTEGER NULL → goal_contributions(id) ON DELETE SET NULL,
      to_spending INTEGER NOT NULL CHECK IN (0,1),
      on_day TEXT NOT NULL,
      moved_at TEXT NULL (…Z GLOB),
      from_txn_id → transactions SET NULL,
      to_txn_id → transactions SET NULL,
      created_at TEXT NOT NULL (…Z GLOB, no default),
      CHECK ((reason = 'treat') = (goal_id IS NULL)))
    ```
    Index `(user_id, moved_at)`.
- `GoalIn` gains `monthly: Option<i64>` and `repeat_months: Option<i64>`.
- `TakeBackIn { id: String, goal_id: Option<String>, reason: TakeBackReason, amount: i64, on: Date, to_spending: bool, moved_on: Option<Date> }`. `TakeBackReason` is (serde snake_case) `TakeBack | Pause | Bought | Treat`.
- `EmiIn { card_id: String, monthly: i64, months_left: i64, as_of_month: i32 }`.
- `PlanInput` gains `take_backs: Vec<TakeBackIn>` and `emis: Vec<EmiIn>`.
  - `take_backs` holds every row whose `moved_at` is NULL with `to_spending = 1`, plus every row moved on or after the period start.
  - `emis` holds every `card_emis` row.
- `db::money::wants::load_take_backs(conn, user_id, period_start: Date, offset_minutes: i64) -> sqlx::Result<Vec<TakeBackIn>>`.
- `db::money::cards::load_emis(conn, user_id) -> sqlx::Result<Vec<EmiIn>>`.
- `import::ImportReport.repairs` gains `("want_goals_as_envelopes", n)`. This only counts the rows. The importer changes no want-goal row (its `monthly_paise` stays NULL).

- [ ] **Step 1: Write failing tests**
  - `import.rs::want_goals_arrive_as_envelopes_unchanged`. The fixture has two want goals (one with `repeat_months = 4`), contributions and a skip. After import:
    - `target_paise`, `target_date`, `priority`, `repeat_months`, the Σ contributions per goal and the skip rows equal the old ones;
    - `monthly_paise IS NULL`;
    - `repairs` contains `("want_goals_as_envelopes", 2)`.
  - `schema.rs::money_tables_bind_created_at` includes `take_backs`.
  - `schema.rs::take_back_reason_and_goal_agree`: inserting `reason='treat'` with a goal_id fails, and `reason='pause'` without one fails.
  - `lifecycle.rs::every_table_is_exported_or_deliberately_left_out`: `take_backs` is exported by `user_id`, after `goal_contributions`.
  - The loader unit test `db::money::wants::loads_open_and_this_period`:
    - an unmoved to-spending row is loaded;
    - a row moved before the period start is not;
    - an unmoved `to_spending = 0` row is not.
- [ ] **Step 2: Run** `cd next && cargo test --test api import schema lifecycle && cargo test --lib db::money::wants` → FAIL.
- [ ] **Step 3: Implement.** Write the migration, the loader fields (`monthly_paise`, `repeat_months` in `load_goals`), `load_take_backs`, `load_emis`, the export entry and the import count. Then run `cargo sqlx prepare` (scratch DB) and `UPDATE_GOLDEN=1 cargo test ts_bindings`.
- [ ] **Step 4: Run** → PASS. `cargo clippy --all-targets -- -D warnings` → clean. `cargo test --lib rules::money` still passes, because the new fields default to empty / `None` in fixtures.
- [ ] **Step 5: Commit** `next: envelope schema (monthly amount, take backs), loader and export`.

### Task 2: Envelopes in the engine (`Plan.wants`, earmarks, personal)

**Files:**
- Create: `next/src/rules/money/envelopes.rs`, `next/src/rules/money/envelopes_tests.rs`
- Modify:
  - `next/src/rules/money/{goals,budget,earmarks,actions,mod}.rs`
  - `next/src/rules/money/{golden.json,golden.rs,plan_props.rs,test_fixtures.rs}`

**Interfaces:**
- `EarmarkKind`: `WantGoal` is renamed `Envelope` (serde `envelope`), and `ToMoveBack` (serde `to_move_back`) is added. Stage 4's `treat_jar` still slots in.
- Earmark placement:
  - Every envelope earmarks its saved in the **reserve**, whatever its `hold` / `account_id`. With no reserve, it uses the Stage 2 fallback.
  - `to_move_back` is one earmark per unmoved `to_spending` take back, labelled `"Taken back from {name}, to move"`. It sits in the reserve after the envelopes and before `bill_set_aside`. It is promise-class (S2-R6): never cut.
- `goals.rs`, for `bucket = Wants`:
  - **Monthly amount:** `monthly = Some(m)` gives `this_month = min(m, remaining)`. `None` keeps the Stage 2 pace (the date's ceil, or 0 when undated).
  - `needs_monthly_paise` is the dated pace, or `m` when there is no date.
  - **Paused before the move:** `skipped` with nothing moved this period (`saved - saved_before <= 0`) behaves as in Stage 2: give 0, `Skipped`, `skipped_paise = m`.
  - **Paused after the move:** `skipped` with `moved = saved - saved_before > 0` gives `give = moved`, status `Skipped`, `skipped_paise = 0`. The budget is unchanged. The money comes back only through its `pause` take back.
- `GoalPlan.ready_by` for a want:
  - with `monthly = Some(m > 0)`: `ready_month(target, saved_before, m, today, skipped)`;
  - otherwise: the Stage 2 effective date.
- `envelopes.rs`:
  - `pub fn ready_month(target: i64, saved_before: i64, monthly: i64, today: Date, paused: bool) -> Option<Date>`. This is the first of month `month_index(today) + ceil((target − saved_before) / monthly) − 1 + (paused as i32)`. It is `None` when `monthly == 0` and the envelope is not full.
  - `EnvelopeOut { id, name, position: i64, target_paise, saved_paise, monthly_paise, monthly_set: bool, wish_by: Option<Date>, ready_by: Option<Date>, late: Option<String>, status: EnvelopeStatus, this_month_paise, moved_this_period_paise, repeat_months: Option<i64> }`.
    - `position` is 1..n by `(priority, name, id)`.
    - `late` is set when `ready_by > wish_by`, as `"Ready in {Month}; {amount} a month makes {Month}"`.
  - `EnvelopeStatus` is `Filling | Paused | Ready | Waiting`:
    - `Waiting`: the monthly amount is 0 and the envelope is not full;
    - `Ready`: saved ≥ target.
  - `TakeBackOut { id, goal_id, name, reason, amount_paise, to_spending, moved_on: Option<Date>, text: String }`. `text` is `"Move ₹2,000 from Kotak to HDFC"` while unmoved.
  - `WantsOut { allowance_paise, dates_paise, envelopes_paise, wants_listed_paise, back_paise, personal: Figure, envelopes: Vec<EnvelopeOut>, take_backs: Vec<TakeBackOut> }`.
  - `pub fn wants(input: &PlanInput, budget: &Budget) -> WantsOut`.
- `budget.rs`: `personal_how` adds `.plus("Back from envelopes", back)`, where `back` is Σ `amount` of `take_backs` with `to_spending && moved_on ∈ [period start, today]` and `goal_id.is_some()`.
  - The term goes after "Skipped goals" and before "Wants paid as fixed payments".
  - `budget()` adds it only when `month == month_index(input.today)`.
- `Plan` gains `wants: WantsOut`.
- `actions.rs`: each unmoved to-spending take back gives an `info` action with its `TakeBackOut.text`.

- [ ] **Step 1: Write failing tests** (`envelopes_tests.rs`, `earmarks_tests.rs`, `plan_tests.rs`):
  - `the_wants_lines_add_up`. Use the owner shape: allowance ₹28,460, Dates ₹16,000, envelopes A (priority 1) and B (priority 2) at ₹2,532 a month each, ₹1,999 of wants paid as fixed payments. Assert:
    - `wants.allowance_paise == 2_846_000`, `dates_paise == 1_600_000`, `envelopes_paise == 506_400`, `wants_listed_paise == 199_900`, `back_paise == 0`;
    - `personal.paise == 539_700`;
    - `allowance + back == dates + envelopes + wants_listed + personal`.
  - `stored_monthly_overrides_the_pace`: an envelope with target ₹6,000, nothing saved, `by` 2027-06-01 and `monthly = Some(200_000)`, today 2026-12-10, gives `this_month_paise == 200_000` and `ready_by == 2027-02-01`. With `monthly = None`, the Stage 2 pace is unchanged: `this_month_paise == 85_715` (₹6,000 over 7 months, rounded up).
  - `late_envelope_says_what_makes_its_date`: the same envelope with `by` 2027-01-01 gives `late == Some("Ready in February; ₹3,000 a month makes January")`.
  - `paused_after_the_move_keeps_the_budget`: an envelope with `saved_before` 0, saved ₹2,532 (moved this period) and `skipped`:
    - `this_month_paise == 253_200`;
    - `budget.personal.paise` equals the unpaused plan's;
    - status `Skipped`.
  - `paused_before_the_move_frees_personal`: nothing moved and `skipped` → `personal` rises by exactly ₹2,532.
  - `moved_take_back_raises_personal_once`: a `take_back` of ₹2,000, `to_spending`, `moved_on` today, gives personal +₹2,000 and a how term `"Back from envelopes"` ₹2,000. The same row moved before the period start gives +₹0.
  - `to_move_back_is_not_spare`: reserve ₹50,000, envelope A saved ₹8,000 after a −₹2,000 take-back contribution, and the unmoved take back of ₹2,000. Assert:
    - the reserve has `to_move_back` ₹2,000;
    - `free` is the balance − ₹8,000 − ₹2,000;
    - `plan.spare` treats ₹2,000 less as spare than without the row.
  - `envelopes_always_sit_in_the_reserve`: a want goal with `keep = true` earmarks in the reserve, not in HDFC (deviation E1).
  - Extend `prop_earmarks_sum_to_balance` and `prop_total_is_conserved` with random envelopes (monthly `Some`/`None`, skipped, moved) and random take backs.
- [ ] **Step 2: Run** `cargo test --lib rules::money` → FAIL.
- [ ] **Step 3: Implement.** Keep `goals.rs` under ~500 lines (move want logic into `envelopes.rs` if needed).
- [ ] **Step 4: Golden.** Run `UPDATE_GOLDEN=1 cargo test --lib golden`. Review the diff by eye: the only changes allowed are `want_goal` → `envelope` and the new `wants` object. `golden_agrees_with_old_except_listed` passes with no new `DEVIATIONS` entry. Then run → PASS, and clippy clean.
- [ ] **Step 5: Commit** `next: envelopes in the engine (wants lines, pause after the move, take backs)`.

### Task 3: Envelope actions as pure decisions

**Files:**
- Create: `next/src/rules/money/wants.rs`, `next/src/rules/money/wants_tests.rs`, `next/src/rules/money/wants_props.rs`

**Interfaces:**
- `WantAction` (serde `tag = "action"`, snake_case):
  - `Reorder { goal_ids: Vec<String> }`
  - `Monthly { goal_id, monthly_paise: Option<i64> }`
  - `Pause { goal_id }`, `Resume { goal_id }`
  - `TakeBack { goal_id, amount_paise: i64, to_spending: bool, expect_saved_paise: i64 }`
  - `CancelTakeBack { take_back_id }`
  - `Bought { goal_id, price_paise: i64, paid_from: PaidFrom }`
  - `MovedBack { take_back_id }`
- `PaidFrom` is `Spending | Reserve { txn_id: String }`.
- `WantWrite`:
  - `SetPriority { goal_id, priority: i64 }`
  - `SetMonthly { goal_id, monthly: Option<i64> }`
  - `AddSkip { goal_id, period_key }`, `RemoveSkip { goal_id, period_key }`
  - `AddContribution { goal_id, amount: i64, on: Date, note: &'static str }` (negative only)
  - `AddTakeBack { take_back: TakeBackIn }` (written with the id of the contribution just added)
  - `RemoveTakeBack { take_back_id }` (also removes its contribution)
  - `MoveTargetDate { goal_id, months: i64 }`
  - `Archive { goal_id }`
  - `Answer { txn_id, parts: Vec<AnswerPart> }` (Stage 2's answer write)
  - `MarkMoved { take_back_id, on: Date }`
- `pub fn decide(input: &PlanInput, plan: &Plan, action: &WantAction, new_id: &mut dyn FnMut() -> String) -> Result<Vec<WantWrite>, WantRefusal>`.
- `pub fn apply(input: &mut PlanInput, writes: &[WantWrite])`. This is the model of what the DB does, and the property tests use it.
- `pub fn preview(input: &PlanInput, plan: &Plan, goal_id: &str, amount: i64) -> Result<TakeBackPreview, WantRefusal>`, where `TakeBackPreview { goal_id, name, amount_paise, saved_before_paise, saved_after_paise, ready_before: Option<Date>, ready_after: Option<Date>, text: String, from_account: String, to_account: String }`.
  - `text` is the fixed copy. When the ready month does not change, it reads `"Take {amount} from {name}? {name} is still ready in {Month}."`.
- `WantRefusal` (each maps to the HTTP code shown):
  - `NotAnEnvelope` → 404
  - `ReorderSetDiffers` → 422 `goal_ids`
  - `AmountOutOfRange` → 422 `amount_paise`
  - `Stale` → 409
  - `AlreadyMoved` → 409
  - `NotPaused` → 409
  - `NotAQuestion` → 404
- Rules:
  - **Lookup:** every goal id is looked up among `input.goals` with `bucket == Wants`. Anything else (a need, unknown, archived) is `NotAnEnvelope`.
  - **Reorder:** the set must equal the active envelopes exactly. Priorities are 1..n in the given order.
  - **Monthly:** `Some(m)` needs `0 ≤ m ≤ target`. `None` goes back to following the date.
  - **Pause:**
    - before the move → `AddSkip`, plus `MoveTargetDate(1)` when dated (as the old skip);
    - after the move (`saved − saved_before > 0`) → `AddSkip` + `AddContribution(−moved, "Paused")` + `AddTakeBack { reason: Pause, amount: moved, to_spending: true }`.
    - Pausing an already-paused envelope is a no-op (`Ok(vec![])`).
  - **Resume:**
    - `NotPaused` unless skipped;
    - otherwise `RemoveSkip` (and `MoveTargetDate(−1)` when the pause moved it);
    - if a `Pause` take back exists this period: unmoved → `RemoveTakeBack`; moved → `AlreadyMoved`.
  - **TakeBack:**
    - `1 ≤ amount ≤ saved`;
    - `expect_saved_paise` must equal the plan's saved, else `Stale`;
    - writes `AddContribution(−amount, "Taken back")` + `AddTakeBack { reason: TakeBack }`.
  - **CancelTakeBack:** only while unmoved. Writes `RemoveTakeBack`.
  - **MovedBack:** only while unmoved and `to_spending`. Writes `MarkMoved(today)`.
  - **Bought:** `price > 0`. Then:
    - `Spending` → `AddContribution(−min(price, saved), "Bought")` + `AddTakeBack { reason: Bought, amount: min(price, saved), to_spending: true }`.
    - `Reserve { txn_id }` → the txn must be one of `plan.questions` (else `NotAQuestion`). Writes `Answer { parts: [Want min(price, saved) on goal] + [WantFromSavings rest] }`, where each part is > 0 and the parts sum to the debit (the debit is the price).
    - Then the envelope restarts: `MoveTargetDate(repeat_months)` when `repeat_months` is set, else `Archive`.

- [ ] **Step 1: Write failing tests** (`wants_tests.rs`; fixtures use the owner shape plus a need goal Emergency):
  - `need_goal_is_not_an_envelope`: every action naming Emergency gives `NotAnEnvelope`.
  - `reorder_must_name_every_envelope`: [B] alone gives `ReorderSetDiffers`. [B, A] gives B priority 1 and A priority 2.
  - `pause_before_move_is_a_skip_only`: writes `[AddSkip, MoveTargetDate(1)]`, with no contribution.
  - `pause_after_move_is_one_take_back`: B moved ₹2,532 this period. Pause writes exactly one `AddContribution(−253_200)` and one `AddTakeBack{Pause, 253_200, to_spending: true}`. After `apply` + `plan`, the reserve `to_move_back == 253_200` and B's envelope earmark drops by ₹2,532.
  - `resume_cancels_an_unmoved_pause`. Also `resume_after_money_moved_back_is_409`, which gives `AlreadyMoved`.
  - `take_back_preview_says_what_changes`. Shoes has target ₹6,000, saved ₹4,000 before this period, monthly ₹2,000, today 2026-12-10. The preview of ₹2,000 has `ready_before == 2026-12-01` (`ready_month`: ceil(₹2,000 / ₹2,000) = 1 → December) and `ready_after == 2027-01-01` (the take-back contribution has no `period_key`, so it counts in saved before; ceil(₹4,000 / ₹2,000) = 2 → January). The text is `"Take ₹2,000 from Shoes? Shoes is ready in January, not December."`.
  - `take_back_over_saved_is_refused`: saved + 1 gives `AmountOutOfRange`. `expect_saved_paise` ₹1 off gives `Stale`.
  - `bought_from_spending_restarts_a_repeat`: `repeat_months` 4 gives `[AddContribution(−saved,"Bought"), AddTakeBack{Bought}, MoveTargetDate(4)]`. Without a repeat, the last write is `Archive`.
  - `bought_from_kotak_answers_the_question`: a reserve question of ₹6,500 against Shoes saved ₹6,000 gives `Answer { parts: [Want 600_000 Shoes, WantFromSavings 50_000] }` and then `Archive`. With no such question → `NotAQuestion`.
- [ ] **Step 2: Property tests** (`wants_props.rs`, 256 cases each):
  - `prop_actions_move_no_paise`: random owner-like inputs and a random sequence of 1 to 8 valid actions, applied through `decide` + `apply`. After each action:
    - every account's balance is unchanged, except under `MovedBack` (the property's model moves −amount reserve / +amount spending, so Σ balances is unchanged);
    - every account has Σ earmarks + free == balance;
    - every envelope's saved is ≥ 0;
    - every need goal's `saved_paise` and `this_month_paise` are unchanged.
  - `prop_refusals_write_nothing`: an action that returns `Err` leaves the input unchanged (`decide` returned no writes).
- [ ] **Step 3: Run** `cargo test --lib rules::money::wants` → FAIL. Implement, then run → PASS, and clippy clean.
- [ ] **Step 4: Commit** `next: envelope actions decided purely (pause, take back, bought, reorder)`.

### Task 4: "Can I afford it?" over 12 months

**Files:**
- Create: `next/src/rules/money/{ahead,afford}.rs`, `next/src/rules/money/afford_tests.rs`

**Interfaces:**
- `ahead.rs`:
  - `pub const AHEAD_MONTHS: usize = 12`.
  - `pub fn walk(input: &PlanInput, plan: &Plan, n: usize) -> Vec<MonthAhead>` returns `n` pay periods after the current one.
  - `MonthAhead { start: Date, label: String, personal_paise: i64, emis_paise: i64, room_paise: i64, envelopes: Vec<(String /*id*/, String /*name*/, i64 /*priority*/, i64 /*this month*/)> }`.
  - Each step builds the next input: `today` = the next payday (`Period::of(...).payday1`); `allocation` = default; `bank_rows`, `questions`, `answers`, `before_answers` and `take_backs` emptied. Each goal's `saved` and `saved_before` grow by the previous step's `this_month_paise`, capped at the target, with no skips. Then `budget(&next, month_index(next.today))`.
  - `emis_paise` = Σ `emi_effective(...).0` for EMIs still running that month.
  - `room_paise = max(0, personal − emis) × SAVE_UP_SHARE_BPS / 10_000`, with `SAVE_UP_SHARE_BPS = 5_000`.
  - `label` = `money_label(start, pays_next_month_from_day)`.
- `afford.rs`:
  - `AffordAsk { price_paise: i64, when: When, envelope_id: Option<String>, pay: Pay }`.
  - `When` is `Now | Month(i32 /*month index*/)`.
  - `Pay` (serde tag `mode`, as the old one) is `Now | Emi { months: i64 /*1..=24*/, rate_bps: i64 /*0..=6000*/, fee_paise: i64 }`.
  - `pub fn emi_monthly(principal: i64, rate_bps: i64, months: i64) -> i64` is integer only. With rate 0 it is `ceil(principal / months)`. Otherwise it is the smallest whole-rupee amount `M` (binary search in i128) such that `n` months of `balance += ceil(balance × rate_bps / 120_000); balance −= M` end ≤ 0.
  - `pub fn with_gst(fee: i64) -> i64` (GST 18%).
  - `pub fn afford(input: &PlanInput, plan: &Plan, ask: &AffordAsk) -> AffordAnswer`.
  - `AffordAnswer { verdict: Verdict, headline: String, how: How, steps: Vec<AffordStep>, month: Option<Date>, monthly_paise: i64, new_envelope: Option<NewEnvelope>, emi: Option<EmiOut> }`.
  - `Verdict` is `FitsNow | FitsIf | FitsLater | NotWithin12 | EmiFits | EmiTooMuch`.
  - `AffordStep { kind: StepKind /*Pause|TakeBack*/, goal_id, name, paise, effect: String }`.
  - `NewEnvelope { name: Option<String>, target_paise, monthly_paise, by: Date }`.
  - `EmiOut { monthly_paise, months, fees_paise, total_paise, extra_paise, until: Date, kept_text: String }`.
- The algorithm. The signature and tests do not determine it, so it is fixed here:
  1. **Now (`Pay::Now`).**
     - Set `free = max(0, min(plan.spending.personal_left_paise, plan.safe_to_spend.paise))`.
     - If an `envelope_id` is given and it is an envelope: `have = free + its saved`. If `price ≤ have`, the answer is `FitsNow` ("Fits from {name}" / with personal). Bought is the one-tap action.
     - If `price ≤ free` → `FitsNow`, `"Fits from your personal money"`.
     - Else take envelopes by `priority` descending (lowest priority first), skipping Dates (never an envelope) and the named envelope:
       - Pause steps first: each unpaused envelope whose this-month money has not moved adds its `this_month_paise`. Stop as soon as the price is covered.
       - Then take-back steps on `saved`, the last one partial.
     - Covered → `FitsIf` with the steps. Each `effect` is the `preview` text's second sentence, or `"{name} is ready a month later"` for a pause. The headline is `"Fits if you pause {names}"` / `"Fits if you take back {amount} from {name}"` (joined with `" and "`).
  2. **Later.** Run this when Now does not fit, or when `when = Month(m)`.
     - `need = price − (named envelope saved)`.
     - For `k = 1..=12` (or only the `k` of month `m`): set `X = ceil(need / k)`. Month `j ≤ k` passes when `X ≤ room_j + paused_j`, where `paused_j` pauses the lowest-priority envelopes in month `j` as needed, **each envelope at most once over the whole plan**.
     - The first passing `k` → `FitsLater`, `month = walk[k−1].start`, `monthly_paise = X`, `new_envelope = { target: price, monthly: X, by: month }`. The steps are its pauses (effect `"pause {name} in {Month}"`). The headline is `"Fits in {Month} if you put {X} a month"`, plus `", and pause {name} once"` when there are pauses.
     - `when = Month(m)` failing but an earlier/later `k` passing → that `k`'s answer, with the headline prefixed `"Not by {Month}. "`.
     - No `k` passes → `NotWithin12`, with the headline `"Not within 12 months"`. Its how line is `price ÷ 12 = X a month against {room_12} you could put aside`.
  3. **EMI.**
     - `monthly = emi_monthly(price, rate, months)`, `fees = with_gst(fee)`, `total = monthly × months + fees`, `extra = total − price`.
     - It fits when `monthly ≤ room_j` for each of the first `min(months, 12)` walked months, and `fees ≤ free` now.
     - Fits → `EmiFits`. `until` = the first of the month `months − 1` after the next statement's month. `kept_text` is the fixed copy. Otherwise → `EmiTooMuch`, and its how line names the month that fails.
     - EMIs never use pauses or take backs.
  - Every answer's `how` sums (`How::sums()`). No step ever names a need goal.

- [ ] **Step 1: Write failing tests** (`afford_tests.rs`; the owner shape: personal ₹5,397, personal left ₹3,000, safe to spend ₹3,000; envelopes A (priority 1, ₹2,532/mo, saved ₹5,064) and B (priority 2, ₹2,532/mo, saved ₹7,000); a card EMI of ₹3,815 with 3 months left as of 2026-11; pay on the 30th; today 2026-12-10):
  - `emi_maths_without_floats`:
    - `emi_monthly(10_000_000, 1_200, 12) == 888_500` (equals the old float result);
    - `emi_monthly(1_500_000, 1_500, 6) == 261_100`;
    - `emi_monthly(1_500_000, 0, 6) == 250_000`;
    - `emi_monthly(4_000_000, 1_600, 12) == 363_000`;
    - `with_gst(19_900) == 23_482`.
  - `small_price_fits_from_personal`: ₹2,500 → `FitsNow`, `"Fits from your personal money"`, no steps.
  - `shoes_fit_if_you_pause_the_last_want`: ₹4,000 → `FitsIf`, steps `[Pause B ₹2,532]`, headline `"Fits if you pause Want B"`.
  - `a_bag_takes_pauses_then_a_take_back`: ₹15,000 → steps `[Pause B 253_200, Pause A 253_200, TakeBack B 693_600]`.
  - `never_offers_a_need`: with an Emergency need saved ₹1,00,000 and a price of ₹50,000, no step's `goal_id` is Emergency, for both `Now` and `Later`.
  - `the_walk_frees_the_emi_after_january`: `walk(..)[0].emis_paise == 381_500` (January money), `walk(..)[1].emis_paise == 0`, and `room` rises by `381_500 / 2`.
  - `a_bag_later_says_when_and_how_much`: ₹30,000 → `FitsLater`, with `monthly_paise × k ≥ 3_000_000`, `month == walk[k−1].start`, and `new_envelope.target_paise == 3_000_000`. Every walked month `j ≤ k` has `X ≤ room_j + paused_j`.
  - `nothing_fits_says_what_it_would_take`: ₹5,00,000 → `NotWithin12`, headline `"Not within 12 months"`, `how.sums()`, `month == None`.
  - `asked_for_a_month_that_is_too_soon`: ₹30,000 with `when` = next month → the headline starts `"Not by "` and names the passing month.
  - `emi_shows_its_cost_and_is_kept`: ₹15,000 over 6 months at 15% with a ₹199 fee → `EmiFits` iff ₹2,611 ≤ every room. `extra_paise == 261_100 × 6 + 23_482 − 1_500_000`, and `kept_text == "Kept as a fixed payment: ₹2,611 a month on your card until {Month}"`.
  - `one_month_emi_is_the_price_plus_fee`: 1 month at 0% → `total_paise == price + with_gst(fee)`.
- [ ] **Step 2: Run** `cargo test --lib rules::money::afford` → FAIL. Implement, then run → PASS, and clippy clean.
- [ ] **Step 3: Commit** `next: can I afford it, 12 months ahead on the engine's own month walk`.

### Task 5: Wants and afford routes; take-back moves matched to the bank

**Files:**
- Create: `next/src/http/money/wants.rs`, `next/tests/api/money/wants.rs`
- Modify:
  - `next/src/http/money/mod.rs`, `next/src/db/money/wants.rs` (`execute(conn, user_id, &[WantWrite], now) -> Result<(), AppError>`)
  - `next/src/db/money/transfers.rs` (`observe`), `next/src/rules/money/questions.rs` (`Known.take_backs`)
  - `next/src/http/money/goals.rs` (`/api/goals/{skip,bought}` on a want goal call `wants::decide`)
  - `next/tests/api/{main,route_contract,read_routes?}.rs`

**Interfaces:**
- Routes (signed in; every POST honours `Idempotency-Key`; each POST runs `load_input` → `plan` → `decide` → `execute` in one `BEGIN IMMEDIATE` and returns the new `WantsOut`):
  - `GET /api/wants` → `WantsOut`.
  - `POST /api/wants/{order,monthly,pause,resume,take-back,take-back/cancel,take-back/moved,bought}`. The bodies are the matching `WantAction` fields. Money text fields go through `validate::paise_from_text`.
  - `POST /api/wants/take-back/preview {goal_id, amount_paise}` → `TakeBackPreview`. It writes nothing.
  - `POST /api/plan/afford` (the old path the old MCP calls) `{amount_paise, pay, when?: "now"|"YYYY-MM", envelope_id?}` → `AffordAnswer`. It writes nothing. `amount_paise ≤ 0` → 422 `amount_paise`. EMI months outside 1..=24 or a rate outside 0..=6000 → 422.
  - `POST /api/wants/afford/apply {ask: AffordAsk, steps: Vec<AffordStep>}`. It recomputes `afford`. Steps that differ → 409. Otherwise it decides and executes each step as `Pause` / `TakeBack { to_spending: true }` in one transaction.
- `take-back/moved` writes the take back's `moved_at = now` and two `balance_moves` (−amount on the reserve, +amount on the spending account at `now`, `txn_id` NULL), as the Stage 2 `moves/record` tap does.
- `observe`:
  - A reserve debit equal to a take back that is unmoved or tap-moved-unlinked (`from_txn_id IS NULL`), within `MATCH_DAYS` of its `on_day` / `moved_at`, links `from_txn_id`. It returns "already moved" when the tap moved the balance.
  - A spending-account credit links `to_txn_id` the same way.
  - An unmoved one matched by both texts is marked moved at the credit's instant.
- `Known` gains `take_backs: Vec<(i64, Date)>`. A reserve debit equal to one within `MATCH_DAYS` is not a question.

- [ ] **Step 1: Write failing API tests** (`tests/api/money/wants.rs`, using the Stage 2 `seed_money` plus envelopes A and B, and Emergency):
  - `wants_reads_the_engine`: `GET /api/wants` equals `summary.wants`.
  - `a_need_is_404_everywhere`: each `/api/wants/*` POST with Emergency's id → 404, and so does another user's envelope.
  - `take_back_end_to_end`:
    1. Preview ₹2,000 from B, then confirm with `expect_saved_paise`.
    2. Check: the reserve `to_move_back == 200_000`, B saved −₹2,000, the reserve balance unchanged, and `summary.safe_to_spend` unchanged.
    3. Tap `take-back/moved`.
    4. Check: Kotak −₹2,000, HDFC +₹2,000, `budget.personal` +₹2,000, and Σ balances unchanged.
  - `stale_take_back_is_409`: preview, then a goal sync changes B, then confirm with the old saved → 409, with no rows written.
  - `take_back_tap_then_texts_move_once`: tap, then amount-only texts (Kotak debit ₹2,000, HDFC credit ₹2,000) → each balance moved once, and both txn ids linked.
  - `take_back_debit_is_not_a_question`: an unmoved take back plus a Kotak debit text of the same amount a day later → not in `/api/money/questions`, and the take back is linked.
  - `pause_after_move_end_to_end`: after the monthly move, pause B → 200 (not the Stage 2 409). `goal_contributions` gains one −₹2,532 row and `take_backs` one `pause` row. A second `GET /api/dashboard/summary` writes nothing more (settle is stable).
  - `same_action_twice_with_one_key_is_one`: two `take-back` POSTs with one `Idempotency-Key` → one `take_backs` row.
  - `writes_match_the_model`: for each action, after the POST, `load_input`'s goals and take backs equal `wants::apply(before, decide(...))`, compared by goal id on (saved, skipped, priority, monthly, by) and by take-back count and amounts.
  - `afford_rejects_zero` → 422. `afford_is_the_engine`: the body equals `afford(&load_input, &plan, &ask)`.
  - `afford_apply_refuses_changed_steps` → 409.
  - `goals_skip_on_a_want_is_the_same_rule`: `/api/goals/skip` on B after the move behaves exactly like `/api/wants/pause`.
  - `route_contract` and `read_routes` pass with the new paths.
- [ ] **Step 2: Run** `cargo test --test api money::wants money::questions money::moves` → FAIL.
- [ ] **Step 3: Implement.** Then `cargo sqlx prepare` and `UPDATE_GOLDEN=1 cargo test ts_bindings`.
- [ ] **Step 4: Run** → PASS. Then run `cargo test --all-targets` and clippy → clean.
- [ ] **Step 5: Commit** `next: wants and afford routes; take backs matched to the bank`.

### Task 6: The Wants section and the afford sheet

**Files:**
- Create:
  - `next/web/src/money/wants/{Wants,EnvelopeRow,TakeBackSheet,AffordSheet,api}.tsx`
  - `next/web/src/money/wants/{Wants,TakeBackSheet,AffordSheet}.test.tsx`
  - `next/e2e/wants.spec.ts`
- Modify: `next/web/src/pages/Money.tsx` (a Wants section after Goals, as part of "Budget"), `next/web/src/services/generated.ts` (regenerated)

**Interfaces:**
- Consumes `WantsOut`, `EnvelopeOut`, `TakeBackOut`, `TakeBackPreview`, `AffordAnswer` from `generated.ts`. The query key is `["wants"]`. Every write invalidates `["wants"]`, `["plan"]` and `["questions"]`.
- **Wants:**
  - The lines list is Wants → Dates → Envelopes → Fixed wants → (Back from envelopes) → Personal, using `HowLine` for `personal.how`.
  - Then one `EnvelopeRow` per envelope in `position` order: a `Bar` of `saved / target`, `"₹X a month · ready in {Month}"` (or `late`), and a status chip.
  - Then the open take backs, each with "I moved it" and "Cancel".
  - Want envelope money is never labelled spendable.
- **EnvelopeRow:** up / down buttons (`aria-label="Move {name} up"`) and native HTML5 `draggable` reorder, both posting `order`. Its menu holds monthly amount, pause / resume, take back and bought it.
- **TakeBackSheet:**
  1. Amount (rupees via `paise_from_text` on the server).
  2. Preview text.
  3. The bank move line `"Move ₹2,000 from Kotak to HDFC"`.
  4. Two buttons: "Take it back to spend" (`to_spending: true`) and "Leave it in savings" (`to_spending: false`). Confirm is disabled until a preview for the current amount has loaded.
- **AffordSheet ("Can I afford…?"):**
  - Inputs: price, when (now / a month picker up to 12), optional envelope, pay now / EMI (months, rate %, fee).
  - It shows `headline`, `HowLine`, the steps with their effects, and one "Do this" button: `afford/apply` for `FitsIf`, `goals/create` with `new_envelope` for `FitsLater`, `wants/bought` when the named envelope covers it.
  - EMI shows `monthly`, `extra` and `kept_text`.
- Copy: lead with what fits. Never "can't afford". Tokens only.

- [ ] **Step 1: Write failing web tests:**
  - `Wants.test.tsx`:
    - the lines render `₹28,460`, `₹16,000`, `₹5,064`, `₹1,999` and `₹5,397` in that order;
    - the "Move Want B up" click posts `{goal_ids: [B, A]}` with an `Idempotency-Key` header;
    - no rendered class contains `#`.
  - `TakeBackSheet.test.tsx`: Confirm stays disabled until the preview resolves. Then the body carries `expect_saved_paise` from the preview.
  - `AffordSheet.test.tsx`:
    - a `FitsIf` answer shows `"Fits if you pause Want B"` and the "Do this" post's steps equal the answer's;
    - a `NotWithin12` answer shows no "Do this".
- [ ] **Step 2: Run** `bun run --cwd next/web test` → FAIL. Implement with `Panel`, `SectionHead`, `Chip`, `Bar`. Run → PASS. `bun run typecheck` and `bun run --cwd next/web lint` → clean.
- [ ] **Step 3: e2e** `wants.spec.ts`:
  1. Seed the owner shape through the API.
  2. Move B above A.
  3. Ask "Can I afford ₹4,000 now?" → "Fits if you pause Want A" (A is now last), then "Do this" → A shows Paused.
  4. Take back ₹1,000 from B → the confirmation text appears, then the take back is listed, then "I moved it" → the Personal line rises by ₹1,000.

  Run `bun run next:e2e` → PASS.
- [ ] **Step 4: Commit** `next: Wants section and Can I afford it sheet`.

### Task 7: Proof on the production copy and Stage 3 notes

**Files:**
- Create: `next/STAGE3_NOTES.md`
- Modify: `next/compare/src/main.rs` (accept codes `E1`, `E2`), `next/compare/allow.txt` (only if a difference appears), `next/CUTOVER.md` (one line under "Importer": "want goals arrive as envelopes with `monthly_paise` NULL; no figure changes (Stage 3 checker run)")

**Interfaces:**
- New deviation codes (each needs a reason in `allow.txt`; any other difference is a bug to fix):
  - **E1:** envelopes always earmark in the reserve (`keep` / an account on a want goal is ignored).
  - **E2:** pausing an envelope after the monthly move is allowed and becomes a take back. The old app refused it.

- [ ] **Step 1: Write the failing test** `compare/src/metrics.rs::stage3_codes_are_known`: `classify` accepts a rule coded `E2` and still rejects `E9`. Run `cd next/compare && SQLX_OFFLINE=true cargo test` → FAIL, implement → PASS.
- [ ] **Step 2: Run on a fresh pull.** Run `bun run pull-prod`, then `bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare`. Expect exit 0 with **zero** differences on `goal.<want id>.{this_month,saved}`, `budget.wants_goals` and `budget.personal`, because conversion leaves `monthly_paise` NULL. Any `UNEXPLAINED` line is fixed in the engine with a test in the owning module, never allow-listed under E1 or E2 unless the cause is exactly that.
- [ ] **Step 3: Conversion proof.** On the imported copy, run a SQL check (kept in `STAGE3_NOTES.md` as a command, with no data). For every `bucket = 'wants'` goal, the per-goal Σ `goal_contributions`, `target_paise`, `target_date` and `priority` must equal the old DB's, and every account's balance must be unchanged. Record the counts.
- [ ] **Step 4: Check by hand** on `bun run next:dev` against `bun run dev:prod`, signed in as the owner:
  - the wants lines equal the old allowance split;
  - every envelope's "ready in" matches the old goal's date;
  - "Can I afford" for a small, a medium and a large price gives a now / if / later / not-within answer, each with a how line that adds up;
  - a take back previewed, confirmed, cancelled → Kotak earmarks back exactly.

  Re-import afterwards to discard the test writes.
- [ ] **Step 5: Write `next/STAGE3_NOTES.md`:**
  - the pull date and the checker result (days × users, differences per code);
  - the conversion counts;
  - the hand-check results as counts;
  - routes added and lines of Rust/TS added;
  - for Stage 4: the `treat` take-back reason is reserved for spending a money treat;
  - for Stage 5: Today must read `plan.wants` only as "not spendable", and the MCP gets `wants` + `afford` tools.

  No names, merchants or per-transaction amounts.
- [ ] **Step 6: Run** `next/scripts/check.sh` and `bun run next:e2e`, plus the old app's checks (unchanged) → all clean.
- [ ] **Step 7: Commit** `next: Stage 3 proof on the production copy; notes`.

---

## Done when

- Envelopes are listed, reordered, re-amounted, paused, resumed, bought and taken back from the Money page. Each is one POST that moves no paise. "I moved it" moves paise between own accounts only (Task 3 property tests, Task 5 `take_back_end_to_end`).
- No Stage 3 path can touch a need (Task 3 `need_goal_is_not_an_envelope`, Task 4 `never_offers_a_need`, Task 5 `a_need_is_404_everywhere`).
- "Can I afford it" answers now, if, later, not within 12 months, and EMI, each with a how line that sums.
- The checker exits 0 on a fresh pull, with zero differences for want goals. `STAGE3_NOTES.md` records it.

## Self-review

- **Spec coverage:**
  - One Wants screen with Dates as its own line: Tasks 2 and 6.
  - "I want to buy something" (fits, pause, take back, lowest-priority first, the month it will fit): Tasks 4 and 6.
  - Pause at any time, turning into a take back after the move: Tasks 2, 3 and 5.
  - Take back as a deliberate step with the bank move and confirmation via tap or matched credit, recorded as a negative contribution: Tasks 3 and 5.
  - The 12-month walk with the EMI fee and GST: Task 4.
  - Want money stays in Kotak and Today is untouched: Global Constraints and Task 6.
  - The controller's six decisions are in place. Decision 1 (conversion proven on prod) is Task 7. Decision 5 (checker) is Task 7.
- **Types:**
  - `TakeBackIn` and `TakeBackReason` are used by Tasks 1–5.
  - `WantWrite` is produced in Task 3 and executed in Task 5.
  - `AffordAsk` and `AffordAnswer` are produced in Task 4 and used in Tasks 5 and 6.
  - `EarmarkKind::Envelope` replaces `WantGoal` everywhere (golden reviewed in Task 2).
- **Proportion:** bodies are only given for the afford algorithm and the EMI rule, which the tests alone do not fix.
- **Stage 2 rulings:** S2-R16 and S2-R17 are untouched. "Bought from Kotak" uses only `want` / `want_from_savings` parts, never need parts, and no Stage 3 code writes before-answers.

## Decisions made in this plan

What was decided, why, and the cost if it is wrong.

**Data and conversion**
- **S3-1: Envelopes stay rows in `goals` (`bucket = 'wants'`); there is no new envelopes table.**
  - Why: the spec names `goal_skips` and a "negative goal contribution". One ledger means no conversion maths, so nothing can drift.
  - Cost: wants and needs share a table, and every wants route must filter by bucket. This is tested as 404.
- **S3-2: Conversion sets `monthly_paise` to NULL ("follow the date"), so no figure changes on import.** The stored monthly is used only once the owner sets it.
  - Why: this gives the owner zero surprise and a checker diff of zero.
  - Cost: an envelope with no date and no monthly shows "Waiting" until the owner sets one (no live want is undated).
- **S3-3 (E1): Envelopes always earmark in the reserve.**
  - Why: the owner's rule is that want money stays in Kotak.
  - Cost: a want goal kept elsewhere would move its earmark. There are none live, and the checker proves it.

**Pause and take back**
- **S3-4 (E2): Pause after the move keeps the month's budget unchanged.** The envelope keeps its moved share in the plan, and a `pause` take back carries the money out (one negative contribution).
  - Why: personal money must not rise before the money is back in HDFC, and nothing may be subtracted twice.
  - Cost: a paused-after-move envelope reads "Paused" while its this-month figure still shows the moved amount, explained by the open take back line.
- **S3-5: Take backs live in one table `take_backs` linked to their negative contribution.** Its reason CHECK already includes `treat`, so Stage 4's "spending a money treat works like a take back" needs no table rebuild.
  - Cost: one reserved reason no Stage 3 code writes.
- **S3-6: A take back is two-stage.**
  - The confirm step only re-labels: envelope → `to_move_back`, a promise earmark that spare money and dips cannot take.
  - Personal money rises only when the move is confirmed, by tap or by matched texts.
  - "Leave it in savings" makes the money plain free savings at once.
  - Why: this reconciles the controller's "back to free savings" with the spec's Kotak → HDFC step.
  - Cost: an unmoved take back sits as `to_move_back` until tapped or matched. Plan actions remind the owner.
- **S3-7: The confirm step carries `expect_saved_paise` and answers 409 when the envelope moved.**
  - Why: the confirmation must show exactly what changes.
  - Cost: a rare retry after a sync.

**Bought it**
- **S3-8: "Bought it" from Kotak works by answering that Kotak withdrawal (Stage 2's `want` answer).** Bought from HDFC or a card is a take back of reason `bought`. A non-repeating envelope is archived, and a repeating one moves its date by `repeat_months`.
  - Why: one money path per real debit, so "bought" can never double-count a Kotak withdrawal.
  - Cost: buying from Kotak before the debit shows needs the question to arrive first. The UI says so.

**One rule and pure decisions**
- **S3-9: `/api/goals/{skip,bought}` on a want goal run the same `wants::decide`.**
  - Why: one rule.
  - Cost: Stage 2's `skip_after_the_move_is_refused` now holds for needs only. That test is narrowed to a need goal.
- **S3-10: Actions are pure decisions (`decide` → `Vec<WantWrite>`) executed by the DB and applied to the model by `apply`.** `writes_match_the_model` ties the two together.
  - Why: the property test proves "moves no paise" on the same writes the DB runs.
  - Cost: a `WantWrite` the DB executes differently from `apply` is caught only by that API test.

**How afford answers**
- **S3-11: Afford's "free" source is the personal money left this period, `min(personal_left, safe_to_spend)`.** Free reserve savings are never offered.
  - Why: the spec lists only personal, pause and take back, and the anti-goals forbid savings as a source.
  - Cost: a purchase that free savings could cover is answered "later". The owner can still answer a Kotak withdrawal as "a want from savings".
- **S3-12: Future months may use half of each month's personal money (after running card EMIs) towards a saving plan.** This is `SAVE_UP_SHARE_BPS = 5_000`, plus pausing each envelope at most once.
  - Why: an answer that spends all personal money is not honest about daily life. "Once" matches the spec's "pause Perfume once".
  - Cost: the number is a guess; it is one constant to change.
- **S3-13: Card EMIs reduce each walked month's personal money until they end.** Why: they are paid from the card out of the allowance (the live EMI ends in January). Cost: if card spend already counts the EMI, answers are ₹3,815 too careful until it ends.
- **S3-14: An EMI answer only informs; it does not record anything.** The EMI is recorded when the bank's conversion text books `card_emis` (Stage 2 Task 7). An EMI must fit in the room without pauses, and the fee must fit in personal money now. The old rule (fits in savings beyond the SIP) is dropped because it would take from need goals.
  - Cost: until the text arrives, the new EMI is not in the plan.
- **S3-15: EMI maths is integer.** Interest is charged each month, rounded up, and the result is the smallest whole-rupee instalment (binary search). It reproduces the old float result on the old test.
  - Cost: it can differ from a bank's own figure by ₹1. The bank's booked EMI is what the plan uses.
- **S3-16: The month walk steps by pay periods and names months by `money_label`** (the 30 Dec pay is "January").
  - Why: this is the real calendar the owner lives by.
  - Cost: "in March" means the money paid on 28 Feb / 30 Mar per the setting.
- **S3-17: The future answer offers a new envelope (target = price, monthly X, by = that month) as its one tap.**
  - Why: "if you put ₹X a month" becomes a real envelope, the same object the owner already rearranges.
  - Cost: an extra envelope per answered question if the owner taps it often (it can be archived).
- **S3-18: `/api/plan/afford` keeps its old path (the old MCP calls it) with a new body.** `when` and `envelope_id` are optional, so the old body still parses.

**Web**
- **S3-19: Reorder uses up/down buttons plus native `draggable`, with no drag library.**
  - Why: there is no animation or drag library (design rules), and arrows are accessible.
  - Cost: drag on touch screens is basic.

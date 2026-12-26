# Today's seven boxes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Today's money card shows Myself, Dates, Goals, Savings, Office travel, Donation and Travel, display only.

**Architecture:** `pots::pots` (pure, `next/src/rules/money/pots.rs`) gains a `segments` part built from figures the plan already holds plus `spent_by_category`; the web (`next/web/src/money/pots/`) only draws it. No existing figure changes.

**Tech Stack:** Rust (next/), ts-rs generated types, React 19 + Bun tests, Playwright e2e.

**Spec:** `docs/superpowers/specs/2026-12-19-today-segregation-design.md`

## Global Constraints
- Money is integer paise; web formats with `inr` (`web/src/money/format.ts`) and does no money rules.
- Tailwind token names only, no hex; every control ≥44px; nothing wraps mid-word at 375px.
- `Plan.pots.myself`, `.dates`, `.needs`, `.savings` stay byte-identical (golden snapshots change only by added fields).
- New feature needs a line in `next/e2e/reach.spec.ts`.
- Generated types: `UPDATE_GOLDEN=1 cargo test ts_bindings` after changing a `ts_rs::TS` struct.

## Review Focus
- No Donation commitment / no Dates budget / no goals: the box is absent, never "₹0 of ₹0".
- A fixed payment paid by the reserve (not in `plan.fixed`): Office travel/Donation box is absent, not wrong.
- `travel` refunds (net negative): Travel shows ₹0, never negative.
- Date travel is shown inside Dates only and is not also counted in Travel.
- Two commitments in one category (office travel and a second one): amounts add up.

---

### Task 1: Server figures for the new boxes

**Files:**
- Modify: `next/src/rules/money/cash.rs` (`FixedOut`), `next/src/rules/money/pots.rs`, `next/src/rules/money/mod.rs:226`
- Test: `next/src/rules/money/pots_tests.rs`
- Regenerate: `next/web/src/services/generated.ts`, golden snapshots

**Interfaces:**
- Produces: `FixedOut.category: String` (the commitment's `category`).
- Produces in `pots.rs`: `pub struct SegmentsOut { goals: Option<GoalsBox>, reserve_balance_paise: Option<i64>, office_travel: Option<FixedBox>, donation: Option<FixedBox>, travel_paise: i64, date_travel_paise: i64 }`, with `GoalsBox { this_month_paise: i64, needs_monthly_paise: i64, count: i64 }` and `FixedBox { amount_paise: i64, paid_paise: i64, left_paise: i64 }`, all `Serialize, ts_rs::TS`; `Pots.segments: SegmentsOut` (Default).
- Produces: `pub fn segments(p: &Plan, by_category: &[(String, i64, i64)]) -> SegmentsOut`. `pots()` stays as is; `plan_once` fills `plan.pots.segments` after it using `spending::spent_by_category(input, &plan.spending, plan.period.start, input.today)`.

- [ ] **Step 1: Write failing tests** in `pots_tests.rs`: `segments_read_the_plans_own_figures` (gold fixture: `goals.this_month_paise` = sum of `p.budget.goals[].this_month_paise`; `reserve_balance_paise` = Reserve account `balance_paise`); `fixed_boxes_sum_commitments_by_category` (fixture with a spread `office_travel` commitment half paid and a `donation` one: `paid`, `amount`, `left` equal the `plan.fixed` entries, two same-category entries add); `boxes_absent_without_data` (no goals → `goals` None, no donation commitment → `donation` None, no reserve → `reserve_balance_paise` None); `travel_excludes_office_and_date_travel` (rows in `travel`, `date_travel`, `office_travel` → `travel_paise` only the first; `date_travel_paise` only the second); `travel_never_negative` (a net refund leaves 0).
- [ ] **Step 2: Run** `cd next && cargo test -p joy-next pots_tests::segments -- --nocapture`; expect compile FAIL (no `segments`).
- [ ] **Step 3: Implement.** Add `category` to `FixedOut` and fill it in `cash.rs:72` from `c.category`; implement `segments` as signatured above (sum by `category == "office_travel"` / `"donation"` over `p.fixed`; travel/date_travel from `by_category`, clamped at 0); wire into `mod.rs`.
- [ ] **Step 4: Regenerate and run** `UPDATE_GOLDEN=1 cargo test ts_bindings`, then update golden snapshots with the repo's usual `UPDATE_GOLDEN=1 cargo test`; `git diff` must show only added fields (no changed existing figures). Run `cargo test` and `cargo clippy --all-targets -- -D warnings`; expect clean.
- [ ] **Step 5: Commit** `next: today boxes: server figures for goals, savings, office travel, donation, travel`.

### Task 2: The boxes on Today

**Files:**
- Create: `next/web/src/money/pots/Segments.tsx`, `Segments.test.tsx`
- Modify: `next/web/src/money/pots/Hero.tsx`, `Hero.test.tsx`, `testData.ts`, `next/e2e/reach.spec.ts`

**Interfaces:**
- Consumes: `plan.pots.segments` (Task 1), `plan.pots.savings`, `Sheet` (`wants/Sheet`), `inr`.
- Produces: `export function Segments({ plan }: { plan: Plan })` rendering five smaller boxes in order Goals, Savings, Office travel, Donation, Travel as a 2-column grid under Myself/Dates; each is a ≥44px button opening a `Sheet` with its working.

- [ ] **Step 1: Write failing tests** (`Segments.test.tsx`): renders `Goals ₹X this month`, `Savings ₹balance` (plus the short line when `savings.short_paise > 0`), `Office travel ₹paid of ₹amount`, `Donation ₹paid of ₹amount`, `Travel ₹N` with no progressbar; an absent figure renders no box; opening a box shows its sheet. In `Hero.test.tsx`: Dates shows "of which date travel ₹X" only when `date_travel_paise > 0`.
- [ ] **Step 2: Run** `bun run --cwd web test src/money/pots`; expect FAIL.
- [ ] **Step 3: Implement** `Segments` with the `Pot`-style classes in `Hero.tsx` (reuse, extracting a shared box class only if it removes duplication); render it in `Hero` below the grid; add the date-travel line to the Dates pot.
- [ ] **Step 4: Add a reach line** to `reach.spec.ts` (Today → each box opens its sheet, at phone width) following the existing step format.
- [ ] **Step 5: Verify** `bun run typecheck`, `bun run --cwd web lint`, `bun run --cwd web test`; then check on the pulled prod copy at 375px (`bun run next:dev -- --pulled` in the Terminal panel): no mid-word wrap, 44px targets.
- [ ] **Step 6: Commit** `next: today boxes: Goals, Savings, Office travel, Donation, Travel on Today`.

### Task 3: Gate
- [ ] Run `bash next/scripts/check.sh --e2e`; expect all clean. Not pushing or deploying until the owner says "release it".

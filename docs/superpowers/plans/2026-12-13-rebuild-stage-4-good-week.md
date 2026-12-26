# Rebuild, Stage 4: The Good Week, Treats, People, Health, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A weekly check of three ticks (gym, ate healthy, spent within means) that decides good weeks; a treat jar that is real money (a savings-split line, an earmark in Kotak, unlocked a quarter per good week, swept to the next need goal at month end, spent as a take back); People catch-ups and quarterly Health readings; an end-of-week message in the app and the evening push. All per person, all imported from the old app, and the Stage 3 carry-over closed first.

**Architecture:** The weekly check is pure rules in `next/src/rules/week/` (no money engine inside it). The treat jar lives inside the money engine (`next/src/rules/money/treat_jar.rs`, `treats.rs`) because it is money: `plan()` reads the week's verdicts from `PlanInput.week` and the jar's ledger from `PlanInput.treat`, puts a `treat_jar` line in the savings split and a `treat_jar` earmark in the reserve, and says what is unlocked, locked and due to be swept. Writes follow the Stage 3 pattern: pure `decide` → `Vec<Write>` → DB executor, with `apply` as the model the property tests drive. Settling (`db/money/settle.rs`) also freezes decided weeks and writes month-end sweeps, each once. People and Health are small pure-rules / SQL / HTTP stacks of their own. Push is ported from the old app so the evening digest exists.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9.1 (SQLite), time, proptest (dev), ts-rs, web-push-native 0.6 (new, as the old app); Bun, React 19, TanStack Query 5, Tailwind 4, shadcn/ui; Playwright.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md`. The Stage 4 section is binding; Stage 5 is the seam this plan must not block (Today's line, navigation, MCP, scoped tokens). Also read:
- `docs/superpowers/rulings/stage-1.md`, `stage-2.md`, `stage-3.md` (all bind; "Carried to Stage 4/5" in stage-3.md is Task 0's list)
- `docs/superpowers/plans/2026-12-11-rebuild-stage-3-wants.md` (the decide/apply/execute pattern this plan reuses)
- `next/STAGE2_NOTES.md`, `next/STAGE3_NOTES.md`, `next/CUTOVER.md`, `docs/design.md`

**Authority for ported behaviour:** the old app, read-only. Weekly check: `src/planner/discipline.rs` (`check_refusal`, `run`, `best_run`, `week_start_of`) and `src/planner/diet.rs` (delivery merchants, eating-out cap). People: `src/planner/people.rs` (`next_due_on`, `status`, `next_occurrence`, `date_in_year`) and `src/handlers/{people/,followups.rs,facts.rs}`. Health: `health_marks` in `src/handlers/diet.rs`. Push: `src/push.rs`, `src/handlers/push.rs`. The old reward fund (`src/planner/reward_fund.rs`) is **not** ported: the spec replaces it.

## Global Constraints

Everything in the Stage 2 and Stage 3 plans' Global Constraints still holds. In particular:
- Integer paise only. `rules/**` is pure and has no clock: `today` and instants come in.
- New tables bind `created_at` from `state.now()` with no default and store `…Z` instants (GLOB checked); days are `YYYY-MM-DD` (GLOB checked).
- Every POST accepts `Idempotency-Key` (the global layer in `http/auth.rs`); every write route is one `BEGIN IMMEDIATE` (`begin_write_settled` → decide → execute → `finish_write` for anything touching money).
- Every new table is in `GET /api/export` (`http/export.rs::USER_TABLES`, parent before child) or on the deny list in `tests/api/lifecycle.rs` with a reason.
- Shared API structs derive `ts_rs::TS`, are listed in `src/ts_bindings.rs`, and `UPDATE_GOLDEN=1 cargo test ts_bindings` regenerates `web/src/services/generated.ts`.
- Design tokens and the type scale from `docs/design.md` / `web/src/index.css` only, never hex; building blocks from `web/src/components/ui/panel.tsx`; motion is plain CSS; no chart or animation library (the Health chart is hand-written SVG).
- No personal content in fixtures, tests or notes: synthetic names ("Friend A"), synthetic figures, counts only in notes.
- After SQL changes: `cargo sqlx prepare -- --bin joy` on a scratch DB; dynamic SQL is wrapped in `sqlx::AssertSqlSafe` and built from constants only.
- No file over ~600 lines; a rules file nearing ~500 lines is split into focused siblings (PF7).
- The old app (`/src`, `/web`) and the live app's data are not modified.

Stage 4 adds:

**Migration**
- Exactly one new migration: `next/migrations/20270101000014_good_week.sql` (the newest today is `20270101000013_goal_archived_at.sql`). It holds every DDL change of this stage and is written whole in Task 0 from the "Schema" section below. Later tasks never edit it; a schema fault found later is fixed by ruling, in that file only while it is unpushed (S3-R7 precedent).

**Rulings that bind here (unchanged by this stage):** S2-R5/R8 (a draw never takes a goal below 0; dip order free savings, then needs lowest priority up; envelopes only when picked), S2-R6 (promises never cut), S2-R13, S2-R45 (an answered withdrawal's draws depend only on the account as it stood at the withdrawal), S2-R46 (settle ≤ 4 passes), S3-5 (`take_backs.reason = 'treat'`, goal NULL), S3-6, S3-R27, S3-R32, S3-R33, S3-R34, S3-R36.

**Money rules for the treat jar**
- The jar moves no paise by itself. The monthly move carries its line into Kotak (like goal money); unlocking, locking and the month-end sweep only relabel money already in Kotak; the only paise movement is "I moved it" on a treat's take back (Kotak → HDFC), which leaves Σ balances unchanged.
- The jar never touches a need wrongly: a sweep only *adds* to a need goal (a positive contribution); spending a treat never names a goal; the treat line comes out of savings only after the safety-net goals' monthly minimums; the jar is never dipped by an answered withdrawal and is never spare money.
- Per person: every Stage 4 table carries `user_id`; every route filters by the caller. Another person's id answers **404**, exactly like an unknown id. Dates stays the couple's and is not touched.

**Notifications:** counts only, never a name or an amount (`CLAUDE.md`). The end-of-week push line drops the jar amount the in-app line carries.

**Fixed copy, used verbatim** (`{amount}` via `format_inr`; `{Weekday}` full English weekday; `{ordinal}` as `rules::week::ordinal`):
- Good week, run 1: `"3 of 3 this week: a good week. Treat jar {amount}."`
- Good week, run ≥ 2: `"3 of 3 this week, your {ordinal} good week in a row. Treat jar {amount}."`
- Not good, met 1 or 2: `"{met} of 3 this week, nearly there. Next week, {missing} makes it a good one."` (`missing` joins `"the gym"`, `"eating well"`, `"spending within your means"` with `" and "`)
- Not good, met 0: `"A fresh week starts {Weekday}. The gym, eating well and spending within your means make it a good one."`
- Push variants: the in-app text with `" Treat jar {amount}."` removed; the not-good push is `"{met} of 3 this week. Next week is a fresh start."`
- Food nudge: `"Was {Weekday} healthy?"`
- Eating-out cap: `"Eating out {amount} of your {cap} this month"`; over: `"Eating out is {amount} over your {cap} this month; it starts again on {d Mon}."`
- Treat locked: `"{n} more good weeks"` (`"1 more good week"`), `"{amount} more in the jar"`.
- Proposal: `"Your safety net is full. Make treats {amount} a month from {Month} money? That's 5% of what you saved and invested last month."`
- Health due: `"Time for this quarter's weight and waist"`; never measured: `"Add your weight and waist to start"`.

## Review Focus

1. **A week edited after its treat was spent.** Last week stays editable, so a good week can turn not-good after the jar money it unlocked was spent. The jar must never go below ₹0, a sweep never below ₹0, and the spent money stays spent. Tested in Task 4 (`relocking_after_a_spend_never_goes_below_zero`, `prop_jar_balance_is_unlocked_plus_locked`).
2. **The partner.** The partner signs in to the same app: they must see their own empty week, jar, people and health, and every id of the other person answers 404 on every Stage 4 route. Tested in Tasks 3, 5, 6, 7 (`partner_sees_none_of_it` in each API module).
3. **A short, late or second monthly move.** A move smaller than the plan, or arriving in two parts, fills the jar only with what really moved, never re-shares an earlier part, and a sweep only ever sweeps what was filled. Tested in Task 0 (`second_move_keeps_an_earlier_draw`) and Task 4 (`short_move_unlocks_no_more_than_filled`, `a_late_fill_is_swept_once`).
4. **The treat's bank move counted twice.** "I moved it" on a treat followed by the Kotak debit and HDFC credit texts moves each balance once, and the Kotak debit is not left as a question. Tested in Task 5 (`treat_tap_then_texts_move_once`, `treat_debit_before_the_tap_is_taken_by_it`).
5. **Food nudge edges.** A grocery or a refund asks nothing; a day already answered asks nothing; a day outside this week and last asks nothing; a delivery merchant filed `uncategorized` still asks. Tested in Task 2 (`food_nudge_edges`).

---

## Schema (written whole in Task 0 as `20270101000014_good_week.sql`)

Every new table: `user_id TEXT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE`, `created_at TEXT NOT NULL` with the `…Z` GLOB and no default; every day column has the `YYYY-MM-DD` GLOB.

```
-- 1. One goal-contribution row per monthly move (S3-R37). '' = a row from before this column
--    (a whole period's row, still split over its moves by amount), 'keep' = the share of a goal kept
--    in the spending account, 'tap:<move_id>' / 'txn:<to_txn_id>' = the move that brought it.
ALTER TABLE goal_contributions ADD COLUMN move_ref TEXT NOT NULL DEFAULT '';
DROP INDEX idx_goal_contributions_period;
CREATE UNIQUE INDEX idx_goal_contributions_period ON goal_contributions (goal_id, period_key, move_ref) WHERE period_key IS NOT NULL;

ALTER TABLE goals ADD COLUMN safety_net INTEGER NOT NULL DEFAULT 0 CHECK (safety_net IN (0, 1));
ALTER TABLE user_settings ADD COLUMN gym_days INTEGER NOT NULL DEFAULT 3 CHECK (gym_days BETWEEN 1 AND 7);
ALTER TABLE user_settings ADD COLUMN healthy_days INTEGER NOT NULL DEFAULT 5 CHECK (healthy_days BETWEEN 1 AND 7);
ALTER TABLE user_settings ADD COLUMN treat_budget_paise INTEGER NOT NULL DEFAULT 100000
  CHECK (treat_budget_paise = 0 OR treat_budget_paise BETWEEN 100000 AND 500000);
ALTER TABLE user_settings ADD COLUMN treat_since TEXT;             -- a pay period start; NULL: no jar yet
ALTER TABLE user_settings ADD COLUMN treat_answered_period TEXT;   -- the period whose proposal was answered

week_ticks (user_id, day, habit TEXT CHECK IN ('gym','healthy'), done INTEGER CHECK IN (0,1),
            source TEXT CHECK IN ('tap','food','import'), created_at, PRIMARY KEY (user_id, habit, day))
week_results (user_id, week_start, gym_days, healthy_days, gym_target, healthy_target,
              spent_paise, share_paise, good INTEGER CHECK IN (0,1), created_at, PRIMARY KEY (user_id, week_start))
treats (treat_id TEXT PK, user_id, name TEXT CHECK length 1..80, kind TEXT CHECK IN ('money','free'),
        cost_paise INTEGER NULL CHECK > 0, unlock_weeks INTEGER NULL CHECK BETWEEN 1 AND 52,
        unlock_jar_paise INTEGER NULL CHECK > 0, archived INTEGER DEFAULT 0 CHECK IN (0,1), created_at,
        CHECK ((kind = 'money') = (cost_paise IS NOT NULL)),
        CHECK (kind = 'free' OR unlock_jar_paise IS NULL),
        CHECK (kind = 'money' OR unlock_weeks IS NOT NULL OR unlock_jar_paise IS NOT NULL))
treat_claims (claim_id TEXT PK, user_id, treat_id → treats CASCADE, on_day,
              take_back_id TEXT NULL → take_backs(take_back_id) ON DELETE CASCADE, created_at)
treat_months (user_id, period_key, budget_paise INTEGER CHECK >= 0, created_at, PRIMARY KEY (user_id, period_key))
treat_jar (entry_id INTEGER PK AUTOINCREMENT, user_id, kind TEXT CHECK IN ('fill','sweep'), period_key,
           amount_paise INTEGER CHECK > 0, move_ref TEXT NOT NULL,     -- fill: 'tap:…'/'txn:…'; sweep: 'sweep:<n>'
           goal_id TEXT NULL → goals SET NULL, contribution_id INTEGER NULL → goal_contributions(id) SET NULL,
           on_day, created_at, UNIQUE (user_id, period_key, kind, move_ref))
people (person_id TEXT PK, user_id, name CHECK length 1..80, every_days INTEGER NULL CHECK BETWEEN 7 AND 365,
        last_contact_on TEXT NULL, archived INTEGER DEFAULT 0, created_at)
person_dates (date_id PK, user_id, person_id → people CASCADE, kind CHECK IN ('birthday','anniversary','remembrance','other'),
              label TEXT DEFAULT '', month 1..12, day 1..31, year INTEGER NULL, remind_days INTEGER DEFAULT 7 CHECK 0..60, created_at)
person_facts (fact_id PK, user_id, person_id → people CASCADE, text CHECK length 1..400, created_at)
followups (followup_id PK, user_id, person_id → people CASCADE, text CHECK length 1..400, due_on NULL, done_on NULL, created_at)
catch_ups (catch_up_id PK, user_id, person_id → people CASCADE, on_day, note TEXT DEFAULT '', created_at)
health_marks (mark_id PK, user_id, kind CHECK IN ('weight','waist','checkup'), measured_on,
              value_x10 INTEGER NULL CHECK (value_x10 IS NULL OR value_x10 > 0), note TEXT DEFAULT '', created_at)
```
Indexes: `(user_id, day)` on week_ticks; `(user_id, period_key)` on treat_jar; `(user_id, archived)` on treats and people; `(person_id)` on each person child; `(user_id, kind, measured_on)` on health_marks.

## File Structure

```
next/
  migrations/20270101000014_good_week.sql                 (Task 0)
  src/rules/money/move_share.rs (+ _tests)                one row per move (Task 0)
  src/rules/money/{budget,goals,earmarks,earmarks_reserve,spending,envelopes,input,mod}.rs   modified
  src/rules/money/treat_jar.rs (+ _tests, _props)          the jar in the engine (Task 4)
  src/rules/money/treats.rs, treats_apply.rs (+ _tests)    treat list state, enjoy/cancel decide + model (Task 4)
  src/rules/week/{mod,food,message}.rs (+ tests)           the weekly check (Task 2)
  src/rules/{people,health}.rs                             (Tasks 6, 7)
  src/rules/digest.rs                                      push bodies, counts only (Task 8)
  src/db/money/{settle,dated,goals}.rs                     per-move sync (Task 0); weeks frozen, sweeps (Tasks 3, 5)
  src/db/money/treats.rs                                   jar ledger load + execute + sweep (Tasks 4, 5)
  src/db/{week,people,health,push}.rs
  src/http/{week,treats,people,health,push}.rs
  src/import/convert.rs                                    diet, disciplines, rewards → week and treats (Task 1)
  src/import/{tables,mod}.rs, src/http/export.rs, src/ts_bindings.rs, src/config.rs
  tests/api/{week,treats,people,health,push}.rs, tests/api/money/moves_per_move.rs
  web/src/me/{Week,Treats,Health}.tsx, web/src/people/{People,Person}.tsx (+ tests), web/src/me/Notifications.tsx
  e2e/{week,treats,people}.spec.ts
  compare/{allow.txt,src/metrics.rs}                       codes G1, G2
  STAGE4_NOTES.md, CUTOVER.md
```

---

### Task 0: Stage 4 migration and the Stage 3 carry-over

Closes every "Carried to Stage 4/5" item of `rulings/stage-3.md` that belongs here, and lays the stage's one migration.

**Files:**
- Create: `next/migrations/20270101000014_good_week.sql`, `next/src/rules/money/move_share.rs`, `next/src/rules/money/move_share_tests.rs`, `next/tests/api/money/moves_per_move.rs`
- Modify: `next/src/db/money/{settle.rs,dated.rs,goals.rs,moves.rs}`, `next/src/db/money.rs` (load the moves), `next/src/rules/money/{input.rs,input_dated.rs,mod.rs}`, `next/src/http/export.rs`, `next/tests/api/{lifecycle,schema,main}.rs`, `next/tests/api/money/mod.rs`, `next/compare/{src/metrics.rs,allow.txt}`, `docs/superpowers/ideas.md`

**Interfaces:**
- `AllocationState` gains `moves: Vec<MoveIn>`: every counted allocation move of the current period, ordered by `(at, rowid)`.
  - `MoveIn { move_ref: String, at: String, amount: i64 }`. `move_ref` is `"tap:<move_id>"` for a tap and `"txn:<to_txn_id>"` for a bank-source move (stable across relinks, which recreate bank moves). `at` is the tap's `created_at`, or for a bank move the credit row's instant (`dated::instant_of`), never the recreated row's `created_at`.
- `rules::money::move_share`:
  - `pub enum FillTarget { Goal(String) }` (Task 4 adds `TreatJar`).
  - `pub fn fill(b: &Budget, amount: i64, to_archived: i64, frozen: &[(String, i64)]) -> Vec<(FillTarget, i64)>`: `left = amount − reserve_needs − wants_set_aside − to_archived`; then the goals in plan order, each `min(this_month, left)`, kept goals skipped; a goal in `frozen` (bought this period, S2-R28) takes exactly its frozen amount.
  - `pub struct MoveShare { move_ref: String, target: FillTarget, paise: i64 }`.
  - `pub fn shares(input: &PlanInput, to_archived: i64, frozen: &[(String, i64)]) -> Vec<MoveShare>`: for move `i` with cumulative `A_i`, `plan_i = plan(&input.as_moved(&at_i))` (or `plan(input)` when no answer is later than `at_i`); `rows_i[t] = fill(plan_i, A_i)[t] − fill(plan_i, A_{i−1})[t]`, rows of 0 left out.
  - `pub fn keep_shares(b: &Budget) -> Vec<(String, i64)>`: kept goals' `this_month` (ref `"keep"`).
- `db::money::goals::write_move_rows(conn, user_id, period_key, want: &[(String /*goal*/, String /*move_ref*/, i64, Date /*on_day*/)], now)`: rows whose `(goal, move_ref)` is not wanted go (this period's `''` rows included), each wanted row is upserted on `(goal_id, period_key, move_ref)`, changed only when its amount differs; `on_day` is the move's local day and is never rewritten for an unchanged row.
- `dated::contributions`: a row with `move_ref` `tap:`/`txn:` is dated at its move's `at`; `''` rows with a period key keep today's proportional `split`; `keep` rows count by `on_day`.
- Budget month: `plan_once` passes `budget(input, period_money_month(&period, &input.settings))` where `pub fn period_money_month(p: &Period, s: &SettingsIn) -> i32` is `money_month(p.start, d)` when `pays_next_month_from_day = Some(d)`, else `month_index(today)` (the walk already does this, F-I4).

- [ ] **Step 1: Write the migration** exactly as the Schema section, then `DATABASE_URL=sqlite:///tmp/prep4.db?mode=rwc cargo sqlx database setup`.
- [ ] **Step 2: Write failing tests:**
  - `schema.rs::stage4_tables_bind_created_at` (every new table: no default on `created_at`, insert without it fails) and `schema.rs::treat_kind_checks` (money without cost fails; free with neither unlock fails; free with `unlock_jar_paise` passes).
  - `lifecycle.rs::every_table_is_exported_or_deliberately_left_out` passes only once each new table is in `USER_TABLES` by `user_id` (person children after `people`, `treat_claims` after `take_backs`, `treat_jar` after `goal_contributions`).
  - `move_share_tests.rs`:
    - `each_move_fills_in_plan_order`: bills ₹2,000, Emergency `this_month` ₹10,000, Backup ₹5,000; one move ₹12,000 → Emergency ₹10,000, Backup ₹0, and nothing else; a second move ₹6,000 → its rows are Backup ₹5,000 (savings ₹1,000 unrowed).
    - `a_second_move_never_reshares_the_first`: with an answer dated between the two moves, move 1's rows equal `fill(plan(as_moved(at_1)), A_1)` whatever the second move's size (5%, 10%, 50% of the allocation).
    - `bought_goal_keeps_its_rows` (S2-R28).
    - `prop_rows_add_up_to_what_moved_less_bills`: Σ rows over all moves = `min(Σ this_month of unkept goals, Σ moved − bills − to_archived)`, every row ≥ 0.
  - `tests/api/money/moves_per_move.rs` (the final review's `second_move_at` probe, wants seed):
    - `second_move_keeps_an_earlier_draw`: part of the month's move at 08:00; at 10:00 a withdrawal ₹1,666 bigger than free, answered "invested"; the rest of the move at 12:00 the same day, and in a second run at 12:00 the next day; for second moves of 5% and 10%, read the summary 12 times → Emergency `drawn_paise == 166_600` on every read, Kotak free identical on every read, and again on the next day.
    - `one_row_per_move`: two moves → `goal_contributions` has one row per (goal, move_ref) for the period; undoing the second move removes only its rows.
    - `a_period_row_keeps_its_day`: the first move's rows keep `on_day` = its local day after a settle on the next day (the re-dating the final review saw).
    - `same_day_move_after_a_withdrawal_counts_after`: a move at 12:00 after a 10:00 answered withdrawal is not in that withdrawal's balance (S2-R50 by instant).
    - `imported_period_rows_still_count`: a `''` row from the importer counts in `saved` and is split over its moves as before; the next settle in that period replaces it with per-move rows of the same total.
  - `budget_tests.rs::days_after_payday_are_the_money_month`: pay on the 30th, `pays_next_month_from_day = Some(25)`, an every-3-months commitment due in January only; today 2026-12-30 → `plan(input).budget.needs_paise` counts January's share (equal to `budget(input, month_index(2027-01-01))`); today 2026-12-29 → December's.
- [ ] **Step 3: Run** `cd next && cargo test --lib rules::money::move_share budget && cargo test --test api schema lifecycle money::moves_per_move` → FAIL.
- [ ] **Step 4: Implement.** `sync_goals` writes `shares` + `keep_shares` through `write_move_rows` (the Look/Write contract and `PASSES` unchanged); `load_input` fills `allocation.moves`; `dated::contributions` dates per row; drop `first_allocation_at` and its comment once nothing uses it; add the export lines; `cargo sqlx prepare -- --bin joy`.
- [ ] **Step 5: Golden and checker codes.** `UPDATE_GOLDEN=1 cargo test --lib golden` only if the golden day falls between a payday and the 1st (review the diff by eye: only budget-month figures may move). `compare/src/metrics.rs::valid_code` accepts `G1` (plan by money month) and `G2` (the treat line, used from Task 4); test `stage4_codes_are_known` (accepts `G2`, rejects `G9`). Append to `docs/superpowers/ideas.md` one line: the card statement day seam (S3-R25's cost, EMI hold double-counts after billing; pessimistic).
- [ ] **Step 6: Run** `next/scripts/check.sh` and the checker on a fresh `.backup` of the copy (`bun run next:compare -- --old <backup> --work <scratch>`) → exit 0. A `G1` difference may appear only on days from a payday to the 1st; add one allow line per metric with that code and reason, nothing else. **Commit** `next: Stage 4 migration; one goal row per move (S3-R37); plan by money month`.

### Task 1: The importer brings across the week, treats, People and Health

**Files:**
- Create: `next/src/import/convert.rs`
- Modify: `next/src/import/{tables.rs,mod.rs}`, `next/tests/api/import.rs`, `next/tests/fixtures/old_small.sql`

**Interfaces:**
- `tables.rs`:
  - `KEPT` gains, parent before child after `goals`: `people` (drops `circle` "People keep who, not which circle" and `note` "becomes a fact"), `person_dates` (drops `gift_budget_paise` "gifts are removed"), `person_facts`, `followups`, `touches` → new `catch_ups` (`touch_id` → `catch_up_id`, drops `kind` and `cost_paise` "a catch-up is one tap"), `health_marks` (copied; `created_at` via `ts`).
  - New `pub const CONVERTED: &[(&str, &str)]` (old table, what it becomes): `diet_habits`, `diet_weeks`, `diet_week_habits`, `disciplines`, `discipline_checks`, `discipline_rewards`, `discipline_perks`. `fate()` checks it before `REMOVED_PREFIXES`; a converted table's rows are also written to the removed archive whole, so feel, notes and unconverted rows are kept.
  - `PENDING` loses `people`, `person_*`, `touches`, `followups`, `health_marks`, `diet_*`. `REMOVED` is unchanged for `rewards`, `reward_claims`, `reward_months`, `reward_settings`, `activity_log`, `discipline_skips`, `discipline_fund`, `discipline_fund_months`, `discipline_perk_spends` (replaced, archived only).
  - `NEW_EMPTY` gains `week_results` ("decided weeks are frozen by the new app"), `treat_claims`, `treat_months`, `treat_jar` ("the jar starts at the first pay period after the import").
- `convert.rs::run(conn, old, today, report) -> anyhow::Result<()>`, called from `copy_tables` after the kept tables, writing these repairs:
  - `week_ticks_from_diet`: the active habit with preset `workout` gives the gym target (`user_settings.gym_days = target_days`); among active presets `home_dinner`, `no_sugary`, `fruit_veg`, `early_dinner` the one with the lowest `sort` gives `healthy_days`. Each logged week's `days_hit = n` of those two habits becomes `done = 1` ticks (`source = 'import'`) on the week's first `n` days (the old app kept counts, not days).
  - `week_ticks_from_disciplines`: a `days` discipline whose name, lowercased, contains `gym` or `workout` gives gym ticks on its exact `discipline_checks` days (merged with diet ticks; one row per day) and, with no `workout` habit, the gym target `per_week`.
  - `treats_from_discipline_rewards`: unclaimed, unarchived `kind = 'treat'` rewards → treats: `cost_paise > 0` → money (cost, `unlock_weeks = weeks_target`), else free (`unlock_weeks = weeks_target`). `wildcard` and `partner` rewards are archived only.
  - `treats_from_perks`: unarchived perks → free treats, `unlock_weeks = stars` (capped at 52).
  - `person_notes_as_facts`: a non-empty `people.note` becomes one `person_facts` row.
  - `safety_net_goals`: need goals with `kind = 'emergency'`, and unarchived need goals whose name lowercased contains `backup`, get `safety_net = 1`.
  - `treat_jars_from`: every user with an income source gets `treat_since` = the start of the first pay period beginning after `today` (`calendar::pay_period` on their incomes), so no figure on or before the import day changes (G2 stays empty on the import run).
  - `discipline_fund_left_as_savings`: Σ old fund paid in − Σ claimed costs, reported in paise (count line only); no jar fill is invented.
- Every converted row binds `created_at` from the import clock (S3 T0 concern, accepted).

- [ ] **Step 1: Extend `old_small.sql`** with synthetic rows: habits `workout` (3), `home_dinner` (5), `water` (5) and two logged weeks; the existing `Gym` discipline with three checks; a treat reward (cost ₹500, 4 weeks), a partner reward, a perk (3 stars); person "Friend A" with a note, a dated birthday with a gift budget, a touch, a follow-up and a fact; health weight, waist and checkup.
- [ ] **Step 2: Write failing tests** (`tests/api/import.rs`):
  - `people_and_health_come_across`: counts equal; `catch_ups.on_day` equals the touch's day; Friend A's note is a fact; `circle`, `gift_budget_paise`, `kind`, `cost_paise` values are in the removed archive.
  - `weekly_check_comes_from_diet_and_disciplines`: `gym_days == 3`, `healthy_days == 5`; week 1's gym ticks are its first `days_hit` days; the discipline's exact check days are ticks; no day is ticked twice; the `water` habit's rows are only in the archive.
  - `rewards_are_archived_and_treats_converted`: one money treat (₹500, 4 weeks), one free treat from the perk (3 weeks); `reward_months` rows only in the archive.
  - `safety_net_and_treat_jar_start`: the emergency goal and a goal named "Backup fund" have `safety_net = 1`; `treat_since` is the next period start after the import day.
  - `tables.rs::fates` asserts `diet_habits` and `discipline_rewards` are `Converted`, `discipline_fund` `Removed`, `people` `Kept`.
- [ ] **Step 3: Run** `cargo test --test api import && cargo test --lib import` → FAIL. **Implement**, keeping `import/mod.rs` under 600 lines. Run → PASS; clippy clean.
- [ ] **Step 4: Run** the checker on a fresh backup → exit 0, UNEXPLAINED 0, no new difference (the jar starts after the import day; ticks and people touch no money). **Commit** `next: import the weekly check, treats, People and Health`.

### Task 2: The weekly check as pure rules

**Files:**
- Create: `next/src/rules/week/{mod.rs,food.rs,message.rs,week_tests.rs,food_tests.rs}`
- Modify: `next/src/rules/mod.rs`, `next/src/rules/money/spending.rs` (extract the window helper)

**Interfaces:**
- `rules::week` (week days from `user_settings.week_start`, 0 = Sunday, via `rules::dates::week_start_of`):
  - `pub enum Habit { Gym, Healthy }` (serde snake_case).
  - `pub struct TickIn { day: Date, habit: Habit, done: bool }`; `pub struct WeekResultIn { week_start: Date, gym: i64, healthy: i64, spent: i64, share: i64, good: bool }`.
  - `pub struct SpendRowIn { txn_id: String, on: Date, amount: i64, debit: bool, category: String, merchant: String, from_card: bool, dates_linked: bool, pass_through: bool }`: spending-account and card rows from `min(period start, last week's start)` to today.
  - `pub struct WeekIn { week_start_day: i64, gym_target: i64, healthy_target: i64, ticks: Vec<TickIn>, results: Vec<WeekResultIn>, rows: Vec<SpendRowIn>, eating_out_cap: Option<i64> }` (part of `PlanInput`, Task 3).
  - `pub fn check_refusal(day: Date, today: Date, week_start: i64) -> Option<&'static str>`, ported without `started_on`: `"That day hasn't happened yet."` / `"Only this week and last week can be changed."`.
  - `pub fn share(personal_paise: i64, period_days: i64) -> i64 = personal × 7 / period_days` (floor; 0 when days ≤ 0).
  - `pub fn week_spent(rows: &[SpendRowIn], commitments: &[CommitmentIn], treats_moved: &[(Date, i64)], from: Date, to: Date) -> i64`: debits with `against_allowance` and not `is_emergency`, not pass-through, not Dates-linked, not matched to a fixed payment (`spending::matched_payments` over the window), less refunds, less treat take backs moved in the window; floor 0.
  - `pub fn verdict(gym: i64, healthy: i64, spent: i64, share: i64, gym_target: i64, healthy_target: i64) -> Verdict { met: i64, good: bool, within_means: bool }`.
  - `pub fn run(weeks: &[(Date, bool, bool /*decided*/)]) -> i64` and `best_run`, ported: this week counts once good, else neither counts nor breaks.
  - `pub fn ordinal(n: i64) -> String`: `"second"`…`"tenth"`, then `"11th"`, `"12th"`, `"13th"`, `"21st"`, `"22nd"`, `"23rd"`.
- `food.rs`:
  - `pub const DELIVERY: [&str; 8] = ["swiggy", "zomato", "eatsure", "box8", "domino", "faasos", "magicpin", "eatclub"]`.
  - `pub fn is_eating_out(category: &str, merchant: &str) -> bool`: category `food`, or any category with a `DELIVERY` merchant.
  - `pub struct FoodNudge { day: Date, text: String, orders: i64 }`; `pub fn nudges(rows, ticks, today, week_start) -> Vec<FoodNudge>`: one per day in this week and last with an eating-out debit and no `Healthy` tick row (done or not), oldest first.
  - `pub fn cap_line(rows, cap: Option<i64>, period: &Period, next_start: Date) -> Option<String>` (the fixed copy; `{d Mon}` is the next period's start).
- `message.rs`: `pub fn end_of_week(v: &Verdict, run: i64, jar_unlocked: i64, next_week_starts: Date) -> String` and `pub fn end_of_week_push(v: &Verdict, run: i64) -> String`, the fixed copy.
- `spending.rs`: `spend_seen`'s per-row classification moves into `pub(crate) fn counts_against_allowance(r: &BankRow) -> bool`, used by both (no behaviour change; golden unchanged).

- [ ] **Step 1: Write failing tests** (`week_tests.rs`, `food_tests.rs`; Monday weeks; today Wed 2026-12-16):
  - `check_refusal_this_week_and_last_only`: 2026-12-17 → the future message; 2026-12-06 → `"Only this week and last week can be changed."`; 2026-12-07 and 2026-12-16 → `None`.
  - `spent_within_means_is_the_weeks_share`: `share(539_700, 30) == 125_930`; spent 125_930 → within; 125_931 → not.
  - `a_good_week_needs_all_three`: targets 3/5, gym 3, healthy 5, spent ₹2,000 against ₹2,500 → `met 3, good`; gym 2 → `met 2`, not good.
  - `week_spent_counts_only_personal`: a ₹500 food debit, a ₹700 card shopping debit, a ₹1,000 rent debit, a ₹300 refund, a Dates-linked ₹900 debit, a ₹1,200 uncategorized debit equal to a fixed payment due that day, and a moved ₹400 treat → 50_000 + 70_000 − 30_000 − 40_000 = 50_000.
  - `run_counts_good_weeks_in_a_row`: [good, good, not, good, good(this week, undecided)] → 3 (this week, good, counts); this week not good yet → 1.
  - `ordinals`: 2 → "second", 10 → "tenth", 11 → "11th", 21 → "21st", 22 → "22nd", 23 → "23rd".
  - `end_of_week_copy`: run 2, unlocked 75_000 → `"3 of 3 this week, your second good week in a row. Treat jar ₹750."`; run 1 → the `": a good week."` text; met 2 missing gym → `"2 of 3 this week, nearly there. Next week, the gym makes it a good one."`; met 0, next week starts Monday → the fresh-week text; each push variant contains no `₹`.
  - `food_nudge_edges`: Tuesday 2026-12-15 with a `food` debit → `"Was Tuesday healthy?"`; a `groceries` debit, a `food` refund, a day with a healthy tick of `done = false`, and a day in the week before last → none; a `swiggy.in` debit filed `uncategorized` → asks.
  - `cap_line_says_when_it_starts_again`: cap ₹4,000, ₹4,400 eaten out this period, next period 2026-12-30 → `"Eating out is ₹400 over your ₹4,000 this month; it starts again on 30 Dec."`
- [ ] **Step 2: Run** `cargo test --lib rules::week rules::money::spending` → FAIL. Implement. Run → PASS (golden untouched); clippy clean.
- [ ] **Step 3: Commit** `next: the weekly check as pure rules (ticks, means, food nudge, end-of-week words)`.

### Task 3: The week in the engine, frozen weeks, and the week routes

**Files:**
- Create: `next/src/db/week.rs`, `next/src/http/week.rs`, `next/tests/api/week.rs`
- Modify: `next/src/rules/money/{input.rs,mod.rs}`, `next/src/db/money.rs`, `next/src/db/money/settle.rs`, `next/src/http/mod.rs`, `next/src/ts_bindings.rs`, `next/tests/api/{main,read_routes,route_contract}.rs`

**Interfaces:**
- `PlanInput.week: WeekIn`; `db::week::load(conn, user_id, today, period_start, offset_minutes) -> sqlx::Result<WeekIn>` (ticks and results from the earliest of last week's start and `treat_since`'s first week; targets default 3 and 5 with no settings row).
- `Plan.week: WeekOut` built by `rules::week::week_out(input, &budget, &period) -> WeekOut`:
  - `WeekOut { this: WeekView, last: WeekView, run: i64, best_run: i64, food: Vec<FoodNudge>, cap: Option<String>, ended: Option<String>, gym_target: i64, healthy_target: i64 }`.
  - `WeekView { start: Date, end: Date, days: Vec<DayView>, gym_days, healthy_days, spent_paise, share_paise, within_means: bool, met: i64, good: bool, decided: bool }`; `DayView { day, gym: Option<bool>, healthy: Option<bool>, can_change: bool, eating_out: bool }`.
  - The share is `share(budget.personal.paise, period.days_total)` of the current plan for both weeks; `ended` is `end_of_week` of last week (with the jar's unlocked money from Task 4; ₹0 until then).
- Settling freezes a week once it can no longer change (today ≥ its start + 14 days): `db::week::freeze(conn, user_id, &input, &plan, now, mode) -> Result<Option<bool>, AppError>`, called in `settled()` after `sync_goals`, writing one `week_results` row per week from the user's first tick week (or `treat_since`) on, `INSERT … ON CONFLICT DO NOTHING`; a frozen row is never rewritten.
- Routes (signed in; POSTs one write each, answering the new `WeekOut`):
  - `GET /api/week` → `WeekOut` (through `plan_for`).
  - `POST /api/week/tick {day, habit, done}`: 422 `day` with `check_refusal`'s message; 422 `habit`.
  - `POST /api/week/food {day, healthy}`: a `Healthy` tick with `source = 'food'`; same refusals.
  - `POST /api/week/targets {gym_days, healthy_days}`: 422 outside 1..=7 (upserts `user_settings`).

- [ ] **Step 1: Write failing API tests** (`tests/api/week.rs`, app clock set to Wed 2026-12-16):
  - `week_reads_the_engine`: `GET /api/week` equals `summary.week`.
  - `ticks_make_a_good_week`: gym on 3 days and healthy on 5 days of this week with no spending → `this.met == 3`, `this.good`, `run == 1`.
  - `only_this_week_and_last`: a tick on 2026-12-06 → 422 `day` "Only this week and last week can be changed."; 2026-12-17 → 422.
  - `food_answer_stops_the_question`: a `food` debit on Tuesday → one nudge; `POST /api/week/food {day: Tuesday, healthy: false}` → no nudge, and `this.days[Tuesday].healthy == Some(false)`.
  - `a_decided_week_is_frozen_once`: move the clock 14 days on; one `week_results` row for the week; changing targets afterwards leaves it unchanged; two summaries at once write it once (`tokio::join!`).
  - `targets_out_of_range_are_422`.
  - `partner_sees_none_of_it`: the partner's `GET /api/week` has no ticks; the partner's ticks never show in the owner's week.
  - `same_tick_twice_with_one_key_is_one`.
- [ ] **Step 2: Run** `cargo test --test api week` → FAIL. Implement; `cargo sqlx prepare`; `UPDATE_GOLDEN=1 cargo test ts_bindings`; review the golden diff (only the new `week` object). Run → PASS; `cargo test --all-targets` and clippy clean.
- [ ] **Step 3: Commit** `next: the week in the engine; ticks, food answers and frozen weeks`.

### Task 4: The treat jar in the engine

**Files:**
- Create: `next/src/rules/money/{treat_jar.rs,treat_jar_tests.rs,treat_jar_props.rs,treats.rs,treats_apply.rs,treats_tests.rs}`
- Modify: `next/src/rules/money/{input.rs,budget.rs,move_share.rs,earmarks.rs,earmarks_reserve.rs,envelopes.rs,spending.rs,actions.rs,mod.rs,golden.rs,test_fixtures.rs,plan_props.rs}`

**Interfaces:**
- `input.rs`:
  - `GoalIn.safety_net: bool`; `TakeBackIn.treat_name: Option<String>` (the treat a `Treat` take back pays for).
  - `TreatIn { since: Option<Date>, setting_paise: i64, answered_period: Option<Date>, months: Vec<(Date, i64)>, fills: Vec<JarEntryIn>, sweeps: Vec<JarEntryIn>, last_period_moved_paise: i64, last_period_sip_paise: i64, treats: Vec<TreatListIn>, claims: Vec<ClaimIn> }`; `JarEntryIn { period_key: Date, move_ref: String, amount: i64, at: String }`; `TreatListIn { id, name, kind: TreatKind /*Money|Free*/, cost: Option<i64>, unlock_weeks: Option<i64>, unlock_jar: Option<i64>, created_on: Date }`; `ClaimIn { id, treat_id, on: Date, take_back_id: Option<String> }`. `PlanInput.treat: TreatIn`.
- `treat_jar.rs` constants: `TREAT_BASE_PAISE = 100_000`, `TREAT_MIN_PAISE = 100_000`, `TREAT_MAX_PAISE = 500_000`, `PROPOSAL_BPS = 500`, `CAP_MONTHS = 3`, `QUARTERS = 4`.
- `pub fn safety_full(goals: &[GoalIn]) -> bool`: at least one `safety_net` need goal, all saved ≥ target.
- `pub fn budget_for(input: &PlanInput, period_start: Date) -> i64`: 0 before `since` or when `setting_paise == 0`; the frozen `months` row when there is one; else `TREAT_BASE_PAISE` while the safety net is not full, `setting_paise` once it is.
- `pub fn treat_line(budget: i64, rest_savings: i64, safety_minimums: i64) -> i64 = budget.min((rest_savings − safety_minimums).max(0))`, where `safety_minimums` is Σ `needs_monthly_paise` of safety-net goals not done, from a first `goal_plan` pass; need goals are then planned on `rest_savings − line`.
- `budget.rs`: `Budget` gains `treat_paise`; `savings_split` becomes `sip`, `need_goals`, `treat_jar` ("Treat jar"), `plain_savings`; `plain_savings = rest − line − needs_goals − skipped`; `allocation_paise` is unchanged in total. Personal's how line gains `"Treat from the jar"` (Σ `Treat` take backs moved this period) after `"Back from envelopes"`; `spending_of` adds the same to personal left (S3-R14's rule).
- `move_share.rs`: `FillTarget::TreatJar`, filled after the safety-net goals and before every other goal, up to `treat_paise`.
- `pub fn unlocked_for(budget: i64, filled: i64, good_weeks: i64) -> i64 = filled.min(budget × good_weeks.min(4) / 4)`.
- `pub fn jar(input: &PlanInput, b: &Budget, period: &Period, week: &WeekOut) -> TreatJarOut`. A week belongs to the pay period holding its last day; only decided weeks unlock (frozen results, or last week once over). The algorithm, which the signature and tests do not fix:
  ```
  available = 0                                       # unlocked money carried, oldest period first
  for each period p from `since` to today:
      filled = Σ fills(p); unlocked = unlocked_for(budget_p, filled, good_weeks(p))
      spent  = Σ Treat take backs with on ∈ p (moved or not)
      eff    = max(unlocked, min(filled, spent − available))   # a spend made while unlocked stays spent
      available = available + eff − spent
      if p is closed and frozen (today ≥ start of the week after p's last week + 7 days):
          excess = max(0, available − CAP_MONTHS × budget_p); available −= excess
          due_p  = max(0, filled − eff + excess − Σ sweeps(p))
  balance  = Σ fills − Σ sweeps − Σ Treat take backs
  unlocked = max(0, available); locked = balance − unlocked − Σ unmoved Treat take backs
  ```
  `TreatJarOut { budget_paise, line_paise, balance_paise, unlocked_paise, locked_paise, cap_paise, good_weeks_this_period, sweeps_due: Vec<SweepDue>, proposal: Option<TreatProposal>, how: How }`; `SweepDue { period_key, amount_paise, goal_id: Option<String> }` with the goal = the first need goal in plan order not done and not skipped (none → `None`, the money stays as free savings); `TreatProposal { paise, from_label, text }` only when the net is full, `answered_period` is not this period, and `paise != budget`: `paise = clamp(floor_to_100_rupees(PROPOSAL_BPS × (moved + sip) / 10_000), MIN, MAX)`; `from_label` is this period's money month when no allocation move has happened yet, else the next.
- Earmarks: `EarmarkKind::TreatJar` (serde `treat_jar`), label `"Treat jar"`, in the reserve after the envelopes, promise-class (S2-R6: never cut, never spare, never dipped). An unmoved `Treat` take back is a `to_move_back` earmark labelled `"Treat: {name}, to move"`. `Plan` gains `treat_jar: TreatJarOut`; `WeekOut.ended` uses its `unlocked_paise`.
- `treats.rs`:
  - `pub fn treat_state(t: &TreatListIn, good_weeks_since: i64, unlocked: i64) -> TreatState { Unlocked | Locked(String) }`: weeks are good decided weeks since the treat's last claim (or `created_on`); a money treat also needs `unlocked ≥ cost`; a free treat with `unlock_jar` needs `unlocked ≥ it` and spends nothing.
  - `pub enum TreatAction { Enjoy { treat_id, expect_unlocked_paise: i64 }, Cancel { claim_id }, Moved { take_back_id } }`; `pub enum TreatWrite { AddClaim(ClaimIn), AddTakeBack(TakeBackIn), RemoveClaim { claim_id }, RecordTap { take_back_id, amount } }` (removing a claim removes its take back through the FK).
  - `pub fn decide(input, plan, action, new_id) -> Result<Vec<TreatWrite>, TreatRefusal>`; refusals: `NotATreat` 404, `Locked(String)` 409 with the locked text, `Stale` 409 (`expect_unlocked_paise` ≠ plan), `AlreadyMoved` 409. Enjoying a money treat writes a `Treat` take back of its cost with `to_spending = true`.
- `treats_apply.rs`: `pub fn apply(input: &mut PlanInput, writes: &[TreatWrite])` (the model, as `wants_apply`), and `pub fn apply_sweep(input: &mut PlanInput, due: &SweepDue)` (a `sweep:<n>` entry plus the goal's positive contribution).

- [ ] **Step 1: Write failing tests** (`treat_jar_tests.rs`, `treats_tests.rs`; budget ₹1,000; Emergency and Backup are safety-net needs):
  - `the_treat_line_comes_after_the_safety_minimums`: rest ₹30,000 with safety paces ₹29,500 → line ₹500 and `needs_goals_paise == 2_950_000`; rest ₹40,000 → line ₹1,000; the split reads `sip, need_goals, treat_jar, plain_savings` and sums to `savings_paise`.
  - `no_jar_before_since`: `since` next period → line 0, no `treat_jar` earmark, golden unchanged.
  - `a_good_week_unlocks_a_quarter`: filled ₹1,000, one decided good week → unlocked ₹250, locked ₹750; five → ₹1,000.
  - `short_move_unlocks_no_more_than_filled`: filled ₹600, four good weeks → ₹600.
  - `month_end_sweeps_the_locked_part_to_the_next_need`: closed and frozen, two good weeks, Emergency full → `sweeps_due == [₹500 to Backup]`; not frozen yet → none.
  - `a_late_fill_is_swept_once`: a fill for a period already swept ₹500 → one more due of exactly the late part not unlocked.
  - `unlocked_stays_up_to_three_months`: four periods filled ₹1,000, every week good, nothing spent → at the fourth close ₹1,000 is due as excess.
  - `relocking_after_a_spend_never_goes_below_zero`: ₹250 unlocked and spent, then the week turns not good → unlocked ₹0, sweep ₹750, balance ₹750 → ₹0 after the sweep, nothing negative.
  - `proposal_after_the_safety_net`: both full, moved ₹40,000 + SIP ₹6,789 → ₹2,300; moved ₹10,000 → ₹1,000; ₹2,00,000 → ₹5,000; not full, or answered this period → `None`.
  - `the_jar_is_an_earmark_in_the_reserve`: reserve earmarks include `treat_jar` = balance; an unmoved treat take back of ₹500 shows `to_move_back` "Treat: Perfume, to move"; Σ earmarks + free = balance.
  - `a_moved_treat_is_personal_money`: personal's how line has `"Treat from the jar" ₹500`; the week's spend leaves it out.
  - `enjoying_a_locked_treat_says_why`: cost ₹1,000 with ₹250 unlocked → `Locked("₹750 more in the jar")`; a free treat of 4 weeks with 3 → `Locked("1 more good week")`; `expect_unlocked_paise` ₹1 off → `Stale`.
- [ ] **Step 2: Property tests** (`treat_jar_props.rs`, 256 cases; random owner-like inputs, random weeks, random sequences of moves, enjoy, cancel, moved, and due sweeps applied through `decide` + `apply` / `apply_sweep`):
  - `prop_jar_moves_no_paise`: every account's balance is unchanged except under `RecordTap` (−amount reserve, +amount spending; Σ unchanged); every account's Σ earmarks + free == balance.
  - `prop_jar_balance_is_unlocked_plus_locked`: after due sweeps, `balance == unlocked + locked + unmoved treats`; all ≥ 0; every `due ≥ 0`; Σ sweeps ≤ Σ fills.
  - `prop_jar_never_takes_from_a_need`: no need goal's saved ever falls across jar steps; a sweep raises exactly one need goal's saved by its amount, or none; with `rest_savings ≥ Σ safety paces` every safety-net goal's `this_month ≥` its pace.
  - Extend `plan_props::prop_earmarks_sum_to_balance` and `prop_total_is_conserved` with random jars.
- [ ] **Step 3: Run** `cargo test --lib rules::money` → FAIL. Implement (split files at ~500 lines). **Golden:** `UPDATE_GOLDEN=1 cargo test --lib golden`; allowed changes are the `treat_jar` split line (0), the `treat_jar` object and the `week` object; `golden_agrees_with_old_except_listed` needs no new deviation. Run → PASS; clippy clean.
- [ ] **Step 4: Commit** `next: the treat jar in the engine (line, earmark, unlocks, sweeps, spends)`.

### Task 5: Treats: loading, settling sweeps, and the routes

**Files:**
- Create: `next/src/db/money/treats.rs`, `next/src/http/treats.rs`, `next/tests/api/treats.rs`
- Modify: `next/src/db/money.rs`, `next/src/db/money/{settle.rs,wants.rs,moves.rs}`, `next/src/http/money/{mod.rs,moves.rs}`, `next/src/http/mod.rs`, `next/src/ts_bindings.rs`, `next/tests/api/{main,read_routes,route_contract}.rs`

**Interfaces:**
- `db::money::treats::load(conn, user_id, period_start, offset_minutes) -> sqlx::Result<TreatIn>` (`last_period_moved_paise` from the previous period's counted allocation moves; `last_period_sip_paise` from `budget(input, previous money month).sip_paise`, filled in `load_input`).
- `execute(conn, user_id, &[TreatWrite], now) -> Result<(), AppError>`; `RecordTap` calls the same take-back tap writer `/api/wants/take-back/moved` uses (one `moves` row of kind `take_back`, `relink`, S3-R33's window).
- Settle (inside `settled()`, after `freeze`): `treat_month` writes this period's `treat_months` row at the period's first counted move (`INSERT … ON CONFLICT DO NOTHING`); the goal sync writes `treat_jar` fill rows from `move_share`'s `TreatJar` rows exactly as goal rows (`write_move_rows`' rules); `sweep` writes each `SweepDue` once: a `treat_jar` row `move_ref = 'sweep:<n>'` (n = that period's sweep count + 1, `ON CONFLICT DO NOTHING`) and, with a goal, a positive `goal_contributions` row (note `"From the treat jar"`, no period key, `on_day` today, `created_at` now) linked by `contribution_id`.
- `/api/moves/less` on a treat take back's tap shrinks the take back to what moved (the rest is unlocked jar money again; S3-R32's rule).
- Routes (signed in; every POST one write through `begin_write_settled` → `decide` → `execute` → `finish_write`, answering `TreatsOut`):
  - `GET /api/treats` → `TreatsOut { jar: TreatJarOut, treats: Vec<TreatOut>, open: Vec<TakeBackOut> }`; `TreatOut { id, name, kind, cost_paise, unlock_weeks, unlock_jar_paise, state: TreatState, last_enjoyed: Option<Date> }`.
  - `POST /api/treats/create {name, kind, cost | cost_paise, unlock_weeks?, unlock_jar | unlock_jar_paise?}`, `/update {treat_id, …}`, `/archive {treat_id}`: 422 per field, matching the table CHECKs; money text through `paise_from_text`.
  - `POST /api/treats/enjoy {treat_id, expect_unlocked_paise}`, `/enjoy/cancel {claim_id}`, `/moved {take_back_id}`.
  - `POST /api/treats/budget {answer: "approve" | "decline", paise}`: approve sets `treat_budget_paise` (409 when `paise` is not the current proposal); both set `treat_answered_period`.
  - `POST /api/treats/settings {on: bool}`: off sets the budget to 0 from the next unfrozen period; on sets ₹1,000 and, with no `treat_since`, the next period start.

- [ ] **Step 1: Write failing API tests** (`tests/api/treats.rs`; the money seed plus Emergency and Backup as safety-net needs, `treat_since` this period):
  - `the_move_fills_the_jar`: the month's tap → one `treat_jar` fill of ₹1,000; the reserve earmark `treat_jar` ₹1,000; Kotak's balance moved only by the tap.
  - `a_good_week_lets_a_treat_be_enjoyed`: tick a good week, move the clock past it → unlocked ₹250; enjoy a ₹250 money treat → a `treat` take back; "I moved it" → Kotak −₹250, HDFC +₹250, personal +₹250, jar ₹750, Σ balances unchanged.
  - `enjoy_more_than_unlocked_is_409` with the locked text; `stale_enjoy_is_409`; `cancel_after_moved_is_409`.
  - `month_end_sweep_is_one_contribution`: past the freeze day → one sweep row and one `"From the treat jar"` contribution to Backup; repeated summaries write nothing more; two at once write once.
  - `treat_tap_then_texts_move_once` and `treat_debit_before_the_tap_is_taken_by_it` (S3-R33 for treats).
  - `moved_less_on_a_treat_returns_the_rest_to_the_jar`.
  - `proposal_is_approved_once`: both goals full, last period moved → proposal shown; approve with another figure → 409; approve → budget set, proposal gone.
  - `writes_match_the_model`: after each POST, `load_input`'s take backs and claims equal `treats_apply::apply(before, decide(…))`.
  - `partner_sees_none_of_it`: partner's jar is empty and every owner id is 404.
  - `same_enjoy_twice_with_one_key_is_one`.
- [ ] **Step 2: Run** `cargo test --test api treats money::wants money::moves` → FAIL. Implement; `cargo sqlx prepare`; `UPDATE_GOLDEN=1 cargo test ts_bindings`. Run → PASS; `cargo test --all-targets` and clippy clean.
- [ ] **Step 3: Commit** `next: treats routes; fills, sweeps and spends in the ledger`.

### Task 6: People

**Files:**
- Create: `next/src/rules/people.rs` (+ `people_tests.rs`), `next/src/db/people.rs`, `next/src/http/people.rs`, `next/tests/api/people.rs`
- Modify: `next/src/rules/mod.rs`, `next/src/http/mod.rs`, `next/src/ts_bindings.rs`, `next/tests/api/{main,read_routes,route_contract}.rs`

**Interfaces:**
- `rules::people` (ported): `PersonIn { id, name, every_days: Option<i64>, last_contact_on: Option<Date>, created_on: Date }`, `next_due_on`, `status(today) -> Option<Due { Overdue | Soon | Ok }>` (soon = within 7 days), `next_occurrence(month, day, today)` (29 Feb → 28 Feb), `turns(year, on)`.
  - `pub fn people_out(people, dates, followups, today) -> PeopleOut`. `PeopleOut { people: Vec<PersonRow>, upcoming: Vec<DateRow>, nudges: Vec<PeopleNudge>, nudge: Option<PeopleNudge>, counts: PeopleCounts }`.
  - Nudges, most pressing first: follow-ups due (`due_on ≤ today`, not done), catch-ups overdue (oldest due first), dates within their `remind_days`. `nudge` is the first: Stage 5's one People nudge on Today. `PeopleCounts { catch_ups_due, followups_due, dates_soon }` for push.
  - Texts: `"{name} is due a catch-up"`, `"Follow up with {name}: {text}"`, `"{name}'s birthday is on {d Mon}"` (`turns {n}` when the year is known).
- Routes (signed in; another person's id → 404; each POST answers the person or the list):
  - `GET /api/people` → `PeopleOut`; `GET /api/people/{id}` → `PersonOut { person, dates, facts, followups, catch_ups (last 10) }`.
  - `POST /api/people/{create,update,archive,unarchive}`: `name` 1..80 chars (422), `every_days` 7..365 or null (422).
  - `POST /api/people/caught-up {person_id, on?}` (one tap: `on` defaults to today; not in the future, 422) inserts a `catch_ups` row and sets `last_contact_on` to the latest catch-up day; `POST /api/people/caught-up/undo {catch_up_id}` recomputes it.
  - `POST /api/people/dates/{create,update,delete}` (422 on an impossible day, `possible_day`), `/facts/{create,delete}`, `/followups/{create,done,undo,delete}`.

- [ ] **Step 1: Write failing tests:** `people_tests.rs`: `overdue_after_the_cadence` (every 30 days, last 2026-11-10, today 2026-12-13 → Overdue; never caught up → counts from `created_on`), `feb_29_is_the_28th_in_a_common_year`, `nudges_most_pressing_first`. `tests/api/people.rs`: `one_tap_logs_a_catch_up` (status goes Ok, `last_contact_on` today), `undo_restores_the_last_catch_up`, `followup_due_is_a_nudge_until_done`, `impossible_day_is_422`, `partner_sees_none_of_it`, `same_catch_up_twice_with_one_key_is_one`.
- [ ] **Step 2: Run** → FAIL. Implement; `cargo sqlx prepare`; ts bindings. Run → PASS; clippy clean.
- [ ] **Step 3: Commit** `next: People (catch-ups, follow-ups, dates, facts)`.

### Task 7: Health

**Files:**
- Create: `next/src/rules/health.rs` (+ tests), `next/src/db/health.rs`, `next/src/http/health.rs`, `next/tests/api/health.rs`
- Modify: `next/src/rules/mod.rs`, `next/src/http/mod.rs`, `next/src/ts_bindings.rs`, `next/tests/api/{main,read_routes,route_contract}.rs`

**Interfaces:**
- `rules::health`: `pub const EVERY_MONTHS: i32 = 3`; `pub fn due(readings: &[MarkIn], today: Date) -> Option<String>`: due when weight or waist has no reading, or its latest reading's day plus 3 months (`calendar::add_months`, clamped) is on or before today; the fixed copy. `pub fn health_out(readings, today) -> HealthOut { weight: Vec<Point>, waist: Vec<Point>, last_checkup: Option<Date>, due: Option<String>, next_due: Option<Date> }`, `Point { on: Date, value_x10: i64 }` oldest first (the chart's series over years).
- Routes: `GET /api/health` → `HealthOut`; `POST /api/health/add {kind, measured_on, value | value_x10, note?}` (value as typed "70.5" → 705; weight 200..=3000, waist 400..=2000 in tenths, 422 `value`; a future day 422 `measured_on`; `checkup` takes no value); `POST /api/health/delete {mark_id}`.

- [ ] **Step 1: Write failing tests:** `due_every_three_months` (last weight 2026-09-13 → due on 2026-12-13, not on 2026-12-12; waist missing → due), `series_are_oldest_first`; API `add_and_read_back`, `value_out_of_range_is_422`, `partner_sees_none_of_it`.
- [ ] **Step 2: Run** → FAIL. Implement. Run → PASS; clippy clean.
- [ ] **Step 3: Commit** `next: Health readings every three months`.

### Task 8: Notifications: push and the evening digest

**Files:**
- Create: `next/src/rules/digest.rs` (+ tests), `next/src/db/push.rs`, `next/src/http/push.rs`, `next/tests/api/push.rs`
- Modify: `next/Cargo.toml` (`web-push-native = "0.6"`), `next/src/config.rs`, `next/src/state.rs`, `next/src/http/mod.rs`, `next/CUTOVER.md`

**Interfaces:**
- `rules::digest`: `pub enum Slot { Morning, Evening, Weekly }` (parse `"morning" | "evening" | "weekly"`); `pub struct DigestCounts { today: KindCounts, tomorrow: KindCounts, money_moves: usize, money_questions: usize, dates_to_confirm: usize, texts_to_sort: usize, food_questions: usize, week_end: Option<(Verdict, i64 /*run*/)>, catch_ups_due: usize, followups_due: usize, health_due: bool }`; `KindCounts { bills, dates, birthdays, followups }`. `pub fn body(c: &DigestCounts, slot: Slot) -> Option<String>`:
  - Morning: `"Today: …."` from `today`, then `"Needs you: …."` (money moves, money questions, dates to confirm, bank texts to sort, food questions), as the old `digest`.
  - Evening: `end_of_week_push` when `week_end` is set (only on the week's last day), then `"Tomorrow: …."`, then money moves.
  - Weekly: catch-ups due, follow-ups due, `"time for your weight and waist"` when due.
  - Never a name or an amount; `None` when there is nothing.
- `db::push::counts(conn, user_id, slot, today, offset) -> DigestCounts` from the settled plan (`plan.upcoming`, `plan.planned`, `plan.actions` urgent, `plan.questions` unanswered, `plan.week`), `jar::pending::pending`, `unrecognized_alerts`, `rules::people`, `rules::health`.
- Routes, ported from the old app: `GET /api/push` (`public_key`, `subscribed`), `POST /api/push/subscribe`, `POST /api/push/unsubscribe` (signed in; the old validation), and `POST /api/internal/push/run?slot=` (not signed in; `Authorization: Bearer <PUSH_RUN_TOKEN>` compared in constant time; 404 when the token is unset, 401 when wrong). The sender is a trait (`Sender`, the real `WebPushSender` from `VAPID_PRIVATE_KEY`/`VAPID_CONTACT`); a gone subscription (404/410) is deleted. Logs keep route templates only.

- [ ] **Step 1: Write failing tests:** `digest_tests`: `evening_on_the_last_day_carries_the_week` (good run 2 → starts `"3 of 3 this week, your second good week in a row."`), `no_names_or_amounts` (bodies over random counts contain no `₹` and no digit run of 4+), `nothing_means_no_message`; API: `run_needs_the_token` (401, 404 unset), `run_sends_counts_only` (a recording sender: one message per subscribed user, body has no name or amount), `gone_subscription_is_removed`, `partner_gets_their_own_counts`.
- [ ] **Step 2: Run** → FAIL. Implement. Run → PASS; clippy clean. Tick `VAPID_PRIVATE_KEY`, `VAPID_CONTACT`, `PUSH_RUN_TOKEN` as ported in `CUTOVER.md` (the Fly scheduled calls stay as they are).
- [ ] **Step 3: Commit** `next: push and the evening digest with the end-of-week line`.

### Task 9: Web: This week, Treats and notifications

**Files:**
- Create: `next/web/src/me/{Week,Treats,Notifications,api}.tsx`, `next/web/src/me/{Week,Treats}.test.tsx`, `next/e2e/{week,treats}.spec.ts`
- Modify: `next/web/src/pages/Me.tsx`, `next/web/src/App.tsx`, `next/web/src/services/generated.ts` (regenerated)

**Interfaces:**
- Query keys `["week"]`, `["treats"]`; every write sends one `Idempotency-Key` per submit and invalidates `["week"]`, `["treats"]`, `["plan"]`, `["wants"]`.
- `/me/week` (Week): this week's seven days as two rows of toggles (Gym, Ate healthy; `aria-label="Gym on Tuesday"`), the spending tick shown as automatic with `spent / share`; last week below, editable; a day with `can_change = false` is not a button; food nudges as yes/no questions above; the cap line; `ended` as the week's message; run and best run. Server text only, no client maths.
- `/me/treats` (Treats): the jar (unlocked, locked, this period's good weeks, how line), the proposal card with Approve / Not now, the list with each treat's state, "Enjoy it" on unlocked ones; a money treat then shows the bank move `"Move ₹X from Kotak to HDFC"` with "I moved it" and "Cancel", as the Stage 3 take-back sheet does; create / edit / archive a treat.
- Me: a This week card (three ticks and the jar's unlocked amount) linking to `/me/week`, links to Treats and Health, the notifications toggle (`Notifications.tsx`, ported from the old `NotificationsSection`), then the existing partner cards and Sign out.

- [ ] **Step 1: Write failing web tests:** `Week.test.tsx`: tapping "Gym on Tuesday" posts `{day, habit: "gym", done: true}` with an `Idempotency-Key`; a locked day renders no button; the food question's "No" posts `/api/week/food` with `healthy: false`. `Treats.test.tsx`: a locked treat shows its locked text and no "Enjoy it"; enjoying posts `expect_unlocked_paise` from the read; the proposal's Approve posts its `paise`.
- [ ] **Step 2: Run** `bun run --cwd next/web test` → FAIL. Implement with `Panel`, `SectionHead`, `Chip`, `Bar`, `pillClass`. Run → PASS; `bun run typecheck`, `bun run --cwd next/web lint` clean.
- [ ] **Step 3: e2e:** `week.spec.ts`: tick gym three days and healthy five days → the week reads "3 of 3"; move the app clock a week on → last week's message is shown. `treats.spec.ts`: seed a filled jar and a decided good week, enjoy a ₹250 treat, "I moved it" → the jar reads ₹750. Run `bun run next:e2e` → PASS.
- [ ] **Step 4: Commit** `next: This week and Treats pages; notifications toggle`.

### Task 10: Web: People and Health

**Files:**
- Create: `next/web/src/people/{People,Person,api}.tsx`, `next/web/src/people/People.test.tsx`, `next/web/src/me/Health.tsx`, `next/web/src/me/Health.test.tsx`, `next/e2e/people.spec.ts`
- Modify: `next/web/src/App.tsx`, `next/web/src/layout/places.ts` (Us also covers `/people`)

**Interfaces:**
- `/people`: the list (name, "due in 5 days" / overdue chip from the server status, last catch-up), a one-tap "Caught up" per row, nudges on top; `/people/:id`: dates, facts, follow-ups (done / undo), recent catch-ups with undo. Us lights up for `/people` (`placeFor`).
- `/me/health`: the due line, add weight / waist / check-up, and one SVG line chart per measure over all years (data in colour, axes and labels in tokens; years on the x axis; no library).

- [ ] **Step 1: Write failing web tests:** `People.test.tsx`: "Caught up" posts `{person_id}` with an `Idempotency-Key`, and the row's chip comes from the server; `Health.test.tsx`: the chart has one point per reading in order, and "Add" posts the typed value as text.
- [ ] **Step 2: Run** → FAIL. Implement. Run → PASS; typecheck and lint clean.
- [ ] **Step 3: e2e** `people.spec.ts`: add Friend A every 30 days, tap Caught up → the row reads due in 30 days. Run `bun run next:e2e` → PASS.
- [ ] **Step 4: Commit** `next: People and Health pages`.

### Task 11: Proof on the production copy and Stage 4 notes

**Files:**
- Create: `next/STAGE4_NOTES.md`
- Modify: `next/compare/src/metrics.rs` (the `treat_jar` earmark counts as reserve savings in `reserve.free_before_goals`), `next/compare/allow.txt` (only for a difference that appears), `next/CUTOVER.md`

- [ ] **Step 1: Write the failing test** `compare/src/metrics.rs::the_jar_is_reserve_savings_for_the_old_meaning`: a new plan with a ₹1,000 `treat_jar` earmark gives the same `reserve.free_before_goals` as without it. Run `cd next/compare && SQLX_OFFLINE=true cargo test` → FAIL, implement → PASS.
- [ ] **Step 2: Checker** on a fresh `.backup` of the 9 Dec copy (the live app stays hands-off; S3 done-when ruling): exit 0, UNEXPLAINED 0; any difference is fixed in the engine with a test in the owning module, or is `G1` (payday-to-1st days, Task 0) with its allow lines. Then run it once more with `treat_since` set to the copy's first statement month on a scratch import, to see the jar's effect: expect only `G2` differences on `budget.needs_goals`, `budget.allocation` (none: unchanged in total), `goal.*.this_month` and `reserve.free_before_goals` (none, Step 1). Record the counts; this run's rules are not added to `allow.txt`.
- [ ] **Step 3: Conversion proof** on a fresh import (kept in the notes as a command, with no data): old vs new counts for people, person_dates, person_facts, followups, touches → catch_ups, health_marks; diet weeks → ticks (Σ `days_hit` of the two mapped habits per week, less days already ticked by a discipline, equals the import's ticks); unclaimed treat rewards and perks → treats; every account balance unchanged.
- [ ] **Step 4: Check by hand** on the imported copy (`bun run next:dev`, signed in as the owner, scratch database discarded afterwards): this week's ticks and the imported targets; a food nudge for a recent eating-out day; the jar shows it starts next period; People and Health show the imported rows; the partner sees none of it.
- [ ] **Step 5: Write `next/STAGE4_NOTES.md`:** the copy's pull date, the checker results per code, the conversion counts, the hand-check results as counts, routes and lines added, and the seams:
  - For Stage 5: Today reads `plan.week` (three ticks), `plan.treat_jar.unlocked_paise` and `PeopleOut.nudge`; "how life is going in one line" is built from `week.this.met`, `week.run`, the jar's unlocked money and `PeopleCounts.catch_ups_due`.
  - For Stage 5: scope decisions for `/api/week`, `/api/treats`, `/api/people`, `/api/health`, `/api/push` when scoped tokens land; MCP tools for the week and treats.
  - For Stage 5: navigation moves This week, Treats and Health under Me, People under Us (done here only as links and `placeFor`).
  - No names, merchants or per-row amounts.
- [ ] **Step 6: CUTOVER.md** lines: the jar starts at the first pay period after the import (`treat_since`); diet and discipline rows convert as Task 1 says and stay whole in the removed archive; rewards are archived only; push is ported (run the scheduled calls against next after cutover).
- [ ] **Step 7: Run** `next/scripts/check.sh` and `bun run next:e2e`, plus the old app's checks (unchanged) → all clean. **Commit** `next: Stage 4 proof on the production copy; notes`.

---

## Done when

- A week of ticks makes a good week; last week can be changed and nothing older; a food debit asks and never ticks (Tasks 2, 3).
- The treat jar takes its line from savings after the safety minimums, sits in Kotak as an earmark, unlocks a quarter per good week, sweeps the rest to the next need goal as a real contribution, caps at three months, and a money treat leaves only as a take back, with property tests that it moves no paise and never takes from a need (Tasks 4, 5).
- People and Health work and come across from the old app; disciplines and diet become ticks and treats; rewards are archived (Tasks 1, 6, 7).
- The end-of-week message is in the app and the evening push, counts only in the push (Tasks 2, 8).
- A second monthly move never re-shares the first or changes an earlier draw (Task 0).
- The checker exits 0 with UNEXPLAINED 0; every check passes; `STAGE4_NOTES.md` records it (Task 11).

## Self-review

- **Spec coverage:** weekly check with default targets 3 and 5 and the automatic means tick → Tasks 2, 3; this week and last editable (`check_refusal`) → Tasks 2, 3; food nudge (owner answers, joy never decides) → Tasks 2, 3, 9; per person → every API module's `partner_sees_none_of_it`; treat jar ₹1,000 from savings, after safety minimums, earmark, quarter unlocks never above the month's budget, sweep to the next need goal as a contribution, three-month cap, money treats as take backs, a list of money and free treats unlocked by weeks or a jar amount → Tasks 4, 5, 9; proposals after the ₹2 lakh net (5%, ₹1,000–₹5,000, approved) → Tasks 4, 5, 9; end-of-week message → Tasks 2, 8, 9; People → Tasks 1, 6, 10; Health → Tasks 1, 7, 10; the diet merge named in Stage 1 (days_hit → ticks, cap → food nudge) → Tasks 1, 2.
- **Types:** `WeekIn`/`WeekOut`/`Verdict` (Task 2–3) feed `jar()` (Task 4) and `DigestCounts` (Task 8); `FillTarget` grows from Task 0 to Task 4; `TreatWrite` is produced in Task 4 and executed in Task 5; `TakeBackIn.treat_name` is set by Task 5's loader.
- **Stage 3 carry-over:** per-move rows, across-days draw, money month → Task 0 tests; the statement-day seam → `ideas.md` (Task 0).
- **Proportion:** a body is given only for the jar's period walk, which the tests alone do not fix.

## Decisions made in this plan

What was decided, why, and the cost if it is wrong.

**Carry-over**
- **S4-1: One contribution row per move, keyed by a stable `move_ref` (`tap:<id>`, `txn:<credit>`), recomputed from the plan as it stood at that move.** Why: S3-R37's full fix; bank moves are recreated on relink, their credits are not. Cost: legacy `''` rows of past periods keep the proportional split.
- **S4-2 (G1): `plan()` budgets the pay period's money month.** Why: the triage's ruling; the walk already does. Cost: 1–2 days a month differ from the old app (allow-listed as G1).

**Schema and import**
- **S4-3: The whole stage's DDL is one migration written in Task 0.** Why: one migration per stage, and Task 0 needs its first column. Cost: Task 0 also exports tables later tasks fill.
- **S4-4: The safety net is a `goals.safety_net` flag; the importer sets it on the emergency goal and need goals named like "backup".** Why: no stored marker exists, and a name rule at import time is visible and editable. Cost: a backup goal under another name needs one tap.
- **S4-5: Diet `days_hit` becomes ticks on the week's first days; `workout` is the gym, the first of the healthy-eating presets is "ate healthy"; gym-named disciplines give exact days; unclaimed treat rewards and perks become treats; rewards, the reward fund and other diet habits are archived only.** Why: the spec merges diet into the check and replaces rewards. Cost: imported ticks sit on the wrong weekdays (counts are right).
- **S4-6: People drop circle, gift budgets, touch kind and cost; a person's note becomes a fact; `checkup` health rows are kept.** Why: the spec's simplified People; nothing entered is lost (archive). Cost: circle-based ordering is gone.

**The week**
- **S4-7: "Spent within means" = the week's personal debits (spending account and cards, not Dates-linked, not fixed payments, less refunds and treats) ≤ this plan's personal × 7 / days in the pay period.** Why: one engine's personal figure, card spends counted by day. Cost: card alerts that never arrive are missed for the week.
- **S4-8: A week is decided when it ends and frozen (`week_results`) 14 days after it starts, when it can no longer change.** Why: the jar and the run need verdicts that never move. Cost: a frozen week keeps the share of the day it froze.
- **S4-9: The food nudge asks for any `food` debit or a delivery merchant, per day, until answered yes or no.** Why: the categorizer's `food` is eating out (groceries are separate). Cost: a bakery counts as eating out.

**The treat jar**
- **S4-10: The jar starts at the first pay period after the import (`treat_since`).** Why: no goal amount changes mid-month after money moved, and the checker stays at zero on the import run. Cost: no treats in the cutover month.
- **S4-11: Fill order of a move: bills, safety-net goals, the treat jar, other goals.** Why: "after the safety-net goals' minimums". Cost: a short move fills the jar before lower goals.
- **S4-12: A week unlocks in the pay period holding its last day; the sweep waits until that period's last week is frozen.** Why: last week stays editable. Cost: locked money sits up to about two weeks into the next period.
- **S4-13: A spend made while unlocked stays spent; a later edit takes the difference out of the sweep, never below ₹0.** Why: money already in HDFC cannot be relocked. Cost: an edited week can leave a little more spent than earned once.
- **S4-14: Above three months' budget, unlocked money is swept at the period close like locked money.** Why: "up to three months' budget". Cost: none.
- **S4-15: The jar is a promise earmark: never cut, never spare, never dipped by an answer.** Why: same as envelopes (dipped only when picked; there is no pick for the jar). Cost: a dip may reach Backup while the jar holds treat money.
- **S4-16: With no open need goal the sweep stays as free savings.** Cost: none.
- **S4-17: The budget is ₹1,000 until the net is full (0 if turned off); a proposal is `clamp(⌊5% × (last period moved + SIP)⌋ to ₹100, ₹1,000, ₹5,000)`, applying from the first period whose money has not moved; each period's budget is frozen at its first move (`treat_months`).** Why: the spec's numbers; a frozen month never rewrites fills. Cost: an approval after the move waits a month.
- **S4-18: A money treat spent is a `treat` take back (S3-5); its moved amount is a "Treat from the jar" term in personal and is left out of the week's spend.** Why: the spend should not cost a good week. Cost: one how-line term.
- **S4-19: Treat unlocks count good weeks since the treat was last enjoyed (or added).** Cost: none.

**Notifications and pages**
- **S4-20: Push is ported in Stage 4 (the three old slots), with the end-of-week line in the evening slot on the week's last day.** Why: the spec puts the message in the evening digest, which next did not have. Cost: one task and one dependency.
- **S4-21: Pages land at `/me/week`, `/me/treats`, `/me/health` and `/people` (Us covers it); Stage 5 owns navigation.** Cost: links only until then.

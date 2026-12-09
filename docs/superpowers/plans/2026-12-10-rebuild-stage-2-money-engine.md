# Rebuild, Stage 2: One Money Engine You Can Trust, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every money figure in `next/` comes from one pure engine whose per-account earmarks add up exactly to each bank balance, shows its working, asks what money leaving Kotak was for, and is proven against the old `planner::compute` day by day on the production copy.

**Architecture:** One pure module tree `next/src/rules/money/` with `pub fn plan(input: &PlanInput) -> Plan`, fed by one loader `next/src/db/money.rs::load_input(conn, user_id, today)`. Every money route (`next/src/http/money/`) and, in Stage 5, the MCP read `Plan`; nothing else computes money. A separate crate `next/compare/` links the old `joy` lib and `joy_next` and diffs their headline figures for every day on the production copy.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9.1 (SQLite), time, proptest (dev), ts-rs; Bun, React 19, TanStack Query 5, Tailwind 4, shadcn/ui; Playwright.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md` (Stage 2 is binding; Stages 3 to 5 shape the seams). Also read `docs/superpowers/rulings/stage-1.md` (R17 freshness, R19 parked minors), `next/STAGE1_NOTES.md`, `next/CUTOVER.md`, root `CLAUDE.md` (money rules) and `docs/design.md`.

**Authority for ported behaviour:** the old app, read-only: `src/planner/{mod,goals,order,spend,transfers,spare,bills,cycle,autopost,card_alert}.rs`, `src/handlers/{dashboard,plan,goals,transfers,moves,card_cycle,card,bills,autopost,surplus}.rs`, `src/planner/compute_golden.{rs,json}`. Port the rules, not the file shapes. Not ported (removed by the spec): forecast, life, lifeline, road, tax, education, work, wedding, couple goals, insights, projection, what-if, quiet marks, vetoes, reward fund, checkin, calibration.

## Global Constraints

- Money is integer paise (`i64`) everywhere; rupees typed in become paise only through `validate::paise_from_text`; form values use `validate::plain_rupees`. No float money, not even in tests.
- Frequency is read only through `Freq::from_columns(frequency, every_months, first_month)`; `every_months` 2 to 11 with a `first_month`; the `frequency` CHECK (`'monthly','yearly'`) is not widened.
- `src/rules/money/**` does no IO and never reads a clock: `today` is in `PlanInput`. Money SQL never uses `'now'`, `datetime('now')` or `'localtime'`: the loader binds days derived from `today` (the checker runs past days).
- Each file in `src/rules/money/` stays under ~500 lines; no other new file over ~600.
- New tables: every instant is `TEXT` RFC 3339 UTC `…Z` (GLOB CHECK as in `balance_moves`), `created_at` is `NOT NULL` with **no default**, bound from `state.now()` (R19). Days are `'YYYY-MM-DD'`.
- Migrations are never edited. New ones are numbered after the newest in `next/migrations/` (`20270101000003_balance_moves.sql`): this plan adds `…000004`, `…000005`, `…000006`. After any SQL change: `DATABASE_URL=sqlite:///tmp/next-prep.db?mode=rwc cargo sqlx database setup && cargo sqlx prepare` (sqlx-cli 0.9.1) in `next/`, commit `.sqlx/`.
- Dynamic SQL is wrapped in `sqlx::AssertSqlSafe` and built from constants only.
- Every new POST honours the `Idempotency-Key` header (`http/idempotency.rs`); `/api/moves/record` still reads the old body field `idempotency_key`.
- Every user table is in `http/export.rs::USER_TABLES` (parent before child) or on the deny list in `tests/api/lifecycle.rs` with a reason.
- Old API paths are kept where the old web or MCP call them (R2): `/api/dashboard/summary`, `/api/goals/*`, `/api/plan/{commitment,income,settings}/*`, `/api/plan/surplus`, `/api/plan/spare/apply`, `/api/moves/{record,undo,list,transfers,purpose}`, `/api/card/*`, `/api/bills`, `/api/reminders/*`, `/api/public/reminders/{file}`. Response bodies are the new shapes; the MCP is rebuilt on them in Stage 5. `tests/api/route_contract.rs` covers every path the new web calls.
- Shared API structs derive `ts_rs::TS`, are listed in `next/src/ts_bindings.rs`, and the web imports them from `web/src/services/generated.ts` (regenerate with `UPDATE_GOLDEN=1 cargo test ts_bindings`).
- Web: `docs/design.md` (Technical Grotesque); Tailwind token names (`card`, `raised`, `separator`, `accent-red`, `good`, `warn`, `text-section-title`…), never hex; building blocks from `components/ui/panel.tsx`; motion is 180 ms `ease-state` CSS only.
- Copy: lead with what's going well; never "behind" without when it is fixed and what fixes it; numbers exact (`format_inr`).
- Logs record route templates only.
- The old app (`/src`, `/web`, `/migrations`, root `Cargo.toml`) is not modified; `next/compare/` only reads it as a library.
- Committed fixtures and notes carry no personal content: neutral labels ("Want A", "Backup"), counts and amounts by kind only.

## Review Focus

1. **The 40 "PAID VIA CRE" credits and their equal debits must not flood the Kotak inbox or count as income.** A CRED pass-through pair is not a question and the credit is filed `transfer`. Tested in Task 1 (`cred_credits_are_refiled_on_import`) and Task 5 (`cred_pass_through_is_not_a_question`).
2. **Answering, re-answering or clearing a withdrawal must move no paise.** Only labels change, and a cleared answer restores every earmark exactly. Tested in Task 5 (`reanswering_replaces_draws_exactly`, `clearing_an_answer_restores_goal_money`) and Task 3 (`prop_draws_move_no_paise`).
3. **A text older than the account's real figure, or at its instant, must not raise a false "the bank says something else".** Tested in Task 7 (`older_text_makes_no_check`, `text_at_the_base_instant_makes_no_check`).
4. **Month edges:** a payday on the 31st in February, today being payday, a yearly bill due this month, and a goal skipped after the monthly move. Tested in Task 2 (`payday_on_the_31st_clamps_in_february`, `today_is_payday_starts_a_new_period`) and Task 8 (`skip_after_the_move_is_refused`).
5. **A GET that settles (auto-posting and goal sync) runs twice, or two tabs answer at once.** It must write once. Tested in Task 4 (`two_summaries_settle_once`) and Task 5 (`same_answer_twice_with_one_key_is_one`).

---

## File Structure

```
next/
  migrations/20270101000004_money.sql            Stage 2 money tables (Task 1)
  migrations/20270101000005_reserve_answers.sql  Kotak answers and their draws (Task 5)
  migrations/20270101000006_balance_checks.sql   Avl Bal checks (Task 7)
  src/rules/money/mod.rs        Plan, plan(): the orchestrator only
  src/rules/money/input.rs      PlanInput and its parts; Role, Bucket, GoalBucket
  src/rules/money/calendar.rs   Freq, month_index, commitment_dates, monthly_equivalent, pay_period, put_off, cycle dates, labels
  src/rules/money/how.rs        How, Term, Figure; format_inr
  src/rules/money/budget.rs     the month's budget split (by month index, so Stage 3 can walk months)
  src/rules/money/goals.rs      goal plan, draws, refill and "back on track by"
  src/rules/money/cards.rs      card amounts, statement close, EMI ageing, card-alert figures
  src/rules/money/spending.rs   spend seen, spread payments, allowance split (personal / Dates)
  src/rules/money/earmarks.rs   per-account earmarks, free, gaps and their causes
  src/rules/money/questions.rs  which reserve debits are questions, CRED pairs, answer allocation
  src/rules/money/transfers.rs  ledger pieces, cover taps
  src/rules/money/order.rs      the month in order; the Dates pot
  src/rules/money/bills.rs      upcoming, sinking funds
  src/rules/money/spare.rs      spare money in the reserve
  src/rules/money/autopost.rs   due postings
  src/rules/money/golden.rs, golden.json, golden_old.json (tests)
  src/db/money.rs               load_input (the one loader), settle
  src/db/money/{goals,commitments,cards,moves,answers,checks}.rs   SQL helpers
  src/http/money/{mod,summary,goals,plan,moves,cards,bills,questions}.rs
  src/ts_bindings.rs
  compare/{Cargo.toml,src/main.rs,src/metrics.rs,allow.txt}   the side-by-side checker (own crate)
  tests/api/money/{mod,summary,goals,plan,moves,questions,cards,checks}.rs
  web/src/pages/Money.tsx, web/src/money/**, web/src/pages/Today.tsx (one card)
  STAGE2_NOTES.md
```

---

### Task 1: Money schema, importer and export

**Files:**
- Create: `next/migrations/20270101000004_money.sql`, `next/tests/api/money/mod.rs`
- Modify: `next/src/import/{tables,mod}.rs`, `next/src/http/export.rs`, `next/tests/api/{import,lifecycle,schema}.rs`, `next/tests/fixtures/old_small.sql`, `next/CUTOVER.md`
- Create: `next/src/rules/money/{mod,income}.rs` (only `income.rs` now; `mod.rs` declares it)

**Interfaces:**
- Produces tables (old columns kept, timestamps converted with `ts(...)`): `income_sources`, `commitments` (with `every_months`, `first_month`, `waiting_from`, `spread`, `to_account_id`, `due_month`, `start_month`, `end_month`; `tax_section` dropped to the archive with the reason "tax removed"), `goals`, `goal_contributions`, `goal_skips`, `moves` (incl. `source`, `to_txn_id`, `from_txn_id`, `tap_id`, `idempotency_key`), `bill_set_asides`, `auto_postings`, `pending_charges`, `card_snapshots`, `card_emis`, `user_settings`, `reminder_feeds`. Imported `created_at` values are converted; rows written by next bind `created_at` (no default).
- `rules::money::income::is_card_payment_credit(direction: &str, merchant: Option<&str>, raw: Option<&str>) -> bool`: a credit whose merchant or narration ends `PAID VIA CRE` or `PAID VIA CRED` (case-insensitive, trailing spaces ignored).
- `import::ImportReport` gains `repairs: Vec<(String, u64)>`; the CLI prints them.
- `PENDING` keeps `card_events`, `card_running_state`, `dismissed_recurring`, `analyses`, `touches`, `followups`, `health_marks`, `settings`; `PENDING_PREFIXES` becomes `["people", "person_", "diet_"]`.

- [ ] **Step 1: Write failing tests**
  - `tests/api/import.rs::money_tables_import_one_for_one`: `old_small.sql` (extend it with 2 rows per table above, including a commitment with `every_months = 4, first_month = '2026-10'` and one with `spread = 1`) imports with old = new counts, and `commitments.first_month`, `spread` and `every_months` survive unchanged.
  - `import.rs::cred_credits_are_refiled_on_import`: three credits in the fixture: `"UPI-ACME-…-PAID VIA CRE"` income (unlocked) → `transfer`; `"…PAID VIA CRED"` income locked by hand → stays `income`; a salary credit → stays `income`. `report.repairs == [("cred_credits_refiled", 1)]`.
  - `import.rs::card_pending_tables_stay_pending`: `card_events` and `card_running_state` rows appear in `pending-<day>.json`, not in the new database.
  - `schema.rs::money_tables_bind_created_at`: for each table above (and `balance_moves`), `pragma_table_info(t)` shows `created_at` with `dflt_value IS NULL` except tables imported unchanged where the old default is kept (none in this list).
  - `lifecycle.rs::every_table_is_exported_or_deliberately_left_out` passes with the new tables exported (it fails first).
  - `rules::money::income` unit test `cred_credit_is_never_income`: `("credit", Some("ACME PAID VIA CRE"), None) → true`; `("credit", None, Some("UPI-X-…-PAID VIA CRED  ")) → true`; `("debit", Some("… PAID VIA CRED"), None) → false`; `("credit", Some("SALARY"), None) → false`.
- [ ] **Step 2: Run** `cd next && cargo test --test api import lifecycle schema && cargo test --lib rules::money::income` → FAIL.
- [ ] **Step 3: Write the migration and the maps.** Copy each table's columns and CHECKs from the production copy's schema (`sqlite3 ../local-data/joy.db .schema <t>`), with the timestamp and `created_at` rules above. `goal_contributions.id` keeps AUTOINCREMENT and `carry_sequences` carries its sequence. After the copy, in the same transaction, run the CRED repair (`UPDATE transactions SET category='transfer' WHERE direction='credit' AND category='income' AND category_locked=0 AND <is_card_payment_credit as SQL LIKE over merchant/raw_text>`) and record its count. Add each table to `USER_TABLES` in parent-before-child order (`income_sources`, `commitments`, `goals`, `goal_contributions`, `goal_skips`, `bill_set_asides`, `moves`, `auto_postings`, `card_snapshots`, `card_emis`, `pending_charges`, `user_settings`; `reminder_feeds` exported without `token`, which is already a secret column).
- [ ] **Step 4: Add the CUTOVER line** under "Importer": "Imported balances start as `balance_source = 'estimate'` bases (the old app's own reckoning); the first bank Avl Bal or statement after cutover replaces each (R19). Check every account has a real figure within a week of cutover."
- [ ] **Step 5: Run** the tests → PASS; `cargo sqlx prepare`; `cargo clippy --all-targets -- -D warnings` → clean.
- [ ] **Step 6: Commit** `next: Stage 2 money tables, import and export`.

### Task 2: Engine foundations (calendar, budget, goals, cards, how)

**Files:**
- Create: `next/src/rules/money/{input,calendar,how,budget,goals,cards}.rs`
- Modify: `next/src/rules/money/mod.rs`, `next/Cargo.toml` (proptest is already a dev-dependency; check it stays)
- Port tests from: `src/planner/tests.rs`, `src/planner/{goals,cycle,card_alert}.rs` module tests (only those for kept behaviour)

**Interfaces:**
- `input.rs`: `PlanInput { today: Date, accounts: Vec<AccountIn>, incomes: Vec<IncomeIn>, commitments: Vec<CommitmentIn>, cards: Vec<CardIn>, settings: SettingsIn, allocation: AllocationState, planned_dates: Vec<PlannedDateIn>, goals: Vec<GoalIn>, bank_rows: Vec<BankRow>, answered_bills: Vec<AnsweredBill>, partner: PartnerIn, dates: Option<DatesIn>, bill_set_asides: Vec<BillSetAside>, questions: Vec<QuestionIn> }`. Fields as the old ones in `src/planner/mod.rs:190-360`, plus:
  - `AccountIn { id, name, balance: i64, locked: bool, role: Role, dates_purpose: bool, kind: String, balance_as_of: Option<String> }` (no `updated`).
  - `GoalIn` as old `goals::GoalIn` plus `account_id: Option<String>` and `draws: Vec<GoalDraw>`; `GoalDraw { amount: i64, on: Date, refill_monthly: i64 }`.
  - `BankRow { txn_id: String, on: Date, amount: i64, debit: bool, account_id: String, role: Role, category: String, pass_through: bool }` (every own-account row in the period; `pass_through` set by Task 5's pairing, `false` until then).
  - `AnsweredBill { commitment_id: String, on: Date, amount: i64 }`; `QuestionIn { txn_id: String, account_id: String, on: Date, amount: i64, answered: i64 }`.
  - `BillSetAside { commitment_id, due: Date, amount: i64 }` (already net of draws).
- `calendar.rs`: `Freq::from_columns(frequency: &str, every_months: i64, first_month: Option<&str>) -> Freq`, `Freq::due_in`, `Freq::period_months`; `month_index(Date) -> i32`; `commitment_dates(&CommitmentIn, from: Date, to: Date) -> Vec<Date>`; `monthly_equivalent(&CommitmentIn, month: i32) -> i64`; `pay_period(today: Date, incomes: &[IncomeIn]) -> PayPeriod { start, payday1, payday2 }`; `put_off(&CommitmentIn, today) -> Result<(i32, i32), PutOffRefusal>`; `undo_put_off(&CommitmentIn) -> Option<(i32, Option<i32>)>`; `clamped`, `add_months`, `day_in_month_offset`, `next_statement_date`, `last_statement_date`, `due_date_for`, `money_label(arrives, next_month_from: u8) -> String`, `short_date(Date) -> String`. Same results as the old functions of the same names.
- `how.rs`: `Term { label: String, paise: i64 }` (signed); `How { terms: Vec<Term>, result_paise: i64 }` with `How::new(first: Term) -> How`, `fn minus(self, label, paise) -> How`, `fn plus(self, label, paise) -> How`, `fn equals(self, label) -> How` (closes it, setting `result_paise` to the sum), `fn sums(&self) -> bool`, `fn text(&self) -> String`; `Figure { paise: i64, how: How }`. `format_inr` re-exported from `rules::ingest`.
- `budget.rs`: `budget(input: &PlanInput, month: i32) -> Budget`. `Budget` has the old fields (`income_paise … kept_paise`, `goals: Vec<GoalPlan>`), plus `wants_listed_paise: i64`, `savings_split: Vec<SplitLine>` (`SplitLine { key: &'static str, label: String, paise: i64 }`, keys `sip`, `need_goals`, `plain_savings`, in that order; Stage 4 inserts `treat_jar` after `need_goals`) and `personal: Figure`.
- `goals.rs`: `goal_plan(goals: &[GoalIn], savings: i64, today: Date) -> Vec<GoalPlan>`. `GoalPlan` has the old fields plus `account_id: Option<String>`, `drawn_paise: i64`, `ready_by: Option<Date>` (the effective date) and `back_on_track_by: Option<Date>` (first of a month).
- `cards.rs`: `card_amounts(CardNumbers) -> CardAmounts`, `after_statement(CardAmounts, pending: i64) -> CardAmounts`, `emi_effective(monthly, remaining, months_left, as_of_month: i32, month: i32) -> (i64, i64, i64)`, and `card_alert::{apply, close_statement, apply_to_closed_bill, owed_from_limit}` as in the old files.

- [ ] **Step 1: Port the unit tests** of the functions above from the old planner, unchanged in values, and add:
  - `payday_on_the_31st_clamps_in_february`: income day 31, today 2027-02-10 → `pay_period` start 2027-01-31, payday1 2027-02-28.
  - `today_is_payday_starts_a_new_period`: income day 30, today 2026-10-30 → start 2026-10-30.
  - `every_four_months_from_october`: `Freq::from_columns("monthly", 4, Some("2026-10"))` is due in 2026-10, 2027-02, 2027-06 and not 2026-11.
  - `how_closes_on_its_own_sum`: `How::new(Term{"Wants",2_846_000}).minus("Dates",1_600_000).minus("Want goals",506_400).minus("Wants paid as fixed payments",199_900).equals("Personal")` → `result_paise == 539_700`, `sums()`, and `text() == "₹28,460 Wants − ₹16,000 Dates − ₹5,064 Want goals − ₹1,999 Wants paid as fixed payments = ₹5,397 Personal"`.
  - `personal_split_matches_the_owner_shape`: a budget whose allowance is ₹28,460 with a Dates share ₹16,000, two want goals of ₹2,532 a month and ₹1,999 of wants commitments → `budget.personal.paise == 539_700` and `budget.personal.how.sums()`.
  - `a_draw_moves_a_dated_goal_later`: need goal target ₹12,000, by 2027-06-01, saved ₹6,000 before a draw of ₹2,000 on 2026-12-09 with `refill_monthly` ₹1,000, today 2026-12-10 → `saved_paise == 400_000`, `ready_by == 2027-08-01`, `back_on_track_by == Some(2027-02-01)`, `this_month_paise == 88_889` (₹8,000 over 9 months, rounded up).
  - `a_draw_on_an_open_need_says_when_it_is_whole`: Emergency (no date), this month's share ₹3,000, drawn ₹7,879 on 2026-12-09 with `refill_monthly` ₹3,000 → `back_on_track_by == Some(2027-03-01)`, status not `Behind`.
  - `a_draw_with_no_refill_has_no_date`: `refill_monthly == 0` → `back_on_track_by == None` and `fixes` holds "Refills once the goals above it are full".
- [ ] **Step 2: Run** `cargo test --lib rules::money` → FAIL.
- [ ] **Step 3: Implement.** Draw rule (decided here, see D-P4): `saved = Σ contributions − Σ draws`; a dated goal's effective date is `by` plus `Σ ceil(draw / refill_monthly)` months over draws with `refill_monthly > 0`; `back_on_track_by` is the first of the month that many months after the earliest draw's month, and is shown only while `today` is before it. Saturating arithmetic as the old `goals::plan`.
- [ ] **Step 4: Run** → PASS; clippy clean.
- [ ] **Step 5: Commit** `next: money engine foundations (calendar, budget, goals, cards, how)`.

### Task 3: `plan()`: spending, earmarks, gaps, how lines, golden

**Files:**
- Create: `next/src/rules/money/{spending,earmarks,order,bills,spare,autopost,transfers}.rs`, `next/src/rules/money/{golden.rs,golden.json,golden_old.json}`
- Modify: `next/src/rules/money/mod.rs`

**Interfaces:**
- Consumes: Task 2's types.
- `spending.rs`: `spend_seen(input: &PlanInput, from: Date, to: Date) -> SpendSeen { spent: i64, paid: Vec<String>, spread_paid: Vec<(String, i64)> }`. It does what old `planner::spend::spend_paid_spread` does, with two changes: spread payments count debits of their category from **any** own account (`bank_rows`, any role, `pass_through == false`) plus `answered_bills` of that commitment in the window; only spending-role debits count against the allowance, as before.
- `earmarks.rs`: `EarmarkKind` (serde snake_case): `need_goal`, `want_goal`, `bill_set_aside`, `fixed_payments`, `card_money`, `card_money_to_move`, `savings_to_move`, `dates`, `left_to_spend`, `locked`. Stage 3 adds `envelope`, Stage 4 `treat_jar`; the web draws unknown kinds by `label`. `Earmark { kind, label: String, paise: i64, ref_id: Option<String> }`; `AccountEarmarks { account_id, name, role, balance_paise, balance_as_of: Option<String>, earmarks: Vec<Earmark>, free: Figure, gap: Option<Gap>, bank_check: Option<BankCheck> }`; `Gap { paise: i64, causes: Vec<GapCause>, text: String }`; `GapCause { txn_id, on: Date, amount_paise, took_paise }`; `QuestionOut { txn_id, account_id, on, amount_paise, answered_paise, free_before_paise, took_goal_money_paise }`; `BankCheck { at: String, expected_paise, bank_paise, diff_paise }` (filled by Task 7; `None` until then).
- `transfers.rs`: `Open`, `OpenBill`, `Piece`, `Purpose`, `Open::split`, `could_be_own_money`, `MATCH_DAYS = 3` (old `planner/transfers.rs`) and `cover_taps(tap: i64, credits: &[(String, i64)]) -> Option<Vec<String>>` (the smallest set of credits, oldest first, whose sum reaches the tap).
- `bills.rs`, `spare.rs`, `autopost.rs`, `order.rs`: the old modules' behaviour, on the new input. `spare::plan` takes `spare = max(0, reserve free − floor)`.
- `mod.rs`: `pub fn plan(input: &PlanInput) -> Plan`. `Plan { today, period: PeriodOut { start, until, days_left, label: Option<String>, next_income: Option<NextIncome> }, safe_to_spend: Figure, per_week: Figure, status: Status, budget: Budget, spending: Spending, cash: CashOut { free_before_top_up, alloc_remaining, alloc_to_move, alloc_unfunded, free, for_dates }, accounts: Vec<AccountEarmarks>, cards: Vec<CardOut>, questions: Vec<QuestionOut>, dates_pot: Option<DatesPot>, order: Vec<Step>, upcoming: Vec<Upcoming>, actions: Vec<Action>, recovery: Option<Recovery>, next_period: Option<NextPeriod>, planned: Planned, spare: SparePlan, idle_paise: i64 }`. `Status`, `Spending`, `DatesPot`, `Step`, `Upcoming`, `Action`/`LedgerAction`/`LedgerPart`, `Recovery`, `NextPeriod`, `Planned` keep the old field names. The old `stale`, `breakdown` and `saved_on` are gone: `safe_to_spend.how` replaces `breakdown`, and R17 `balance_as_of` replaces `stale`.

**Earmark rules (decided here):**
- Each goal sits in an account: `account_id`; otherwise the spending account if `keep`, else the reserve, else the spending account. It earmarks its `saved_paise`.
- **Reserve:** goals kept there (`need_goal`, `want_goal`); `bill_set_aside` per commitment (set-asides net of draws, every due date); `fixed_payments` (payments from the reserve before payday); `card_money` = the **covered** part of card bills (`Σ min(covered, bill)`); then `free`.
- **Spending account:** `fixed_payments` (`Outflows.from_spending`); `card_money_to_move` (uncovered bills); `savings_to_move` (`alloc_to_move`); goals kept there; `dates` (`for_dates`); `left_to_spend` (`safe_to_spend`); then `free` (spare beyond the allowance, or a negative gap that is old `short_by`).
- **Dates RD** (`dates_purpose`): one `dates` earmark for its balance. **Other locked** accounts: their goals, then `locked` for the rest.
- `free = balance − Σ earmarks`. Every earmark is ≥ 0 and is cut to what is left in its account, in the order above. A goal earmark is never cut: the gap shows instead.
- **Reserve gap causes:** replay `questions` with `answered < amount`, oldest first, from `free_now + Σ unanswered`. For each one, `free_before` is the running free; `took = max(0, −after) − max(0, −free_before)`. Causes are those with `took > 0`, newest first. The text is "₹32,910 on 9 Dec took ₹7,879 of goal money".
- **Other accounts' gap causes:** that account's period debits, newest first, until they cover the gap.
- **How lines:** `safe_to_spend.how` is built from the spending account's earmarks (balance − fixed payments − card money to move − savings to move − goals kept − Dates = free cash; then capped by personal left, with the term "Held back to fit your allowance"). `free.how` for each account is balance − each earmark. `per_week.how` is safe ÷ weeks left. `budget.personal.how` is from Task 2.

- [ ] **Step 1: Write failing tests** in `mod.rs` / `earmarks.rs` tests:
  - `every_fixture_sums_exactly`: for every golden scenario and every account, `Σ earmarks + free == balance`, every earmark ≥ 0, and every `How` in the plan `sums()` and equals its figure.
  - `the_gold_gap`: reserve balance ₹19,424; Emergency (priority 1) saved ₹20,000; Backup (priority 2) saved ₹6,345; a set-aside of ₹958; questions 8 Dec ₹2,450 and 9 Dec ₹32,910, unanswered → reserve `free.paise == -787_900`; `gap.causes == [GapCause{ on: 2026-12-09, amount_paise: 3_291_000, took_paise: 787_900, .. }]`; `gap.text == "₹32,910 on 9 Dec took ₹7,879 of goal money"`; questions' `free_before_paise` are `2_748_100` (8 Dec) and `2_503_100` (9 Dec).
  - `safe_to_spend_how_ends_on_the_figure`: in `busy_mid_period`, `plan.safe_to_spend.how.result_paise == plan.safe_to_spend.paise`, and the first term is the HDFC balance.
  - `uncovered_card_money_is_earmarked_in_spending`: visa bill ₹18,000 with ₹6,000 covered → reserve `card_money` ₹6,000; HDFC `card_money_to_move` includes ₹12,000.
  - `spread_counts_reserve_and_answered_debits`: office travel ₹2,000, spread, category `transport`; a ₹300 HDFC transport debit, a ₹450 Kotak transport debit and an answered ₹200 bill payment → `spread_paid == [("office", 95_000)]`, and the HDFC `fixed_payments` hold back ₹1,050 for it.
  - `pass_through_debits_pay_nothing`: the same ₹450 Kotak debit with `pass_through = true` pays nothing towards the spread.
  - Property tests (proptest, 256 cases each): `prop_earmarks_sum_to_balance` (random accounts, goals saved, set-asides, card bills with covered ≤ bill, questions and draws; every account sums exactly, earmarks ≥ 0); `prop_total_is_conserved` (`Σ balances == Σ over accounts (Σ earmarks + free)`).
- [ ] **Step 2: Port the golden scenarios.** Translate the 13 scenarios of `src/planner/compute_golden.rs` into `PlanInput` (`bank_rows` empty, accounts' `kind` `bank`/`fd`/`rd`). Add `wants_split` (Task 2's owner shape) and `the_gold_gap`. Copy the old `src/planner/compute_golden.json` verbatim to `golden_old.json`.
- [ ] **Step 3: Write** `golden.rs::plan_matches_the_pinned_output` (as the old one; `UPDATE_GOLDEN=1` writes `golden.json`). Also write `golden.rs::golden_agrees_with_old_except_listed`. For the 13 shared scenarios, compare these paths between `golden_old.json` and the new plan: `safe_to_spend_paise`↔`safe_to_spend.paise`, `per_week_paise`, `status`, `until`, `days_left`, `budget.*_paise` (old names), `spending.{left,personal_left,overspend,spent}_paise`, `pots.spending.free_paise`↔`cash.free`, `recovery`, `next_period`, `upcoming`, `order`, `dates_pot`. Any difference must appear in `const DEVIATIONS: &[(&str /*scenario*/, &str /*path*/, &str /*code*/)]`, whose codes are only those listed under "Intended deviations" below. `pots.reserve.*` and `stale` are not compared (replaced, D1/D6).
- [ ] **Step 4: Run** `cargo test --lib rules::money` → FAIL; implement `plan()` and the modules; run `UPDATE_GOLDEN=1 cargo test --lib golden` once; then run everything → PASS. Review `golden.json` by eye before committing.
- [ ] **Step 5: Commit** `next: plan(): earmarks, gaps, how lines, golden snapshot`.

**Intended deviations from the old `compute` (each a code the tests and the checker use):**
- **D1** Card money is split by where it really is. The reserve earmarks only covered card money; uncovered money is `card_money_to_move` in the spending account. The old `pots.reserve.{required,short,free_savings}` counted the whole bill against the reserve.
- **D2** Goals kept in the spending account (`hold = 'keep'`) are earmarked there, so safe to spend can be lower when cash is tight. No live goal uses `keep`.
- **D3** Spread payments count debits from every own account and answered Kotak withdrawals. Old: spending account only.
- **D4** "PAID VIA CRE" credits are `transfer`, and their paired reserve debit is a pass-through. `compute` is unaffected (income comes from `income_sources`); only transaction categories differ.
- **D5** Answered withdrawals draw on goals and set-asides (`answer_draws`), so goal `saved`, `this_month` and dates differ once answers exist. Nothing differs on a fresh import.
- **D6** `stale`, `breakdown` and `saved_on` are removed, replaced by R17 `balance_as_of` and the how lines.
- **D7** `pending_charges` count from `today − 30 days`, not the real clock. This differs only on past days of the checker; there are 0 live rows.
- **D8** `budget.personal` includes wants paid as fixed payments: `personal = old personal_allowance − wants_listed`. The old `spending.personal_left` is unchanged.

### Task 4: The loader, settle, `GET /api/dashboard/summary`, Dates money

**Files:**
- Create: `next/src/db/money.rs`, `next/src/db/money/{goals,commitments,cards,moves}.rs`, `next/src/db/money/settle.rs`, `next/src/http/money/{mod,summary}.rs`, `next/src/ts_bindings.rs`, `next/tests/api/money/summary.rs`
- Modify: `next/src/db/mod.rs`, `next/src/http/mod.rs` (merge `money::routes`), `next/src/http/accounts.rs` (balances come with earmarks from the plan), `next/src/jar/money.rs` (`dates_saving` and `dates_month` read commitments), `next/src/lib.rs`, `next/CUTOVER.md` (tick the Stage 1 `dates_saving` and `dates_month` lines)

**Interfaces:**
- `db::money::load_input(conn: &mut SqliteConnection, user_id: &str, today: Date) -> Result<PlanInput, AppError>`: the old `handlers::dashboard::load_input` on the new schema. Accounts come from `accounts` (`balance_paise`, `balance_as_of`, `purpose = 'dates'`). Partner money and Dates come from `jar::money`. Coverage comes from `moves`. Cards are built as in old `load_breakdowns` (`today` bound, no `'now'`). Goals have `draws` empty until Task 5, and `bank_rows` hold every own-account row from the period start to `today`. `questions` and `answered_bills` stay empty until Task 5.
- `db::money::settle(conn, user_id, today, now: OffsetDateTime) -> Result<bool, AppError>`: auto-posting (`rules::money::autopost::due_postings`; each posting is an `auto_postings` row plus a `ledger::add_move` at the end of its local day, when `user_settings.auto_post = 1`) and goal sync (old `goals::sync_moves`). Returns whether it wrote. Both are idempotent.
- `db::money::plan_for(state: &AppState, user_id: &str) -> Result<(PlanInput, Plan), AppError>`: one write transaction that settles, then loads and plans. Every money GET uses it.
- `GET /api/dashboard/summary` → `Plan`. `GET /api/accounts` → `Vec<AccountEarmarks>` from the same plan, sorted by name.
- `ts_bindings.rs` exports `Plan` and everything it contains.

- [ ] **Step 1: Write failing API tests** (`tests/api/money/summary.rs`; a helper `seed_money(t, user)` inserts HDFC spending ₹43,016.99, Kotak reserve ₹95,000, an FD locked, income ₹95,000 on the 30th, commitments Rent ₹22,000 from Kotak and SIP ₹30,000 from HDFC, a visa card with a snapshot, and one need goal; the clock is fixed at 2026-10-05 10:00 IST):
  - `summary_is_the_engine`: the body equals `serde_json::to_value(rules::money::plan(&load_input(...)))` for the same `today`.
  - `screens_agree`: `/api/accounts` balances and earmarks equal `summary.accounts`.
  - `two_summaries_settle_once`: with an auto-post due, two GETs leave one `auto_postings` row and one `balance_moves` row for it.
  - `settle_never_posts_what_a_text_already_moved`: an HDFC debit text for the Rent amount, dated a day off, means no auto-posting for Rent.
  - `joy_summary_now_counts_the_trips_rd`: with a ₹2,000 monthly commitment into an account with `purpose = 'dates'`, `/api/joy/summary` `dates_saving_paise == 200_000`. `/api/joy/summary` `partner_paise` and `month.your_share_paise` differ from the same fixture without that commitment by exactly `200_000` (the Stage 1 difference, see `STAGE1_NOTES.md`).
  - `no_now_in_money_sql`: a unit test that greps `src/db/money*.rs` and `src/db/money/` for `'now'` and `localtime`, and finds none.
- [ ] **Step 2: Run** `cargo test --test api money::summary` → FAIL.
- [ ] **Step 3: Implement**, then `UPDATE_GOLDEN=1 cargo test ts_bindings` and `cargo sqlx prepare`.
- [ ] **Step 4: Run** → PASS; full `cargo test --all-targets` and clippy clean.
- [ ] **Step 5: Commit** `next: one loader, settle, summary and accounts read the engine`.

### Task 5: Money leaving Kotak gets one question

**Files:**
- Create: `next/migrations/20270101000005_reserve_answers.sql`, `next/src/rules/money/questions.rs`, `next/src/db/money/answers.rs`, `next/src/http/money/questions.rs`, `next/tests/api/money/questions.rs`
- Modify: `next/src/db/money.rs` (fill `questions`, `answered_bills`, goal `draws`, set-asides net of draws, `bank_rows[].pass_through`), `next/src/http/export.rs`, `next/tests/api/lifecycle.rs`

**Interfaces:**
- Tables:
  - `reserve_answers (answer_id TEXT PK, user_id → users CASCADE, txn_id → transactions CASCADE, kind TEXT CHECK IN ('want','want_from_savings','need','invested','moved_to_spending'), amount_paise INTEGER CHECK > 0, goal_id → goals SET NULL, commitment_id → commitments SET NULL, position INTEGER NOT NULL, created_at TEXT NOT NULL)`.
  - `answer_draws (draw_id TEXT PK, answer_id → reserve_answers CASCADE, goal_id → goals CASCADE NULL, commitment_id → commitments CASCADE NULL, due_on TEXT NULL, amount_paise INTEGER CHECK > 0, refill_monthly_paise INTEGER NOT NULL CHECK >= 0, on_day TEXT NOT NULL, created_at TEXT NOT NULL, CHECK ((goal_id IS NULL) <> (commitment_id IS NULL)))`.
- `questions::cred_pairs(rows: &[LedgerRow]) -> Vec<(String /*credit*/, String /*debit*/)>`: a credit with `is_card_payment_credit` and a debit of the same amount on the same account within 1 day; one to one, nearest first.
- `questions::classify(rows: &[LedgerRow], known: &Known, today: Date) -> Vec<String /*txn_id*/>`. It returns the reserve debits from the last `QUESTION_DAYS = 45` days that are none of these: linked to a move (`moves.from_txn_id`/`to_txn_id`), a transfer to an own account (an equal credit in another own account within ±3 days), a card bill (`rules::ingest::is_card_bill_payment` on the narration, or `alerts::debit_kind == Some("card")`, or the amount equals a card's `due_now` within 10 days of its due date), a fixed payment from the reserve (as `matched_payments`, ±3 days), an auto-posting, or a CRED pass-through. `LedgerRow { txn_id, account_id, role, on, amount, debit, category, merchant, raw }`; `Known { move_txns: HashSet<String>, card_dues: Vec<(i64, Date)>, reserve_commitments: Vec<CommitmentIn>, autoposts: Vec<(String /*account*/, Date, i64)> }`.
- `questions::allocate(debit: &QuestionOut, parts: &[AnswerPart], reserve: &AccountEarmarks, goals: &[GoalPlan], set_asides: &[BillSetAside], on: Date) -> Result<Vec<DrawOut>, AnswerRefusal>`. `AnswerPart { kind: AnswerKind, amount_paise: i64, goal_id: Option<String>, commitment_id: Option<String> }`; `DrawOut { goal_id: Option<String>, commitment_id: Option<String>, due_on: Option<Date>, amount_paise: i64, refill_monthly_paise: i64 }`; `AnswerRefusal::{PartsDontAddUp, WantNeedsAGoal, NeedNeedsABill, NotAWantGoal, NotANeed}`. Rules:
  1. Parts must sum exactly to the debit.
  2. Each part, in order, first draws on its own earmark: a `want` part on the chosen want goal; a `need` part on the chosen bill's set-aside (soonest due first) or the chosen need goal. Each draw is up to what it holds.
  3. What is left is absorbed by `max(0, free_before)`, shared in part order.
  4. The rest is a dip on need goals, lowest priority first (highest `priority` number), each up to its saved. Want goals are never dipped unless picked.
  5. Anything left stays a gap.
  6. `refill_monthly` is the goal's `this_month_paise`, or `needs_monthly_paise` when that is 0. It is 0 for set-asides.
- Routes:
  - `GET /api/money/questions` → `Vec<QuestionOut>` with the merchant and a choices list (want goals, need goals, commitments).
  - `POST /api/money/questions/answer {txn_id, parts: [AnswerPart]}` → the new `Plan`. It replaces any earlier answer for the txn in one transaction (delete, then insert answers and draws).
  - `POST /api/money/questions/clear {txn_id}` → `Plan`.
  - An answer for a txn that is not one of the caller's questions → 404. Parts that don't add up → 422 with `field: "parts"`.

- [ ] **Step 1: Write failing tests:**
  - Unit `cred_pass_through_is_not_a_question`: a Kotak credit "…PAID VIA CRE" of ₹1,234 on 3 Dec and a Kotak debit of ₹1,234 on 3 Dec → `classify` returns nothing; the same debit on 6 Dec is a question.
  - Unit `the_gold_answered_as_invested`: from `the_gold_gap`, answering 9 Dec ₹32,910 as `invested` → draws `[Backup ₹6,345, Emergency ₹1,534]` with `refill_monthly` from each goal; re-planning gives reserve `free == 0` and no gap.
  - Unit `the_8_dec_split`: 8 Dec ₹2,450 split `want_from_savings ₹2,000` + `need office ₹450` (spread, no set-aside) → no draws (free before was ₹27,481); `plan().spending` spread paid includes ₹450.
  - Unit `a_need_draws_its_set_aside_first`: a ₹958 set-aside for Insurance and a ₹1,000 `need` answer for Insurance with `free_before` −₹100 → draws `[Insurance set-aside ₹958, Backup ₹42]`.
  - Unit `wants_are_never_dipped_unless_picked`: the only goals are a want goal ₹5,000 and a need ₹100; a gap of ₹1,000 → the dip takes ₹100 from the need and leaves a ₹900 gap.
  - Property `prop_draws_move_no_paise` (in `questions.rs`): for random reserves and answers, applying `allocate`'s draws leaves the reserve balance unchanged, `Σ earmarks + free` unchanged, and no goal saved below 0.
  - API `answer_and_see_the_goals_move` (`tests/api/money/questions.rs`): seeded gold fixture; `GET /api/money/questions` lists 2; answering 9 Dec as `invested` returns a plan whose Backup `back_on_track_by` is set and whose reserve gap is gone.
  - API `reanswering_replaces_draws_exactly`: answer 9 Dec as `invested`, then as `moved_to_spending` → `answer_draws` rows are only the second answer's; goal saved equals a fresh single answer's.
  - API `clearing_an_answer_restores_goal_money`: answer then clear → `/api/goals` saved equal the pre-answer values, and the gap is back.
  - API `parts_must_add_up` → 422; `not_my_question_is_404` (another user's txn, or an HDFC debit) → 404.
  - API `same_answer_twice_with_one_key_is_one`: two POSTs with one `Idempotency-Key` → one set of `reserve_answers` rows.
  - Lifecycle: both tables exported (`reserve_answers` by `user_id`, `answer_draws` through it).
- [ ] **Step 2: Run** `cargo test --lib rules::money::questions && cargo test --test api money::questions lifecycle` → FAIL.
- [ ] **Step 3: Implement**, wire the loader (the debit's `free_before` comes from `plan()`'s replay; the handler calls `load_input` → `plan` → `allocate` inside the write transaction), then run `cargo sqlx prepare`.
- [ ] **Step 4: Run** → PASS; clippy clean.
- [ ] **Step 5: Commit** `next: Kotak withdrawals ask once; answers draw on goals in order`.

### Task 6: Moves, transfer matching and cover taps

**Files:**
- Create: `next/src/http/money/moves.rs`, `next/src/db/money/transfers.rs`, `next/tests/api/money/moves.rs`
- Modify: `next/src/db/money/moves.rs`, `next/src/http/ingest/{text,statement}.rs` (call `observe`), `next/src/http/ingest/mod.rs` (R19 ATM reversal), `next/src/db/ledger.rs`

**Interfaces:**
- Routes, with the old bodies (`src/handlers/moves.rs`, `transfers.rs`):
  - `POST /api/moves/record {kind, key, amount_paise, mode, from_account_id, to_account_id, idempotency_key?}` → `{move_id, status}`. A `moved` tap adds two `balance_moves` (−from, +to) at `state.now()` with `txn_id` NULL.
  - `POST /api/moves/undo {move_id}` deletes the move and its two balance moves.
  - `GET /api/moves/list`, `GET /api/moves/transfers?days=`.
  - `POST /api/moves/purpose {txn_id, purpose: "savings"|"card"}`.
  - After each, `settle` runs the goal sync.
- `db::money::transfers::observe(conn, ctx: &mut Ctx, user_id, txn_id, now) -> Result<bool /*balance already moved*/, AppError>` and `observe_range(conn, ctx, user_id, account_id, first: &str, last: &str, now)`, as the old ones. `Ctx::load(conn, user_id, today)` builds `Open` from `plan()`. A matched tap links `moves.to_txn_id`/`from_txn_id`. Cover taps write zero-amount `moves` rows with `tap_id`. An untapped credit becomes `source = 'bank'` moves split by `Open::split`.
- An amount-only text whose transaction a tap or an auto-posting already moved adds no `balance_moves` row.
- `ledger::move_at_of(conn, account_id: &str, txn_id: &str) -> sqlx::Result<Option<String>>`: the `at` of the move that `txn_id` made on that account.

- [ ] **Step 1: Write failing tests** (port the old `src/handlers/transfers.rs` and `moves.rs` tests, then add):
  - `tap_then_bank_texts_move_once`: tap ₹5,000 HDFC→Kotak; then amount-only texts (HDFC debit ₹5,000, Kotak credit ₹5,000) → each balance moved once, and the tap is linked to both txns.
  - `one_tap_paid_as_two_credits`: tap ₹10,000; credits ₹6,000 and ₹4,000 within 3 days → two zero-amount cover rows with `tap_id`; balances move only by the tap.
  - `untapped_credit_is_savings_then_card`: allocation open ₹15,000, a card bill open ₹4,000; an untapped matched credit ₹20,000 → moves `allocation ₹15,000`, `card_bill ₹4,000`, `card_bill(next) ₹1,000`, all `source = 'bank'`.
  - `move_replay_with_body_key`: the same `idempotency_key` body field twice → one move.
  - `atm_refile_reverses_at_the_original_instant` (R19): an ATM text at 10:00 moves ₹2,000 into the wallet. Re-file it as spending at 23:00 the same day after a wallet real figure set at 12:00 → the reversal is dated 10:00, so it counts in neither direction against the 12:00 figure, and the wallet balance equals the 12:00 figure.
  - `kotak_question_disappears_once_matched`: a Kotak debit ₹3,000 and an HDFC credit ₹3,000 two days later → not in `/api/money/questions`.
- [ ] **Step 2: Run** `cargo test --test api money::moves ingest` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; clippy, sqlx prepare.
- [ ] **Step 5: Commit** `next: I moved, transfer matching, cover taps`.

### Task 7: Bank texts check the engine (Avl Bal, CRED, holder names, EMI, layouts)

**Files:**
- Create: `next/migrations/20270101000006_balance_checks.sql`, `next/src/db/money/checks.rs`, `next/tests/api/money/checks.rs`
- Modify: `next/src/http/ingest/{text,upload,statement}.rs`, `next/src/db/ledger.rs`, `next/src/db/ingest/{mod,statement}.rs`, `next/src/rules/money/earmarks.rs` (fill `bank_check`), `next/src/db/money.rs`, `next/src/http/export.rs`, `next/CUTOVER.md` (tick holder names and `card_emis`)

**Interfaces:**
- Table `balance_checks (check_id TEXT PK, account_id → accounts CASCADE, txn_id → transactions SET NULL, at TEXT NOT NULL (…Z), expected_paise INTEGER NOT NULL, bank_paise INTEGER NOT NULL, created_at TEXT NOT NULL)`.
- `ledger::expected_at(conn, account_id: &str, at: &str) -> sqlx::Result<Option<i64>>`: `base_paise + Σ moves with balance_as_of < m.at <= at`. It is `None` when `balance_as_of` is NULL or `at <= balance_as_of`.
- `AccountEarmarks.bank_check` (type from Task 3): the latest check of the account when its `diff != 0` (a later check that agrees clears it).
- Ingest text with Avl Bal: `expected = expected_at(at) + signed` is computed before `set_balance` and stored, and the hint reads "Kotak says ₹19,424; joy expected ₹19,324: ₹100 more than joy knew. Using the bank's figure."
- A credit with `is_card_payment_credit` is filed `transfer` (text and statement).
- `db::ingest::holder_names` reads `user_settings.holder_names` (comma-separated, as the old app).
- A card EMI conversion text (`alerts::parse_emi_booking`) also inserts a `card_emis` row (`monthly_paise`, `remaining_principal_paise`, `months_left`, `as_of_month` = the text's month), once per `(card, principal, month)`.
- R19: `import_and_catch_up` and `save_layout` run in one transaction (`db::ingest::statement::save_layout` takes `&mut SqliteConnection`).

- [ ] **Step 1: Write failing tests:**
  - `avl_bal_difference_is_kept_and_shown`: Kotak base ₹20,000 at 09:00, an amount-only debit ₹500 at 10:00, then a text at 11:00 for a ₹100 debit with Avl Bal ₹19,500 → check `expected 1_940_000, bank 1_950_000`; the balance is ₹19,500; `summary.accounts[kotak].bank_check.diff_paise == 10_000`; the hint names ₹100.
  - `agreeing_text_clears_the_check`: a later text whose Avl Bal equals the expected balance → `bank_check == None`.
  - `older_text_makes_no_check`: a text dated before `balance_as_of` → no `balance_checks` row.
  - `text_at_the_base_instant_makes_no_check`.
  - `cred_credit_text_is_a_transfer`: a Kotak credit text whose payee ends "PAID VIA CRED" → category `transfer`.
  - `holder_name_payee_is_a_transfer`: with `holder_names = 'A KUMAR'`, a credit from "A Kumar" → `transfer`.
  - `emi_conversion_books_the_emi`: the old fixture EMI text → one `card_emis` row; the same text again → still one.
  - `a_failed_statement_import_saves_no_layout`: a statement upload with `save_profile` whose rows fail validation → no `statement_profiles` row.
  - Lifecycle: `balance_checks` exported through `accounts`.
- [ ] **Step 2: Run** `cargo test --test api money::checks ingest lifecycle` → FAIL.
- [ ] **Step 3: Implement**; sqlx prepare.
- [ ] **Step 4: Run** → PASS; clippy.
- [ ] **Step 5: Commit** `next: bank texts check the engine; CRED credits, holder names, EMI booking`.

### Task 8: Goals, fixed payments, income, settings, spare

**Files:**
- Create: `next/src/http/money/{goals,plan}.rs`, `next/src/db/money/{goals,commitments}.rs` (extend), `next/tests/api/money/{goals,plan}.rs`

**Interfaces:**
- Routes with the old bodies and validation (`src/handlers/{goals,plan,surplus}.rs`):
  - `GET /api/goals` → `{ goals: Vec<GoalPlan>, reserve: AccountEarmarks }` from `plan_for`.
  - `POST /api/goals/{create,update,archive,unarchive,skip,bought,contribute}`, `GET /api/goals/archived`.
  - `POST /api/plan/commitment/{create,update,delete,put-off,put-off/undo}`, `GET /api/plan/commitment/list`, `POST /api/plan/income/{create,update,delete}`, `GET /api/plan/income/list`.
  - `GET /api/plan/settings/get`, `POST /api/plan/settings/{update,reset}` (fields: `spending_paise`, `spending_bps`, `allocation_day`, `savings_floor_paise`, `recovery_months`, `auto_post`, `green_per_week_paise`, `pays_next_month_from_day`, `holder_names`).
  - `GET /api/plan/surplus` → `{ reserve: SparePlan }`; `POST /api/plan/spare/apply {spare_paise}`, which answers 409 when `spare_paise` is not the plan's current spare and otherwise writes `bill_set_asides` / `goal_contributions` only.
- Commitments accept `every_months` 1 to 11 with `first_month` (required when > 1), `spread` only with monthly; read back through `Freq::from_columns`. Money fields go through `validate::paise_from_text` where the old handler did.

- [ ] **Step 1: Port the old handler tests** for these routes, then add:
  - `goals_and_summary_agree`: after creating two goals, each `/api/goals` `this_month_paise` equals the same goal in `/api/dashboard/summary`.
  - `skip_after_the_move_is_refused`: a `move` goal whose money went to the reserve this period → skip 409 (old rule).
  - `bought_restarts_a_repeat_goal`: `repeat_months = 4` → a negative "Bought" contribution and the date moved 4 months.
  - `perfume_every_four_months`: create `{frequency:"monthly", every_months:4, first_month:"2026-10"}` → `/api/bills` lists it in Feb 2027 and not in Nov 2026.
  - `put_off_then_undo`: matches the old `put_off` / `undo_put_off` months.
  - `spread_only_monthly` → 422.
  - `stale_spare_is_409`: apply with a `spare_paise` ₹1 off → 409; with the exact figure → the next yearly bill within 90 days gets its set-aside.
- [ ] **Step 2: Run** `cargo test --test api money::goals money::plan` → FAIL.
- [ ] **Step 3: Implement**; sqlx prepare.
- [ ] **Step 4: Run** → PASS; clippy.
- [ ] **Step 5: Commit** `next: goals, fixed payments, income, settings and spare money`.

### Task 9: Cards, EMIs, bills and the reminders feed

**Files:**
- Create: `next/src/http/money/{cards,bills}.rs`, `next/src/db/money/cards.rs` (extend), `next/tests/api/money/cards.rs`

**Interfaces:**
- Card routes with the old bodies:
  - `POST /api/card/{create,update,delete}`, `GET /api/card/get_all_cards`.
  - `POST /api/card/snapshot` (a `card_snapshots` row; `created_at` bound from `state.now()`), `POST /api/card/breakdown` → `CardOut`.
  - `POST /api/card/emi/{create,update,delete}`, `POST /api/card/pending/{create,clear}`.
  - Not ported (card page history, Stage 5): `get_card`, `history`, `reset`, `delete_transaction`, which need `card_events`.
- `GET /api/bills?from&to` → `Vec<Upcoming>` from `rules::money::bills`.
- `GET /api/reminders/link`, `POST /api/reminders/link/reset`, and the public `GET /api/public/reminders/{file}`. The feed serves a valid `VCALENDAR` for a known token and 404 for an unknown one. Its events come back with Stage 4 (people dates, weekly check); the link itself survives cutover.

- [ ] **Step 1: Port the old card-cycle tests**, then add:
  - `statement_closed_since_snapshot_moves_unbilled_to_due`: a snapshot read before the last statement date → `CardOut.due_now` is the old unbilled (old `after_statement`).
  - `emi_ages_to_this_month`: an EMI as of 2026-08 with 6 months left → in Oct, 4 left and its monthly in `next_bill_est`.
  - `card_money_earmark_follows_covered`: record a ₹6,000 `card_bill` move → the reserve `card_money` earmark rises by ₹6,000 and HDFC `card_money_to_move` falls by ₹6,000; the total is unchanged.
  - `old_feed_link_still_answers`: an imported `reminder_feeds` token → 200 `text/calendar`; an unknown token → 404.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement**; sqlx prepare. **Step 4: Run** → PASS; clippy.
- [ ] **Step 5: Commit** `next: cards, EMIs, bills and the reminders link`.

### Task 10: The Money place and Today's one card

**Files:**
- Create: `next/web/src/money/{EarmarkBar,HowLine,Questions,Goals,Bills,Headline}.tsx`, `next/web/src/money/api.ts`, `next/web/src/money/*.test.tsx`, `next/e2e/money.spec.ts`
- Modify: `next/web/src/pages/{Money,Today}.tsx`, `next/web/src/services/generated.ts` (regenerated), `next/tests/api/route_contract.rs` (the new paths)

**Interfaces:**
- Consumes `Plan`, `AccountEarmarks`, `QuestionOut`, `GoalPlan`, `Upcoming` from `generated.ts`. React Query keys: `["plan"]` for `/api/dashboard/summary`, `["questions"]`. Every write invalidates both.
- Money page order:
  1. Headline: safe to spend, with its `HowLine`, per week, and days to payday.
  2. Questions: "₹2,450 left Kotak on 8 Dec. What was it?", with the five choices and Split.
  3. One `EarmarkBar` per account.
  4. Goals, with "back on track by <Month>" when set.
  5. Bills and fixed payments (upcoming).
- `EarmarkBar`: one segment per earmark, sized `paise / balance`, using shade tokens and `left_to_spend` in `good`. A negative free is drawn after the bar in `accent-red`, with "₹7,879 short" and each `GapCause` as "₹32,910 on 9 Dec took ₹7,879 of goal money". The bank check line reads "Kotak says ₹19,424; joy expected ₹19,324". Freshness is from `balance_as_of` (absolute instant; relative rendering is Stage 5).
- `HowLine` renders `How.terms` as "₹28,460 Wants − ₹16,000 Dates … = ₹5,397 Personal", from the struct only.
- `Questions` Split: rows of (kind, amount, pick). Submit is disabled until the rows add up to the debit; it POSTs with an `Idempotency-Key`.
- Today: one `Panel` "Left to spend this period" (`safe_to_spend` and its how line, until `period.until`); the rest stays a placeholder until Stage 5.

- [ ] **Step 1: Write failing web tests:**
  - `EarmarkBar.test.tsx`: segments' widths are proportional; a negative free shows `text-accent-red` and each cause line; no hex colours appear in the rendered class names.
  - `HowLine.test.tsx`: the owner-shape terms render the exact string above.
  - `Questions.test.tsx`: Split with ₹2,000 + ₹400 for ₹2,450 keeps Submit disabled; ₹2,000 + ₹450 enables it, and the body's `parts` sum to `245000`.
  - `route_contract` passes with `/api/money/questions{,/answer,/clear}`.
- [ ] **Step 2: Run** `bun run --cwd next/web test` → FAIL. **Step 3: Implement** with `Panel`, `SectionHead`, `Chip`, `Bar` from `components/ui/panel.tsx`.
- [ ] **Step 4: e2e** `money.spec.ts`: seed the gold fixture through the API. Kotak shows "₹7,879 short" and the 9 Dec cause. Answer 9 Dec as "Invested" → the gap disappears and a goal reads "Back on track by". Run `bun run next:e2e` → PASS.
- [ ] **Step 5: Run** `next/scripts/check.sh` → clean. **Commit** `next: the Money place (earmarks, how lines, questions, goals, bills)`.

### Task 11: The side-by-side checker on the production copy

**Files:**
- Create: `next/compare/{Cargo.toml,src/main.rs,src/metrics.rs,allow.txt}`, `next/STAGE2_NOTES.md`
- Modify: root `.gitignore` (`next/compare/target/`), root `package.json` (`"next:compare": "cd next/compare && SQLX_OFFLINE=true cargo run --release --"`), `next/CUTOVER.md` (a line: the checker shows no unexplained difference on a fresh pull)

**Interfaces:**
- `next/compare/Cargo.toml`: its own package `joy-compare`, an empty `[workspace]` table, dependencies `joy = { path = "../.." }`, `joy-next = { path = ".." }`, `tokio`, `sqlx` 0.9.1 (same features as both), `time`, `serde_json`, `anyhow`. It is not built by `next/scripts/check.sh` or CI.
- CLI: `joy-compare --old <old.db> --work <dir> [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--allow allow.txt]`.
  - It copies `old.db` into `work`, imports the copy into `work/next.db` with `joy_next::import::run`, and opens both read-only.
  - For each user and each day from `--from` (default: the earliest `statement_imports.first_date`) to `--to` (default: today), it runs `joy::handlers::dashboard::load_input` + `joy::planner::compute` and `joy_next::db::money::load_input` + `joy_next::rules::money::plan` with the same `today`. Neither side settles or writes.
- `metrics::old(&joy::planner::PlanInput, &joy::planner::Summary) -> BTreeMap<String, i64>` and `metrics::new(&PlanInput, &Plan) -> BTreeMap<String, i64>` over the same keys:
  - `safe_to_spend`, `per_week`, `status` (0/1/2), `days_left`
  - `budget.{income,needs,spending,savings,sip,allocation,needs_goals,wants_goals}`
  - `budget.personal`: old = `spending.personal_allowance − Σ monthly_equivalent(wants commitments)` (D8)
  - `spending.{left,personal_left,overspend,spent}`, `spending.dates.left`
  - `pots.spending.free` (new: `cash.free`)
  - `reserve.free_before_goals`: old = `pots.reserve.free_savings`; new = reserve `free + Σ goal earmarks + card_money_to_move of the cards it pays` (D1)
  - `goal.<id>.{this_month,saved}`, `card.<id>.{due_now,next_bill_est}`
  - `spread.<commitment_id>.paid` (old from `input.spread`)
  - `dates_pot.{budget,left}`, `account.<id>.balance`
- `allow.txt`: one rule per line, `<metric glob>\t<from>..<to or *>\t<code>\t<reason>`, where `<code>` is one of `D1`..`D8` or `removed:<feature>`. A difference that no rule covers is printed as `UNEXPLAINED` and the process exits 1.
- Output, one line per difference: `<day> <user#> <metric> old=<paise> new=<paise> diff=<paise> [code]`. Then a summary per code: count, days, max abs diff. Users are printed as `user#1`, `user#2`, never names.

- [ ] **Step 1: Write failing tests** in `next/compare/src/metrics.rs`:
  - `same_fixture_same_keys`: the Task 3 golden scenario `busy_mid_period`, built in both crates' input types, gives the same key set from `metrics::old` and `metrics::new`.
  - `unexplained_fails`: `classify(diffs, rules)` with one uncovered diff → `Err` naming the metric.
  - `glob_and_range_match`: `goal.*.saved` with `2026-12-01..*` covers `goal.g1.saved` on 2026-12-09 and not on 2026-11-30.
  Run `cd next/compare && SQLX_OFFLINE=true cargo test` → FAIL, then implement → PASS.
- [ ] **Step 2: Run on the production copy:** `bun run pull-prod`, then `bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare`. For every `UNEXPLAINED` line, either fix the new engine (and add a golden or unit test for it in the owning module) or add an `allow.txt` rule with its code and reason. Repeat until it exits 0. A rule may only use a code from Task 3's deviation list or `removed:<feature>` from the spec's removed list; any other cause is a bug to fix.
- [ ] **Step 3: Check by hand** on `bun run next:dev` (`:3300`) against `bun run dev:prod` (`:3200`), signed in as the owner:
  - Every account's earmarks add up to its balance.
  - The Kotak gap and its causes match the spec's facts in shape.
  - Answering the two December withdrawals as the owner described (gold as Invested; ₹2,000 gift as a want from savings plus ₹450 transport as office travel) leaves no gap, and Emergency and Backup show "back on track by".
  Then re-import (to discard the test answers).
- [ ] **Step 4: Write `next/STAGE2_NOTES.md`:**
  - the checker's command, the pull date, days × users compared;
  - per code: count of differences, days affected, max abs diff in rupees;
  - the result of Step 3 in counts ("2 questions, 0 unexplained");
  - lines of Rust/TS added, routes added;
  - anything left for later stages.
  No names, merchants or per-transaction amounts.
- [ ] **Step 5: Run** `next/scripts/check.sh`, `bun run next:e2e`, and the old app's checks from `CLAUDE.md` (unchanged) → all clean.
- [ ] **Step 6: Commit** `next: side-by-side checker; Stage 2 notes`.

---

## Done when

- `GET /api/dashboard/summary` and every money route answer from `plan()`; no other code computes money (Task 4 `summary_is_the_engine`, Task 8 `goals_and_summary_agree`).
- Every account's earmarks plus free equal its balance in every fixture and property case; a gap is shown in red with its causes.
- The checker exits 0 on a fresh production pull, and `STAGE2_NOTES.md` records it.
- `next/scripts/check.sh` and `bun run next:e2e` are clean; the old app is untouched.

## Decisions made in this plan

Each line gives what was decided, why, and the cost if it is wrong.

- **P1 (D1): card money sits where it is.** The reserve earmarks only the covered part; the uncovered part is "to move" in the spending account. Why: per-account sums must match real balances, and the old engine counted unmoved money against Kotak. Cost: Kotak's "short" reads lower than the old app's until bills are moved; the checker rule documents it.
- **P2 (D2): kept goals are earmarked in their own account.** Why: the money is there. Cost: safe to spend is lower in tight months for `keep` goals (none live).
- **P3: dips are `answer_draws` rows cascading from `reserve_answers`, not negative `goal_contributions`.** Why: re-answering or clearing is exact and auditable, and contributions stay what was moved. Stage 3's take-back remains a negative contribution, as the spec says. Cost: two places to sum for a goal's saved (one loader query does it).
- **P4: refill.** Each draw stores the goal's monthly amount at answer time. A dated goal's date moves by ceil(draw ÷ monthly) months, and "back on track by" is that many months after the draw's month. A goal with no monthly share says it refills once the goals above it are full. Why: the spec says "refill at the normal amount", which needs a fixed amount. Cost: if the owner changes a goal's target later, its refill months are not recomputed (re-answer to recompute).
- **P5: chronological replay.** A withdrawal's share of a gap is what it pushed below zero, replaying unanswered withdrawals oldest first; answered ones count as before all of them. Why: the gold, not the gift, took the goal money. Cost: with answered withdrawals between unanswered ones, attribution is approximate (the total gap is exact).
- **P6: questions cover reserve debits of the last 45 days only.** Why: 826 historical rows would flood the inbox; their effect is already in the balance. Cost: an older cause shows as an unexplained part of the gap ("older withdrawals").
- **P7: what counts as known.** A linked move, a transfer to an own account (±3 days), a card bill (narration, debit kind, or a card's due amount within 10 days), a reserve fixed payment (±3 days), an auto-posting, or a CRED pass-through (same account, same amount, ≤1 day). Cost: a missed rule asks one needless question.
- **P8 (D3): spread payments count bank and cash accounts of any role, plus answered withdrawals.** Card debits are not counted, because they already count as card spending. Cost: travel paid by card still shows as unpaid spread (a later stage can net card spends).
- **P9 (D4): "PAID VIA CRE" credits are re-filed `transfer` at ingest and once at import.** Hand-locked rows are left alone and reported. Cost: a genuine CRED credit that was income would need re-filing by hand.
- **P10: every Avl Bal check is stored; the latest non-zero one per account is shown.** Why: one later agreeing text clears the warning without deletes. Cost: one small row per balance text.
- **P11: `card_events` and `card_running_state` stay pending** for Stage 5's Cards page, and the card history routes are not ported. Cost: that page's history is missing until Stage 5 (old app still live).
- **P12: settle (auto-posting and goal sync) runs at the start of money GETs in one write transaction,** as the old app did. The checker never settles. Cost: GETs write; mitigated by idempotency tests.
- **P13: old paths, new bodies.** The MCP keeps using the old app until Stage 5 rebuilds it on `Plan`. Cost: the old MCP pointed at next would misread fields; it is not pointed there before cutover.
- **P14 (D6): `stale` is dropped for R17's `balance_as_of`.**
- **P15 (D7): pending charges count from `today − 30 days`.**
- **P16: a non-reserve gap's causes are the period's debits, newest first.** Cost: crude when the cause is a big bill; the gap itself is exact.
- **P17: budget functions take a month index and the savings split is an ordered list,** so Stage 3's month walk and Stage 4's treat-jar line slot in. Cost: none now.
- **P18: one `How` struct per figure, built where the figure is computed,** with a test that every How sums to its figure. Why: no explanation code that can drift.
- **P19 (D8): the personal figure includes wants paid as fixed payments,** so the how line adds up to the owner's ₹5,397. Cost: if that ₹1,999 is something else, the label is wrong (the number is not).
- **P20: the checker compares both engines on today's database for each past day** (current balances, goals and cards on both sides). It proves the maths agrees; it does not reconstruct history. Cost: a bug that only shows with historical balances is not caught here; the golden scenarios cover the branches instead.
- **P21: the allow-list is glob plus day range plus a deviation code,** so every allowed difference names a decision in this plan. Cost: a broad glob could hide an unrelated difference in the same metric; reviewers check each rule's range.
- **P22: the old golden JSON is frozen into `next/` as `golden_old.json`,** so the deviation test survives the old code's deletion at cutover.
- **P23: the reminders feed link is ported now, with no events until Stage 4.** Why: R7 brings `reminder_feeds` in Stage 2, and the link must survive cutover. Its events were from habits and people, which return in Stage 4. Cost: subscribed calendars show nothing from the new app until Stage 4 (only after cutover, which follows Stage 5).

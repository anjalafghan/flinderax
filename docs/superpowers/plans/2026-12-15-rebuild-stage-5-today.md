# Rebuild, Stage 5: Today, Freshness, Navigation, Tech, Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish what Stage 5 of the spec still lacks on the live `next/` app: Today in the spec's order with its alerts, the week's ticks and "how life is going in one line"; freshness that is true to the minute (instants in UTC everywhere, estimates and offline copies labelled); the four places with their sub-pages, Month review included; a server-error counter; the owner's daily backup job; current dependencies with `cargo audit` clean; the docs rewritten for `next/`, and the before/after report.

**Architecture:** Sentences are built on the server in pure rules (`rules/today.rs`, `rules/review.rs`), like `pots::month_line` (S5-R10); the web formats nothing but relative time. Today reads two endpoints: the existing `GET /api/dashboard/summary` (`Plan`, cache shared with Money) and a new `GET /api/today` (`TodayOut`: alerts, the week's ticks, the treat jar, the People nudge, the life line), which composes the settled plan with the jar's pending list, the unread bank texts and (once Stage 4 lands) People. Stage 4's parts are `Option`s in `TodayOut` until their tracks merge (Task 9 fills them). No migration in this stage.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9.1 (SQLite), time, ts-rs; Bun, React 19, TanStack Query 5, Tailwind 4, shadcn/ui; Playwright; launchd (macOS) for the backup job.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md`, "Stage 5: Today, freshness, navigation, tech" (binding) and "Constraints". Also read: `docs/superpowers/rulings/stage-5.md` (S5-R1..R12, S5-T1..T12 bind: they already built the hero, the pots line, the month line and the freshness pill), `stage-3.md` "Carried to Stage 5", the Stage 4 plan's seams (`plans/2026-12-13-rebuild-stage-4-good-week.md`, Task 11 Step 5), `next/CUTOVER.md` ("Time", "Deferred"), `next/STAGE3_NOTES.md` "For Stage 5", `docs/design.md`.

**Already done (do not plan again):** backups and housekeeping, Docker/Fly, the MCP rebuilt on the new API with scoped tokens and audit (including `wants` and `afford`; `/api/wants` scoped), Transactions and Cards pages, the Myself/Dates hero with its how line, the Needs/Savings line, the month line, the freshness pill with "Refreshed …" re-rendered each minute (`money/pots/{Freshness,useNow,words}.ts`), `/money/{fixed,goals,plan}`, the four places in the tab bar (`layout/places.ts`).

**Out of scope (other tracks):** wallet accounts and the account-kind enum (Track A); Stage 4 (week engine, treat jar, People, Health, notifications, their pages); the money-code simplifications in `logs/reviews/2026-12-15-simplify.md`.

## Global Constraints

Everything in the Stage 2–4 plans' Global Constraints holds. In particular:
- Integer paise only; `rules/**` is pure with no clock (`today` and instants are passed in). Amounts in copy via `format_inr`.
- **No migration in this stage.** (Tracks A and B are adding migrations `…017+`; this stage must not race them for a number.)
- Every server instant sent to the web is `YYYY-MM-DDTHH:MM:SSZ` (`time::to_rfc3339`); days are `YYYY-MM-DD`. The server never sends relative time ("N days ago") for money.
- Every POST takes `Idempotency-Key` (the global layer). New GETs join `tests/api/read_routes.rs` (`ROUTE_FILES`), and every new `/api/...` prefix gets a decision in `http/tokens/scopes.rs` (scoped or in `TOKEN_DENIED`); `every_api_prefix_has_a_token_decision` fails until it has one.
- Shared API structs derive `ts_rs::TS`, are listed in `src/ts_bindings.rs`, and `UPDATE_GOLDEN=1 cargo test ts_bindings` regenerates `web/src/services/generated.ts`; the web imports them, never hand-writes them.
- Look: black and white, data focused (owner). Tokens and the type scale from `web/src/index.css` / `docs/design.md`, never hex; `Panel`, `SectionHead`, `PillLink`, `pillClass` from `components/ui/panel.tsx`; colour only in data; plain CSS motion; no chart or animation library.
- **Tone (spec, every new string):** lead with what is going well; never "behind" or "short" without when it is fixed or what fixes it; numbers exact.
- Notifications and logs: counts only; route templates, never real paths.
- The People nudge and the week are personal: a partner never sees the other's; their ids answer 404.
- No personal content in fixtures, tests or notes (synthetic names "Friend A", synthetic figures).
- No file over ~600 lines. `cargo fmt` is not run over files a task does not otherwise change.
- Done for every task: `bash next/scripts/check.sh` green; tasks that touch the web or a route also `bun run next:e2e`; tasks that touch `src/jar/money.rs` or the engine's inputs also the checker on a fresh copy (`bun run next:compare -- --old … --work …`) at its baseline (UNEXPLAINED 0). UI is checked on the production copy (`bun run next:dev -- --pulled`, :3300) at 375 px and desktop.

## Review Focus

1. **Midnight IST.** An instant at `18:45:00Z` is 00:15 the next local day: freshness must say "00:15 today", not "yesterday", and a Date Jar row written then belongs to the new day once `'localtime'` is gone. Tested in Task 3 (`an_instant_after_local_midnight_is_today`) and Task 4 (`a_date_kept_at_0015_ist_counts_that_day`).
2. **An offline copy that says "Refreshed just now".** React Query's `dataUpdatedAt` is the time the service worker answered, not when the data was saved; an offline answer must read "Offline, from 09:12" and never "Refreshed". Tested in Task 3 (`offline_copy_shows_its_saved_time`).
3. **A sealed surprise leaking through a count.** "Did it happen?" on Today counts exactly what `GET /api/dates/pending-happened` lists for that person, never the partner's sealed date. Tested in Task 1 (`today_counts_match_their_routes` for both partners).
4. **A brand-new account (or the partner, who has no income).** Today must answer 200 with no alerts and a line that does not frighten. Tested in Task 1 (`new_account_today_reads_a_fresh_week`) and Task 2 (render with an empty `TodayOut`).
5. **The backup job on a sleeping or offline Mac.** A missed run must not leave a half-written copy or fail silently: the wrapper exits non-zero with a dated log line, and the next run (launchd runs a missed calendar job on wake) succeeds. Tested in Task 8 (`backup_job_test.sh`: offline `curl` and missing keychain item both exit 1 with a log line; no `.part` file left).

---

## Parallel work (worktrees)

Shared one-line registries (`src/http/mod.rs` route nest, `tests/api/main.rs` mod list, `tests/api/read_routes.rs` `ROUTE_FILES`, `src/ts_bindings.rs` + `generated.ts`, `web/src/App.tsx` routes) take trivial merges; everything else below is disjoint.

| Wave | Tasks (parallel) | Waits for |
|---|---|---|
| 1 | 0, 1, 3, 4, 7, 8 | nothing |
| 2 | 2, 5, 6 | 2 needs 1's types; 5 needs Track B (Stage 4 Task 10: `App.tsx`, `places.ts`) merged; merge 5 before 2 (2 links to `/money/accounts`) |
| 3 | 9, 10 | 9 needs Task 1 and Stage 4 Tasks 4–6 merged; 10 after 2, 5, 6 |
| 4 (alone) | 11, then 12 | everything else merged |

---

### Task 0: Before numbers

**Files:**
- Create: `next/scripts/stage5-metrics.sh`, `next/scripts/stage5-metrics-test.sh`

**Interfaces:**
- Produces: `bash next/scripts/stage5-metrics.sh <tree> [--url URL --token-cookie FILE]` prints one `key=value` per line: `rust_lines`, `ts_lines` (tracked `*.rs` / `*.ts(x)` under the tree, generated files and goldens left out), `routes` (count of `.route("` in the server source), `bundle_bytes` (sum of `web/dist/**/*.js` + `*.css` after the tree's web build), and, with `--url`, `today_endpoints` (the `/api/` paths Today requests, from a Playwright run's request log) and `today_ms_p50` / `today_ms_p95` (20 warm requests per Today endpoint).

- [ ] **Step 1: Write the failing test** `stage5-metrics-test.sh`: on a temp tree with 2 `.rs` files of 3 and 4 lines and one `.route("` → prints `rust_lines=7` and `routes=1`; a `generated.ts` is not counted.
- [ ] **Step 2: Run** `bash next/scripts/stage5-metrics-test.sh` → FAIL (no script).
- [ ] **Step 3: Implement** the script (`git ls-files`, `wc -l`, `grep -c`, `curl -w '%{time_total}'`).
- [ ] **Step 4: Run** the test → PASS. Record "before": the old app (repo root, `bun run dev:prod` on the old copy) and `next/` at this commit on the production copy (:3300); paste both blocks into `next/STAGE5_NOTES.md` under "Before".
- [ ] **Step 5: Commit** `next: Stage 5 metrics script and the before numbers`.

### Task 1: `GET /api/today`: alerts, the week's ticks, the life line

**Files:**
- Create: `next/src/rules/today.rs`, `next/src/rules/today_tests.rs`, `next/src/http/today.rs`, `next/tests/api/today.rs`
- Modify: `next/src/rules/mod.rs`, `next/src/http/mod.rs`, `next/src/http/tokens/scopes.rs` (`"/api/today"` joins `TOKEN_DENIED`: it carries the week and People, which tokens never reach), `next/src/ts_bindings.rs`, `next/web/src/services/generated.ts`, `next/tests/api/{main,read_routes}.rs`

**Interfaces:**
- Consumes: `Plan` (`plan.questions`, `plan.accounts[].gap`, `plan.pots.savings` incl. `short_paise`, `back_on_track_by`, `no_refill_goal`, `plan.week`), `db::money::plan_for(state, user_id)`, `jar::pending::pending(db, user_id) -> Vec<PendingDate>`, `ingest store::unrecognized(db, user_id, now)` (the items `GET /api/ingest/unrecognized` lists).
- Produces (all `Serialize + ts_rs::TS`, snake_case):
  - `pub enum AlertKind { Gap, Question, Texts, DidItHappen }`
  - `pub struct Alert { kind: AlertKind, count: i64, text: String, to: String }`
  - `pub struct WeekBrief { gym_days: i64, gym_target: i64, healthy_days: i64, healthy_target: i64, within_means: bool, money_tracked: bool, met: i64, run: i64, ticked: bool }`
  - `pub struct TodayOut { alerts: Vec<Alert>, week: WeekBrief, treat_jar_paise: Option<i64>, people_nudge: Option<String>, life_line: String }` (`treat_jar_paise` and `people_nudge` are `None` until Task 9)
  - `pub struct GapIn { account_id: String, name: String, short_paise: i64, reserve: bool, back_on_track_by: Option<String> /* "YYYY-MM" */, no_refill_goal: Option<String> }`
  - `pub struct AlertCounts { gaps: Vec<GapIn>, questions: i64, reserve_name: String, texts: i64, did_it_happen: i64 }`
  - `pub struct LifeIn { met: i64, ticked: bool, run: i64, jar_unlocked_paise: Option<i64>, catch_ups_due: Option<i64> }`
  - `pub fn alerts(c: &AlertCounts) -> Vec<Alert>`; `pub fn week_brief(w: &WeekOut) -> WeekBrief` (`ticked` = `this.gym_days + this.healthy_days > 0`); `pub fn life_line(l: &LifeIn) -> String`
  - `http::today::today` → `GET /api/today` → `TodayOut`. The reserve's gap uses `pots.savings.short_paise` and is left out when that is 0 (as Today does now); other accounts use `gap.paise`.
- Fixed copy (alerts in this order; a zero count gives no alert):
  - Gap, reserve with a date: `"{name} is {₹} short, back on track by {Month}"`; with `no_refill_goal`: `"{name} is {₹} short: give {goal} a date in Goals to set a refill"`; otherwise and for any other account: `"{name} is {₹} short: tap to see why"`. `to`: `/money/accounts#account-{id}`.
  - Question: `"1 withdrawal from {reserve} to explain"` / `"{n} withdrawals from {reserve} to explain"`; `to`: `/money#questions`.
  - Texts: `"1 bank text joy couldn't read"` / `"{n} bank texts joy couldn't read"`; `to`: `/money#texts`.
  - DidItHappen: `"Did it happen? 1 date to confirm"` / `"Did it happen? {n} dates to confirm"`; `to`: `/joy`.
  - Life line: parts in order — `"{met} of 3 this week"` (or `"A fresh week"` when `met == 0 && !ticked`); `"a good-week run of {run}"` when `run >= 2`; `"treat jar {₹}"` when `Some(p)` and `p > 0`; `"one friend is due a call"` / `"{n in words up to nine, else digits} friends are due a call"` when `Some(n)` and `n > 0`. One part: `"{p}."`; more: all but the last joined by `", "`, then `", and {last}."`.

- [ ] **Step 1: Write failing unit tests** in `today_tests.rs`:
  - `life_line_reads_like_the_spec`: `LifeIn { met: 2, ticked: true, run: 3, jar_unlocked_paise: Some(75_000), catch_ups_due: Some(1) }` → `"2 of 3 this week, a good-week run of 3, treat jar ₹750, and one friend is due a call."`
  - `life_line_fresh_week`: `{ met: 0, ticked: false, run: 0, None, None }` → `"A fresh week."`
  - `life_line_drops_empty_parts`: `{ met: 3, ticked: true, run: 1, Some(0), Some(0) }` → `"3 of 3 this week."`; `catch_ups_due: Some(2)` → ends `", and two friends are due a call."`
  - `alerts_in_order_and_worded`: gaps `[Kotak reserve ₹7,879 by "2027-03"]`, questions 2, texts 1, did 1 → kinds `[Gap, Question, Texts, DidItHappen]`, texts `"Kotak is ₹7,879 short, back on track by March"`, `"2 withdrawals from Kotak to explain"`, `"1 bank text joy couldn't read"`, `"Did it happen? 1 date to confirm"`.
  - `no_alert_for_zero`: all counts 0, no gaps → `[]`.
  - `no_alert_says_behind`: over a grid of counts, no `text` contains `"behind"`, and every `Gap` text contains `"back on track by"`, `"give "` or `"tap to see why"`.
- [ ] **Step 2: Write failing API tests** in `tests/api/today.rs`:
  - `today_counts_match_their_routes`: seed 2 unanswered reserve withdrawals, 1 unrecognized text, 1 pending date → `Question.count == 2` and equals the open rows of `GET /api/money/questions`; `Texts.count == 1 == len(GET /api/ingest/unrecognized items)`; `DidItHappen.count == len(GET /api/dates/pending-happened)`, checked for both partners.
  - `partner_today_is_their_own`: the owner's ticks and questions never appear in the partner's `TodayOut`.
  - `new_account_today_reads_a_fresh_week`: 200, `alerts == []`, `life_line == "A fresh week."`, `treat_jar_paise == null`.
- [ ] **Step 3: Run** `cd next && cargo test today` → FAIL.
- [ ] **Step 4: Implement** the rules, the handler (one `plan_for`, then the two counts), the deny entry, ts bindings (`UPDATE_GOLDEN=1 cargo test ts_bindings`), `ROUTE_FILES` entry.
- [ ] **Step 5: Run** `cargo test today && cargo test tokens && cargo test read_routes` → PASS; `bash next/scripts/check.sh` green.
- [ ] **Step 6: Commit** `next: GET /api/today (alerts, the week's ticks, the life line)`.

### Task 2: Today page in the spec's order

**Files:**
- Create: `next/web/src/today/{api.ts,Alerts.tsx,WeekTicks.tsx,LifeLine.tsx,Spent.tsx}`, `next/web/src/today/today.test.tsx`, `next/e2e/today.spec.ts`
- Modify: `next/web/src/pages/Today.tsx`, `next/web/src/pages/Today.test.tsx`

**Interfaces:**
- Consumes: `TodayOut`, `Alert`, `WeekBrief` (generated, Task 1); `usePlan()`; existing `Hero`, `MonthLine`, `Freshness`, `SavingsDip`, `PotsLine`.
- Produces: `useToday()` (query key `["today"]`, `GET /api/today`); `["today"]` joins the keys `useWrite` in `money/api.ts` invalidates (one line there) so answering a question or a text clears its alert.
- Order on the page (spec): `Hero` (left to spend until payday, how line) → `Spent` ("Spent ₹X since {period start}", from `plan.spending.spent_paise` and `plan.period`; nothing computed) → `MonthLine` → `Freshness` → `Alerts` (each a link to `alert.to`, the old inline gap links removed; `SavingsDip` and `PotsLine` stay right after the hero as now) → `WeekTicks` (three ticks: "Gym 2 of 3", "Ate healthy 4 of 5", "Within means" ✓/–, "not tracked" when `!money_tracked`; then `Treat jar ₹X` when `treat_jar_paise` is set; links to `/me/week`) → People nudge (when set; links to `/people`) → `LifeLine` (the server's sentence). The `Placeholder` goes.

- [ ] **Step 1: Write failing tests** `today.test.tsx`: `Alerts` renders one link per alert with `href` = `to` and its text verbatim; an empty `TodayOut` (no alerts, `treat_jar_paise: null`, `people_nudge: null`) renders the week ticks and the life line and no "Treat jar" or nudge; `WeekTicks` with `money_tracked: false` reads "not tracked". `Today.test.tsx`: sections appear in the order above (by heading or `aria-label` order in the DOM); no "Coming in the new joy".
- [ ] **Step 2: Run** `bun run --cwd next/web test` → FAIL.
- [ ] **Step 3: Implement** with `Panel`, `SectionHead`, `PillLink`; numbers in `font-mono tabular-nums`; ticks as text and outline marks; alerts stay monochrome (they are not data).
- [ ] **Step 4: Run** web test, `bun run typecheck`, `bun run --cwd next/web lint` → clean.
- [ ] **Step 5: e2e** `today.spec.ts` (375 px and 1280 px): seed one unanswered Kotak withdrawal → Today shows "1 withdrawal from Kotak to explain"; tapping it lands on `/money` with the questions section in view; answering it and returning to Today shows no such alert. Run `bun run next:e2e` → PASS.
- [ ] **Step 6: Commit** `next/web: Today in the spec's order (alerts, ticks, the line)`.

### Task 3: Freshness: estimates, offline copies, refetching

**Files:**
- Create: `next/web/src/hooks/useOffline.ts`, `next/web/src/services/queryClient.ts`, `next/web/src/services/queryClient.test.ts`
- Modify: `next/web/src/money/pots/{Freshness.tsx,Freshness.test.tsx,words.ts,words.test.ts}`, `next/web/src/services/api.ts`, `next/web/src/main.tsx`

**Interfaces:**
- Consumes: `useAccounts()` (`AccountOut.moves_since`, `balance_as_of`, `balance_source` from `GET /api/accounts`); the service worker's `x-joy-offline: 1` and `x-joy-saved-at: <ms>` headers (`public/sw.js`, unchanged).
- Produces:
  - `api.ts` records, per response, `offlineSavedAt: number | null` (from the two headers) into a tiny store; `useOffline(): number | null` returns the saved time of the latest offline answer, cleared by the next live answer.
  - `words.ts`: `freshness(a, now, movesSince = 0)` → with `movesSince > 0`: `"HDFC estimated: statement 5 Dec + 3 texts since"` (`"+ 1 text since"`); `balance_source` other than `bank_text|statement|typed`: `"HDFC estimated: carried over, 5 Dec"`; else unchanged (S5-R11). `offlineFrom(ms, now)` → `"Offline, from 09:12"` (same day) / `"Offline, from yesterday 18:40"` / `"Offline, from 5 Dec"`.
  - `Freshness({ account, updatedAt })` keeps its props (Today unchanged); it looks up `moves_since` by `account.account_id` in `useAccounts()` and, when `useOffline()` is set, shows `offlineFrom` instead of "Refreshed …".
  - `queryClient.ts`: `export const queryClient` with `staleTime: 30_000`, `refetchOnWindowFocus: true`, `refetchOnReconnect: true` (explicit, so a later edit can't drop them); `main.tsx` imports it.

- [ ] **Step 1: Write failing tests:** `words.test.ts`: `estimate_says_texts_since` (`statement` at `2026-12-05T10:00:00Z`, moves 3, now 15 Dec → `"HDFC estimated: statement 5 Dec + 3 texts since"`), `one_text_is_singular`, `carried_over_is_an_estimate`, `an_instant_after_local_midnight_is_today` (`2026-12-14T18:45:00Z` with now `2026-12-15T09:00+05:30`, `TZ=Asia/Kolkata` → `"…, 00:15 today"`), `offline_from_words`. `Freshness.test.tsx`: `offline_copy_shows_its_saved_time` (a response with `x-joy-offline: 1`, saved at 09:12 → "Offline, from 09:12" and no "Refreshed"). `queryClient.test.ts`: the three defaults.
- [ ] **Step 2: Run** `bun run --cwd next/web test` → FAIL.
- [ ] **Step 3: Implement.** No money arithmetic: `moves_since` is the server's count.
- [ ] **Step 4: Run** web test, typecheck, lint → clean.
- [ ] **Step 5: Commit** `next/web: freshness says estimates and offline copies; refetch defaults pinned`.

### Task 4: Instants and days: UTC everywhere, no `'localtime'`

**Files:**
- Create: `next/tests/api/instants.rs`
- Modify: `next/src/jar/{money.rs,pending.rs}`, `next/src/jar/db/{mod.rs,day_plan.rs,nudges.rs,regulars.rs,txn_link.rs}`, `next/src/jar/api/{year.rs,month.rs,middle.rs}`, `next/src/db/mod.rs` (the TZ check and its test go), `next/src/main.rs` or wherever `serve` calls it, any jar output struct that sends `DATETIME` text, `next/CUTOVER.md` ("Time": both Deferred lines ticked), `next/tests/api/main.rs`

**Interfaces:**
- Every jar query that read `'localtime'` / `datetime('now', …)` / `unixepoch()` for a *day* takes `today: Date` (and `offset_minutes: i64` where it turns an instant into a day) bound as parameters, from `state.today()` / `state.utc_offset_minutes`. `jar::db::spent_in_month(db, couple, month, offset_minutes)` and `jar::money::local_payload(db, …, today, offset_minutes)` take them too, so a past-day replay reads that day.
- A jar `DATETIME` text column (`'YYYY-MM-DD HH:MM:SS'`, UTC) leaves the server as `…Z` through `time::parse_old_sqlite_ts`; the stored text is not changed (baseline comment: the SQL compares it).
- The startup refusal (`TZ` vs `JOY_UTC_OFFSET_MINUTES`) is removed once `no_localtime_sql_left` passes; `TZ=Asia/Kolkata` stays in `fly.toml` (harmless).

- [ ] **Step 1: Write failing tests:**
  - `tests/api/instants.rs::every_instant_sent_is_utc`: walk the same signed-in GETs as `read_routes` (reuse its route list) on an account with a kept date, a regular, a settlement, a token and a move; every JSON string under a key ending `_at`, `_as_of` or `as_of` matches `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$` or is a day `^\d{4}-\d\d-\d\d$`.
  - `jar/db` unit `no_localtime_sql_left`: no `.rs` file under `src/` contains `'localtime'` (a source scan, like `route_contract`).
  - `jar` unit `a_date_kept_at_0015_ist_counts_that_day`: with the process `TZ=UTC`, offset 330, a date kept at `2026-12-14T18:45:00Z` is in December 15's day and in `spent_in_month` for 2026-12.
- [ ] **Step 2: Run** `cd next && cargo test instants no_localtime a_date_kept_at_0015` → FAIL.
- [ ] **Step 3: Implement**; `cargo sqlx prepare -- --bin joy` on a scratch DB; commit `.sqlx/`.
- [ ] **Step 4: Run** `bash next/scripts/check.sh` and the checker on a fresh copy → baseline (UNEXPLAINED 0; a past-day Dates difference that the replay now gets right is a fix: record it in `STAGE5_NOTES.md`, add no allow line without a ruling). `bun run next:e2e` → PASS (jar specs).
- [ ] **Step 5: Commit** `next: the Date Jar reads days from the app clock; every instant leaves as UTC`.

### Task 5: Navigation: four places and their pages

**Files:**
- Create: `next/web/src/pages/{MoneyAccounts.tsx,MoneyBudget.tsx}` (+ tests), `next/web/src/layout/SubTabs.tsx`, `next/e2e/nav.spec.ts`
- Modify: `next/web/src/layout/{places.ts,places.test.ts,Nav.tsx}`, `next/web/src/App.tsx`, `next/web/src/pages/{Money.tsx,Me.tsx}`, `next/web/src/money/{Questions.tsx,daily/UnreadTexts.tsx}` (section ids `questions`, `texts`), e2e specs that open Money sections (`money.spec.ts`, `wants.spec.ts`, `round2.spec.ts`)

**Interfaces:**
- `places.ts` gains `MONEY_TABS`, `US_TABS`, `ME_TABS: SubTab[]` and `subTabsFor(pathname): SubTab[]` (`JAR_TABS` becomes the first part of `US_TABS`):
  - Money: Overview `/money` (exact), Spending `/money/transactions`, Cards `/money/cards`, Accounts `/money/accounts`, Budget `/money/budget` (also lit on `/money/fixed`, `/money/goals`, `/money/plan`).
  - Us: the seven Jar tabs, then People `/people`.
  - Me: This week `/me/week`, Month review `/me/review`, Treats `/me/treats`, Health `/me/health`, Settings `/me` (exact).
- `SubTabs` draws the current place's tabs (the inverted pill is the current one; `JAR_TABS`' rendering generalised; `aria-label="{place} pages"`).
- Money split (components moved, none rewritten): Overview = `Headline`, `UnreadTexts`, `DoThis`, `Questions`, `DateGroups`, `MonthOrder`, `PasteText`; Accounts = the `EarmarkBar` list (ids `account-{id}`; the hash scroll moves here) and `StatementImport`; Budget = `Goals`, `Wants` (with "Can I afford it?"), `Bills`, links to Fixed payments, Goals, Pay and settings. `/money#account-{id}` redirects to `/money/accounts#account-{id}`.
- Me (`/me`) keeps Connector, BankTexts, the Dates settings cards and Sign out, under the heading "Settings". A Me tab whose page has not merged yet (Stage 4 Tasks 9–10) routes to `Placeholder`.

- [ ] **Step 1: Write failing tests:** `places.test.ts`: `subTabsFor("/money/goals")` is `MONEY_TABS` with Budget current; `"/people"` → Us with People current; `"/me/review"` → Month review current; `placeFor("/people")` is Us. `MoneyAccounts.test.tsx`: one bar per plan account, each with `id="account-{id}"`. Overview renders `#questions` and `#texts`.
- [ ] **Step 2: Run** web test → FAIL.
- [ ] **Step 3: Implement.** Below `md` the sub-tabs scroll horizontally in one row (44 px targets, T8-1).
- [ ] **Step 4: Run** web test, typecheck, lint → clean.
- [ ] **Step 5: e2e** `nav.spec.ts` (375 px and 1280 px): every tab of every place opens with its heading and no console error; `/money#account-x` lands on Accounts. Update the moved-section selectors in the existing specs. `bun run next:e2e` → PASS.
- [ ] **Step 6: Commit** `next/web: four places with their own pages (Money split, Us and Me tabs)`.

### Task 6: Month review

**Files:**
- Create: `next/src/rules/review.rs` (+ `review_tests.rs`), `next/src/http/review.rs`, `next/tests/api/review.rs`, `next/web/src/me/Review.tsx` (+ `Review.test.tsx`)
- Modify: `next/src/rules/mod.rs`, `next/src/http/mod.rs`, `next/src/http/tokens/scopes.rs` (`"/api/review"` in `TOKEN_DENIED`: it carries the week), `next/src/ts_bindings.rs`, `generated.ts`, `next/tests/api/{main,read_routes}.rs`, `next/web/src/App.tsx` (`/me/review`)

**Interfaces:**
- Reviews one **pay period** (the engine's), by default the last finished one. `GET /api/review/month?start=YYYY-MM-DD` (a period start; 422 for a day that is not one, 404 for a future period) → `MonthReview`.
- `db`: the plan as at the period's last day (`db::money::load_input(conn, user_id, last_day, offset)` then `rules::money::plan`), read-only (no settle, no writes). Only flows are read from it (spent, allowance, Dates, moves, goal contributions); balances are not shown (a past-day replay starts from today's base, P20).
- `pub struct MonthReview { start: Date, end: Date, income_paise: i64, spent_paise: i64, allowance_paise: i64, dates_spent_paise: Option<i64>, dates_allowance_paise: Option<i64>, moved_to_savings_paise: i64, planned_move_paise: i64, goals: Vec<GoalStep>, good_weeks: i64, weeks: i64, top: Vec<CategoryAmount /* top 5 */>, sentences: Vec<String>, previous: Option<Date>, next: Option<Date> }`; `GoalStep { name: String, added_paise: i64, saved_paise: i64, target_paise: i64 }`.
- `pub fn sentences(r: &MonthReview) -> Vec<String>`, good news first: within allowance → `"You spent ₹X of your ₹Y: ₹Z to spare."`; over → `"You spent ₹X, ₹Z over your ₹Y; the new allowance started on {d Mon}."`; moved ≥ planned → `"₹X went to savings, all of the plan."`, else `"₹X of ₹Y went to savings; the rest is in this period's move."`; weeks → `"{g} good weeks of {w}."` (left out when `weeks == 0`).
- Web `/me/review`: the figures as a bordered table (Geist Mono amounts), the sentences above, previous/next period pills.

- [ ] **Step 1: Write failing tests:** `review_tests.rs`: `within_allowance_leads_with_spare` (spent 4_00_000 of 5_39_700 → first sentence `"You spent ₹4,000 of your ₹5,397: ₹1,397 to spare."`), `over_says_when_it_starts_again`, `short_move_says_where_the_rest_is`, `no_weeks_no_week_sentence`. API: `last_finished_period_by_default` (seed income on the 30th of two months, spend in the first period → its `spent_paise` equals the engine's `spending.spent_paise` for that period as at its last day), `not_a_period_start_is_422`, `future_period_is_404`, `partner_sees_their_own`, `review_writes_nothing` (row counts of every table unchanged).
- [ ] **Step 2: Run** `cargo test review` → FAIL. Implement. Run → PASS.
- [ ] **Step 3: Web test** `Review.test.tsx`: the sentences render verbatim; Next is absent on the latest finished period. Implement; web test, typecheck, lint clean.
- [ ] **Step 4: Check** on the production copy: November's period reads sensibly next to the Transactions page (counts only into `STAGE5_NOTES.md`). `check.sh` and `next:e2e` green.
- [ ] **Step 5: Commit** `next: Month review of the last pay period`.

### Task 7: Count server errors per route

**Files:**
- Create: `next/src/http/server_errors.rs`, `next/tests/api/server_errors.rs`
- Modify: `next/src/http/mod.rs` (one layer), `next/tests/api/main.rs`, `next/CUTOVER.md` (tick "a `server_errors` writer")

**Interfaces:**
- `pub async fn count(db: &SqlitePool, day: &str, route: &str, status: u16)`: `INSERT … ON CONFLICT (day, route, status) DO UPDATE SET count = count + 1`. Port of the old `src/server_errors.rs`.
- A middleware after routing: a response with status ≥ 500 counts under `MatchedPath` (the template; unmatched → `"fallback"`), day = `state.today()`. Never the real path, never a body. A failure to count is logged and ignored (the response is not changed).

- [ ] **Step 1: Write failing tests:** `a_500_is_counted_by_template` (a test-only route `/api/test/boom/{id}` answering 500, called twice with different ids → one row `route = "/api/test/boom/{id}"`, `count = 2`); `a_404_is_not_counted`; `errors_route_reports_it` (`GET /api/internal/errors` with the backup token lists the row).
- [ ] **Step 2: Run** `cargo test server_errors` → FAIL. Implement; `cargo sqlx prepare`. Run → PASS; `check.sh` green.
- [ ] **Step 3: Commit** `next: count 5xx per route template per day`.

### Task 8: The owner's daily backup job (launchd)

**Files:**
- Create: `next/scripts/backup-job/{joy-backup.sh,dev.joy.backup.plist.in,install.sh,backup_job_test.sh}`
- Modify: `docs/backups.md` (a "Daily on your Mac" section), `next/CUTOVER.md` (owner step)

**Interfaces:**
- `joy-backup.sh`: reads the token with `security find-generic-password -s joy-backup -w`; runs `next/scripts/pull-backup.sh "$DEST"` (default `~/joy-backups`, outside `~/Documents` so launchd needs no Full Disk Access); appends `"<ISO time> ok|failed: <reason>"` to `~/Library/Logs/joy-backup.log`; exit 1 on any failure; leaves no `.part` file.
- `dev.joy.backup.plist.in`: `Label dev.joy.backup`, `ProgramArguments [/bin/bash, <repo>/next/scripts/backup-job/joy-backup.sh]`, `StartCalendarInterval {Hour 10, Minute 30}`, `RunAtLoad false`, stdout/stderr to the log. launchd runs a missed calendar run on wake.
- `install.sh [--dest DIR] [--uninstall]`: fills `<repo>` and the destination, writes `~/Library/LaunchAgents/dev.joy.backup.plist`, `plutil -lint`, `launchctl bootout` (ignore absent) then `launchctl bootstrap gui/$(id -u)`; refuses if the keychain item is missing, printing the exact `security add-generic-password -s joy-backup -a joy -w` command for the owner to run. It never reads or prints the token.

- [ ] **Step 1: Write the failing test** `backup_job_test.sh` (fakes `security`, `curl`, `sqlite3`, `launchctl` on `PATH`; a temp `HOME`): `install` without the keychain item exits 1 and prints the add command; with it, writes a plist that passes `plutil -lint` and names the temp repo path; `joy-backup.sh` with `curl` failing exits 1, logs one `failed:` line, leaves no `.part`; with everything succeeding logs `ok`; `--uninstall` removes the plist and calls `bootout`.
- [ ] **Step 2: Run** `bash next/scripts/backup-job/backup_job_test.sh` → FAIL. Implement. Run → PASS. Add it to `next/scripts/check.sh` (macOS only: skipped when `plutil` is absent, so CI on Linux stays green).
- [ ] **Step 3: Commit** `next: daily backup job for the owner's Mac (launchd)`.
- Owner steps (not run by the implementer): set `BACKUP_RUN_TOKEN` as a Fly secret if not set; add the keychain item; run `bash next/scripts/backup-job/install.sh`; next morning check `~/joy-backups/db/` and the log.

### Task 9: Today's Stage 4 parts: the treat jar and the People nudge

Starts after Task 1 and Stage 4 Tasks 4–6 (treat jar in the engine, treats routes, People) are merged.

**Files:**
- Modify: `next/src/http/today.rs`, `next/tests/api/today.rs`, `next/src/rules/today_tests.rs`

**Interfaces:**
- Consumes: `plan.treat_jar.unlocked_paise` (Stage 4 Task 4), `rules::people::people_out(...) -> PeopleOut { nudge: Option<PeopleNudge>, counts: PeopleCounts { catch_ups_due, .. } }` (Stage 4 Task 6). Use the names as merged; if they differ, the merged code wins and this task's tests follow it.
- `TodayOut.treat_jar_paise = Some(unlocked)` once the person has a jar (`treat_since` set), else `None`; `people_nudge = nudge.text`; `LifeIn.jar_unlocked_paise` / `catch_ups_due` filled the same way.

- [ ] **Step 1: Write failing API tests:** `today_shows_the_jar_once_it_exists` (no jar → `null`; a jar with ₹750 unlocked → `75_000` and the line contains `"treat jar ₹750"`); `today_carries_the_first_people_nudge` (Friend A overdue → `people_nudge == "Friend A is due a catch-up"`, line ends `"and one friend is due a call."`); `partner_today_is_their_own` extended to jar and people.
- [ ] **Step 2: Run** → FAIL. Implement. Run → PASS; `check.sh`, `next:e2e` green (Task 2's page already renders both when set).
- [ ] **Step 3: Commit** `next: Today shows the treat jar and the People nudge`.

### Task 10: Tone pass over Today, Money and Me

**Files:**
- Create: `next/web/src/tone.test.ts`, `next/src/rules/tone_tests.rs`
- Modify: only strings found by the tests and the read-through, plus the Stage 3 carry: the pause step that refills the EMI hold says why it shows less than the share (`rules/money/wants*.rs` copy only)

**Interfaces:**
- `tone.test.ts`: renders Today, Money Overview/Accounts/Budget, Month review with `testData` fixtures in their worst states (a gap, an overspend, a dip with no refill) and asserts no text node matches `/\bbehind\b/i`, and every node matching `/\bshort\b|\bover\b/` also matches `/by |starts again|tap to see|give .* a date|goes back/`.
- `tone_tests.rs`: the same rule over `pots::month_line`, `today::alerts`, `review::sentences` across their test inputs.

- [ ] **Step 1: Write the two tests** → run → note failures (FAIL expected if any copy breaks the rule).
- [ ] **Step 2: Fix** each failing string (copy only, no figures); read through every new Stage 5 screen at 375 px on the production copy.
- [ ] **Step 3: Run** `check.sh` → green. **Commit** `next: tone pass (what's fine first, when a shortfall ends)`.

### Task 11: Dependencies current, `cargo audit` clean (alone)

**Files:**
- Modify: `next/Cargo.toml`, `next/Cargo.lock`, `next/compare/Cargo.lock`, `next/web/package.json`, `next/web/bun.lock`, `next/mcp/package.json`, `next/mcp/bun.lock`, `.github/workflows/ci.yml` (an `audit` step for `next/Cargo.lock`: `cargo install cargo-audit --locked && cargo audit --file next/Cargo.lock`), `next/.sqlx/` if a sqlx bump changes it

- [ ] **Step 1:** `cargo audit --file next/Cargo.lock` and `bun audit` in `next/web`, `next/mcp`; record the findings (counts) in `STAGE5_NOTES.md`.
- [ ] **Step 2:** `cargo update` in `next/` and `next/compare/`; raise major versions where `cargo outdated` shows one, one crate per commit when it needs code changes; keep `sqlx` at the CLI's 0.9.x unless both move together. `bun update --latest` in `next/web` and `next/mcp` (React, Router, TanStack, Tailwind, lucide, ESLint, TypeScript), one commit per package needing code changes.
- [ ] **Step 3: Run** `bash next/scripts/check.sh`, `bun run next:e2e`, `bun run next:image-smoke`, the checker at baseline; `cargo audit --file next/Cargo.lock` → 0 vulnerabilities (an unfixable advisory is ignored only with a reason line in `next/audit.toml`).
- [ ] **Step 4: Commit** `next: dependencies current; cargo audit in CI for next`.

### Task 12: Docs for the new app and the after numbers (alone, last)

**Files:**
- Modify: `CLAUDE.md` (rewritten for `next/`: layout `next/src/{rules,db,http,jar,import}`, `next/web`, `next/mcp`; the rules that hold, with their new paths; checks = `bash next/scripts/check.sh && bun run next:e2e`; release = the current next lines; the old app reduced to the rollback paragraph), `docs/design.md` (paths), `docs/notifications.md` (next's push, or "not sent yet" if Stage 4 Task 8 has not merged), `docs/backups.md`, `next/CUTOVER.md` (ticks), `next/mcp/README.md` (Today and review are not token routes)
- Create: `next/STAGE5_NOTES.md` (Before from Task 0; After; rulings made while building; counts only)

- [ ] **Step 1:** Run `stage5-metrics.sh` on `next/` against the production copy → "After": lines, routes, Today's endpoints (expect 2: `/api/dashboard/summary`, `/api/today`), bundle bytes, Today p50/p95 server time. Table Before/After in `STAGE5_NOTES.md`.
- [ ] **Step 2:** Rewrite the docs. Check every path named in `CLAUDE.md` exists (`grep -o '`[^`]*/[^`]*`' CLAUDE.md` → `test -e` each, a one-off).
- [ ] **Step 3:** `check.sh` green. **Commit** `docs: CLAUDE.md and docs/ describe next/; Stage 5 before and after`.

---

## Not planned here (and why)

- `POST /api/import` and the PENDING tables (`analyses`, `dismissed_recurring`, `card_events`, `card_running_state`: bill suggestions, the card running total): the owner does not use import; recovery is the daily copy and volume snapshots (CUTOVER "Deferred"). Owner decision below.
- Account edit/delete under Me (STAGE2_NOTES): it touches accounts, which Track A is rewriting; belongs after the account-kind enum.
- Stage 3 carries that are cosmetic or accepted (tap rest before credit, 5 Dec moves-list dating, pause month-end drift, stranger's credit label): no change; the EMI-hold copy is in Task 10.
- Moving `next/` to the repo root: after the 30-day rollback window (CLAUDE.md), not in this stage.
- Scope decisions for `/api/treats`, `/api/people`, `/api/health`, `/api/push`: the Stage 4 tracks make them when they add the routes (the token test forces it); this plan assumes all four are denied, like `/api/week`.

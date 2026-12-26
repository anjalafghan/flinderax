# Rebuild, Stage 1: Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A new joy app in `next/` that you can sign into with your existing login, holding an imported copy of the production data, with the Date Jar fully working and bank texts landing as transactions, while the old app stays live and untouched.

**Architecture:** A standalone Rust crate (`next/`, its own `Cargo.lock`, migrations and `.sqlx/`) plus a Bun/React SPA (`next/web/`). The code is split into pure rules (`src/rules/`), SQL (`src/db/`), HTTP (`src/http/`) and the ported Date Jar (`src/jar/`). An `import` subcommand copies the old database into a fresh one. Money features beyond the raw ledger come in Stages 2 to 4.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9 (SQLite), tokio, time, rusty_paseto (v4 local), argon2, ts-rs; Bun, React 19, React Router 7, TanStack Query 5, Tailwind 4, shadcn/ui; Playwright.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md` ("How the rebuild is done", Stage 1).

**Later plans** (written after the stage before them lands): Stage 2, one money engine, the checker and earmarks; Stage 3, wants envelopes and afford; Stage 4, the weekly check, treats, people and health; Stage 5, Today, navigation, freshness, MCP and cutover.

## Global Constraints

- Money is integer paise everywhere; rupees typed into a form become paise only through `validate::paise_from_text` (ported verbatim). No floats for money.
- Every new timestamp column is `TEXT` holding an RFC 3339 UTC instant ending in `Z` (`strftime('%Y-%m-%dT%H:%M:%SZ','now')` as the default). Calendar days stay `'YYYY-MM-DD'`. The Date Jar's existing unix-second integer columns stay as they are.
- Pure modules (`src/rules/`, `src/jar/picker.rs`, `src/jar/taste.rs`) do no IO and take `today` as a parameter.
- No source file over ~600 lines, except files ported verbatim from the old Date Jar (split those only in later stages).
- Logs record route templates, never real paths.
- A slip sealed as a surprise answers **404** to the partner it is for, through `visible_list` / `visible_get` / `unsealed` only (the kept-sealed 403 exception in `history::open_row` is ported as is).
- Sessions: the `joy_session` cookie (HttpOnly, SameSite=Strict, 30 days), `X-Joy: 1` on unsafe cookie requests, bearer tokens still accepted; tokens are PASETO v4 local with claims `sub`, `role`, `tv`, `exp` (RFC 3339), keyed by `PASETO_KEY`.
- Signed links use `DATES_URL_KEY` with the same derivation as the old app (falls back to the key derived from `PASETO_KEY`).
- Every authenticated POST honours `Idempotency-Key` as `src/idempotency.rs` does today.
- `GET /api/export` covers every user table, or the table is on a deny list in the lifecycle test.
- The old app (`/src`, `/web`, `/migrations`, root `Cargo.toml`) is not modified in this stage.
- Look and feel: `docs/design.md`; tokens from `web/src/index.css`; self-hosted fonts.

## Review Focus

1. **A login made by the old app must work in the new one:** a cookie issued before cutover keeps you signed in. Tested in Task 3 (`old_token_still_verifies`).
2. **Running the importer twice gives the same database:** the owner will re-import before cutover. Tested in Task 4 (`import_is_repeatable`).
3. **Old `CURRENT_TIMESTAMP` text is UTC and must not be read as local time:** `2026-12-09 04:34:25` becomes `2026-12-09T04:34:25Z`, not 04:34 IST. Tested in Task 4 (`old_timestamps_become_utc`).
4. **A surprise slip stays hidden from its partner after import:** a 404, not a 403 or a leak in a list. Tested in Task 5 (ported `sealed_*` tests, plus `imported_surprise_stays_sealed`).
5. **A bank text that arrives twice (SMS and paste) is stored once,** and an unreadable one is kept in the inbox. Tested in Task 6 (`same_alert_twice_is_one_row`, `unreadable_text_is_kept`).

---

## File Structure

```
next/
  Cargo.toml                 crate `joy-next`, bin `joy`
  migrations/20270101000000_baseline.sql
  src/main.rs                CLI: `serve` (default) and `import --from <old.db> --to <new.db>`
  src/lib.rs
  src/config.rs              env: the old names unchanged (DATABASE_URL, PASETO_KEY, DATES_URL_KEY, STATIC_DIR, PORT, JOY_PHOTOS_DIR, PUBLIC_URL, SIGNUP_CODE, JOY_UTC_OFFSET_MINUTES, and the Jar's PERSON_*/HOME_*/OFFICE* settings)
  src/state.rs               AppState { db, paseto_key, url_key, ... }
  src/time.rs                now_utc(), today_local(offset), to_rfc3339(), parse_old_sqlite_ts()
  src/validate.rs            ported verbatim from /src/validate.rs
  src/http/mod.rs            router, static SPA fallback, /healthz, /api/{*rest} 404
  src/http/error.rs          AppError (ported from handlers/common.rs) + helpers
  src/http/auth.rs           login, register, logout, session cookie, middleware
  src/http/idempotency.rs    ported from /src/idempotency.rs
  src/http/headers.rs        ported CSP and security headers (new inline-script hash)
  src/http/ingest.rs         /api/ingest/* and /api/hook/ingest
  src/http/export.rs
  src/db/users.rs  src/db/ledger.rs  src/db/ingest.rs
  src/rules/alerts.rs        ported bank-text parser (from /src/alerts.rs) with its fixtures
  src/rules/statement.rs     ported statement parser (from /src/statement.rs)
  src/rules/merchant.rs      ported categoriser (planner/merchant.rs + merchant_seed.rs)
  src/import/mod.rs          the importer
  src/import/tables.rs       one `TableMap` per kept table
  src/jar/                   ported /src/joy minus savings, wants, vetoes, Dates goals
  tests/api/main.rs + common.rs + auth.rs + import.rs + jar.rs + ingest.rs + lifecycle.rs
  web/                       ported build setup, ui kit, session, auth page, Date Jar; placeholders for Today, Money, Me
  scripts/dev-prod.sh        import local-data/joy.db into local-data/next.db and serve on :3300
```

---

### Task 1: Skeleton crate, health check, test harness

**Files:**
- Create: `next/Cargo.toml`, `next/src/{main,lib,config,state,time}.rs`, `next/src/http/{mod,error}.rs`, `next/tests/api/{main,common}.rs`, `next/.gitignore`, `next/scripts/check.sh`
- Modify: root `.gitignore` (add `next/target/`), root `package.json` scripts (`next:check`, `next:dev`)

**Interfaces:**
- Produces: `joy_next::http::build_router(state: AppState) -> axum::Router`; `joy_next::state::AppState::for_tests(db: SqlitePool) -> AppState`; `joy_next::time::{now_utc() -> OffsetDateTime, today_local(offset_minutes: i64) -> Date, to_rfc3339(OffsetDateTime) -> String}`; `http::error::{AppError, bad_request, unprocessable, not_found, internal}` with the same signatures and JSON error body as `/src/handlers/common.rs`; `tests/api/common.rs::{app() -> TestApp, TestApp::get/post(path, body)}`.

- [ ] **Step 1: Write failing tests** in `next/tests/api/main.rs` (module `health`): `healthz_answers_200_after_select_1`, and `unknown_api_path_is_json_404` (`GET /api/nope` → 404 with body `{"error": …, "code": "not_found"}` as the old `api_not_found`).
- [ ] **Step 2: Run** `cd next && cargo test --test api` → fails to compile (no crate).
- [ ] **Step 3: Implement** the crate. Copy the release and dev profiles from the root `Cargo.toml`. `main.rs` parses `serve` | `import`. Migrations run at startup with `sqlx::migrate!()`. Copy the root test-database pattern: a migrated template copied per test (port `test_support`).
- [ ] **Step 4: Run** `cargo test --test api` → PASS; `cargo clippy --all-targets -- -D warnings` → clean.
- [ ] **Step 5: `scripts/check.sh`** runs, in `next/`: `cargo test --all-targets`, `cargo clippy --all-targets -- -D warnings`, `bun run --cwd web typecheck`, `bun run --cwd web lint`, `bun run --cwd web test` (the web steps skip until Task 7 adds `web/`).
- [ ] **Step 6: Commit** `next: skeleton crate, health check, test harness`.

### Task 2: Baseline schema

**Files:**
- Create: `next/migrations/20270101000000_baseline.sql`, `next/tests/api/schema.rs`

**Interfaces:**
- Produces the tables later tasks write to. Kept with their old names and columns (so ported Jar SQL runs unchanged): `users`, `couples`, `couple_invites`, `api_tokens`, `audit_log`, `push_subscriptions`, `idempotency_keys`, `server_errors`, `ingest_keys`, and every `joy_*` table except `joy_savings`, `joy_wants`, `joy_vetoes`, plus `joy_history.from_savings` dropped. The ledger tables `accounts`, `cards`, `transactions`, `merchant_rules`, `unrecognized_alerts`, `statement_imports`, `statement_profiles`, `balance_snapshots` are cleaned as below.

- [ ] **Step 1: Write failing tests** in `tests/api/schema.rs`:
  - `every_timestamp_column_defaults_to_utc_z`: insert a `users` row and a `transactions` row with defaults; assert `created_at` matches `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`.
  - `removed_tables_do_not_exist`: `joy_savings`, `joy_wants`, `joy_vetoes`, `goal_items`, `goal_milestones` are absent from `sqlite_master`.
  - `accounts_carry_balance_freshness`: `accounts` has `balance_as_of TEXT` (UTC instant, nullable) and `balance_source TEXT CHECK (balance_source IN ('bank_text','statement','typed','estimate'))`.
- [ ] **Step 2: Run** → FAIL (no migration).
- [ ] **Step 3: Write the migration.** Start from the production copy: `sqlite3 local-data/joy.db .schema`. Copy kept tables, then:
  - change every `DATETIME … DEFAULT CURRENT_TIMESTAMP` to `TEXT … DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))`;
  - on `accounts`, replace `updated_at` / `balance_set_on` with `balance_as_of` and `balance_source`;
  - keep `balance_history` and its triggers;
  - keep every index and CHECK.
- [ ] **Step 4: Run** → PASS. Then generate `.sqlx/`: `DATABASE_URL=sqlite:///tmp/next-prep.db?mode=rwc cargo sqlx database setup` (sqlx-cli 0.9.1).
- [ ] **Step 5: Commit** `next: baseline schema`.

### Task 3: Sign-in, sessions, idempotency, headers

**Files:**
- Create: `next/src/http/{auth,idempotency,headers}.rs`, `next/src/db/users.rs`, `next/tests/api/auth.rs`
- Port from: `/src/handlers/common.rs:163-400`, `/src/app.rs:287-440`, `/src/idempotency.rs`, `/src/headers.rs`, `/src/ratelimit.rs`

**Interfaces:**
- Produces: `http::auth::protected(state: &AppState, router: Router) -> Router` (adds the auth middleware; puts `Extension<(user_id, role)>` in the request, the same as the old `User`); `http::auth::mint(user_id, role, tv, exp, key) -> Result<String, AppError>`.
- Routes: `POST /api/register`, `POST /api/login`, `POST /api/logout`, `GET /api/me`. Same paths and bodies as the old app; check `web/src/services/api.ts` for the exact ones.

- [ ] **Step 1: Write failing tests:**
  - `old_token_still_verifies`. Mint a token with the **old crate's** `get_paseto_token` under a fixed test key, store the token string as a fixture (`tests/fixtures/old_token.txt`, generated once by a throwaway test in the old crate, then left there), and assert the new middleware accepts it as user `u1`, role `user`, version 0.
  - `cookie_login_sets_joy_session`. `Set-Cookie` holds `joy_session=`, `HttpOnly`, `SameSite=Strict`, `Max-Age=2592000`.
  - `unsafe_cookie_request_without_x_joy_is_403`.
  - `bumped_token_version_signs_out`.
  - `idempotent_post_replays_success` (two POSTs with the same `Idempotency-Key` return the same body; the handler runs once).
  - `request_still_running_answers_409`.
  - `login_is_rate_limited` (as the old limits).
  - `csp_header_present_with_index_hash`.
- [ ] **Step 2: Run** `cargo test --test api auth` → FAIL.
- [ ] **Step 3: Port** the code, behaviour unchanged. Tokens renew on the old schedule (`renewal`). Leave scoped API tokens and their audit to Stage 5 (MCP): this stage rejects `api_tokens` bearer tokens with 401 and a clear message.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `next: sign-in, sessions, idempotency, security headers`.

### Task 4: The importer

**Files:**
- Create: `next/src/import/{mod,tables}.rs`, `next/tests/api/import.rs`, `next/tests/fixtures/old_small.sql` (a few rows per kept table, written by hand from the old schema)
- Modify: `next/src/main.rs` (wire `import`)

**Interfaces:**
- Produces: `import::run(from: &Path, to: &Path, archive_dir: &Path) -> anyhow::Result<ImportReport>`; `ImportReport { tables: Vec<(String, u64 /*old*/, u64 /*new*/)>, archived: Vec<(String, u64)> }`, printed as an aligned table by the CLI.
- `time::parse_old_sqlite_ts(s: &str) -> Option<String>`: `'2026-12-09 04:34:25'` → `'2026-12-09T04:34:25Z'`; already-RFC-3339 input passes through; `None` for anything else.

- [ ] **Step 1: Write failing tests:**
  - `imports_every_kept_table`. Load `old_small.sql` into a temp db, run the import, and assert each kept table's new count equals its old count.
  - `old_timestamps_become_utc`. `transactions.created_at '2026-12-09 04:34:25'` → `'2026-12-09T04:34:25Z'`.
  - `account_freshness_from_latest_snapshot`. `balance_as_of` is the latest `balance_snapshots.created_at` for that account, as UTC. `balance_source` is that snapshot's `source` mapped `typed→typed`, `statement→statement`, else `estimate`; with no snapshot it is `updated_at` and `estimate`.
  - `removed_features_go_to_archive`. Rows in `education_plan`, `job_leads`, `joy_savings`, `joy_wants`, `joy_vetoes`, `goal_items`, `goal_milestones`, `couple_goals`, `couple_goal_contributions`, `life_profiles`, `life_choices`, `whatif_scenarios`, `reward_months`, `reward_claims`, `reward_settings`, `rewards`, `activity_log`, `tax_entries`, `planned_outflows`, `gifts`, `gift_seasons`, `checkins`, `joy_checkins` and any `discipline*` table each appear in `archive_dir/removed-<YYYYMMDD>.json` with the same row count.
  - `money_tables_wait_for_stage_2`. `commitments`, `goals`, `goal_contributions`, `goal_skips`, `income_sources`, `moves`, `card_*`, `pending_charges`, `auto_postings`, `bill_set_asides`, `settings`, `user_settings`, `people*`, `touches`, `followups`, `person_*`, `health_marks`, `diet_*` are copied verbatim into `archive_dir/pending-<YYYYMMDD>.json`. Later stages import them from the old database again; this file is only a record.
  - `import_is_repeatable`. Import twice into two fresh targets and assert every table's rows are identical (`SELECT * ORDER BY rowid`).
  - `refuses_non_empty_target`. The import errors when the target already has users.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement.** One `TableMap { old: &str, new: &str, columns: &[(&str /*old expr*/, &str /*new col*/)] }` per table, and one transaction for the whole import. Open the old database read-only (`?mode=ro`). Order the tables parent before child. Copy `joy_history` without `from_savings`. The archive JSON is `{table: [ {col: value} ]}`.
- [ ] **Step 4: Run** → PASS. Then run it for real: `cargo run -- import --from ../local-data/joy.db --to ../local-data/next.db --archive ../local-data/backups`. The report must show old = new for every kept table.
- [ ] **Step 5: Commit** `next: importer from the old database`.

### Task 5: Port the Date Jar (server)

**Files:**
- Create: `next/src/jar/**` (copied from `/src/joy/**`), `next/src/http/jar.rs` (routes from `/src/routes/dates.rs` and `/src/routes/joy.rs`), `next/src/rules/dates.rs` (`parse_ymd`, `fmt_ymd`, `month_key`, from `/src/planner/dates.rs`), `next/src/rules/joy_money.rs` (from `/src/planner/joy.rs`), `next/tests/api/jar.rs`
- Delete inside the copy: `jar/db/savings.rs`, `jar/db/vetoes.rs`, the Dates goal and savings endpoints, every `from_savings` use, the quiet-mark (wants) weighting in `picker.rs` (weights become uniform where a want weight was used)

**Interfaces:**
- Consumes: `http::error::*` (Task 1), `validate::{paise_from_text, plain_rupees}`, `rules::dates::*`, `http::auth::protected` (Task 3).
- Produces: `/api/dates/*`, `/api/public/dates/*` (envelopes, calendar, photos) and `/api/joy/{summary,partner,settle}`, with the same paths and JSON as the old app, minus the removed endpoints.

- [ ] **Step 1: Copy** `/src/joy` to `next/src/jar` and fix the imports (`crate::handlers::common` → `crate::http::error`, `crate::planner::dates` → `crate::rules::dates`). Copy the module tests with it.
- [ ] **Step 2: Run** `cargo test jar::` → the ported unit tests compile and pass, except those for removed features: delete those, and list each deleted test name in the commit message.
- [ ] **Step 3: Write failing API tests** in `tests/api/jar.rs`. Port the old Dates API tests (`/tests/api/` Dates modules) as they are, then add:
  - `imported_surprise_stays_sealed`. Import a fixture with a sealed surprise; the partner gets 404 on the slip, it is absent from `/api/dates/jar`, and the creator sees it.
  - `old_signed_photo_link_still_opens`. A link signed by the old crate's signer (fixture string) returns the photo.
  - `draw_never_offers_archived_or_sealed`.
  - `removed_endpoints_are_404` (the savings, wants and vetoes paths).
- [ ] **Step 4: Run** → PASS (`cargo test --test api jar`).
- [ ] **Step 5: Regenerate** `.sqlx/` and run clippy, both clean.
- [ ] **Step 6: Commit** `next: port the Date Jar server (without savings, quiet marks, vetoes)`.

### Task 6: Bank texts and statements into the ledger

**Files:**
- Create: `next/src/rules/{alerts,statement,merchant}.rs` (ported with their fixtures), `next/src/db/{ledger,ingest}.rs`, `next/src/http/ingest.rs`, `next/tests/api/ingest.rs`
- Port from: `/src/alerts.rs`, `/src/statement.rs`, `/src/planner/merchant.rs`, `/src/planner/merchant_seed.rs`, `/src/merchant_rules.rs`, and the parsing, dedupe and balance parts of `/src/handlers/ingest/{mod,statement}.rs`. Do **not** port transfer matching, moves, auto-posting or spread (Stage 2).

**Interfaces:**
- Produces: `POST /api/hook/ingest` (same auth as now: the per-user `ingest_keys` hash), `POST /api/ingest/text`, `POST /api/ingest/statement`, `GET /api/ingest/unrecognized`, `POST /api/ingest/unrecognized/{id}/dismiss`, `PATCH /api/transactions/{id}` (category), `GET /api/transactions?from&to&account`.
- `db::ledger::set_balance(db, account_id, paise, as_of: &str /*RFC 3339*/, source: BalanceSource) -> sqlx::Result<bool>`: it writes only when `as_of` is newer than the stored `balance_as_of`, and returns whether it wrote.

- [ ] **Step 1: Copy** the parser modules and their fixture tests; run `cargo test rules::` → PASS before any other change.
- [ ] **Step 2: Write failing API tests:**
  - `same_alert_twice_is_one_row`: the same text through hook and paste is one transaction.
  - `avl_bal_text_sets_balance_and_freshness`: the balance equals the text's Avl Bal, `balance_source = 'bank_text'`, and `balance_as_of` is the text's time, or the receipt time when the text has none.
  - `amount_only_text_moves_estimate`: the balance moves by the amount, `balance_source = 'estimate'`, and `balance_as_of` is unchanged.
  - `older_text_never_overwrites_newer_balance`.
  - `unreadable_text_is_kept`: it lands in `unrecognized_alerts`, with a 30-day expiry as now.
  - `statement_import_adds_rows_and_balance`.
  - `merchant_rule_categorises`.
  - `hook_with_wrong_key_is_401`.
- [ ] **Step 3: Implement** the handlers on `db::ingest` and `db::ledger`. Keep the old dedupe key logic byte for byte.
- [ ] **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `next: bank texts and statements into the ledger`.

### Task 7: Web app: shell, sign-in, Date Jar

**Files:**
- Create: `next/web/` (copy `web/{package.json,build.ts,bunfig.toml,tsconfig.json,eslint.config.js,components.json,index.html,head-extras.ts,split-static.sh,public/}` and `web/src/{index.css,fonts,theme,components/ui,session.ts,offline.ts,services/{errors,renew}.ts,utils/{motion,money,storage}.ts,joy/**}`)
- Create: `next/web/src/App.tsx`, `next/web/src/layout/Nav.tsx`, `next/web/src/pages/{Auth,Today,Money,Me}.tsx` (Today, Money and Me are placeholders that say "Coming in the new joy")
- Create: `next/tests/api/route_contract.rs` (ported: every `/api/...` path in `next/web/src` reaches a route)

**Interfaces:**
- Consumes: the routes from Tasks 3, 5 and 6.
- Nav: four places in this order, **Today** `/`, **Money** `/money`, **Us** `/joy` (the Jar's own sub-tabs: Jar, Slips, Kept, Museum, Calendar, Regulars, Middle), **Me** `/me`. Use the inverted pill for the current place, per `docs/design.md`.

- [ ] **Step 1: Copy** the files. In the copied `web/src/joy`, remove the savings, wants-marks and vetoes UI, and replace imports of removed shared modules (`@/components/layout/Header`, `@/services/types`) with the new `Nav` and with `generated.ts` types.
- [ ] **Step 2: Run** `bun install && bun run typecheck && bun run lint && bun test` in `next/web` → the ported jar tests pass. Delete the tests for removed UI and list them in the commit.
- [ ] **Step 3: Write a failing** `route_contract` test → FAIL until the paths match. Fix the paths → PASS.
- [ ] **Step 4: Recompute** the inline theme-script hash and update `http/headers.rs`. `csp_header_present_with_index_hash` (Task 3) must pass against the new `index.html`.
- [ ] **Step 5: Commit** `next: web shell, sign-in and the Date Jar`.

### Task 8: Run it on the production copy, end to end

**Files:**
- Create: `next/scripts/dev-prod.sh`, `next/e2e/{playwright.config.ts,jar.spec.ts,signin.spec.ts}`
- Modify: root `package.json` (`next:dev` runs `next/scripts/dev-prod.sh`, `next:e2e`)

**Interfaces:**
- `dev-prod.sh`: deletes `local-data/next.db*`, runs the import from `local-data/joy.db`, builds `next/web`, and serves on `:3300` with `DATABASE_URL=sqlite://local-data/next.db`, `STATIC_DIR=next/web/dist` and `JOY_PHOTOS_DIR=local-data/photos`.

- [ ] **Step 1: Write the e2e tests** (each test gets its own client address, as in the old e2e):
  - `signin.spec`: sign up, sign out, sign in; the nav shows Today, Money, Us and Me.
  - `jar.spec`: add a slip, draw it, keep it, rate it, and it shows in Kept. A surprise made by user A is invisible to user B.
- [ ] **Step 2: Run** `bun run next:e2e` → PASS.
- [ ] **Step 3: Run** `bun run next:dev`. Sign in on the production copy as the owner (`local-pass-123`) and check that the Jar, Kept, Museum and photos match the old app at `:3200` for the same slips. Record any difference in `next/STAGE1_NOTES.md`; each one is either fixed or explained.
- [ ] **Step 4: Run** `next/scripts/check.sh` → all clean. Also run the old app's checks from `CLAUDE.md` → still clean, since the old app is untouched.
- [ ] **Step 5: Commit** `next: production-copy dev server and e2e`.

---

## Done when

- The owner can run `bun run next:dev`, sign in with their real (copied) login, and use the whole Date Jar on their real data, with bank texts and statements landing.
- The import report shows old = new for every kept table. The archive files hold every row of removed and pending tables.
- `next/scripts/check.sh` and `bun run next:e2e` are clean, and the old app's checks are unchanged and clean.

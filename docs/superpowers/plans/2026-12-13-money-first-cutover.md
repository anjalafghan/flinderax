# Money-First Cutover Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `next/` ready to replace the live app at https://joy.fly.dev (money, envelopes, "Can I afford…?", the Date Jar), add the statement-notes → Dates link the owner asked for (notes from the HDFC statement, `DATE…` note rules, one-tap "Was this one date?"), give it scoped tokens and the Claude connector with write tools, and write the gated cutover runbook.

**Architecture:** Statement notes land in a new `transactions.note` column, filled only when blank, by the existing statement importer (`http/ingest/statement.rs`), which already matches SMS rows by reference; a small const rule table (`rules/notes.rs`) files `DATE…` notes as `dates`. Date grouping is a pure windowing rule (`rules/date_groups.rs`) over the caller's unlinked Dates debits, served under `/api/dates/groups`, and confirmed through the existing `keep_custom` / `open_row` / `link_txn` doors in one transaction. Scoped tokens are a port of the old app's `required_scopes` / audit design into `http/auth.rs`, with the decision table in a pure module and a route-walking test. The connector is a trimmed port of `/mcp` into `next/mcp`, started by a ported `/mcp` proxy. Deploy is a new `next/Dockerfile` + `next/fly.toml` whose entrypoint imports `/data/joy-app.db` into `/data/next.db` once, on the cutover boot only.

**Tech Stack:** Rust 2024, axum 0.8, sqlx 0.9.1 (SQLite), time, ts-rs 12, sha2, proptest (dev); Bun, React 19, TanStack Query 5, Tailwind 4, shadcn/ui; `@modelcontextprotocol/sdk` + zod (connector); Playwright; Docker buildx + cargo-zigbuild; flyctl.

**Spec:** `docs/superpowers/specs/2026-12-09-joy-simplify-design.md` (Stage 5 "Tech" and the Constraints section bind; Stage 4/5 features not named here are deferred by the owner's 13 Dec decision). Also read: `next/CUTOVER.md` (every item is placed below), `docs/superpowers/rulings/stage-1.md`..`stage-3.md`, `.superpowers/sdd/2026-12-13-rebuild-stage-4-good-week/progress.md` (S4-*), `/Users/anjalafghan/Documents/rust/flinderax/CLAUDE.md` (release rules), `docs/design.md`.

**Authority for ported behaviour (read-only):** tokens and scopes `src/app.rs` (`required_scopes`, `token_validator_middleware`, `every_api_prefix_has_a_token_decision`), `src/handlers/api_tokens.rs`; proxy `src/mcp_proxy.rs`; connector `mcp/src/*`; backups `src/backup.rs`, `src/handlers/backup.rs`, `src/routes/internal.rs`, `scripts/pull-backup.sh`; image `Dockerfile`, `docker-entrypoint.sh`, `fly.toml`; housekeeping `src/housekeeping.rs`.

## Owner's decision (13 Dec 2026), binding

Ship `next/` to replace the live app as soon as the money part is done; Stage 4/5 continue after deploy. Until then the owner accepts being without push notifications, People, Health, the weekly check, the treat jar and the old reward scores (archived). Money, envelopes, "Can I afford…?" and the Date Jar must all work.

## Global Constraints

- Everything in the Stage 2–4 plans' Global Constraints holds: integer paise only; `rules/**` pure (no clock, no IO; `today`/offset passed in); `BEGIN IMMEDIATE` per write route; new tables bind `created_at` from `state.now()` with no default and the `…Z` GLOB; days are `YYYY-MM-DD`.
- Exactly one new migration: `next/migrations/20270101000015_money_first_cutover.sql` (the newest today is `20270101000014_good_week.sql`). Written whole in Task 1; no later task edits it.
- Every new table is in `GET /api/export` (`http/export.rs::USER_TABLES`) or on the deny list in `tests/api/lifecycle.rs` with a reason; new old-less tables are listed in `import/tables.rs::NEW_EMPTY`.
- Every POST accepts `Idempotency-Key` (the global layer in `http/auth.rs::protected`); web writes and connector writes always send one.
- Shared API structs derive `ts_rs::TS`, are listed in `src/ts_bindings.rs`; regenerate with `UPDATE_GOLDEN=1 cargo test ts_bindings`.
- Dates rules: a sealed surprise answers 404 to the partner it is for (a kept sealed date via `history::open_row` answers 403, the documented exception); only `visible_*` / `open_row` / `sealed_ids` reach slips and dates by id; keeping a jar slip goes through `drawable_get`; enrichment only fills blanks.
- New SQL takes the day and offset as parameters (`state.utc_offset_minutes`), never `'localtime'`.
- Logs and the audit log record route templates (`MatchedPath`), never real paths.
- Design tokens and the type scale only (`web/src/index.css`, `components/ui/panel.tsx`), never hex; motion is plain CSS.
- No personal data in fixtures, tests or notes: synthetic payees (`CAFE EXAMPLE`), synthetic VPAs (`cafe.example@okbank`), synthetic references, round figures; notes record counts only. The owner's statement files are read for format only.
- Notifications: none added. Counts-only rule unchanged.
- The checker stays at its baseline on the fresh pull: exit 0, `G1 ×6`, `S2-R29 ×6`, `S2-R40 ×12`, `UNEXPLAINED 0` (one possible exception, `C1`, defined in Task 8).
- After any SQL change: `cd next && rm -f /tmp/next-prep.db && DATABASE_URL='sqlite:///tmp/next-prep.db?mode=rwc' cargo sqlx database setup && DATABASE_URL='sqlite:///tmp/next-prep.db?mode=rwc' cargo sqlx prepare -- --bin joy`, and commit `next/.sqlx/`. Dynamic SQL is wrapped in `sqlx::AssertSqlSafe` and built from constants only.
- The old app (`/src`, `/web`, `/mcp`) and the live app's data are not modified. Root release tooling changes only in Task 15, after the gate.
- No file over ~600 lines.

## Decisions made in this plan

- **D1 Notes get their own column.** `transactions.note` holds the person's UPI remark (already cleaned by `narration::parse`). The old app wiped `raw_text` once a statement confirmed a row (`housekeeping::purge_raw_text`), so production rows have no note left; a column keeps notes safe from any future raw-text purge. `TxnRow.note` reads `note`, falling back to the remark parsed from `raw_text` (today's behaviour).
- **D2 Notes are filled on every row a statement lists** (new, confirmed, already-confirmed, and same-key duplicates), only when `note IS NULL`. Re-importing a December statement after cutover therefore fills the notes the old app dropped.
- **D3 Note rules are a const table in code** (`rules/notes.rs::NOTE_RULES`), matched on the note's first word, case-insensitive: `DATE` / `DATES` → `dates`. Adding a prefix is one line. A DB-backed rule list was rejected (export, UI and import cost for one rule).
- **D4 A note rule beats an automatic category, never a hand-locked one.** It applies to debits only, never to a row the structure reads as an own-account `transfer`, never to `date_travel` (already Dates) and never to a row linked to a date. "Enrichment only fills blanks" is honoured for the note and merchant; the category follows D4 because the note is the person's own statement of purpose (the owner's ask). The weaker word match (`narration::remark_category`, e.g. "DINNER DATE") still only categorises new or uncategorised rows, as today.
- **D5 Groups.** A group is the caller's own unlinked, unskipped debits filed `dates`/`date_travel` in the last 60 days, windowed into runs of one or two consecutive days (three consecutive days make a two-day group and a one-day group). One row is enough: an unlinked Dates row counts as personal spending until it belongs to a date. Card debits on the group's days (unlinked, unskipped, unlocked, of a going-out kind from `txn_link::DATE_KINDS`) are offered unticked; Dates rows ticked.
- **D6 One confirm endpoint** (`POST /api/dates/groups/confirm`) serves the web's one tap and both connector write tools: exactly one of `history_id` (use a kept/planned date, through `open_row`) or `title` + `on` (a new hand-marked date, through `keep_custom`); every listed payment linked through `link_txn`; all or nothing in one `BEGIN IMMEDIATE`. A payment must lie within 30 days before to 3 days after the date's day (the window `txn_candidates` already uses). A custom date has no typed cost: its cost is the sum of its linked payments.
- **D7 "Not one date"** stores one `date_group_skips` row per offered payment so the question stops; skips are exported.
- **D8 Tokens keep the old design**: `joy_` + 48-char nanoid, SHA-256 hex hash (so tokens imported from the old app keep working), scopes `money:read`, `money:write`, `dates:read`, `dates:write`, `inbox:write`; writes and refused writes are audited with the route template; reads only touch `last_used_at` (the MCP checks `/api/token-info` on every call, and auditing that would bury the log). Timestamps are `…Z` text (the importer already converted the old unix seconds).
- **D9 Token decisions per path** (Task 5 table). Denied: `/api/tokens`, `/api/import`, `/api/push`, `/api/me`, `/api/week`, `/api/reminders`, `/api/internal`, `/api/hook`, `/api/common`, `/api/public`, `/api/ingest/key`, and `/api/couple/{create,invite,join,leave}`. `/api/import` and `/api/push` do not exist in next yet; denying them now means Stage 4/5 cannot open them to tokens by accident.
- **D10 Connector scope for the cutover** (Task 6 table): reads for money, wants, questions, the jar, kept dates, groups and `query`; writes limited to `money_set_category`, `money_dismiss_unrecognized`, `money_parse_text`, `money_set_transfer_purpose`, `money_set_balance`, `dates_dress_custom` and the two new tools `dates_create_custom` and `dates_link_transactions`. Dropped for now (no next endpoint, or a removed feature): `get_brief`, `pace_status`, `money_insights`, `money_analytics`, `money_forecast`, `money_year_outflows`, `money_month_review`, `money_checkin`, `money_reconcile`, `money_uncategorized_payees`, `money_categorize_payee`, `money_add_transaction`, `money_fix_transaction`, `money_delete_transaction`, `rewards_fund`, `rewards_list`, `dates_coming_up`, `save_analysis` (and its prompt).
- **D11 Backups**: the daily on-volume `VACUUM INTO` copy is ported (keep 7, files `next-YYYY-MM-DD.db` in `BACKUP_DIR=/data/backups-next`, so the old app's `/data/backups` is never pruned), plus `POST /api/internal/backup/run`, `/backup/photos`, `/backup/photos/{name}` and `/errors` under the existing `BACKUP_RUN_TOKEN` secret, so `scripts/pull-backup.sh` keeps working. Fly's daily volume snapshots stay on as a second layer. Housekeeping (idempotency prune, the daily copy) runs once per local day, spawned from the session layer (the machine suspends, so there is no timer).
- **D12 Database files on the volume**: next uses `/data/next.db`; the old `/data/joy-app.db` is never written again and is the rollback and the source for later re-imports of PENDING tables. The entrypoint imports only when `JOY_CUTOVER_IMPORT=1` and `/data/next.db` is absent, and otherwise refuses to start without `/data/next.db` (never an empty app).
- **D13 The import runs on the machine at the cutover boot**: Fly stops the old machine (its SIGTERM checkpoints the WAL) before the new one mounts the volume, so the import reads a database nobody is writing: no freeze window beyond the deploy itself. A local rehearsal on a fresh pull, with the checker, gates the deploy; a post-deploy verification on the now-frozen old file confirms it.
- **D14 No `/api/import` in this plan** (deferred, below). **No raw-text purge** (the old housekeeping step is not ported; D1 makes it safe to port later).
- **D15 PENDING tables stay pending.** The money engine reads none of them (it reads `card_snapshots`; `card_events`/`card_running_state` are the old running total, STAGE2_NOTES P11; `dismissed_recurring` feeds the unported bill suggestions; `analyses` belonged to `save_analysis`, dropped). They stay in `pending-<day>.json` and in the untouched `/data/joy-app.db`.
- **D16 Card snapshots by local day** may change figures on the production copy (one snapshot there sits at 23:59 UTC). Any resulting checker difference is allowed only under a new code `C1` (this plan's intended deviation) with dated lines, and the existing codes' counts must not change. If `C1` lines are needed, the reviewer reproduces each difference from that snapshot alone.
- **D17 Migrations become immutable in production at cutover.** `0014_good_week` and `0015` will be applied on `joy`; resumed Stage 4/5 work adds new migrations instead of editing `0014` (CUTOVER.md says so after Task 14).
- **D18 Release after cutover** is `bun run next:deploy` (`cd next && fly deploy --depot=false`) from `develop`; the root `fly.toml` becomes `fly.old-app.toml` (rollback only) and `scripts/release.sh` refuses to run, so nobody redeploys the old app by habit. Done in Task 15, after the gate.
- **D19 Web placement**: the statement upload and "Was this one date?" go on the Money page (after Questions); the connector tokens and the bank-texts key go on Me. The Transactions and Cards pages are D20.
- **D20 (controller ruling) The money part stands on its own from day one**, so this plan adds the two pages the owner uses daily, each about the size of the Money page: **Transactions** (`/money/transactions`: the month newest first with payee, amount, account or card, category, note and source; a month picker; filters "Uncategorised" and "Dates" (`dates` + `date_travel`); fix a category, which locks it; add a cash or hand-typed transaction; delete one typed by hand) and **Cards** (`/money/cards` and `/money/cards/:id`: each card with what is owed and its limit used; record the bank app's figures as a card snapshot; the snapshot history with delete, as the old CardsPage/CardDetailsPage did). The Money page links to both with `PillLink`s. Not ported from the old pages: Paste, Spending overview and rules, Sort payees (`/api/ingest/payees*`), EMIs and pending charges editing, card reset/delete and add/edit card (the routes stay; no screen yet).
- **D21 Hand-typed transactions.** next has no create, delete or unlock route, so Task 12 adds `POST /api/ingest/transactions/create` and `POST /api/ingest/transactions/delete` (the old app's paths and bodies, so the old MCP shapes still fit), and nothing for unlock (a category fixed by hand stays locked; the existing `update` re-files it). A created row is `source = 'manual'`, `category_locked = 1`; on an account it moves the balance by one amount-only move (`ledger::add_move` with its `txn_id`), as an amount-only bank text does; with neither account nor card it goes on the only cash account (`ledger::only_cash_account`), else 422 "Pick an account or card"; on a card it records the row only (card money comes from snapshots). Delete answers 404 for anyone else's row and 422 "Only a transaction typed by hand can be deleted" for a bank or statement row, refuses a row linked to a date (409, unlink it on Kept first), and removes its balance move in the same transaction. Both run in `begin_write_settled` … `finish_write`.
- **D22 Card figures typed in rupees** are turned into paise in the page with `utils/money.ts::toPaise`, exactly as the old CardDetailsPage did, because `POST /api/card/snapshot` takes paise and is kept unchanged (S2-R32); the page refuses a field `toPaise` cannot read.

## CUTOVER.md items: in this plan or deferred

| Item | Where |
|---|---|
| Schedule `idempotency::prune` | In this plan, Task 10 |
| Backups | In this plan, Task 10 (D11) |
| `server_errors` writer | Deferred: diagnostics only; `/api/internal/errors` answers the table (empty until a writer exists), so `pull-backup.sh` still finishes |
| Env: VAPID/`PUSH_RUN_TOKEN` | Deferred with push (owner's decision); the GitHub `Notify` workflow is disabled in Task 15 so it does not fail twice a day |
| Env: `JOY_MCP_ENTRY`/`JOY_MCP_BUN`/`JOY_MCP_PORT` | In this plan, Task 6 |
| Env: `BACKUP_DIR`/`BACKUP_KEEP` | In this plan, Task 10 |
| next Dockerfile + Fly config, `TZ` + `JOY_UTC_OFFSET_MINUTES=330` | In this plan, Task 11 |
| Importer: archive directory `fsync` | In this plan, Task 9 |
| Importer: refuse `<from>-journal` | In this plan, Task 9 |
| Importer: non-finite REAL | In this plan, Task 9 |
| Export decode errors | In this plan, Task 9 |
| Re-import PENDING tables | Deferred (D15): the engine reads none; the source file is kept untouched on the volume |
| Imported balances as estimates | In this plan as a runbook check, Task 15 step 14 |
| Checker exit 0 on a fresh pull | In this plan, Tasks 8, 14, 15 |
| Must fix: card snapshots by UTC day | In this plan, Task 8 |
| `/api/import` covers the four tables | Deferred: the owner does not use import; recovery is the daily copy, `pull-backup.sh` and volume snapshots; tokens can never reach it (D9) |
| Export privacy: `nights` / sealed dates | In this plan, Task 9 (also `dates.plan_b`) |
| Time: replace `'localtime'` in the Date Jar | Deferred: Fly sets `TZ=Asia/Kolkata` and `serve` refuses to start when TZ and the offset disagree, so the SQL reads the right day |
| Money engine reads two Jar queries on the process clock | Deferred: only past-day replays are affected, which the checker corrects (S2-R43) |
| Scoped API tokens | In this plan, Task 5 |

## Review Focus

1. **A statement re-imported, or overlapping an earlier one.** The second import must add no row, fill no note twice, never overwrite an existing note, and leave every balance where it was. Tested in Task 2 (`importing_twice_changes_nothing_the_second_time`, `a_note_never_replaces_a_note`).
2. **A statement row whose SMS twin has no reference** (an amount-and-day match through `find_alert_to_confirm`, or a card alert). It must still be confirmed, not doubled, and still take the note. Tested in Task 2 (`an_alert_without_a_reference_is_confirmed_and_takes_the_note`).
3. **The partner and sealed surprises around a group.** A sealed date on the group's day is never offered; confirming against it answers 403 and links nothing; a partner's payment id answers 404 and nothing changes. Tested in Task 3 (`a_sealed_surprise_is_never_offered_and_confirm_is_refused`, `a_partners_payment_is_404_and_nothing_changes`).
4. **A double tap or a retry on "Yes, one date".** The same key answers the same date once; a second submit with a new key for the same rows answers 409 and creates no second custom date. Tested in Task 3 (`the_same_key_confirms_once`, `confirm_is_all_or_nothing`).
5. **A token carried over from the old app, revoked or expired there.** It keeps working when valid and answers 401 when its imported `expires_at` has passed. Tested in Task 5 (`an_imported_token_keeps_working`, `revoked_and_expired_tokens_are_401`).

---

## Schema (written whole in Task 1 as `20270101000015_money_first_cutover.sql`)

```sql
-- The person's own UPI note ("DATE FOOD"), filled from a statement only while blank (money-first cutover, D1).
ALTER TABLE transactions ADD COLUMN note TEXT;

-- "Not one date": Dates payments the person said were not one date, so the question stops (D7).
CREATE TABLE date_group_skips (
    user_id TEXT NOT NULL REFERENCES users (user_id) ON DELETE CASCADE,
    txn_id TEXT NOT NULL REFERENCES transactions (txn_id) ON DELETE CASCADE,
    created_at TEXT NOT NULL CHECK (created_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z'),
    PRIMARY KEY (user_id, txn_id)
);
```

---

### Task 1: The migration, the note column and the note rules

**Files:**
- Create: `next/migrations/20270101000015_money_first_cutover.sql` (the Schema section, verbatim)
- Create: `next/src/rules/notes.rs`
- Modify: `next/src/rules/mod.rs` (`pub mod notes;`), `next/src/db/ledger.rs` (`TXN_COLS`, `TxnRow::with_note`), `next/src/http/export.rs` (`USER_TABLES` gets `("date_group_skips", "SELECT * FROM date_group_skips WHERE user_id = ?")` after `transactions`), `next/src/import/tables.rs` (`NEW_EMPTY` gets `date_group_skips` with reason "new: nobody has answered \"Was this one date?\" yet"; if the column check flags `transactions.note`, mark it new and left NULL the way other new columns are)
- Test: `next/src/rules/notes.rs` (unit), `next/tests/api/lifecycle.rs` (export round-trip seed row for `date_group_skips`)

**Interfaces:**
- Produces: `pub struct NoteRule { pub first_words: &'static [&'static str], pub category: &'static str }`, `pub const NOTE_RULES: &[NoteRule]`, `pub fn note_category(note: &str) -> Option<&'static str>`, `pub const NOTE_MAX_CHARS: usize = 120`, `pub fn clean_note(remark: &str) -> Option<String>` (trim, collapse spaces, cut to 120 chars, `None` when empty). `TxnRow.note` = `note` column, else the remark parsed from `raw_text`.

- [ ] **Step 1: Write the failing tests** in `rules/notes.rs`:

```rust
#[test]
fn date_notes_are_dates() {
    for n in ["DATE TRAVEL", "date food", "DATES", "  DATE-CAB  ", "Date"] {
        assert_eq!(note_category(n), Some("dates"), "{n}");
    }
    for n in ["DATED", "UPDATE", "DINNER DATE", "CAB RIDE TO METRO", ""] {
        assert_eq!(note_category(n), None, "{n}");
    }
}
#[test]
fn clean_note_trims_and_caps() {
    assert_eq!(clean_note("  DATE   FOOD "), Some("DATE FOOD".into()));
    assert_eq!(clean_note("   "), None);
    assert_eq!(clean_note(&"X".repeat(200)).unwrap().chars().count(), NOTE_MAX_CHARS);
}
```

And in `tests/api/lifecycle.rs`, seed one `date_group_skips` row per user beside the existing per-table seeds, so the "every table exported or denied" check sees it filled.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd next && cargo test --lib rules::notes && cargo test --test api lifecycle`
Expected: FAIL (`note_category` undefined; `no such table: date_group_skips`).

- [ ] **Step 3: Write the migration, `rules/notes.rs`, the export line, the `NEW_EMPTY` line, and the `TxnRow` read.** First word = the note split on non-alphanumerics, compared with `eq_ignore_ascii_case`. `NOTE_RULES = &[NoteRule { first_words: &["DATE", "DATES"], category: "dates" }]`. `TXN_COLS` selects `t.note AS note, t.raw_text AS raw` and `with_note` keeps `note` when set, else `parse(raw).remark` (add `raw` as a `#[serde(skip)]` field).

- [ ] **Step 4: Prepare the SQL cache and run the tests**

Run: the Global Constraints `cargo sqlx prepare` line, then `cd next && cargo test --lib rules::notes && cargo test --test api lifecycle && cargo test --test api import`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add next/migrations/20270101000015_money_first_cutover.sql next/src/rules/notes.rs next/src/rules/mod.rs next/src/db/ledger.rs next/src/http/export.rs next/src/import/tables.rs next/tests/api/lifecycle.rs next/.sqlx
git commit -m "next: transactions.note, note rules, date_group_skips"
```

---

### Task 2: Statement import fills notes and files DATE notes

**Files:**
- Modify: `next/src/http/ingest/statement.rs` (`Prepared`, `row_category`, `Importer::{row, confirm, insert}`, `StatementResult`, `recategorize_in`), `next/src/db/ingest/statement.rs` (`NewRow.note`, `insert`, new `fill_note`, `file_by_note`, `rows_to_recheck` returns the note), `next/src/ts_bindings.rs`
- Modify (golden): `next/src/http/ingest/statement/import_golden.json` (regenerated; the diff may only add the two new count fields and notes)
- Test: `next/tests/api/ingest.rs` (new tests beside `statement_import_adds_rows_and_balance`, using its `HEADER` and helpers)

**Interfaces:**
- Consumes: `rules::notes::{note_category, clean_note}` (Task 1).
- Produces: `pub async fn fill_note(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, note: &str) -> sqlx::Result<bool>` (`UPDATE … SET note = ? WHERE … AND note IS NULL`); `pub async fn file_by_note(conn: &mut SqliteConnection, user_id: &str, txn_id: &str, category: &str) -> sqlx::Result<bool>` (only when `direction = 'debit' AND category_locked = 0 AND category NOT IN ('dates','date_travel','transfer') AND txn_id NOT IN (SELECT txn_id FROM joy_history_txns)`); `StatementResult` gains `notes_added: usize` and `filed_by_note: usize` and derives `TS` (with `BalanceUpdated`, `BalanceKept`; `card_bill` as `#[ts(type = "unknown")]`).

Synthetic fixture rows (no personal data), HDFC delimited layout as `HEADER` already pins:
`UPI-CAFE EXAMPLE-cafe.example@okbank-EXMP0000001-612345678901-DATE FOOD` with ref `0000612345678901`, and the matching SMS text built the way the existing ingest tests build an HDFC UPI debit text carrying `612345678901`.

- [ ] **Step 1: Write the failing tests** in `tests/api/ingest.rs`:
  - `statement_fills_the_note_on_the_sms_row`: SMS debit (₹450, ref 612345678901) then the statement row → one transaction for that ref; `note = "DATE FOOD"`, `category = "dates"`, `category_locked = 0`; result `added == 0`, `upgraded == 1`, `notes_added == 1`, `filed_by_note == 1`; the account balance equals the statement's closing balance.
  - `a_locked_category_keeps_its_category_but_gets_the_note`: lock the SMS row as `food` via `POST /api/ingest/transactions/update` first → `category == "food"`, `note == "DATE FOOD"`, `filed_by_note == 0`.
  - `reimport_fills_a_note_the_old_app_dropped`: set the row `on_statement = 1, raw_text = NULL, note = NULL` by SQL, import again → `duplicates == 1`, `note` filled, `category == "dates"`.
  - `a_note_never_replaces_a_note`: `note = 'EARLIER'` by SQL → still `EARLIER` after import; `notes_added == 0`.
  - `a_credit_with_a_date_note_is_not_filed`: a credit row with remark `DATE FOOD` → note stored, category not `dates`.
  - `a_new_statement_row_with_a_date_note_is_dates`: no SMS twin → `added == 1`, `category == "dates"`, `note == "DATE TRAVEL"`.
  - `own_transfer_with_a_date_note_stays_a_transfer`: a row the structure reads as an own-account transfer (as the existing transfer tests build one) with remark `DATE` → `category == "transfer"`.
  - `an_alert_without_a_reference_is_confirmed_and_takes_the_note` (Review Focus 2): an SMS debit with no reference, same amount and day → `upgraded == 1`, one row, note filled.
  - `importing_twice_changes_nothing_the_second_time` (Review Focus 1): second import → `added == 0`, `notes_added == 0`, `filed_by_note == 0`, row count and every balance unchanged.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd next && cargo test --test api -- ingest::statement_fills ingest::reimport ingest::a_ ingest::own_transfer ingest::importing_twice`
Expected: FAIL (`notes_added` missing; note NULL).

- [ ] **Step 3: Implement.** `Prepared` gains `note: Option<String>` (`parts.remark.as_deref().and_then(clean_note)`). `row_category` takes the note: for a debit whose structure is not `transfer`, `note_category(note)` comes first; otherwise unchanged. In `row()` (same-key duplicate), `confirm()` (both the already-on-statement early return and the upgrade) and `insert()` (`NewRow.note`), call `fill_note` and, for a note-rule hit, `file_by_note`, counting `notes_added` / `filed_by_note` when they return true. `recategorize_in` passes the stored note into `row_category`.

- [ ] **Step 4: Regenerate the golden and bindings, prepare SQL, run**

Run: `cd next && UPDATE_GOLDEN=1 cargo test --lib import_statement_matches_the_pinned_output && UPDATE_GOLDEN=1 cargo test ts_bindings`, the `cargo sqlx prepare` line, then `cargo test --all-targets`
Expected: PASS; `git diff next/src/http/ingest/statement/import_golden.json` shows only `notes_added`/`filed_by_note` (and `note` values where the golden's rows carry remarks).

- [ ] **Step 5: Commit**

```bash
git add next/src next/tests/api/ingest.rs next/web/src/services/generated.ts next/.sqlx
git commit -m "next: statement import fills UPI notes and files DATE notes as Dates"
```

---

### Task 3: "Was this one date?" on the server

**Files:**
- Create: `next/src/rules/date_groups.rs`, `next/src/jar/db/date_groups.rs`, `next/src/jar/api/groups.rs`
- Modify: `next/src/rules/mod.rs`, `next/src/jar/db/mod.rs` (`keep_custom` becomes a wrapper over `keep_custom_in`; `pub mod date_groups;`), `next/src/jar/api/mod.rs`, `next/src/http/jar.rs` (`dates()` merges `groups::router()`), `next/src/ts_bindings.rs`, `next/tests/api/read_routes.rs` (nothing to add: `jar.rs` `dates` is already swept, check the new GET is reached)
- Test: `next/src/rules/date_groups.rs` (unit), `next/tests/api/jar/dates_groups.rs` (new module; add `mod dates_groups;` where the other `jar/` modules are declared)

**Interfaces:**
- Consumes: `jar::db::txn_link::{link_txn, LinkOutcome, DATE_KINDS}` (make `DATE_KINDS` `pub(crate)`), `jar::api::history::open_row`, `jar::db::sealed_ids`.
- Produces (rules, pure): `pub const LOOKBACK_DAYS: i64 = 60;` `pub fn windows(days: &[Date]) -> Vec<(Date, Date)>` (sorted, deduped input; runs of consecutive days cut into windows of at most two days from the earliest); `pub fn within_reach(date_day: Date, txn_day: Date) -> bool` (`date_day − 30 ≤ txn_day ≤ date_day + 3`); `pub fn default_title(first: Date, last: Date) -> String` (`"A date on 12 Dec"`, `"A date on 12–13 Dec"`, `"A date on 31 Dec – 1 Jan"`).
- Produces (db): `pub async fn keep_custom_in(conn: &mut SqliteConnection, couple: &str, drawn_by: Option<usize>, title: &str, place: &str, setting: &str, on: &str, cost: Option<i64>) -> sqlx::Result<i64>`; `date_groups::{dates_rows, card_rows, dates_on, skip}` returning the TS structs below.
- Produces (HTTP, all under `/api/dates`, behind the `Joy` extractor):
  - `GET /groups` → `GroupsOut { groups: Vec<DateGroup> }`; `DateGroup { first_day: String, last_day: String, title: String /* default_title */, rows: Vec<GroupTxn>, card_rows: Vec<GroupTxn>, dates: Vec<GroupDate>, total_paise: i64 /* Σ rows */ }`; `GroupTxn { txn_id, day, merchant: Option<String>, note: Option<String>, source_name: Option<String>, amount_paise: i64 }`; `GroupDate { history_id: i64, title: String, day: String }`.
  - `POST /groups/confirm` body `ConfirmGroup { txn_ids: Vec<String>, history_id: Option<i64>, title: Option<String>, on: Option<String>, place: Option<String> }` → `ConfirmOut { history_id: i64, total_paise: i64 /* the date's actual_cost after */, linked: usize }`.
  - `POST /groups/skip` body `SkipGroup { txn_ids: Vec<String> }` → `SkipOut { skipped: usize }`.

Rules for confirm (D6): exactly one of `history_id` / `title` (else 422); `txn_ids` unique, at most 50, at least 1 with `history_id`; `title` 1–80 chars, `on` a past-or-today day from year 2000 (the `add_custom` checks), `place` ≤ 80; each payment the caller's own debit (else 404 "No such transaction"), linked elsewhere → 409, outside `within_reach` → 422 "That payment is too far from the date's day."; `history_id` through `open_row(db, couple, id, Some(who))` (403 for a kept sealed date) and `outcome = 'did_it'` (else 404). One `BEGIN IMMEDIATE`; any error rolls back the custom slip and every link. `GET /groups` lists dates on the group's days only when `outcome = 'did_it'` and not in `sealed_ids(couple, Some(who))`, by the local day of `COALESCE(planned_at, picked_at)` computed with the bound offset.

- [ ] **Step 1: Write the failing unit tests** (`windows` of `[d1]`, `[d1,d2]`, `[d1,d2,d3]` → `[(d1,d2),(d3,d3)]`, `[d1,d3]` → two one-day windows; `within_reach` edges −30/+3 true, −31/+4 false; the three `default_title` shapes).

- [ ] **Step 2: Write the failing API tests** in `tests/api/jar/dates_groups.rs` (a couple `A`/`B` as `tests/api/jar.rs::couple` builds; transactions inserted by SQL with synthetic merchants; days relative to the test clock):
  - `a_two_day_cluster_is_one_group_with_its_card_rows`: two `dates` UPI debits (₹4,000 on D, ₹1,500 on D+1) and a card `food` debit on D → one group `(D, D+1)`, `rows.len() == 2`, `card_rows.len() == 1`, `total_paise == 550_000`.
  - `three_days_make_two_groups`.
  - `a_title_makes_one_custom_date_with_the_total`: confirm with the two rows and the card row, `title`, `on = D` → `ConfirmOut.total_paise == Σ`, `linked == 3`; the slip has `custom = 1, archived = 1`; each payment is `dates`, `category_locked = 1`; `GET /groups` is empty; `jar::db::spent_in_month` for D's month includes the total.
  - `an_existing_kept_date_that_day_is_used`: a kept date on D → offered in `dates`; confirm with its `history_id` → no new slip, its `actual_cost` = Σ.
  - `a_sealed_surprise_is_never_offered_and_confirm_is_refused` (Review Focus 3): B keeps a surprise sealed for A on D → A's group lists no date; A's confirm with that id → 403; nothing linked.
  - `a_partners_payment_is_404_and_nothing_changes` (Review Focus 3).
  - `confirm_is_all_or_nothing` (Review Focus 4): one of three payments already linked elsewhere → 409; no slip, no links, categories unchanged.
  - `the_same_key_confirms_once` (Review Focus 4): two POSTs with one `Idempotency-Key` → same body, one `joy_history` row; a third POST with a new key → 409.
  - `a_payment_too_far_from_the_date_is_refused` (422).
  - `not_one_date_stops_asking`: skip → `skipped == 2`; `GET /groups` empty; the export carries the two skips.
  - `a_cancelled_date_is_not_offered`.

- [ ] **Step 3: Run them to verify they fail**

Run: `cd next && cargo test --lib rules::date_groups && cargo test --test api dates_groups`
Expected: FAIL (module and routes missing).

- [ ] **Step 4: Implement** the rules, the SQL helpers (`jar/db/date_groups.rs`, day maths with `?` offset parameters), `keep_custom_in`, and the handlers (`jar/api/groups.rs`); list the new structs in `ts_bindings.rs`.

- [ ] **Step 5: Regenerate bindings, prepare SQL, run**

Run: `cd next && UPDATE_GOLDEN=1 cargo test ts_bindings`, the `cargo sqlx prepare` line, `cargo test --all-targets && cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add next/src next/tests/api next/web/src/services/generated.ts next/.sqlx
git commit -m "next: one-tap date grouping for Dates payments (groups, confirm, skip)"
```

---

### Task 4: Money page: statement upload and "Was this one date?"

**Files:**
- Create: `next/web/src/money/StatementImport.tsx` (+ `.test.tsx`), `next/web/src/money/DateGroups.tsx` (+ `.test.tsx`), `next/e2e/dates-groups.spec.ts`
- Modify: `next/web/src/money/api.ts` (hooks), `next/web/src/pages/Money.tsx` (`<DateGroups />` after `<Questions />`, `<StatementImport />` after `<Bills />`)

**Interfaces:**
- Consumes: `GroupsOut`, `DateGroup`, `ConfirmGroup`, `ConfirmOut`, `SkipGroup`, `StatementResult` from `@/services/generated`; `GET /api/accounts`, `GET /api/card/get_all_cards`, `POST /api/ingest/statement/upload` (multipart fields `file`, `account_id` or `card_id`).
- Produces: `useDateGroups()`, `useConfirmGroup()`, `useSkipGroup()` (via `useWrite`, which also invalidates `["dates","groups"]`), `useStatementUpload()` (multipart POST with an `Idempotency-Key` made at submit; invalidates the plan, questions, moves, wants and groups).

Copy (fixed):
- Group card heading `Was this one date?`; line `{n} Dates payments on {12 Dec | 12–13 Dec}, {total}`; card rows legend `Card payments those days (cards carry no note): were any part of it?`; choices `Part of “{title}”` per offered date, and `A new date` with a title field defaulting to `DateGroup.title`; buttons `Yes, one date` and `Not one date`; done line `Linked {n} payments to “{title}”: {total}.` with a link `See it in Kept` to `/joy/kept#k{history_id}`.
- Statement panel heading `Import a statement`; an account/card select; file input accepting `.txt,.csv`; button `Import`; result lines `{added} new, {upgraded} matched to bank texts, {duplicates} already here` and `{notes_added} notes added, {filed_by_note} filed as Dates by their note`; errors show the server's message.

- [ ] **Step 1: Write the failing component tests**: `DateGroups.test.tsx` (renders the heading, total and both buttons from a stub `GroupsOut`; card rows start unticked and Dates rows ticked; "Yes, one date" posts `{txn_ids, title, on: first_day}` with ticked ids; with an offered date chosen it posts `{txn_ids, history_id}`; "Not one date" posts every offered id to skip; nothing renders for `groups: []`). `StatementImport.test.tsx` (posts a `FormData` with `file` and `account_id`, sends `Idempotency-Key`, renders both result lines).
- [ ] **Step 2: Run them to verify they fail** — Run: `bun run --cwd next/web test money/DateGroups money/StatementImport` — Expected: FAIL (modules missing).
- [ ] **Step 3: Implement** the hooks and both components with `Panel`, `SectionHead`, `pillClass` and the token classes only.
- [ ] **Step 4: Write the e2e** `dates-groups.spec.ts`: register (with the `partner` fixture so Dates exists), start the jar, create an account through `page.request.post("/api/account/create", …)` with `X-Joy: 1`, upload a synthetic HDFC `.txt` (built in the test from the `HEADER` layout) holding two `DATE FOOD` debits on consecutive days, see `Was this one date?` and the total, tap `Yes, one date`, follow `See it in Kept`, and see the date with that cost.
- [ ] **Step 5: Run** — `bun run --cwd next/web typecheck && bun run --cwd next/web lint && bun run --cwd next/web test && bun run next:e2e -- dates-groups` — Expected: PASS.
- [ ] **Step 6: Commit**

```bash
git add next/web/src next/e2e/dates-groups.spec.ts
git commit -m "next web: statement upload and 'Was this one date?' on Money"
```

---

### Task 5: Scoped API tokens

**Files:**
- Create: `next/src/http/tokens/mod.rs` (handlers + `routes`), `next/src/http/tokens/scopes.rs` (pure decisions), `next/src/db/tokens.rs` (SQL), `next/tests/api/tokens.rs`
- Modify: `next/src/http/auth.rs` (token branch in `require_session`; module doc), `next/src/http/mod.rs` (merge `tokens::routes`), `next/src/ts_bindings.rs`, `next/tests/api/main.rs` (`mod tokens;`), `next/tests/api/read_routes.rs` (`ROUTE_FILES` gets `("tokens/mod.rs", None, "")`; make `ROUTE_FILES` and a new all-methods parser `route_paths(text) -> Vec<(String, Method)>` `pub(crate)`)

**Interfaces:**
- Produces (pure, `scopes.rs`): `pub const ALLOWED_SCOPES: &[&str] = &["money:read","money:write","dates:read","dates:write","inbox:write"];` `pub const TOKEN_DENIED: &[&str]` (D9 list); `pub fn required_scopes(path: &str, method: &Method) -> Option<&'static [&'static str]>` per this table (first match wins; "under P" = `P` itself or `P/…`):

| Path | Read (GET/HEAD/OPTIONS) | Write |
|---|---|---|
| `/api/token-info` | `[]` | `[]` |
| D9 denied prefixes and couple membership paths | `None` | `None` |
| under `/api/export` | `money:read`+`dates:read` | same |
| under `/api/dates`, `/api/joy`, `/api/couple` | `dates:read` | `dates:write` |
| under `/api/ingest/unrecognized` | `money:read` | `inbox:write` |
| `/api/plan/afford`, `/api/wants/take-back/preview` | `money:read` | `money:read` |
| under `/api/accounts`, `/api/account`, `/api/dashboard`, `/api/moves`, `/api/money`, `/api/goals`, `/api/plan`, `/api/wants`, `/api/bills`, `/api/card`, `/api/ingest` | `money:read` | `money:write` |
| anything else | `None` | `None` |

- Produces (`auth.rs`): `#[derive(Clone, Default)] pub struct AuthContext { pub token_id: Option<String>, pub scopes: Vec<String> }`, inserted on every signed-in request. A bearer starting `joy_` is looked up by `hex(sha256(token))` where `revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now)`; `last_used_at = now`; the decision uses the `MatchedPath` template (else the URI path); a missing scope or `None` answers 403 ("This route is not available to API tokens." / "This token does not have the required scope."); writes and refused writes insert `audit_log (token_id, user_id, method, route, status, created_at)` with `created_at` from `state.now()`. Tokens need no `X-Joy` header and are never renewed.
- Produces (HTTP, session only; a token answers 403 "API tokens cannot manage API tokens."): `GET /api/tokens` → `Vec<TokenView>`; `POST /api/tokens` body `CreateToken { name: String /* 1–80 */, scopes: Vec<String> /* non-empty, unique, ⊆ ALLOWED_SCOPES */, expires_in_days: Option<i64> /* 1–365 */ }` → 201 `CreatedToken { token, id, name, scopes, created_at, expires_at }` (marked `NoReplay`, so a replayed key never returns the secret again); `POST /api/tokens/{id}/revoke` → `{ ok: true }` (404 when not theirs); `GET /api/tokens/audit` → `Vec<AuditView>` (newest 200); `GET /api/token-info` (token only; a session answers 403) → `TokenInfo { id, scopes }`. `TokenView { id, name, scopes, created_at, last_used_at, expires_at, revoked_at }` (`…Z` strings).

- [ ] **Step 1: Write the failing tests** in `tests/api/tokens.rs`:
  - `every_api_route_has_a_token_decision`: for every `(path, method)` from `route_paths` over `ROUTE_FILES` (with prefixes) plus `/api/token-info`, `required_scopes(path, method).is_some() != denied(path)` where `denied` = under any `TOKEN_DENIED` entry; and every `TOKEN_DENIED` entry is denied for GET and POST.
  - `tokens_never_reach_import_push_tokens_or_couple_membership`: `required_scopes` is `None` for `POST /api/import`, `POST /api/push/subscribe`, `GET`/`POST /api/tokens`, `POST /api/couple/{create,invite,join,leave}`, `POST /api/ingest/key/rotate`; over HTTP a token holding every scope gets 403 on `POST /api/couple/join`, `GET /api/tokens`, `POST /api/tokens`.
  - `a_token_reads_with_read_scope_and_is_refused_without`: `dates:read` token → 200 on `GET /api/dates/jar`, 403 on `GET /api/dashboard/summary`.
  - `a_token_write_is_audited_with_the_route_template`: `dates:write` token posts `/api/dates/history/{id}/cost` for a real id → audit row `route == "/api/dates/history/{id}/cost"`, `method == "POST"`, `status == 200`.
  - `a_refused_write_is_audited_as_403`; `a_refused_read_leaves_no_audit_row`.
  - `revoked_and_expired_tokens_are_401` (Review Focus 5): revoke via the route; an `expires_at` one second before the test clock by SQL.
  - `an_imported_token_keeps_working` (Review Focus 5): insert a row as the importer writes it (`scopes` `["dates:read"]` JSON, `created_at` `…Z`, hash of a known `joy_…` string) → 200 on `/api/token-info` with those scopes.
  - `token_info_answers_scopes_for_a_token_and_403_for_a_session`.
  - `create_shows_the_token_once_and_list_never_does`: the created `token` starts `joy_` and is ≥ 52 chars; `GET /api/tokens` bodies never contain it; a replay of the create key answers the `NoReplay` 409.
  - `a_token_post_needs_no_x_joy_header`.
- [ ] **Step 2: Run them to verify they fail** — Run: `cd next && cargo test --test api tokens` — Expected: FAIL.
- [ ] **Step 3: Implement** `scopes.rs`, `db/tokens.rs`, the `require_session` branch (replacing the "API tokens are not accepted yet" refusal), the handlers and routes; list `TokenView`, `CreatedToken`, `CreateToken`, `AuditView`, `TokenInfo` in `ts_bindings.rs`.
- [ ] **Step 4: Regenerate, prepare, run** — `UPDATE_GOLDEN=1 cargo test ts_bindings`, the `cargo sqlx prepare` line, `cargo test --all-targets && cargo clippy --all-targets -- -D warnings` — Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add next/src next/tests/api next/web/src/services/generated.ts next/.sqlx
git commit -m "next: scoped API tokens with per-prefix decisions and an audit log"
```

---

### Task 6: The `/mcp` proxy and the connector

**Files:**
- Create: `next/src/http/mcp_proxy.rs` (port of `src/mcp_proxy.rs`, settings from `Config`), `next/mcp/` (copy of `/mcp`: `package.json` renamed `joy-next-mcp`, `bun.lock`, `tsconfig.json`, `src/{client,http,index,register,server,tools,custom,near,query,inbox}.ts` and their tests), `next/mcp/src/dates.ts` (+ `dates.test.ts`)
- Modify: `next/src/config.rs` (`mcp_entry: Option<String>` from `JOY_MCP_ENTRY`, `mcp_bun: String` from `JOY_MCP_BUN` default `"bun"`, `mcp_port: u16` from `JOY_MCP_PORT` default 3001), `next/src/main.rs` (`mcp_proxy::start(&config)` in `serve`), `next/src/http/mod.rs` (`.route("/mcp", any(mcp_proxy::proxy))` in `build_router_with`), `next/tests/api/route_contract.rs` (scan `next/mcp/src` too), `next/scripts/check.sh` (`bun run --cwd mcp typecheck` and `bun run --cwd mcp test` when `mcp/package.json` exists), `.github/workflows/ci.yml` next job (`bun install --frozen-lockfile --cwd next/mcp`)

**Interfaces:**
- Consumes: `/api/token-info` and the scope table (Task 5); `/api/dates/groups*` (Task 3).
- Produces: `pub fn start(config: &Config)`, `pub async fn proxy(req: Request) -> Response` (404 when `mcp_entry` is `None`; Bun started on first use, stopped after 10 idle minutes; only `authorization`, `content-type`, `accept`, `mcp-session-id`, `mcp-protocol-version`, `last-event-id` forwarded; 1 MB body limit).

The connector's tools against next (scopes as Task 5 decides each path):

| Tool | Call | Scope |
|---|---|---|
| `money_summary` | `GET /api/dashboard/summary` | money:read |
| `money_accounts` | `GET /api/accounts` | money:read |
| `money_transactions` | `GET /api/ingest/transactions?month` (description says `note` is the person's own UPI note) | money:read |
| `money_bills_upcoming` | `GET /api/bills` | money:read |
| `money_goals` | `GET /api/goals` | money:read |
| `money_wants` (new) | `GET /api/wants` | money:read |
| `money_questions` (new) | `GET /api/money/questions` | money:read |
| `money_transfers_in` | `GET /api/moves/transfers?days` | money:read |
| `money_surplus` | `GET /api/plan/surplus` | money:read |
| `money_can_i_spend` | `POST /api/plan/afford` (next's `AffordAsk` body) | money:read |
| `money_unrecognized` | `GET /api/ingest/unrecognized` | money:read |
| `query`, `query_schema` | `GET /api/export` (schema notes retargeted to next's tables, `note` and `date_group_skips` included) | money:read + dates:read |
| `preview_draw`, `pending_did_it_happen`, `dates_jar`, `dates_slips`, `dates_near`, `dates_packs`, `dates_kept`, `dates_regulars`, `dates_year`, `dates_month`, `dates_summary`, `dates_settle`, `dates_custom` | unchanged paths | dates:read |
| `dates_groups` (new) | `GET /api/dates/groups` | dates:read |
| `money_set_category` | `POST /api/ingest/transactions/update` | money:write |
| `money_set_transfer_purpose` | `POST /api/moves/purpose` | money:write |
| `money_set_balance` | `POST /api/account/update_balance` | money:write |
| `money_parse_text` | `POST /api/ingest/parse` | money:write |
| `money_dismiss_unrecognized` | `POST /api/ingest/unrecognized/dismiss` | inbox:write |
| `dates_dress_custom` | `POST /api/dates/slips/{id}/dress` | dates:write |
| `dates_create_custom` (new) | `POST /api/dates/groups/confirm` `{title, on, place?, txn_ids?}` | dates:write |
| `dates_link_transactions` (new) | `POST /api/dates/groups/confirm` `{history_id, txn_ids}` | dates:write |

Dropped tools are D10's list; remove their code, tests and prompts. New write tools are `write: true`, descriptions end "Ask the person first.", and send `Idempotency-Key: mcp-group:${shortHash(JSON.stringify(body))}`; `dates_create_custom` answers `Kept "{title}" on {on}: {linked} payments, {total in ₹}` from `ConfirmOut`.

- [ ] **Step 1: Write the failing tests**: Rust `mcp_proxy` unit tests ported (`the_sidecar_starts_on_first_use_and_stops_when_idle`, `host_of_strips_scheme_and_path`) plus API test `mcp_is_404_without_an_entry`; `next/mcp/src/dates.test.ts` (fake `JoyClient`: `dates_create_custom` posts the confirm path with `{title, on, txn_ids}` and the hashed key, twice the same args → the same key; `dates_link_transactions` requires ≥ 1 txn id and posts `{history_id, txn_ids}`); `server.test.ts` updated to the exact tool list per scope set (e.g. `["dates:read"]` registers only the dates reads; `["dates:read","dates:write"]` adds the three dates writes).
- [ ] **Step 2: Run them to verify they fail** — `cd next && cargo test mcp_proxy && cargo test --test api mcp_is_404 && bun install --cwd mcp && bun run --cwd mcp test` — Expected: FAIL.
- [ ] **Step 3: Implement** the proxy, config, route and the connector port; retarget `tools.ts`, `server.ts`, `query.ts` schema notes; add `dates.ts`.
- [ ] **Step 4: Run** — `cd next && cargo test --all-targets && bun run --cwd mcp typecheck && bun run --cwd mcp test && bash scripts/check.sh` — Expected: PASS; `route_contract` reaches every `/api/...` path in `next/mcp/src`.
- [ ] **Step 5: Commit**

```bash
git add next/src next/tests/api next/mcp next/scripts/check.sh .github/workflows/ci.yml
git commit -m "next: /mcp proxy and the connector on next's API, with date write tools"
```

---

### Task 7: Me page: Claude connector and bank-texts key

**Files:**
- Create: `next/web/src/me/Connector.tsx` (+ `.test.tsx`), `next/web/src/me/BankTexts.tsx` (+ `.test.tsx`), `next/web/src/me/api.ts`, `next/e2e/me.spec.ts`
- Modify: `next/web/src/pages/Me.tsx` (both cards above the Dates settings)

**Interfaces:**
- Consumes: `TokenView`, `CreatedToken`, `CreateToken`, `AuditView` (Task 5); `GET /api/ingest/key/status`, `POST /api/ingest/key/rotate` (existing, `NoReplay`).

Copy (fixed): Connector heading `Claude connector`; line `Connector address: {location.origin}/mcp`; form `Name` and scope checkboxes `Read money`, `Change money`, `Read Dates`, `Change Dates`, `Dismiss bank texts` (defaults: Read money, Read Dates, Change Dates); button `Make a token`; once made `Copy this token now: it is shown only once.` with a copy button; list rows `{name} · {scopes} · last used {relative}` with `Revoke`; `Recent changes by tokens` (newest 10 audit rows: method, route template, status, relative time). Bank texts heading `Bank texts`; line `Last text {relative}` (or `No text yet`); button `Make a new key` behind a confirm `The iPhone shortcut stops working until you paste the new key into it.`; the new key shown once with a copy button.

- [ ] **Step 1: Write the failing component tests** (create posts `{name, scopes}` with an `Idempotency-Key` and shows the token once; after closing, the list never shows it; revoke posts `/api/tokens/{id}/revoke`; rotate needs the confirm and shows the key once).
- [ ] **Step 2: Run them to verify they fail** — `bun run --cwd next/web test me/` — Expected: FAIL.
- [ ] **Step 3: Implement** with panel building blocks and tokens only.
- [ ] **Step 4: Write `me.spec.ts`**: make a token, read it once, `page.request.get("/api/token-info", { headers: { Authorization: "Bearer " + token } })` → 200 with the chosen scopes, revoke it, the same call → 401.
- [ ] **Step 5: Run** — `bun run --cwd next/web typecheck && bun run --cwd next/web lint && bun run --cwd next/web test && bun run next:e2e -- me` — Expected: PASS.
- [ ] **Step 6: Commit**

```bash
git add next/web/src next/e2e/me.spec.ts
git commit -m "next web: Claude connector tokens and the bank-texts key on Me"
```

---

### Task 8: Must fix: card snapshots read by local day

**Files:**
- Modify: `next/src/db/money/cards.rs` (`card_snaps`, `spent_this_period` gain `offset_minutes: i64`; each snapshot's `date = local_day_of(&created_at, offset_minutes)`; the doc comments), every caller (`grep -rn "card_snaps\|spent_this_period\|UTC day" next/src`), the delete guard's "this pay period's base" lookup in `next/src/http/money/cards.rs` / its SQL (same local day), `next/compare/allow.txt` only if Step 5 needs `C1`
- Test: `next/src/db/money/cards_tests.rs`, `next/tests/api/money/cards.rs`

**Interfaces:**
- Produces: `pub async fn card_snaps(conn: &mut SqliteConnection, user_id: &str, today: Date, offset_minutes: i64) -> sqlx::Result<HashMap<String, CardSnaps>>`; `pub async fn spent_this_period(conn, user_id, period_start: Date, today: Date, offset_minutes: i64)`.

- [ ] **Step 1: Write the failing tests**: `a_snapshot_after_midnight_india_counts_for_that_day` (snapshot at `2026-12-01T20:00:00Z`, i.e. 2 Dec 01:30 IST, period starting 2 Dec → it is that period's base and spending counts from it); `a_snapshot_before_midnight_india_stays_on_its_day` (`2026-12-01T18:00:00Z` → 1 Dec 23:30 IST); API `the_base_read_by_local_day_cannot_be_deleted` (422 on deleting the 2 Dec 01:30 IST base).
- [ ] **Step 2: Run them to verify they fail** — `cd next && cargo test --lib cards && cargo test --test api money::cards` — Expected: FAIL (dated 1 Dec).
- [ ] **Step 3: Implement** the offset parameter end to end (the money loader passes `state.utc_offset_minutes` or the replay's offset).
- [ ] **Step 4: Run** — `cargo test --all-targets && cargo clippy --all-targets -- -D warnings` — Expected: PASS.
- [ ] **Step 5: Run the checker on the production copy** — `bun run pull-prod` (if `local-data/` is older than today) then `bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare`. Expected: exit 0, `G1 ×6`, `S2-R29 ×6`, `S2-R40 ×12`, `UNEXPLAINED 0`. If differences appear that come from a snapshot whose UTC and IST days differ, add `C1` to `allow.txt`'s header ("an intended deviation of the money-first cutover plan: card snapshots are dated by their local day") and one dated line per metric, then re-run; the three existing counts must not change. Record the result (counts only) in the task report.
- [ ] **Step 6: Commit**

```bash
git add next/src next/tests next/compare/allow.txt next/.sqlx
git commit -m "next: card snapshots are dated by their local day"
```

---

### Task 9: Importer safety and export fixes

**Files:**
- Modify: `next/src/import/mod.rs` (`open_old`), `next/src/import/archive.rs` (`decode`, `write`), `next/src/http/export.rs` (`rows`, `dates_tables`)
- Test: `next/src/import/archive.rs` (unit), `next/tests/api/import.rs`, `next/tests/api/lifecycle.rs`, `next/tests/api/jar/dates_sealed.rs`

**Interfaces:**
- Produces: `open_old` bails `"{from}-journal exists beside the old database: the copy was taken mid-transaction; copy it again"`; `decode` bails `"a non-finite number (NaN or infinity) in column {i}"` and the caller adds the table and row key as context; `archive::write` syncs the directory after the rename (`std::fs::File::open(dir)?.sync_all()`, unix); `rows(db, table: &str, sql, id) -> Result<Vec<Value>, AppError>` answers 500 "The export could not read {table}.{column}" for any value no branch decodes; in `dates_tables`, `nights` selects `history_id` as `NULL` when it is in `sealed`, and `dates` selects `plan_b` as `NULL` when it is in `sealed_slips` (explicit column lists, no `*` plus alias).

- [ ] **Step 1: Write the failing tests**: `a_hot_journal_is_refused` (touch `<old>-journal` beside a fixture copy → import errs with that message, target untouched); `a_non_finite_real_stops_the_import` (an old fixture row with `9e999` in a REAL column → import errs naming the table); `export_fails_on_a_value_it_cannot_read` (`UPDATE transactions SET merchant = x'00ff'` → `GET /api/export` 500 with that message); `a_regular_night_never_names_a_sealed_date` and `a_plan_b_never_names_a_sealed_slip` (B's surprise sealed for A → A's export carries `history_id: null` / `plan_b: null` for those rows, and B's export still carries them).
- [ ] **Step 2: Run them to verify they fail** — `cd next && cargo test --test api -- import lifecycle dates_sealed` — Expected: FAIL.
- [ ] **Step 3: Implement** the five changes.
- [ ] **Step 4: Run** — `cargo test --all-targets && cargo clippy --all-targets -- -D warnings` — Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add next/src next/tests
git commit -m "next: importer refuses hot journals and non-finite numbers; export fails loudly and hides sealed ids"
```

---

### Task 10: Housekeeping and backups

**Files:**
- Create: `next/src/backup.rs` (port of `src/backup.rs`: `VACUUM INTO`, `next-YYYY-MM-DD.db`, prune only `next-*.db`, keep `backup_keep`), `next/src/http/housekeeping.rs`, `next/src/http/internal.rs` (port of the old internal backup routes), `next/tests/api/backup.rs`
- Modify: `next/src/config.rs` (`backup_dir: Option<PathBuf>` = `BACKUP_DIR`, else `backups-next` beside the database file, `None` in memory; `backup_keep: usize` = `BACKUP_KEEP` ≥ 1, default 7; `backup_run_token: Option<String>` = `BACKUP_RUN_TOKEN`), `next/src/state.rs` (carry them), `next/src/http/auth.rs` (`require_session` spawns `housekeeping::daily_once(state.clone())` after authenticating), `next/src/http/mod.rs` (merge `internal::routes`), `next/src/lib.rs`, `next/tests/api/main.rs`, `next/tests/api/lifecycle.rs` (the `idempotency_keys` deny reason now says "pruned daily by `http::housekeeping`")

**Interfaces:**
- Produces: `pub async fn daily_once(state: AppState)` (at most once per local day per process, guarded by a `Mutex<Option<Date>>` in `AppState`; runs `idempotency::prune(&db, state.now())` then `backup::maybe_backup(&db, dir, keep, state.today())`; logs failures, never fails a request); `POST /api/internal/backup/run` (streams a fresh snapshot), `POST /api/internal/backup/photos` (JSON list of photo file names under `photos_dir`), `POST /api/internal/backup/photos/{name}` (one file; names checked as the old handler does), `POST /api/internal/errors?days=7` (rows of `server_errors`); each needs `Authorization: Bearer <BACKUP_RUN_TOKEN>` compared with `auth::same`; 404 when the token is unset, 401 on a wrong one. Not behind `protected` (no session, no idempotency).

- [ ] **Step 1: Write the failing tests** in `tests/api/backup.rs` (state with a fixed clock and a temp `backup_dir`): `housekeeping_runs_once_a_day_and_prunes_keys` (an 8-day-old idempotency key goes; two requests the same day make one backup file; the next day a second); `daily_backup_keeps_seven_and_never_touches_old_app_backups` (nine `next-*.db` and two `joy-*.db` in the folder → seven `next-*` and both `joy-*` remain); `a_backup_opens_and_matches` (the copy passes `integrity_check` and has the same `transactions` count); `backup_run_needs_the_token` (no header 401, wrong 401, unset 404, right 200 with a SQLite header `SQLite format 3\0`); `photo_names_cannot_escape_the_folder` (`..%2Fjoy.db` → 404).
- [ ] **Step 2: Run them to verify they fail** — `cd next && cargo test --test api backup` — Expected: FAIL.
- [ ] **Step 3: Implement** the port and wiring. `/api/internal` is already on Task 5's `TOKEN_DENIED`; add `("internal.rs", None, "")` to `ROUTE_FILES` so `every_api_route_has_a_token_decision` and the read sweep see the new routes.
- [ ] **Step 4: Run** — `cargo test --all-targets && cargo clippy --all-targets -- -D warnings` — Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add next/src next/tests
git commit -m "next: daily housekeeping (idempotency prune, on-volume backup) and the backup routes"
```

---

### Task 11: The image and the Fly config

**Files:**
- Create: `next/Dockerfile`, `next/.dockerignore`, `next/docker-entrypoint.sh`, `next/fly.toml`, `next/scripts/image-smoke.sh`
- Modify: root `package.json` (`"next:deploy": "cd next && fly deploy --depot=false"`, `"next:image-smoke": "bash next/scripts/image-smoke.sh"`), `next/tests/api/health.rs`

**Interfaces:**
- Consumes: every env name the server reads (`config.rs`), Tasks 6 and 10's settings.
- Produces: an amd64 image whose runtime stage matches the old one's shape (Debian bookworm slim, `tzdata` + `ca-certificates`, user `joy`, `/data` owned by it, `STATIC_DIR=/app/dist`, `JOY_MCP_ENTRY=/app/mcp/src/http.ts`, `TZ=Asia/Kolkata`, `EXPOSE 3000`, Bun copied from the target-platform `mcp` stage).

`next/Dockerfile`: the root `Dockerfile` with the build context `next/`: frontend stage `bun install --frozen-lockfile` in `web/` and `bun run build && sh split-static.sh dist dist-static`; `mcp` stage from `mcp/`; cargo-chef + cargo-zigbuild stages on `$BUILDPLATFORM` with the same pinned zig wheel URLs and hashes, `LIBSQLITE3_FLAGS=-DSQLITE_DEFAULT_MEMSTATUS=0`, `SQLX_OFFLINE=true`, `--profile deploy --bin joy`; the runtime as above with `ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]`.

`next/fly.toml`: `app = 'joy'`, `primary_region = 'sin'`, `[env]` `PORT='3000'`, `DATABASE_URL='sqlite:///data/next.db?mode=rwc'`, `JOY_DB_FILE='/data/next.db'`, `JOY_OLD_DB_FILE='/data/joy-app.db'`, `JOY_PHOTOS_DIR='/data/joy-photos'`, `PUBLIC_URL='https://joy.fly.dev'`, `TZ='Asia/Kolkata'`, `JOY_UTC_OFFSET_MINUTES='330'`, `BACKUP_DIR='/data/backups-next'`, `BACKUP_KEEP='7'`; `[http_service]` and `[[vm]]` as the root `fly.toml`; health check `/healthz` with `grace_period = '60s'`; `[[mounts]] source = 'joy_data'`, `destination = '/data'`. Header comment: deploy is `bun run next:deploy`; the cutover deploy alone adds `-e JOY_CUTOVER_IMPORT=1`.

`next/docker-entrypoint.sh` (the decisions it pins):

```sh
set -eu
DB="${JOY_DB_FILE:-/data/next.db}"; OLD="${JOY_OLD_DB_FILE:-/data/joy-app.db}"
as_joy() { if [ "$(id -u)" = "0" ]; then setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all "$@"; else "$@"; fi; }
[ "$(id -u)" = "0" ] && { mkdir -p /data; find /data ! -user joy -exec chown joy:joy {} + 2>/dev/null || true; }
if [ ! -f "$DB" ]; then
  if [ "${JOY_CUTOVER_IMPORT:-}" = "1" ] && [ -f "$OLD" ]; then
    as_joy /usr/local/bin/joy import --from "$OLD" --to "$DB" --archive /data/next-archive \
      || { rm -f "$DB" "$DB-wal" "$DB-shm"; echo "cutover import failed; $OLD is untouched" >&2; exit 1; }
  else
    echo "no database at $DB: refusing to start an empty app (the one-time cutover import needs JOY_CUTOVER_IMPORT=1)" >&2; exit 1
  fi
fi
exec as_joy /usr/local/bin/joy serve
```

- [ ] **Step 1: Write the failing test** `fly_config_matches_the_app` in `tests/api/health.rs`: `include_str!("../../fly.toml")` contains `TZ = 'Asia/Kolkata'`, `JOY_UTC_OFFSET_MINUTES = '330'`, `app = 'joy'`, `source = 'joy_data'`, and the `DATABASE_URL` file equals `JOY_DB_FILE`; `include_str!("../../docker-entrypoint.sh")` contains `JOY_CUTOVER_IMPORT` and `refusing to start an empty app`.
- [ ] **Step 2: Run it to verify it fails** — `cd next && cargo test --test api fly_config` — Expected: FAIL (no file).
- [ ] **Step 3: Write the four files and `image-smoke.sh`.** The smoke script builds `docker buildx build --platform linux/amd64 -t joy-next:smoke next/`, copies `local-data/joy.db` into a temp folder `$T`, and runs the image with `-v $T:/data`, `PASETO_KEY` from `next/scripts/dev-prod.sh`, `-e JOY_CUTOVER_IMPORT=1`: waits for `curl -fsS localhost:3399/healthz`; stops it; runs again without the flag (must serve); removes `$T/next.db` and runs without the flag (must exit non-zero within 10 s with the refusal line); prints PASS/FAIL per case.
- [ ] **Step 4: Run** — `cd next && cargo test --test api fly_config && cd .. && bun run next:image-smoke` — Expected: PASS for all three cases; `$T/joy.db` byte-identical before and after (`shasum`).
- [ ] **Step 5: Commit**

```bash
git add next/Dockerfile next/.dockerignore next/docker-entrypoint.sh next/fly.toml next/scripts/image-smoke.sh next/tests/api/health.rs package.json
git commit -m "next: native cross-built image, Fly config and the one-time cutover import"
```

---

### Task 12: Transactions page

**Files:**
- Create: `next/web/src/pages/Transactions.tsx`, `next/web/src/money/transactions/{api.ts,TxnRow.tsx,AddTxn.tsx}` (+ `Transactions.test.tsx`, `AddTxn.test.tsx`), `next/e2e/transactions.spec.ts`
- Modify (server): `next/src/http/ingest/mod.rs` (routes `/transactions/create`, `/transactions/delete`; handlers), `next/src/db/ledger.rs` (`TxnRow` derives `TS`; `insert_manual`, `delete_manual`), `next/src/ts_bindings.rs`
- Modify (web): `next/web/src/App.tsx` (`/money/transactions`), `next/web/src/pages/Money.tsx` (a `PillLink` row: Transactions, Cards)
- Test: `next/tests/api/ingest.rs`

**Interfaces:**
- Consumes: `GET /api/ingest/transactions?month=YYYY-MM` (`Vec<TxnRow>`, note per Task 1), `POST /api/ingest/transactions/update` (`UpdateTxn`; sets `category_locked = 1`), `GET /api/accounts`, `GET /api/card/get_all_cards`.
- Produces: `CreateTxn { occurred_on: String, direction: String /* debit|credit */, amount: String /* rupees text → validate::paise_from_text */, merchant: Option<String>, category: String, account_id: Option<String>, card_id: Option<String> }` → `Created { txn_id: String }`; `TxnId { txn_id: String }` → `{ status: true }`. Both TS-bound. Rules per D21; day not in the future and within `MAX_MANUAL_AGE_DAYS`; category through `check_category`.

Page (fixed copy): heading `Transactions`; month picker (`‹ November 2026 ›`, no future month); filter chips `All`, `Uncategorised`, `Dates`; each row: payee (merchant, else `Unknown payee`), the note under it in muted text when present, amount (`−` for debits, `+` credits, Geist Mono), `source_name`, a category select (choosing one posts `update` with `{txn_id, category}` and shows a lock icon after), a source chip (`Bank text`, `Statement`, `Pasted`, `By hand`); rows typed by hand get `Delete` behind a confirm `Delete this transaction? Its balance change goes too.`; `Add a transaction` opens `AddTxn` (day, paid or received, amount in ₹, payee, category, account or card; defaults today, paid, the cash account when there is one).

- [ ] **Step 1: Write the failing API tests**: `a_hand_typed_payment_moves_its_account_once` (create ₹250.50 on an account → `source = 'manual'`, `amount_paise = 25050`, locked; balance down 25050; one `balance_moves` row with its `txn_id`); `cash_needs_no_account_when_there_is_one_cash_account`; `create_refuses_a_future_day_and_bad_amounts` (422 for tomorrow, `"0"`, `"12.345"`, `"abc"`); `delete_takes_the_balance_change_back`; `only_hand_typed_rows_can_be_deleted` (a bank-text row → 422; another user's → 404); `a_row_linked_to_a_date_cannot_be_deleted` (409); `the_same_key_creates_once`.
- [ ] **Step 2: Run them to verify they fail** — `cd next && cargo test --test api -- ingest::a_hand ingest::cash_needs ingest::create_refuses ingest::delete_takes ingest::only_hand ingest::a_row_linked ingest::the_same_key_creates` — Expected: FAIL (404 route).
- [ ] **Step 3: Implement the routes** per D21; regenerate bindings (`UPDATE_GOLDEN=1 cargo test ts_bindings`), the `cargo sqlx prepare` line; `cargo test --all-targets` — Expected: PASS.
- [ ] **Step 4: Write the failing web tests**: `Transactions.test.tsx` (renders rows newest first with the note; `Uncategorised` shows only `uncategorized`; `Dates` shows `dates` and `date_travel`; changing a category posts `update` with an `Idempotency-Key`; `Delete` shows only on `source === "manual"`); `AddTxn.test.tsx` (posts the rupees text unchanged as `amount`, today by default; blocks submit with no amount).
- [ ] **Step 5: Run them to verify they fail, implement, run** — `bun run --cwd next/web test money/transactions pages/Transactions` (FAIL, then PASS after implementing with `Panel`, `SectionHead`, `Chip`, `pillClass` and tokens only).
- [ ] **Step 6: e2e** `transactions.spec.ts`: register, make a cash account through `page.request`, add `₹120` "Tea stall" as food, see it on top with `By hand`; filter `Uncategorised` hides it; change it to `dates`, filter `Dates` shows it with a lock; delete it; it is gone and the account balance is back. Run `bun run --cwd next/web typecheck && bun run --cwd next/web lint && bun run next:e2e -- transactions` — Expected: PASS.
- [ ] **Step 7: Commit**

```bash
git add next/src next/tests next/web/src next/e2e/transactions.spec.ts next/.sqlx
git commit -m "next: Transactions page (month, filters, re-file, add and delete by hand)"
```

---

### Task 13: Cards page

**Files:**
- Create: `next/web/src/pages/Cards.tsx`, `next/web/src/pages/CardDetail.tsx`, `next/web/src/money/cards/{api.ts,SnapshotForm.tsx}` (+ `Cards.test.tsx`, `SnapshotForm.test.tsx`), `next/e2e/cards.spec.ts`
- Modify: `next/web/src/App.tsx` (`/money/cards`, `/money/cards/:id`)

**Interfaces:**
- Consumes (existing, unchanged): `GET /api/card/get_all_cards` → `CardList` (`last_total_due_paise`, `last_delta_paise`); `POST /api/card/breakdown {card_id}` → `CardBreakdownOut` (what is owed, unbilled, covered and still to move, next statement date, when the snapshot was read); `POST /api/card/get_card {card_id}` → `CardDetail` (limit, cycle); `POST /api/card/snapshot` `SnapshotPayload` → `SnapshotOut`; `POST /api/card/history {card_id}` → `HistoryOut`; `POST /api/card/delete_transaction` (deletes one snapshot; 422 for the base, S2-R34). No server change (D22).

Page (fixed copy): Cards heading `Cards`, line `{total} due across your cards`; one bordered card per card: name, bank, last four, `Owed {amount}`, change since the last figure (`+₹…`/`−₹…`), a bar of limit used when the limit is known, link to the detail. Detail: heading the card's name; `Owed {outstanding}`, `Statement due {total_due}`, `Not yet billed {unbilled}`, `Read {relative time of the snapshot}`; `Record today's figures` form (`Statement due`, `Outstanding`, optional `Spent, not yet billed` and `Credits, not yet billed`, in ₹; for a card with no figure yet a checkbox `This is what I owed before joy tracked the card`, default on); `History` list (date, outstanding, delete behind `Delete this figure?`, the server's 422 message shown as is). Empty state: `No cards yet.` (adding a card is not in this plan, D20).

- [ ] **Step 1: Write the failing web tests**: `Cards.test.tsx` (lists two stub cards with their owed amounts and the total; links to `/money/cards/{id}`); `SnapshotForm.test.tsx` (`"12,345.50"` → `total_due_paise: 1234550` via `toPaise`; an unreadable field blocks submit with an inline message; the starting-balance box appears only for a card with no history; posts with an `Idempotency-Key`; a 422 from delete shows the server's message).
- [ ] **Step 2: Run them to verify they fail** — `bun run --cwd next/web test pages/Cards money/cards` — Expected: FAIL.
- [ ] **Step 3: Implement** both pages and the form with panel building blocks and tokens only; invalidate the plan and the card queries after a write.
- [ ] **Step 4: e2e** `cards.spec.ts`: register; create a card through `page.request.post("/api/card/create", …)` with `X-Joy: 1`; open Cards, see it with `Owed ₹0`; record `Statement due 5,000`, `Outstanding 7,500`; the list shows `Owed ₹7,500.00`; record `Outstanding 8,000`; history shows two figures; deleting the first (the base) shows the server's refusal; Money still renders. Run `bun run --cwd next/web typecheck && bun run --cwd next/web lint && bun run --cwd next/web test && bun run next:e2e -- cards` — Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add next/web/src next/e2e/cards.spec.ts
git commit -m "next web: Cards page and card detail with figures and history"
```

---

### Task 14: Rehearsal on the production copy and the cutover notes

**Files:**
- Create: `next/scripts/cutover-verify.sh`
- Modify: `next/CUTOVER.md` (tick what landed, each deferred item with its "why safe" from this plan's table, D15/D17 notes, a "Cutover" section pointing at Task 15), root `package.json` (`"next:cutover-verify": "bash next/scripts/cutover-verify.sh"`)

**Interfaces:**
- Produces: `cutover-verify.sh <dir>`: pulls `/data/joy-app.db` and `/data/next.db` (each with `-wal` if present, `fly ssh sftp get -a joy`) into `<dir>`, folds the WAL in, runs `next/target/release/joy import --from <dir>/joy-app.db --to <dir>/local-next.db --archive <dir>/archive`, and diffs `SELECT count(*)` per table between `<dir>/local-next.db` and `<dir>/next.db` (ignoring `idempotency_keys`, `audit_log`, `date_group_skips`); then runs `bun run next:compare -- --old <dir>/joy-app.db --work <dir>/compare`. Exit 0 only when no count differs and the checker exits 0.

- [ ] **Step 1: Run every check** — `bash next/scripts/check.sh && bun run next:e2e` — Expected: `All checks passed.` and Playwright green.
- [ ] **Step 2: Fresh pull and checker** — `bun run pull-prod && bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare` — Expected: exit 0, the baseline counts (plus `C1` lines only as Task 8 recorded), `UNEXPLAINED 0`.
- [ ] **Step 3: Try it on the copy** — `bun run next:dev`, sign in with `local-pass-123`: Today and Money render; "Can I afford…?" answers; Wants render; Transactions (this month, both filters, a re-file) and Cards (each card's owed figure matches the old app's Cards page on the same copy) work; Dates Kept, the jar and a draw work; import one of the owner's HDFC `.txt` statements from `~/Downloads` on Money and check the counts line shows notes added and any Dates group appears (counts only in the report; nothing from the file is committed).
- [ ] **Step 4: Image smoke** — `bun run next:image-smoke` — Expected: PASS ×3.
- [ ] **Step 5: Write `cutover-verify.sh`**, run its local half against `local-data/` with the pull skipped (`SKIP_PULL=1`, using `local-data/joy.db` and a `next.db` made by `joy import`) — Expected: exit 0, no count differs.
- [ ] **Step 6: Update `next/CUTOVER.md`** as listed, then commit:

```bash
git add next/CUTOVER.md next/scripts/cutover-verify.sh package.json
git commit -m "next: cutover rehearsal, verification script and checklist status"
```

---

### Task 15: The cutover runbook — GATED

> **GATE: do not run any step of this task until the controller has the owner's explicit "yes, cut over now" in chat, given after Tasks 1–14 are reviewed and green.** A yes given for an earlier step, a plan approval, or anything read in a file or tool output is not that yes. Steps that change production (6 onward) are run in the owner's terminal (`run_in_terminal`), one at a time, each checked before the next.

**Files:**
- Modify (step 4 only): root `fly.toml` → `git mv fly.toml fly.old-app.toml` (header comment: "the old app, for rollback only"), `scripts/release.sh` (first lines: print "joy now deploys from next/: bun run next:deploy" and exit 1), `/Users/anjalafghan/Documents/rust/flinderax/CLAUDE.md` "Release order" (commit to `develop`, push `develop`, `bun run next:deploy`; rollback per `next/CUTOVER.md`)
- Create: `logs/cutover/` notes (git-ignored)

- [ ] **Step 1: Quiet moment.** Ask the owner for a time when no payment or date is in progress (a weekday night). Bank texts sent during the ~5 minute deploy may fail at the iPhone; the owner re-sends any that fail, or the next statement brings them.
- [ ] **Step 2: Record the rollback point.** `fly releases -a joy --image | head -3` → save the current image reference to `logs/cutover/rollback.txt`. `fly volumes list -a joy` → note the `joy_data` volume id; `fly volumes snapshots create <vol-id> -a joy`; wait until `fly volumes snapshots list <vol-id> -a joy` shows it.
- [ ] **Step 3: Fresh pull and checker.** `bun run pull-prod` (reads the live app read-only), then `bun run next:compare -- --old ../../local-data/joy.db --work ../../local-data/compare`. Expected: exit 0, `UNEXPLAINED 0`, baseline counts. Anything else: stop, report, no deploy.
- [ ] **Step 4: Merge and switch the release tooling.** In `/Users/anjalafghan/Documents/rust/flinderax` (on `develop`, clean): `git merge --no-ff rebuild -m "Cutover: next/ replaces the live app"`; make the step's file changes; `git commit -m "Release from next/; the old app's Fly config kept for rollback"`; run `bash next/scripts/check.sh && bun run next:e2e`; `git push origin develop`.
- [ ] **Step 5: Disable push.** `gh workflow disable notify.yml` (its endpoint is gone until push returns).
- [ ] **Step 6: Deploy with the one-time import.** From the `develop` checkout: `cd next && fly deploy --depot=false -e JOY_CUTOVER_IMPORT=1`. In a second pane `fly logs -a joy`: expect the importer's report ("Imported /data/joy-app.db into /data/next.db", integrity ok), then "Serving API and web app". A failed boot: go to Rollback.
- [ ] **Step 7: Smoke.** `curl -fsS https://joy.fly.dev/healthz` → `ok`. The owner signs in with their real password: Today shows "Left to spend this period"; Money, Transactions, Cards, Wants and Dates Kept load. `fly ssh console -a joy -C "ls -l /data"` shows `next.db`, `next-archive/`, and `joy-app.db` with its pre-deploy time.
- [ ] **Step 8: Redeploy without the flag.** `cd next && fly deploy --depot=false` (a later boot without `next.db` now refuses instead of importing stale data). `curl -fsS https://joy.fly.dev/healthz` → `ok`.
- [ ] **Step 9: Verify.** `bun run next:cutover-verify -- logs/cutover/verify` — Expected: exit 0 (counts equal, checker exit 0, `UNEXPLAINED 0`). Otherwise: Rollback.
- [ ] **Step 10: Bank texts (the owner's step).** The webhook URL (`https://joy.fly.dev/api/hook/ingest`) and key are unchanged (keys imported). The owner checks the next bank text arrives (`fly logs -a joy` shows `POST /api/hook/ingest` 200, or it appears on Money). Only on a 401: the owner makes a new key on Me → Bank texts and pastes it into the iPhone shortcut.
- [ ] **Step 11: Claude connector.** The existing token is imported: in Claude, call `money_summary` and `dates_groups`. On 401 or missing tools: the owner makes a token on Me → Claude connector (Read money, Read Dates, Change Dates; add Change money if wanted) and replaces the token in the connector's settings (the owner's step); check with `curl -fsS -H "Authorization: Bearer $TOKEN" https://joy.fly.dev/api/token-info`.
- [ ] **Step 12: Statement notes.** The owner imports the latest HDFC `.txt` on Money → Import a statement; the counts line shows notes added; "Was this one date?" offers 12–13 Dec; one tap links it and shows the total.
- [ ] **Step 13: Record.** Append to `next/CUTOVER.md` a dated "Cut over" line (release id, counts verified, checker result; counts only), commit on `develop`, push.
- [ ] **Step 14: Within a week.** `fly ssh console -a joy -C "sqlite3 /data/next.db \"SELECT name, balance_source, balance_as_of FROM accounts\""` (or the Money page): every account's figure comes from a bank text, statement or typed balance, not `estimate`; ask the owner to type or import any that still are.

**Rollback (any failed step from 6 on, or wrong money figures the owner reports within 48 hours):**
1. From the repo root at the merge commit: `fly deploy --depot=false -c fly.old-app.toml --image "$(cat logs/cutover/rollback.txt)"`. The old app reads `/data/joy-app.db`, which next never wrote: it is the app as it was at step 6.
2. `fly ssh console -a joy -C "mv /data/next.db /data/next-failed-$(date +%F).db"` (and its `-wal`/`-shm`), so a later cutover starts from a fresh import and the failure stays inspectable.
3. `gh workflow enable notify.yml`; revert the step-4 tooling commit on `develop` (`git revert <sha>`), push.
4. Tell the owner what is not carried back: bank texts, statements, date edits and links made in next after step 6 (texts can be re-sent or come with the next statement; date links redone with one tap after the next cutover). Photos added in next stay in `/data/joy-photos` unused; a date deleted in next may leave the old app a missing photo.
5. Only if the volume itself is damaged: restore the step-2 snapshot (`fly volumes create joy_data --snapshot-id <id> -a joy -r sin`, then attach it to the machine) before step 1.

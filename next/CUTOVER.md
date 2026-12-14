# Cutover checklist (Stage 5)

What has to be true before the rebuilt app (`next/`) replaces the old one in production. Each item
was left out of Stage 1 on purpose; tick it off when it lands.

## Housekeeping the old app did that next does not yet

- [x] **Schedule `idempotency::prune`**: done (money-first cutover Task 10): `http/housekeeping.rs`
      runs it once per local day, started by the first signed-in request.
- [x] **Backups**: done (Task 10): the daily `VACUUM INTO` copy `next-YYYY-MM-DD.db` in `BACKUP_DIR`
      (default `backups-next` beside the database; keep `BACKUP_KEEP`, default 7; only `next-*.db`
      is pruned), and `/api/internal/backup/{run,photos,photos/{name}}` + `/api/internal/errors`
      under `BACKUP_RUN_TOKEN`. Fly volume snapshots stay on. Photos are listed per couple folder
      under flat names `<couple id>~<file>` (the old app listed none); pull them with
      `next/scripts/pull-backup.sh` (Task 15 points the owner's daily job at it).
- Deferred: **a `server_errors` writer**. The table exists (and is on the export deny list) but
      nothing counts per-route 5xx into it yet. Why safe: diagnostics only; `/api/internal/errors`
      answers the table (empty until a writer exists), so `pull-backup.sh` still finishes.

## Environment

- [x] Settings the old app reads that next ignores today, each to be ported or dropped on purpose:
      `VAPID_PRIVATE_KEY`, `VAPID_CONTACT`, `PUSH_RUN_TOKEN` (push digests), `JOY_MCP_ENTRY`,
      `JOY_MCP_BUN`, `JOY_MCP_PORT` (the MCP proxy), `BACKUP_DIR`, `BACKUP_KEEP` (backups).
      `BACKUP_DIR`, `BACKUP_KEEP`, `BACKUP_RUN_TOKEN` (else `PUSH_RUN_TOKEN`) done (Task 10).
      `JOY_MCP_*` done (money-first cutover Task 6: read in `config.rs`, used by
      `http/mcp_proxy.rs`; the image ships Bun and `next/mcp`, Task 11). Deferred with push (the
      owner's decision of 13 Dec): `VAPID_PRIVATE_KEY`, `VAPID_CONTACT`, `PUSH_RUN_TOKEN` as a push
      setting (it stays the fallback for `BACKUP_RUN_TOKEN`). Why safe: next sends no notifications,
      and Task 15 disables the GitHub `Notify` workflow so it does not fail twice a day.
- [x] **A next `Dockerfile` and Fly config** that set **both** `TZ=Asia/Kolkata` and
      `JOY_UTC_OFFSET_MINUTES=330`. `serve` refuses to start when the process time zone and the
      offset disagree (the Date Jar's SQL still reads `'localtime'`). Done (money-first cutover
      Task 11): `next/Dockerfile` (native cross-build, Bun + `next/mcp` with `JOY_MCP_ENTRY`),
      `next/fly.toml` (app `joy`, volume `joy_data`, database `/data/next.db`), and
      `next/docker-entrypoint.sh`, which imports `/data/joy-app.db` only on the cutover boot
      (`fly deploy -e JOY_CUTOVER_IMPORT=1`), through `next.db.importing` renamed on success, and
      otherwise refuses to start without `/data/next.db`. `bun run next:image-smoke` boots the image
      on a copy of the production pull. Week recording (`db::week::WEEK_FREEZE_LIVE`) ships off
      until Stage 4 resumes.

## Importer

- Want goals arrive as envelopes with `monthly_paise` NULL; no figure changes (Stage 3 checker run).

- The import relinks every imported "I moved" tap once (S3-R11, report line `taps_relinked`): the
  links between taps and bank rows are worked out from the facts (S3-R6/R9/R10), so a write after
  cutover changes nothing. On the production copy this reworks 5 Dec: 2 taps both on one larger
  transfer, their 2 old cover rows (no share) gone, and the smaller transfer and the ₹2 past the
  taps counted as extra savings moved (dated when the pair arrived), not card money. Balances do
  not change; the checker shows no figure different from the old app for it.

- Card figures typed for "the end of the day" (money-first cutover Task 8, owner's ruling of
  13 Dec): an imported card snapshot stored at exactly 23:59:00 or 23:59:59 UTC is no time the old
  app wrote on its own (statement snapshots are 18:29:59 UTC, typed ones the clock's), so it is
  read as typed by hand for the end of that UTC day and re-dated to the end of the same calendar
  day in local time (`…T18:29:59Z` at +05:30), where the old app counted it. Matched by that rule
  only, never by id or amount; report line `card_snapshots_end_of_day_redated`. On the production
  copy this is 1 snapshot (30 Nov, payday): read by local day it would have fallen on 1 Dec and
  moved the current period's card base back to an older snapshot. If that figure really was the
  bank's on the morning of 1 Dec, this period's card spending reads from a later base, as the old
  app does today.

- [x] `fsync` the archive directory after writing `removed-<day>.json` / `pending-<day>.json`
      (money-first cutover Task 9, `import/archive.rs`).
- [x] Refuse when `<from>-journal` exists beside the old database: a hot rollback journal means the
      copy was taken mid-transaction (Task 9; the entrypoint copies a `-journal` too, so the import
      sees it and refuses).
- [x] Fail on a non-finite REAL (NaN, ±inf) instead of copying it (Task 9).
- [x] Fail on export decode errors (Task 9): `http/export.rs` answers 500 instead of writing `null`.
      Checked on real data (preflight F-I11): `GET /api/export` answers 200 for every user of the
      production copy in the Task 14 rehearsal; `cutover-verify.sh` checks it again after cutover.
- Deferred (D15): **re-import the PENDING tables** `analyses`, `dismissed_recurring`, `card_events`,
      `card_running_state` (recorded in `pending-<day>.json`; `reminder_feeds` is imported since
      Stage 2). Why safe: the money engine reads none of them (it reads `card_snapshots`;
      `card_events`/`card_running_state` are the old running total, STAGE2_NOTES P11;
      `dismissed_recurring` feeds the unported bill suggestions; `analyses` belonged to the dropped
      `save_analysis`), and `/data/joy-app.db` stays untouched on the volume as their source.
- [ ] Imported balances start as `balance_source = 'estimate'` bases (the old app's own reckoning);
      the first bank Avl Bal or statement after cutover replaces each (R19). A runbook check: Task
      15 step 14 checks every account has a real figure within a week of cutover.

## Money engine

- [ ] **The side-by-side checker shows no unexplained difference on a fresh pull**: `bun run
      pull-prod`, then `bun run next:compare -- --old ../../local-data/joy.db --work
      ../../local-data/compare` exits 0 (rules in `next/compare/allow.txt`; Stage 2's run is in
      `STAGE2_NOTES.md`). Task 14 (14 Dec): on the 9 Dec copy, exit 0 at the baseline (`G1` ×6,
      `R:S2-R29` ×6, `R:S2-R40` ×12, `UNEXPLAINED` 0). On the fresh pull of 14 Dec, exit 1:
      `UNEXPLAINED` ×12, all `pots.spending.free` for one user on 18–29 Aug (the days and amount of
      the existing `R:S2-R40` spread line), and `G1` ×4. Cause: the spending account's real balance
      figure was re-set after 9 Dec, and past days are replayed from today's base, so on those days
      the spending account's free money, not the pot, now decides `free`, and the R40 difference
      shows through it; reverting only that account row gives back the exact baseline. Waiting for a
      ruling (extend the R40 line to `pots.spending.free`, or not); allow.txt is unchanged. Task 15
      step 3 runs the checker again right before the deploy, and `cutover-verify.sh` on the frozen
      file after it.
- [x] **Must fix: card snapshots are read by UTC day** while periods are local days (inherited
      from the old app): a 01:30 IST snapshot counts as the day before. Read snapshot days with the
      bound offset everywhere (`spent_for_card` and the delete base together). Both engines agree
      today, so the checker does not show it. (Money-first cutover Task 8: `db::money::cards`
      dates every snapshot, the card's added day and its last update by `local_day_of` under the
      configured offset, in `card_snaps`, `spent_this_period`, `load_breakdowns` and the delete
      guard; the importer re-dates end-of-day figures, below. The checker stays at its baseline.)
- Deferred: Stage 5's `/api/import` covers `reserve_answers`, `reserve_before_answers` (with
      `undated_paise`), `balance_checks` and `balance_figures` (S2-R49 M4; `balance_figures`
      binds `created_at` from the app clock since migration 0011, so the import writes it too).
      Why safe: next has no `/api/import` yet and the owner does not use it; recovery is the daily
      copy, `pull-backup.sh` and Fly volume snapshots; tokens can never reach it (D9).
- Known, accepted (preflight M2): a date counts in its own calendar month for Dates
  (`jar::db::spent_in_month`), not in its payments' pay period. A group confirmed on 30 Nov is
  November's Dates spending even when its payments fall in the period that began on payday. This
  predates "Was this one date?", which makes it routine; pinned by
  `a_group_on_the_last_of_the_month_counts_in_that_month`.

## Privacy

- [x] **Export**: `dates.nights` rows (`joy_regular_visits`) carry `history_id` and `plan_b`, which
      may name a date still sealed for the person exporting. Done (Task 9): both are nulled when
      they point at a date or slip sealed for the exporter (`dates.plan_b` too).
- Known, accepted (preflight M8): a `dates:read` token reads the caller's own payment notes and
  card or account names through `GET /api/dates/groups`, as `/history/{id}/candidates` already
  shows their payments. Never the partner's. The connector's description says so (Task 6).

## Time

- Deferred: replace the Date Jar's `'localtime'` SQL (`jar/db/*`, `jar/api/year.rs`, `month.rs`,
      `middle.rs`, `pending.rs`, `money.rs`, `txn_link.rs`) with day parameters from
      `AppState::today` / the configured offset, so nothing depends on the process `TZ`; then the
      startup TZ check can go. Why safe: Fly sets `TZ=Asia/Kolkata`, and `serve` refuses to start
      when `TZ` and `JOY_UTC_OFFSET_MINUTES` disagree, so the SQL reads the right day.
- Deferred: the money engine still reads two Date Jar queries on the process clock: `jar::db::spent_in_month`
      (`'localtime'`) gives `DatesIn.spent`, and `jar::money::local_payload` (`'localtime'`,
      `unixepoch()`) gives the months behind `DatesIn.budget`. A past-day replay (the checker) sees
      today's Dates figures until they take the day and offset as parameters. Why safe: only
      past-day replays are affected, which the checker corrects (S2-R43); the live app reads today.

## Carried from Stage 1 (see `STAGE1_NOTES.md`)

- [x] `dates_saving` (the trips RD's monthly payment) comes back with commitments in Stage 2;
      `/api/joy/summary` and `/api/joy/settle` differ from the old app by exactly that until then.
      (Stage 2 Task 4: `jar::money::dates_saving` reads commitments into accounts kept for Dates.)
- [x] `money::dates_month` and the Dates money pieces that read commitments (Stage 2 Task 4:
      `jar::money::{dates_month, partner_covers, planned_dates}` on one connection, read by the
      money loader).
- [x] `card_emis`: booking the EMI itself when a card buy is converted (today only the purchase is
      re-filed `emi_purchase`). (Stage 2 Task 7: `db::ingest::book_card_emi`, once per card,
      principal, monthly amount and months.)
- [x] Holder names (`user_settings.holder_names`): `db::ingest::holder_names` returns none until the
      settings come over, so money to or from the holder's own name is not yet a transfer. (Stage 2
      Task 7: read from `user_settings`, one per line as the old app saved them, or comma-separated.)
- [x] Scoped API tokens (`api_tokens`, `/api/tokens`, the MCP): money-first cutover Task 5
      (`http/tokens/`, the token branch of `auth::require_session`; every write audited by route
      template; `tests/api/tokens.rs::every_api_route_has_a_token_decision` walks every route table).
- [x] The Claude connector at `/mcp`: money-first cutover Task 6 (`http/mcp_proxy.rs`, the
      connector ported to next's API in `next/mcp`, with `dates_groups`, `dates_create_custom` and
      `dates_link_transactions`; the tools dropped for now are D10's).

## Migrations (D17)

- From the cutover, every migration applied on `joy` is immutable, `20270101000014_good_week.sql`
  and `20270101000015_money_first_cutover.sql` included. Resumed Stage 4/5 work adds new
  migrations (named after the newest file) and never edits one already in `next/migrations/`.

## Cutover

The runbook is Task 15 of `docs/superpowers/plans/2026-12-13-money-first-cutover.md`, gated on the
owner's explicit yes. What it relies on from here:

- **Rehearsal (Task 14, 14 Dec 2026)** on a fresh pull of production and on the 9 Dec copy: the
  image (`next/Dockerfile`, linux/amd64) booted with `JOY_CUTOVER_IMPORT=1` on a copy laid out as
  the volume, limited to the Fly machine (`--memory=256m --memory-swap=256m --cpus=1`). On both copies: the import
  read a copy (54 tables, none with old != new; integrity and foreign keys ok), the old file stayed
  byte-identical with nothing new beside it, `/healthz` 200 within 4 s, no second import on a
  restart with or without the flag, and every user signs in; Money ("Can I afford…?" answers),
  Transactions (both filters), Cards (each card's page) and "Was this one date?" load; `GET
  /api/export` 200 for every user. The import alone: under 1 s, peak 41 MiB (the container's
  cgroup); the serving process peaked at 142 MiB RSS after six sign-ins and every page (amd64 under
  emulation on a Mac, so an upper bound). `cutover-verify.sh` passed every check but the checker.
- **`bun run next:cutover-verify -- logs/cutover/verify`** (runbook step 9, `next/scripts/cutover-verify.sh`)
  pulls `/data/joy-app.db` and `/data/next.db` read-only and passes only when: the frozen
  `joy-app.db` has the sha256 the cutover boot logged; a local import of it gives the same report
  (per-table old and new counts, and the repairs) as the cutover boot's; that import left nothing
  beside its source (T9-shm); `GET /api/export` answers 200 for every user on it (F-I11); and the
  checker exits 0 on it. **Runbook step 6 must save the deploy's `fly logs -a joy` output to
  `logs/cutover/import-report.txt`**: that is the cutover boot's report (`IMPORT_REPORT=` for another
  file). Live table counts of `next.db` against the local import are printed as information only,
  never a rollback trigger (preflight F-C4): settle and bank texts change them on first use.
- Run it from the commit that was deployed (it builds `next/target/release/joy` from the checkout),
  on the same local day as the cutover if possible: a few repairs depend on the import's day (week
  ticks after the import day, the treat jar's start), so on another day a repairs difference is a
  warning to read line by line, not a failure; the per-table counts must still match.
- `bun run pull-prod` reads only the old `/data/joy-app.db` (and `/data/backups`): after the cutover
  it pulls the frozen old data, not next's (preflight F-I10). Use `next/scripts/pull-backup.sh` for
  next's data until pull-prod gains a `next.db` mode.

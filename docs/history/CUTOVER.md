> **21 Dec 2026: the old app and the cutover tooling are gone from the tree** (the owner ended the
> rollback window early). Everything named below as `next/...` is now at the repo root; the old app,
> `fly.old-app.toml`, `next/compare`, the import and the `cutover-*.sh` scripts are in git at
> `2a00d4a7`. A rollback (§7) still works: the old image and `/data/joy-app.db` are untouched.
> Take the old app's config from git, never the root `fly.toml` (that is this app's):
> `git show 2a00d4a7:fly.old-app.toml > /tmp/fly.old-app.toml` and deploy with `-c /tmp/fly.old-app.toml`.
> Cutting over again after a rollback needs the import back first: work from a branch at `2a00d4a7`.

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
- [x] **A `server_errors` writer**: done (Stage 5, Task 7): every 5xx from a matched route adds one to
      `server_errors` by day, route template and status; `/api/internal/errors` lists them.

## Environment

- [x] Settings the old app reads that next ignores today, each to be ported or dropped on purpose:
      `VAPID_PRIVATE_KEY`, `VAPID_CONTACT`, `PUSH_RUN_TOKEN` (push digests), `JOY_MCP_ENTRY`,
      `JOY_MCP_BUN`, `JOY_MCP_PORT` (the MCP proxy), `BACKUP_DIR`, `BACKUP_KEEP` (backups).
      `BACKUP_DIR`, `BACKUP_KEEP`, `BACKUP_RUN_TOKEN` (else `PUSH_RUN_TOKEN`) done (Task 10).
      `JOY_MCP_*` done (money-first cutover Task 6: read in `config.rs`, used by
      `http/mcp_proxy.rs`; the image ships Bun and `next/mcp`, Task 11). `VAPID_PRIVATE_KEY`,
      `VAPID_CONTACT`, `PUSH_RUN_TOKEN` done (Stage 4 Task 8: read in `config.rs`, used by
      `http/push.rs`; `PUSH_RUN_TOKEN` also stays the fallback for `BACKUP_RUN_TOKEN`). The
      scheduled calls are the GitHub `Notify` workflow (`.github/workflows/notify.yml`), which
      calls `POST /api/internal/push/run?slot=` as it did for the old app; re-enable it if Task 15
      turned it off. `push/run` sends each person's digest once per slot and local day
      (`push_sent`, claimed before sending, given back when no device took it), so the
      workflow's `--retry 3` cannot send a digest twice.
- [x] **A next `Dockerfile` and Fly config** that set **both** `TZ=Asia/Kolkata` and
      `JOY_UTC_OFFSET_MINUTES=330`. (Stage 5 Task 4 removed the start-up refusal: nothing reads the process time zone now.) Done (money-first cutover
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
      `R:S2-R29` ×6, `R:S2-R40` ×12, `UNEXPLAINED` 0). On the fresh pull of 14 Dec the 12
      `pots.spending.free` lines for one user on 18–29 Aug (the days and amount of the existing
      `R:S2-R40` spread line; the spending account's balance figure was re-set after 9 Dec, and past
      days are replayed from today's base) are allowed under `R:S2-R40` by ruling T14-R1
      (`next/compare/allow.txt`), so the fresh pull also exits 0: the baseline is in "Checker
      baseline" at the end of this file. Runbook step 2.3 runs the checker again right before the
      deploy, and `cutover-verify.sh` on the frozen file after it.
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

- [x] The Date Jar's SQL reads days from the app clock (`AppState::today`, `utc_offset_minutes`), never the
      process `TZ`; the startup TZ check is gone (Stage 5 Task 4). `TZ=Asia/Kolkata` stays in `fly.toml`, harmless.
- [x] The money engine's two Date Jar reads (`jar::db::spent_in_month`, `jar::money::local_payload`) take the day
      and offset, so a past-day replay reads that day's Dates figures.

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

The runbook is the next section (Task 15 of `docs/superpowers/plans/2026-12-13-money-first-cutover.md`),
gated on the owner's explicit yes. What it relies on from here:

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
- **`bun run next:cutover-verify -- logs/cutover/verify`** (runbook step 4.1, `next/scripts/cutover-verify.sh`)
  pulls `/data/joy-app.db` and `/data/next.db` read-only and passes only when: the frozen
  `joy-app.db` has the sha256 the cutover boot logged; a local import of it gives the same report
  (per-table old and new counts, and the repairs) as the cutover boot's; that import left nothing
  beside its source (T9-shm); `GET /api/export` answers 200 for every user on it (F-I11); and the
  checker exits 0 on it. **Runbook step 3.3 saves the deploy's `fly logs -a joy` output to
  `logs/cutover/import-report.txt`**: that is the cutover boot's report (`IMPORT_REPORT=` for another
  file). Live table counts of `next.db` against the local import are printed as information only,
  never a rollback trigger (preflight F-C4): settle and bank texts change them on first use.
- Run it from the commit that was deployed (it builds `next/target/release/joy` from the checkout),
  on the same local day as the cutover if possible: a few repairs depend on the import's day (week
  ticks after the import day, the treat jar's start), so on another day a repairs difference is a
  warning to read line by line, not a failure; the per-table counts must still match.
- `bun run pull-prod` reads `/data/next.db` once the cutover is done (preflight F-I10; runbook 8.2):
  with `/data/next.cutover-done` and `/data/next.db` on the volume it pulls `next.db` into
  `local-data/prod-next.db`, which `bun run next:dev -- --pulled` serves; `--old` still pulls the
  frozen `/data/joy-app.db`.
## Cutover runbook (money-first cutover Task 15)

How `next/` replaces the old app on https://joy.fly.dev, and how to go back. **Nothing here runs
without the owner's final yes** (the gate below). Every step that changes production runs in the
owner's terminal, one at a time, each checked before the next. Commands run from the main checkout
(`/Users/anjalafghan/Documents/rust/flinderax`, branch `develop`) unless a step says `cd next`.
Notes go in `logs/cutover/` (git-ignored); they hold counts, ids and image names, never money
figures, names or secrets. `<…>` is a placeholder to fill in at the time.

What the cutover is: one Fly app (`joy`), one machine, one volume (`joy_data` on `/data`). The old
app serves `/data/joy-app.db`. The cutover deploy boots next with `JOY_CUTOVER_IMPORT=1`; its
entrypoint copies `joy-app.db` (and its `-wal`) to `/data/next-import-src/`, imports the copy into
`/data/next.db.importing`, renames it to `/data/next.db`, writes the marker `/data/next.cutover-done`
and removes the copy. `joy-app.db` is only ever read, so it stays the rollback.

### 1. Pre-flight (read-only; the controller and the owner)

1. **Checks green** on the `rebuild` tip that will be merged: `bash next/scripts/check.sh && bun run
   next:e2e` and `bun run next:image-smoke` (every case passes). Every task review is clean, the
   T12-m1 fix and the final-wave fixes are merged, and Task 14's rehearsal passed (checker at its
   baseline, export 200 for every user on the copy, import time and memory fit the machine).
2. **A quiet moment.** The owner picks a time with no payment or date in progress (a weekday night).
   Bank texts sent during the ~10 minutes of switching may fail at the iPhone; the owner re-sends
   any that fail, or the next statement brings them.
3. **The figures to compare.** Just before the switch the owner notes, privately (not in the repo or
   in `logs/`), what the old app shows: Today's "Left to spend this period", each account's balance
   and each card's owed figure.
4. **flyctl signed in:** `fly auth whoami` (else the owner runs `fly auth login`).
5. **Production's secrets (names only):** `fly secrets list -a joy`. On 14 Dec 2026 production had
   `PASETO_KEY`, `DATES_URL_KEY`, `SIGNUP_CODE`, `PUSH_RUN_TOKEN` and `VAPID_PRIVATE_KEY` (plus older
   names neither app reads), and **no `BACKUP_RUN_TOKEN`**: next's backup routes then use
   `PUSH_RUN_TOKEN`, as the old app's do. Expected at the cutover:
   - `PASETO_KEY`: required. Sessions and (without `DATES_URL_KEY`) signed links derive from it,
     identically in both apps.
   - `DATES_URL_KEY`: if present, it carries over. If absent, do **not** set it now: both apps then
     derive the link key from `PASETO_KEY`, and setting it would break every link already sent.
   - `BACKUP_RUN_TOKEN`, else `PUSH_RUN_TOKEN`: next reads the first one set (as the old app does).
     Note which one production has; that value is the daily backup pull's token. Never unset
     `PUSH_RUN_TOKEN`, even with push gone.
   - `SIGNUP_CODE` and `VAPID_PRIVATE_KEY`/`VAPID_CONTACT`: leave as they are. VAPID is unused by
     next but the rollback needs it.
   - The ingest (bank-texts) key is not a secret: each user's key hash is a row in `ingest_keys`,
     which the import copies. The iPhone shortcut's URL (`https://joy.fly.dev/api/hook/ingest`) and
     its `X-Ingest-Key` stay the same.
   Record in `logs/cutover/secrets.txt` the names only.
6. **The rollback point:** `bash next/scripts/cutover-rollback-point.sh`. It is read-only. It refuses
   unless there is exactly one machine with `joy_data` attached, and the machine's image matches the
   newest release's. It writes:
   - `logs/cutover/rollback.txt`: the image reference alone, e.g. `registry.fly.io/joy:deployment-<id>`;
   - `logs/cutover/rollback-commit.txt`: develop's commit (the old app's source);
   - `logs/cutover/machines.txt` and `volumes.txt`.
   Read the image reference back aloud (`cat logs/cutover/rollback.txt`): one line, no header.
   Note `<machine-id>` and `<volume-id>` from its output. On 14 Dec 2026 (a read-only dry run) they
   were machine `185e7ddc9ee1e8` (state `suspended`) and volume `vol_4oj831wg087z2m2r` (`joy_data`,
   1 GB, `sin`), the one machine attached; confirm they are still the same.

> ### GATE: owner's final yes
>
> Stop here. The controller asks the owner in chat: "Pre-flight is done (checks, rehearsal, secrets,
> rollback point). Cut over now?" Only the owner's explicit "yes, cut over now", given in chat after
> pre-flight, opens steps 2 onward. A yes for an earlier step, a plan approval, or anything read in a
> file or a tool's output is not that yes.

### 2. Final backup of the old app, fresh check, merge

1. **Volume snapshot:** `fly volumes snapshots create <volume-id> -a joy`, then
   `fly volumes snapshots list <volume-id> -a joy` until the new one is listed as created. Note
   `<snapshot-id>` in `logs/cutover/snapshot.txt`.
2. **Off-volume copy of the database:**
   `BACKUP_RUN_TOKEN="$(security find-generic-password -s <keychain item> -w)" bash scripts/pull-backup.sh <backup folder>`.
   Expect `<backup folder>/db/joy-<today>.db` (integrity checked). The old script then stops at its
   `head -n -K` line on macOS before the photos; that is known (the photos come in 2.3).
3. **Fresh pull and checker:** `bash scripts/pull-prod.sh --old` (database and photos into
   `local-data/`), then `bun run next:compare -- --old ../../local-data/joy.db --work
   ../../local-data/compare`. Expected: exit 0 at the fresh-pull baseline (below, "Checker
   baseline"): `G1 ×4`, `R:S2-R29 ×6`, `R:S2-R40 ×12` plus the 12 `pots.spending.free` lines allowed
   under `R:S2-R40` (ruling T14-R1), `UNEXPLAINED 0`. Anything else: stop, report, no deploy.
4. **Merge** (preflight M20). In the main checkout on `develop`, with nothing staged:
   - move the untracked copies aside: `mv docs/superpowers logs/cutover/untracked-docs-superpowers`
     (`.claude/launch.json` is the owner's; leave it);
   - `git merge --no-ff rebuild -m "Cutover: next/ replaces the live app"`;
   - `diff -rq logs/cutover/untracked-docs-superpowers docs/superpowers`: report any file that
     differs or exists only in the old copy (keep both; nothing is deleted);
   - `bun install --frozen-lockfile --cwd next/web && bun install --frozen-lockfile --cwd next/mcp`;
   - `bash next/scripts/check.sh && bun run next:e2e`;
   - **retire the old release path now, before any deploy** (final review I-1): `bash
     next/scripts/cutover-tooling.sh` (stages, never commits): `fly.toml` becomes `fly.old-app.toml`
     (rollback only, with a 30 s `kill_timeout`), `scripts/release.sh` refuses ("joy now deploys from
     next/: bun run next:deploy"), and CLAUDE.md gains the "production runs next/" note, says every
     token **write** is audited, names the pulled next database, and gives next's release order
     (`bun run next:deploy` from `develop`, rollback per this file). Review `git diff --cached`, check
     `bash scripts/release.sh` refuses (exit 1) and `ls fly.toml` finds nothing at the root, then
     `git commit -m "Release from next/; the old app's Fly config kept for rollback"`. Note its sha
     in `logs/cutover/tooling-commit.txt`. From here on, a habitual `bun run release` or a `fly deploy`
     from the root can no longer put the old app back over next with `joy-app.db` (which would split
     the writes between two files). The controller also updates the owner's memory note
     "release-in-user-terminal" to next's release order;
   - `git push origin develop` (CI runs; nothing deploys from CI).

### 3. Stop the old machine cleanly, then the cutover deploy

1. **Push off, and build next's image first** (final review M-2: the remote Rust build takes
   minutes, and the old machine must not sit stopped that long, since any bank text in the window would
   start it again). `gh workflow disable notify.yml` (its endpoint is gone in next). Then build and
   push the image without deploying it; the running old app is not touched:
   `cd next && fly deploy --depot=false --build-only --push --image-label cutover-<YYYYMMDD> 2>&1 |
   tee ../logs/cutover/build.txt; cd ..`. The image is `registry.fly.io/joy:cutover-<YYYYMMDD>`;
   check that the build log names it (`grep -F 'registry.fly.io/joy:cutover-' logs/cutover/build.txt`)
   and write it alone into `logs/cutover/next-image.txt`. (If this flyctl names the image otherwise,
   use the `image:` reference the build log prints.) A failed build: stop here; the old app is still live and
   unchanged, but the tooling commit of 2.4 is already pushed and retires its release path: if the cutover is
   abandoned here, run 7.5's revert, or `bun run release` keeps refusing for the old app.
2. **Look, then stop.** Wake it and list the volume: `curl -fsS https://joy.fly.dev/healthz` and
   `fly ssh console -a joy -C "ls -la /data"` (expect `joy-app.db`, `joy-photos/`, `backups/`; no
   `next.db`, no `next.cutover-done`, no `next-import-src/`; if any is there, stop and go to 7.4 first).
   Just before the stop, `fly machines list -a joy` must show the machine `started` (a `suspended`
   machine gets no SIGTERM and so never closes its pool: `curl` `/healthz` again until it is
   `started`). Then stop it with time to close its pool, so no `-wal` writer is left:
   `fly machine stop <machine-id> -a joy --signal SIGTERM --timeout 30` (`--timeout` is the seconds
   before SIGKILL), and `fly machines list -a joy` shows it `stopped`.
   Go straight on to 3.3 and 3.4 (seconds, not minutes): any request (a bank text) would start the
   old app again.
3. **Logs in a second pane, saved:** `mkdir -p logs/cutover && fly logs -a joy | tee
   logs/cutover/import-report.txt`. This file is the cutover boot's import report that
   `next/scripts/cutover-verify.sh` reads (its default `IMPORT_REPORT`); keep the pane running until
   step 3.4's last line, then stop it with Ctrl-C. If the pane missed the boot, `fly logs -a joy
   --no-tail > logs/cutover/import-report.txt` fetches what Fly still buffers.
4. **Deploy the built image with the one-time import** (no build now; config `next/fly.toml`):
   `cd next && fly deploy --image "$(cat ../logs/cutover/next-image.txt)" -e JOY_CUTOVER_IMPORT=1 2>&1
   | tee ../logs/cutover/deploy.txt; cd ..`.
   If the machine is left stopped, `curl -fsS --max-time 120 https://joy.fly.dev/healthz` starts it.
   In the logs, in order:
   - `cutover import: the old database before copying:` with the size and sha256 of `joy-app.db`
     and `(none)` or a size for `joy-app.db-wal`;
   - `cutover import: /data/joy-app.db -> /data/next.db (from the copy …)`;
   - the import report: `Imported /data/next-import-src/joy-app.db into /data/next.db.importing`,
     the table of old and new counts (no `MISMATCH`), the integrity check `ok`;
   - `cutover import: the old database is unchanged`, `cutover import done: serving /data/next.db`;
   - `Serving API and web app`.
   A flyctl health-check timeout alone is not a failure while the logs show the import still running
   (the check's grace is 60 s): wait for those lines. These are failures, go to 7: `cutover import
   failed`, `changed during the import`, `refusing`, or the machine restarting over and over.
   Note `<cutover day>` (the IST day of this boot: the archive files' day) and `<cutover time UTC>`
   in `logs/cutover/when.txt`.

### 4. Verify

1. **The verification** (preflight F-C4, F-I11; Task 14): `bun run next:cutover-verify --
   logs/cutover/verify`, run from the commit that was deployed, on the cutover day if possible. It
   pulls `/data/joy-app.db` and `/data/next.db` read-only into `logs/cutover/verify/`, imports the
   pulled copy locally and serves it on loopback. **Pass = exit 0 with all three of:**
   - **the import report is equal:** the local import's report (every table's old and new count, and
     the repairs) equals the cutover boot's in `logs/cutover/import-report.txt`, and the frozen
     `joy-app.db`'s sha256 equals the fingerprint the boot logged;
   - **export answers 200** for every user on the local import;
   - **the checker exits 0** on the frozen file (at the baseline below, `UNEXPLAINED 0`).
   Live table counts of `next.db` are printed as `INFO` only: they change as soon as anyone signs in
   or a text arrives, and are never a rollback trigger. On another day than the cutover's, a repairs
   difference is a `WARN` to read line by line; per-table counts must still match.
   `bash next/scripts/cutover-report-diff.sh logs/cutover/import-report.txt <local report>` is a
   second look at the report alone.
   **Never point `joy import` at `/data/joy-app.db` itself** (on the volume, through `fly ssh
   console`): opening the original can leave a `-shm` beside the rollback file, or read it while
   something writes it. Every import reads a copy: the entrypoint's `/data/next-import-src/`, or the
   pulled file here.
   The volume: `fly ssh console -a joy -C "ls -la /data /data/next-archive"`: `next.db`,
   `next.cutover-done`, `next-archive/removed-<cutover day>.json` and `pending-<cutover day>.json`,
   `joy-app.db` with its pre-deploy time and size, no `next-import-src/`, no `next.db.importing`.
2. **Up and signed in.** `curl -fsS https://joy.fly.dev/healthz` → `ok`. The owner signs in with
   their real password (sessions also carry over: same key). Today, Money, Transactions, Cards,
   Wants, Dates Kept and the jar load.
3. **Money shows today's figures.** Left to spend, each account's balance and each card's owed
   figure match what the owner noted in 1.3 (a bank text that arrived in between explains a change
   of its amount). Wrong figures: go to 7.
4. **A bank text arrives.** The iPhone shortcut is unchanged. When the next bank text comes, `fly logs
   -a joy` shows `POST /api/hook/ingest` answering 200, and it appears on Money. Step 5 need not
   wait for this. Only on a 401: the owner's step 6.4.
5. Optional, with the owner's token from 6.1: `curl -fsS -o /dev/null -w '%{http_code}\n' -H
   "Authorization: Bearer $TOKEN" https://joy.fly.dev/api/export` → `200` (F-I11, live).

### 5. Redeploy without the flag

As soon as 4.1 and 4.2 pass: `cd next && fly deploy --depot=false 2>&1 | tee
../logs/cutover/redeploy.txt; cd ..` (`bun run next:deploy:source` is the same; `next:deploy` ships the same code, built on the Mac). The `-e` value stays in
the machine's config until this deploy; the marker already refuses a second import, and this takes
the flag away too. Check: the logs show no `cutover import` line and `Serving API and web app`;
`curl -fsS https://joy.fly.dev/healthz` → `ok`; `fly machine status <machine-id> -a joy -d | grep -c
JOY_CUTOVER_IMPORT` → `0`.

### 6. Owner steps (the controller cannot do these)

1. **OWNER: a scoped token.** Me → Claude connector: make a token (Read money, Read Dates, Change
   Dates; Change money and the inbox scope if wanted). It is shown once. Check it:
   `read -rs TOKEN` (paste, Enter), then `curl -fsS -H "Authorization: Bearer $TOKEN"
   https://joy.fly.dev/api/token-info` lists its scopes.
2. **OWNER: re-point Claude's connector** (`next/mcp/README.md`). The old entry signs in with a
   stored password; removing it removes that too:
   ```sh
   bun install --cwd next/mcp
   claude mcp remove joy
   claude mcp add joy -e JOY_TOKEN=<your joy_ token> -- bun run <absolute path to the repo>/next/mcp/src/index.ts
   ```
   or the remote form: `claude mcp add --transport http joy https://joy.fly.dev/mcp --header
   "Authorization: Bearer <your joy_ token>"`. Then in Claude call `money_summary` and
   `dates_groups`. Until this is done the old entry keeps working through a password session
   (unscoped, unaudited): accepted for the switch-over window only.
3. **OWNER: the daily backup pull** (a launchd job at 10:30, `next/scripts/backup-job/`; it wraps
   `pull-backup.sh`). Steps, in your terminal:
   1. Make sure Fly has the token: `fly secrets list -a joy` should show `BACKUP_RUN_TOKEN`; if not,
      `fly secrets set BACKUP_RUN_TOKEN=<a long random value> -a joy`. (On 14 Dec production had only
      `PUSH_RUN_TOKEN`, which next reads as the fallback: then use its value as the token below.)
   2. Put the same value in the keychain item `joy-backup` (it prompts for the value):
      `security add-generic-password -s joy-backup -a joy -w`.
   3. From the repo run `bash next/scripts/backup-job/install.sh` (add `--dest DIR` to change the
      folder; the default is `~/joy-backups`). It refuses, printing the command above, if the item is
      missing. `--uninstall` removes the job.
   4. Run it once now: `launchctl kickstart gui/$(id -u)/dev.joy.backup`. A missed 10:30 run (Mac
      asleep) happens on wake.
   5. Check it ran: `tail ~/Library/Logs/joy-backup.log` shows a line `<time> ok: done: next-<today>.db
      ...` (or `failed: <reason>`, exit 1), and `ls ~/joy-backups/db/` has `next-<today>.db`
      (integrity checked) with the photos in `~/joy-backups/photos/` under flat names
      `<couple id>~<file>`; to restore one, split at the first `~` into `joy-photos/<couple id>/<file>`.
4. **OWNER: bank texts, only if they fail.** On a 401 from the hook: Me → Bank texts → new key, and
   paste it into the iPhone shortcut. Nothing else about the shortcut changes.
5. **OWNER: statement notes.** Money → Import a statement with the latest HDFC `.txt`: the counts
   line shows notes added; "Was this one date?" offers the recent Dates payments; one tap links them.
6. **OWNER, first day: office travel.** Money → Fixed payments (the pill under the headline). Open
   office travel and set it to ₹1,000, category Office travel (it was ₹2,000 as Transport in the old app). Today's
   Needs line and "for office travel" follow the save.
7. **OWNER, within a week:** every account's balance comes from a bank text, a statement or a typed
   figure, not the import's estimate. The image has no `sqlite3`, so check a pulled copy:
   `bun run pull-prod`, then `sqlite3 local-data/prod-next.db "SELECT balance_source, count(*) FROM
   accounts GROUP BY 1"`. Type or import a figure for any account that still reads `estimate`.

### 7. Rollback

**Triggers** (any one, from step 3 on, or within the 30-day window):
- the cutover boot crash-loops (`cutover import failed`, `changed during the import`, `refusing`);
- 4.1 fails: `next:cutover-verify` exits non-zero (the reports differ, a table says `MISMATCH`, the
  frozen file's sha256 differs from the logged one, an export is not 200, or the checker exits
  non-zero on the frozen file). **When the only failure is "the reports differ"** (or "no table
  section"), read before rolling back, since live data is at stake: `bash next/scripts/cutover-report-diff.sh
  logs/cutover/import-report.txt logs/cutover/verify/local-import-report.txt` and the raw
  `logs/cutover/import-report.txt` side by side. A difference that is only in how the log was read
  (a line cut, a prefix left, a line from another boot) is not a data difference: fix the reading,
  run 4.1 again, and do not roll back for it. A count that really differs, a `MISMATCH`, or a sha256
  difference is a trigger. (The parsing is tested against a real `fly logs` sample's line shape,
  `next/scripts/cutover-scripts-test.sh`; a real cutover boot's report has never been parsed.)
- `/healthz` does not answer within 5 minutes of the deploy;
- the owner cannot sign in with their real password;
- money figures are wrong (4.3), or the owner reports a wrong figure later.
Not triggers: live table counts differing; a flyctl timeout while the logs show the import running.

1. **Deploy the old image** onto the untouched `/data/joy-app.db`, from the repo root:
   ```sh
   git show 2a00d4a7:fly.old-app.toml > /tmp/fly.old-app.toml   # never the root fly.toml
   fly deploy --depot=false -c /tmp/fly.old-app.toml --image "$(cat logs/cutover/rollback.txt)"
   curl -fsS https://joy.fly.dev/healthz
   ```
   The old app reads `DATABASE_URL=…/data/joy-app.db`, which next never wrote: it is the app as it
   was at step 3. Sessions survive (same key) unless a password was changed in next. If the image
   is gone from Fly's registry, rebuild it from its source: `git worktree add ../joy-rollback "$(cat
   logs/cutover/rollback-commit.txt)" && (cd ../joy-rollback && fly deploy --depot=false)`.
2. **Keep what was entered in next** (only if `next.db` exists):
   `mkdir -p logs/cutover/rollback && fly ssh sftp get -a joy /data/next.db
   logs/cutover/rollback/next.db` (and its `-wal` with `|| true`), then counts only:
   `sqlite3 logs/cutover/rollback/next.db "SELECT source, on_statement, count(*) FROM transactions
   WHERE created_at >= '<cutover time UTC>' GROUP BY 1, 2; SELECT count(*) FROM statement_imports
   WHERE imported_at >= '<cutover time UTC>';"` into `logs/cutover/rollback/counts.txt`.
3. **Tell the owner what does not come back:** bank texts, statements, transactions typed by hand,
   date edits and links made in next after step 3. Texts can be re-sent or come with the next
   statement; statements imported in next are re-imported in the old app from the owner's own
   files; date links are redone with one tap after the next cutover. **Photos deleted in next show
   broken in the old app** (the files are gone from the shared `/data/joy-photos`); photos added in
   next stay there unused.
4. **Move next's files aside (kept, never deleted)**, so a later cutover imports afresh: first
   `bash next/scripts/cutover-move-aside.sh <cutover day>` prints the plan, then `bash
   next/scripts/cutover-move-aside.sh <cutover day> --run` moves `next.db` with its `-wal`/`-shm`,
   any `next.db.importing*`, the marker `next.cutover-done`, a leftover `next-import-src/` and that
   day's `next-archive/*-<cutover day>.json` into `/data/next-moved-<time>/` (same volume, renames
   only). Without this a second cutover would serve the first one's stale `next.db` without
   importing, or refuse because of the marker.
5. **Tooling back:** `gh workflow enable notify.yml`; if the tooling commit of step 2.4 was made,
   `git revert "$(cat logs/cutover/tooling-commit.txt)"` and push `develop` (this brings `fly.toml`
   and `bun run release` back for the old app). Keep `PUSH_RUN_TOKEN` and VAPID set (they were never unset).
6. **Only if the volume itself is damaged** (do this before 7.1): `fly volumes create joy_data
   --snapshot-id <snapshot-id> -a joy -r sin -s 1`, then `fly machine clone <machine-id> -a joy
   --attach-volume <new volume id>:/data`, check it serves, then stop and destroy the old machine
   (the flags exist in flyctl as of 14 Dec 2026; this path was never rehearsed).

**Cutting over again later:** after 7.4, start again from step 1 (a new rollback point, a new
snapshot, a fresh checker run). The second cutover deploy must show `cutover import: … ->
/data/next.db` in its logs; if it shows `Serving` without importing, `next.db` was not moved aside.

### 8. After the cutover

1. **Release tooling** (D18, F-I9, M11): already switched in step 2.4, before the deploy (final
   review I-1). Check it held: `bash scripts/release.sh` refuses, there is no `fly.toml` at the root,
   and `git log -1 --format=%s "$(cat logs/cutover/tooling-commit.txt)"` names the tooling commit.
2. **`pull-prod` now reads `next.db`.** `scripts/pull-prod.sh` checks the volume: with
   `/data/next.cutover-done` and `/data/next.db` there it pulls `/data/next.db` into
   `local-data/prod-next.db` (fallback: the newest `/data/backups-next/*.db`); `bun run next:dev --
   --pulled` serves a fresh copy of it at http://localhost:3300. `--old` still pulls the frozen
   `joy-app.db`.
3. **Record:** append a dated "Cut over" line below (release version from `fly releases -a joy`, the
   report's table count and `MISMATCH` count, the checker result; counts only), commit on
   `develop`, push.
4. **The owner's sign-off.** The controller asks the owner in chat whether everything they use works
   (money, envelopes, "Can I afford…?", the Date Jar, bank texts, the connector). Until that yes the
   cutover is open and section 7 stands ready. The rollback window is the spec's 30 days: `/src`,
   `/web`, `/mcp`, `fly.old-app.toml` and `/data/joy-app.db` stay until it ends; deleting them and
   moving `next/` to the root is a later task.

### Checker baseline

On a fresh pull of production (14 Dec 2026, Task 14 and ruling T14-R1) the checker's baseline is
exit 0 with `G1 ×4`, `R:S2-R29 ×6`, `R:S2-R40 ×12`, plus 12 `pots.spending.free` lines (user #1,
2026-08-18..2026-08-29) allowed by `pots.spending.free 2026-08-18..2026-08-29 R:S2-R40` in
`next/compare/allow.txt`, `UNEXPLAINED 0`. Those 12 days are the same days and cause as the
existing `R:S2-R40` spread-paid lines: the HDFC balance re-set after 9 Dec changes which figure binds
on replayed past days. The 9 Dec copy (`local-data/joy-2026-12-09.db`) stays at `UNEXPLAINED 0`.

### Stage 4 at and after the cutover

- The treat jar starts at the first pay period after the import (`user_settings.treat_since`);
  `treat_jar`, `treat_months` and `treat_claims` start empty.
- Diet and discipline rows convert as Stage 4 Task 1 says (the workout and healthy habits' counts
  become `week_ticks` on each week's first days, never after the import day; a gym discipline's
  days become gym ticks; unclaimed rewards and perks become treats) and stay whole in the removed
  archive. The old reward fund's rewards are archived only.
- Push is ported: the scheduled morning and evening calls go to next's `/api/internal/push/run`.
- Week recording shipped off at the cutover and is on since 18 Dec 2026 (S4-R31): the first look
  after that deploy back-fills each person's ended weeks once, and a frozen week is never rewritten.

### Cutover record

(none yet)

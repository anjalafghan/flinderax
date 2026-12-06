# joy: findings and the path to S tier

Reviewed 15 Nov 2026 on `master` at `d38e9f6`. Written to be handed to an AI agent that will do the work.

**Keep this file out of git.** The repo is public and section 4 names open security items.

## Status at 21 Nov 2026 (`master` at `3b41234`)

Marked from the commit history since 15 Nov plus a quick look at the code, not a full re-review. "Partly" names what is left. Re-check before relying on a "done".

**Still open (do these next):**

| ID                                         | What is left                                                                                                                     |
| ------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------- |
| X1                                         | `flinderax.db` is still in public git history (added in `b75165d`). Needs a history rewrite and key rotation. Highest priority.  |
| O1                                         | Partly: off-volume backup pull exists, but `src/backup.rs` does not cover photos.                                                |
| O2                                         | Partly: clippy runs in CI; the deploy workflow still waits on the `FLY_API_TOKEN` secret, so deploys are by hand.                |
| O3                                         | Partly: `/healthz` and request timeout done; no error reporting.                                                                 |
| O4                                         | `backfill_visit_history` still runs on every boot (`src/main.rs:81`).                                                            |
| G6                                         | Base images float (`cargo-chef:latest-rust-1`, `bun:1`); check whether the runtime still runs as root.                           |
| M1 / C1 / C3                               | Partly: the legacy card ledger is in paise, but `handlers/card.rs` still takes and returns `f64` rupees; two card models remain. |
| A3                                         | `admin` only guards account deletion; otherwise does nothing.                                                                    |
| S13                                        | Partly: link and freshness done; no picture.                                                                                     |
| S14 / E1                                   | Partly: taste learns setting/energy/cost and fades, but is still per couple; no learned per-person model.                        |
| S17                                        | Partly: duplicate check done; no bulk path.                                                                                      |
| E4                                         | No capture from shares (no share target).                                                                                        |
| E8                                         | Partly: recent kind is damped; no "something new" draw.                                                                          |
| I2, I3                                     | One regex parser for every bank (Kotak narrations added); merchant memory added, but rules are still Rust constants.             |
| K1, D5, R3, G1, G3, G5, O5, T4, W4, W6, P2 | Not touched by any commit since 15 Nov; probably still open. W4: 5 page tests for 23 pages.                                      |

**Done since 15 Nov:** S1–S10, S12, S15, S16, X2, M2, M3 (moves), P1, P3, P4, P5, T1, T2, T3, W1, W2, W3, W5, E2, E3, E5, E6, E7, A1, A2, A4, C2, K2, I1, I4, I5, L1, L2, L3, L4 (shocks), D1, D2, D3, D4, R1, R2, R4, G2, G4, G7.

Not judged: S11, X3, W7 (carried lists), I6 (proposal for I1, which is done).

Scope: the whole codebase. Section 3 is the deep pass on the joy slip; section 4 covers the platform; section 5 covers every other area of the code, one by one.

### How much of each area was read

| Area                                                                                                                       | Depth                                               |
| -------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------- |
| Slip model, picker, taste, enrichment, draw, slips API, slip web pages                                                     | Read in full                                        |
| Sign-in, registration, couples, account deletion, router, headers, rate limit, validation, backups                         | Read in full                                        |
| Projection month loop, autopost, alert parser, category rules, photos, weather, envelope, meet in the middle               | Read in full                                        |
| Cards, card cycle, ingest handlers, life line, Kept, regulars, year recap, People, Health, Work, reminders, export, review | Outlined, with the risky paths read                 |
| Web: API client, service worker, app shell, build script, Dates slip pages                                                 | Read in full                                        |
| Web: finance pages and components                                                                                          | Outlined; checked by tests, lint and typecheck only |

Anything in an "outlined" area that is not listed as a finding was not proven correct. It was not examined line by line.

## How to use this document (for the agent)

- Work in the order of section 10. Each item there names the findings it closes.
- Every finding carries a confidence label:
  - **[verified]** I read the code path on this commit and the behaviour follows from it.
  - **[carried]** reported by the 8 Nov audit (`audit_findings.md`) and not re-checked here. Many items from that audit are already fixed, so reproduce each one with a failing test before changing code.
  - **[proposal]** a product or design enhancement, not a defect.
- House rules that already hold in this repo and must keep holding:
  - Commit to `develop`, merge to `master`, then deploy with `fly deploy --depot=false`. The GitHub deploy action does not work (finding O2).
  - After changing any SQL, run `cargo sqlx prepare -- --bin joy` and commit `.sqlx/`.
  - Never edit an existing migration (they are checksummed). Add a new one.
  - Money on the finance side is integer paise (`*_paise`). The Dates side stores whole rupees.
  - A slip sealed as a surprise must answer 404, never 403, to the partner it is for.
- Definition of done for every item: a test that failed before and passes after, `cargo test --all-targets`, `cargo clippy --all-targets`, `bun run typecheck`, `bun run --cwd web lint` and `bun run --cwd web test` all clean.

## 1. What the project is

joy is a private life-planning app for one household (two people in India), built by merging a money app (Flinderax) and a date-jar app (Joy).

| Part                | What it does                                                                                                                  | Where                                                                   |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| Money               | Safe to Spend until payday, card cycles, bank-alert and statement ingest, goals, what-if projections, tax, quarterly check-in | `src/planner/`, `src/handlers/`, `src/alerts.rs`, `src/statement.rs`    |
| Life line           | Net worth by age to 90, with choices switched on and off                                                                      | `src/planner/lifeline.rs`                                               |
| People → Us (Dates) | The date jar: slips, the draw, meet in the middle, day plans, envelopes, Kept, year recap, regulars                           | `src/joy/`, `web/src/joy/`                                              |
| People → Circle     | Birthdays, catch-ups, gifts, follow-ups, facts per person                                                                     | `src/handlers/people.rs`, `src/planner/people.rs`                       |
| Health, Work        | Weekly habits, food money, job leads                                                                                          | `src/planner/habits.rs`, `src/handlers/diet.rs`, `src/handlers/work.rs` |

Stack: one Rust (axum 0.8) server with SQLite (sqlx, WAL) that serves the JSON API and the built React 19 SPA. Bun is the bundler and test runner. One Fly machine in `sin`, 512 MB, suspended when idle, with a volume at `/data`.

Size: about 91,000 lines across Rust, TypeScript, CSS and SQL; 45 migrations; 185 commits.

## 2. Where it stands today

Baseline, run on this commit:

| Check                        | Result                                                                   |
| ---------------------------- | ------------------------------------------------------------------------ |
| `cargo test`                 | 701 pass, 0 fail (631 unit, 70 integration)                              |
| `cargo clippy --all-targets` | no errors, 9 warnings                                                    |
| `tsc --noEmit`               | clean                                                                    |
| `eslint`                     | clean                                                                    |
| `bun test` (web)             | 430 pass, 0 fail; one test logs `ECONNREFUSED 127.0.0.1:80` (finding T3) |

My grade is **B**, not C-. The reasons it is already above C:

- Pure, seeded, unit-tested logic for the picker, planner and projections.
- Compile-time-checked SQL, a strict CSP, Argon2id, revocable tokens, hashed rate-limit keys, `CatchPanicLayer` with `panic = "unwind"`, shared amount validation.
- Most Critical and High items from the 8 Nov audit are fixed: slip delete now archives, planned dates are held back in the dashboard, the remote "Joy link" is gone, sealed surprises answer 404 everywhere.
- The Dates UI is careful: undo toasts, focus return, reduced-motion handling, live regions.

What keeps it from S, in order of weight:

| Area                       | Grade | Main reason                                                                                                         |
| -------------------------- | ----- | ------------------------------------------------------------------------------------------------------------------- |
| Data safety and operations | D     | Backups live on the same volume as the database, photos are not backed up at all, no health check, CI cannot deploy |
| The slip and the draw      | B-    | The model cannot tell a planned date from one that happened; the draw trusts the client; learning is tags-only      |
| One app or two             | C+    | Two money units, two settings stores, two visual systems, two navigation bars                                       |
| Money core                 | B     | Legacy `f32`/`REAL` card money; a list of unverified medium findings                                                |
| Tests                      | B     | Strong unit tests; no browser end-to-end test, no property tests, no coverage gate                                  |
| Security                   | B+    | Good posture; a database file and old keys are still in public git history; envelope links never expire             |
| Web shell                  | B     | Not installable (no manifest), no notifications, hand-kept API types, daily sign-in                                 |
| Bank ingest                | B-    | An alert the parser cannot read is discarded with no trace                                                          |
| Life line                  | B-    | One deterministic path on fixed assumptions, no tax on gains                                                        |
| Structure                  | B-    | Pure planner and picker are excellent; newer areas are 1,400–2,200-line files mixing HTTP, SQL and rules            |
| Export                     | C     | Five user tables and all photos are missing; no import                                                              |

## 3. The joy slip: findings

A slip is a row in `joy_activities`. It is written in `web/src/joy/pages/SlipFormPage.tsx`, saved by `src/joy/api/wishlist.rs` → `src/joy/db.rs::save`, drawn by `src/joy/api/decide.rs` using `src/joy/picker.rs` and `src/joy/taste.rs`, and filled in by `src/joy/enrich.rs`.

### 3.1 Correctness and integrity

**S1 [verified] A slip is marked "done" the moment it is kept, not when the date happens.**
`db::accept` inserts `joy_history.outcome = 'did_it'`, bumps `times_done` and sets `last_done_at = now` at keep time. A date planned for three weeks ahead already counts as done. There is no "planned" state and no "did it happen?" step. Effects:

- `picker::weight` treats the slip as just done from the day it was planned.
- `taste::Taste::from_history` counts a planned, never-happened date as a liked one (the query in `src/joy/api/mod.rs::learned` reads every history row).
- `cost_ratio` and the year recap need special cases to exclude dates that have not happened.

Fix: add outcome `planned`. `accept` writes `planned` when a future time is set. A date becomes `did_it` when its time passes and someone confirms it (or rates it, or enters the cost), and becomes `cancelled` when they say it did not happen. Recompute `times_done` and `last_done_at` from `did_it` rows only. Migrate existing rows: `planned_at > now` → `planned`.

**S2 [verified] Every peek writes a row into the couple's history.**
`decide.rs::pick` calls `db::record(.., false)` on each reroll, which inserts an `outcome = 'skipped'` row and sets `last_skipped_at`. Effects:

- Kept fills with "put back" rows (there is a `clear_putbacks` button to clean them up).
- A slip that was only peeked at now "has history", so `db::delete` archives it and it can never be truly deleted.
- Each peek counts as half a dislike for every tag on the slip (`SKIP_WEIGHT`), even when it was put back for an unrelated reason such as cost or rain.

Fix: move peeks to their own table `joy_peeks (couple_id, activity_id, who, at, reason)`. Keep `last_skipped_at` on the slip for the 3-day damping. Ask for an optional one-tap reason on put-back ("not tonight", "too far", "too pricey", "not my thing") and feed only "not my thing" into taste.

**S3 [verified] The peek limit is enforced by the client.**
`pick` reads `used` and `excluded` from the request body (`f.used.parse().unwrap_or(0)`). Sending `used: 0` every time gives unlimited peeks, and omitting `excluded` lets a put-back slip come round again. The limit is a game rule between two partners, so the risk is low, but the code comment says the server works it out every time.

Fix: a server-side draw session, `joy_draws (id, couple_id, who, filters_json, excluded_json, used, current, expires_at)`. `POST /pick` returns a `draw_id`; reroll, veto and accept name it. This also makes accept idempotent (S6) and gives a place to store "why this slip" (E3).

**S4 [verified] Accept does not check that the slip is still drawable.**
`decide.rs::accept` uses `db::visible_get`, which checks sealing only. An archived slip or one the partner vetoed can be kept by id, and so can a paired slip. `wishlist.rs::plan` has the same gap.

Fix: one `db::drawable_get(couple, who, id)` that requires `archived = 0`, not vetoed, not sealed; use it in accept, the pair branch and plan (plan may reasonably allow archived = false only).

**S5 [verified] Rain is "tonight", whichever day the draw is for, and two definitions of "outdoor" disagree.**

- `decide.rs::rain(ctx)` calls `weather.tonight()`. A draw for next Saturday is still damped by tonight's rain.
- `picker::weight` damps slips tagged `outdoors`. `Activity::outdoor()` uses the `cover` field first and the tag only as a fallback. A slip with `cover = "outdoor"` and no tag is not damped; the jar drawing (`Slip.outdoor`) also uses the tag.

Fix: put `outdoor: bool` on `Candidate`, filled from `Activity::outdoor()`. Fetch the forecast for the slot's date (Open-Meteo gives 16 days) and skip the rain rule when the date is beyond the forecast.

**S6 [verified] Saving a slip and its pairs is two transactions.**
`db::save` runs the insert on the pool, then `set_pairs` opens its own transaction. If the second fails, the slip exists without pairs and a retry creates a duplicate. Fix: one transaction for both. The same shape applies to accept-with-pair (two `db::accept` calls, then `on_keep`).

**S7 [verified] One-off "custom" slips show in the drawer and can be put in the jar.**
`keep_custom` creates an archived slip with `custom = 1` for a date added by hand. `restore_all_archived` skips them on purpose, but `wishlist.rs::page` lists every archived slip (`db::list(.., true)` has no `custom` filter) and `restore` un-archives any of them. Fix: filter `custom = 0` in the drawer list and refuse restore for custom slips.

**S8 [verified] Text fields have no server-side limits and `energy` is not validated.**
`db::save` trims but does not cap `title`, `notes`, `venue`, `area` or `tags`; only `bring` and `station` are capped. The form's `maxLength={120}` is client-only. `setting` and `duration` are validated, `energy` is stored as sent, and an unknown value can never match the energy filter. Fix: cap title 120, venue and area 120, notes 2,000, tags 12 × 24 characters; validate `energy` against `ENERGIES`.

**S9 [verified] Envelope links never expire and cannot be revoked.**
`share_token` is created once and kept forever (`db.rs::share_token`). The README says envelope links are "signed, expiring"; they are neither. A slip envelope still opens after the slip is archived. Fix: add `share_expires_at` (30 days for a slip, the date plus 7 days for a kept date), a "stop sharing" action that nulls the token, and correct the README.

**S10 [verified] "Bring it back" clears both partners' passes.**
`db::unveto` deletes every veto on the slip. If both passed, one of them can restore it for both. Fix: delete only the caller's veto; the slip returns to the draw when no veto is left.

**S11 [carried] Smaller items to re-check:** a note-only save clears the rating (`db::rate` always writes `rating`, which I confirmed, so the web must always send it); `schedule::fit` ignores the current time, so a slot for today can start in the past; the month page and the year page can pick a different "best night"; `swap_plan_b` leaves the old tasks.

### 3.2 Model gaps

**S12 [verified] Every new couple gets 333 slips for Mumbai.**
`seed_new_couple` copies all of `joy_seed_activities` (the test asserts 333) and the seed is Mumbai venues with coordinates, hours and prices. For the owners this is the point. As a product it means a jar that is mostly not theirs, with never-done slips weighted 3× forever, so the couple's own slips are outnumbered. Seed facts also go stale (many notes say "check hours").

Fix: seed nothing by default. Offer starter packs the couple chooses ("At home", "Long distance", "Mumbai"), mark seeded slips `generated = 1`, and give slips the couple wrote a weight boost over generated ones.

**S13 [verified] The slip has no link, no picture, no per-person interest and no freshness date.**
Missing fields that the rest of the app would use:

- `url` (booking page, Instagram post, menu). Seed notes currently carry raw map links in the text.
- A cover photo, or the best photo from the last time it was done.
- `verified_at` for hours and cost, so the card can say "hours last checked 8 months ago".
- Per-person interest (S14).
- `cost_basis` (per person or for both). The form says "for both of us"; seeds were converted by hand.

**S14 [verified] Taste is one number per tag, for the couple as a whole.**
`taste.rs` scores tags only, has no time decay, cannot tell the two people apart, and ignores vetoes (the strongest signal there is). Setting, cost band, energy, distance, weekday and time of day are not learned. See E1 for the replacement.

**S15 [verified] Tags are free text, so moods fragment.**
The mood list on the jar is every distinct tag across slips. "Meet in the middle" offers eight fixed vibes (`middle.rs::VIBES`); a slip tagged outside those eight can never match once either partner picks a vibe. Fix: a canonical tag list with aliases (`foodie` already reads as "Restaurant"), tag chips with autocomplete in the form, and a one-off migration that maps near-duplicates.

**S16 [verified] Enrichment is a command-line tool that nobody will run.**
`joy enrich-slips` fills closed days, coordinates, station and best time from data already in the database. It runs only by hand over SSH. Fix: run `enrich::plan` for the one slip inside `save`, and show what was filled ("Closed Mon, Tue: worked out from the hours") with an undo.

**S17 [verified] No duplicate check and no bulk path.**
Two slips for the same venue can be written. There is no import (paste a list, a CSV, a shared note) and no export of slips alone. Fix: on save, warn when another active slip has the same normalised title or a venue within 100 m; add paste-many and CSV import.

## 4. Platform findings

### 4.1 Data safety and operations

**O1 [verified] The only backups are on the volume they protect, and photos are not backed up.**
`src/backup.rs` writes `VACUUM INTO /data/backups/joy-YYYY-MM-DD.db` on the first request of the day and keeps seven. Commit `f86c3fe` removed the off-site copy. Losing the volume loses the database, every backup and every photo. A backup also only happens on a day someone opens the app. This is the single largest risk in the project: the data is a household's finances and its memories.

Fix: Litestream replicating `/data/joy-app.db` to a Tigris bucket (`fly storage create`), run as the container's supervisor process, plus a nightly `rclone`/S3 sync of `/data/joy-photos`. Add a monthly restore drill script that restores into a temp file and runs `PRAGMA integrity_check`. Litestream v0.5.4+ detects Tigris endpoints on its own.

**O2 [verified] CI cannot deploy and does not lint Rust.**
`.github/workflows/fly-deploy.yml` needs `FLY_API_TOKEN`, which is empty, so every push to `master` shows a failed deploy and real deploys are manual. `ci.yml` runs `cargo test` only: no `cargo clippy -D warnings`, no `cargo fmt --check`, no `cargo audit`/`cargo deny`, no dependency update bot. Fix both; gate deploy on CI.

**O3 [verified] No health check, no request timeout, no error reporting.**
There is no `/healthz` route and `fly.toml` has no `[[http_service.checks]]`, so Fly routes traffic to a machine whose migrations failed. No `TimeoutLayer`. Errors go to Fly's log stream only. Fix: `/healthz` that runs `SELECT 1`, a Fly check, a 30 s timeout layer (longer on upload routes), and an error sink (Sentry, or a daily digest of 5xx log lines).

**O4 [verified] Start-up does work on every boot that belongs in a migration.**
`main.rs` runs `backfill_visit_history` on each start. With suspend/resume this is cheap, but it is a one-off data fix living in the boot path. Make it a migration or a guarded one-time job.

**O5 [verified] Time zone handling is split.**
The Dates side uses SQLite `'localtime'` (44 uses) driven by the container's `TZ`; the money side uses `FLINDERAX_UTC_OFFSET_MINUTES`. Two partners in different zones, or one of them travelling, get the server's day. Fix: one `Clock` in app state with a per-user zone, passed into queries as explicit day strings.

### 4.2 Security

**X1 [verified] A database file and old keys are in public git history.**
`git log --all -- '*.db'` returns 20 commits and `.env` 3. The 10 Nov audit says the newest copy holds two password hashes and about 40 card payments. Fix: `git filter-repo`, force-push, change the affected passwords, and consider making the repo private.

**X2 [verified] The login token is in `localStorage`.**
`web/src/services/api.ts` reads `localStorage.getItem("token")`. The CSP makes script injection hard, but an `HttpOnly; Secure; SameSite=Strict` cookie removes the exposure. The service worker's per-user cache key (a hash of the Authorization header) would need a different key.

**X3 [carried] Open items from the 10 Nov audit:** the partner can see the total of transactions categorised as dates; either partner can record a repayment with no undo; the public repo holds personal details in fixtures and docs.

### 4.3 Money core

**M1 [verified] Card money is still floating point.** 28 uses of `f32` across `src/models.rs`, `src/handlers/card.rs` and `src/handlers/card_cycle.rs`, and 8 `REAL` columns. Everything newer is integer paise. Migrate the card tables to `*_paise` and delete the conversions.

**M2 [verified] Moves are not idempotent.** No idempotency key exists anywhere in `src/`. A double tap or a retried request on "I moved it" moves the money twice. Add a client-generated key with a unique index, on moves first, then on every money-changing POST.

**M3 Status of the 8 Nov audit's money findings.**

Fixed on this commit, do not redo [verified]:

- Projection: scenario maturities are keyed by item position, a past maturity or past start date is clamped to today, a missing or passed card due date is still paid, and the horizon is extended to cover every maturity (`src/planner/projection.rs`, the `simulate` and `project` functions).
- Cards: history ordering has a `rowid` tiebreaker.
- Dates: a bad amount or a future day on a regular night answers 422; `replace_word` in the year recap is Unicode-safe.

Still present [verified]:

- Pending card charges older than 30 days drop out of the next-bill estimate with no notice (`src/handlers/card_cycle.rs:203` and `:297`).
- Deleting a savings deposit has no balance check, so the date jar can go negative (`db::delete_saving`).
- `decide_month` commits before `add_saving` (`src/joy/api/mod.rs:506-509`), so a failure between them loses the month's leftover.
- The alert insert is still `INSERT OR IGNORE` (`src/handlers/ingest.rs:189`), which reports a CHECK failure as a duplicate.

Not re-checked [carried]; reproduce with a failing test first:

- Autopost: an alert without "Avl Bal" stops the scheduled posting but never updates the balance; changing a commitment's day double-posts that month.
- Ingest: a credit with no recognised merchant is categorised as income, refunds included; two identical same-day alerts without a reference collapse into one.
- Plan: a partial commitment update resets frequency, category and active.
- Dashboard: deleting an account or card rewrites past net worth.
- Tax: financial years before 2025 fall back to the latest slabs.

### 4.4 Still two apps

**P1 [verified] Two units of money.** Dates stores whole rupees, finance stores paise, and `src/planner/joy.rs` converts where they meet. Move Dates to paise.

**P2 [verified] One date is still recorded twice.** `planner/joy.rs` labels a bank debit as a date by guessing: within one day and 5% of a Dates entry. Replace the guess with a link: on the kept date, show candidate transactions and let one tap attach them; the actual cost then comes from the transaction.

**P3 [verified] Two navigation systems and two design systems.** `web/src/joy/DatesApp.tsx` renders the global header and then its own "joy" wordmark with six links. Dates has its own fonts and tokens (`web/src/joy/styles/tokens.css`). Decide deliberately: either Dates is a distinct "room" with one shared top bar, or it adopts the main tokens.

**P4 [carried] Settings live in several places** (Plan settings, Dates → Settings as key/value rows named after old `.env` variables such as `PERSON_A` and `HOME_A`, the ingest key on Spending). Give the couple a typed settings table and one settings page.

**P5 [carried] A partner who joins only for Dates lands on an empty money dashboard.** Give them a Dates home.

### 4.5 Tests

**T1 [verified] No browser end-to-end test.** `tests/` holds five API suites; nothing drives the SPA against the real server. Add Playwright for five journeys: sign in, write a slip, draw and keep it, add a transaction and see Safe to Spend move, open an envelope logged out.

**T2 [proposal] Property tests** for `picker` (a pick always satisfies every filter; excluded ids never return; the hint, once applied, yields a match), `statement.rs` parsing, and projection invariants (no money created or lost).

**T3 [verified] One web test makes a real network call** (the `ECONNREFUSED 127.0.0.1:80` in the test log). Make the test setup fail on any unmocked `fetch`.

**T4 [verified] API types are kept by hand in two places.** `web/src/services/types.ts` (768 lines) and `web/src/joy/api.ts` mirror Rust structs. Generate them with `ts-rs` or `specta` and fail CI when they drift.

### 4.6 Web shell

**W1 [verified] The app is not installable.** `web/public/` has a service worker but no web app manifest, and `index.html` links none. On iOS, web push only works for an app added to the Home Screen, so this blocks notifications too.

**W2 [verified] No notifications of any kind.** No Web Push code exists. The app's whole premise (bills due, a date tomorrow, book by Thursday, a birthday) depends on the user opening it.

**W3 [verified] Offline is read-only.** `sw.js` says so on purpose. Writing a slip or checking in for "the middle" with no signal fails.

## 5. The rest of the codebase, area by area

### 5.1 Sign-in, accounts and couples (`src/handlers/common.rs`, `couple.rs`, `lifecycle.rs`, `src/app.rs`)

Sound: Argon2id, constant-time code comparison, a dummy hash for unknown usernames, failures-only lockout, token versions checked against the database on every request, closed sign-up.

- **A1 [verified] The login token lasts 24 hours and cannot be renewed.** `login` sets `Duration::hours(24)` and there is no refresh route, so each person signs in again every day. For an app meant to be opened daily this is the largest everyday friction. Fix: a sliding session (re-issue when under half the lifetime remains) or a 30-day refresh cookie; passkeys later (N6).
- **A2 [verified] Password hashing runs on the async worker thread.** `login`, `register` and `change_password` call Argon2 directly. On one shared CPU this stalls every other request while it runs. Wrap in `spawn_blocking`.
- **A3 [verified] The `admin` role does nothing.** Its only use is the "last admin can't be deleted" guard. Remove the role, or build the two admin actions that would use it (issue a sign-up code, delete a user).
- **A4 [verified] The seed-copy SQL exists twice**, in `couple::create` and in `joy::db::seed_new_couple`. Keep one.

### 5.2 Cards (`src/handlers/card.rs`, `card_cycle.rs`)

- **C1 [verified] Two card models live side by side.** The original one (`card_events`, `card_running_state`, `last_delta`, all `f32`) and the snapshot model (`card_snapshots`, EMIs, pending charges, paise). Snapshots still write through `record_total` into the old tables. Finish the move: one model, in paise (this is M1).
- **C2 [verified] Deferred payment batches are dead code.** Nothing inserts into `deferred_payment_batches` or `deferred_payment_items`, yet there are three routes, a dashboard call (`web/src/pages/DashboardPage.tsx`), export entries and tables. Delete all of it with a migration.
- **C3 [verified] The card API is a different style from everything newer.** Reads are `POST /api/card/get_card` and `POST /api/card/history`; newer areas use `GET /api/people/{id}`. Handlers repeat `.map_err(|e| AppError(500, e.to_string()))` although `From<sqlx::Error>` exists.

### 5.3 Planner (`src/planner/mod.rs`, `cycle.rs`, `bills.rs`, `afford.rs`)

Sound: pure functions, integer paise, `today` passed in, wide unit tests. This is the best part of the codebase.

- **K1 [verified] The household's shape is built into the engine.** Two pots (a spending account and a reserve), salary on a fixed day, an income landing on or after the 20th paying for the next month, a ₹2,000-a-week "green" threshold, spending defaulting to 20% of income. These are constants in `src/planner/mod.rs`. They fit the owners; they should be settings with these defaults, and the `/working` page should show them.
- **K2 [verified] Projection simplifications are not shown to the user.** The whole month's spending leaves on the 15th, deposit interest is compounded monthly in `f64` (the README says quarterly), and remaining EMIs are paid on the first card's due day. List these on the What-if page.

### 5.4 Bank alerts and statements (`src/alerts.rs`, `src/statement.rs`, `src/handlers/ingest.rs`, `payees.rs`)

Sound: hashed ingest keys, a 16 KB body limit on the hook, per-IP and per-user limits, reference-based dedupe, statement rows matched against alerts.

- **I1 [verified] An alert the parser cannot read is thrown away.** `ingest_text` returns `status: "unrecognized"` and stores nothing (`src/handlers/ingest.rs:165-167`). The phone shortcut ignores the answer, so the transaction is silently missing and Safe to Spend is wrong until the next statement upload. Fix: keep unrecognised texts for 30 days in an inbox, show a count on Spending with one-tap "add by hand", and turn each one into a parser test case.
- **I2 [verified] The parser is one set of regular expressions for every bank.** The reject list drops any text containing "offer", "failed" or "declined", including a real debit whose text mentions an offer. Build a fixture corpus per bank (HDFC, Kotak, the cards in use) with golden tests, and count unrecognised alerts per sender.
- **I3 [verified] Category rules are Rust constants** (`DEFAULT_RULES`, `SMALL_MERCHANT_RULES`). A pattern of five or more letters matches anywhere in the name. Move them to a table so they can change without a deploy, and log which rule fired.
- **I4 [verified] The full text of every bank message is kept forever** in `transactions.raw_text`. Drop it after 90 days, or once a statement confirms the row.
- **I5 [verified] `ingest.rs` is 1,947 lines with 65 queries** covering the hook, keys, rules, statement preview and import, reconciliation and manual entry. Split by concern.
- **I6 [proposal] Optional fallback for I1:** send an unrecognised alert to `claude-haiku-5-5` for a structured parse, store the result as "needs a look", never auto-post it. Only the single message text is sent.

### 5.5 Life line, goals, tax, review (`src/planner/lifeline.rs`, `life.rs`, `goals.rs`, `tax.rs`, `checkin.rs`)

- **L1 [verified] The life line is one deterministic path.** Returns and inflation are constants in `src/planner/life.rs` (equity 11.5%, hybrid 9%, debt 7%, inflation 6%, education and medical 10%) and are not editable. A line to age 90 built on single numbers looks more certain than it is. Fix: make the assumptions editable, and draw a band from three runs (cautious, expected, hopeful), or a Monte Carlo fan if wanted.
- **L2 [verified] No tax on investment gains or withdrawals.** `lifeline.rs` never mentions tax; income is take-home, and money withdrawn in retirement is untaxed. Add a simple effective rate on gains, labelled as an estimate.
- **L3 [verified] What-if scenarios are stored in the browser only** (`localStorage`, key `flinderax-whatif-v1` in `web/src/pages/WhatIfPage.tsx`). They do not follow the user to another device and the partner cannot see them. Life-line choices are stored on the server; do the same here.
- **L4 [proposal] Insurance and the emergency fund are profile numbers only.** `LifeProfile` has `term_cover_paise`, `health_cover_paise` and `emergency_saved_paise`, but the line does not model a shock (job loss, a hospital bill, a death). A "what if this goes wrong" choice would use them.

### 5.6 The rest of Dates (`src/joy/api/history.rs`, `dayplan.rs`, `regular.rs`, `year.rs`, `month.rs`, `src/joy/photos.rs`, `weather.rs`, `ics.rs`)

Sound: photos are re-encoded (GPS stripped), size-checked from the header before decoding, one decode at a time; signed, expiring links for photos and calendar invites; the sealed-surprise rule is applied in one place.

- **D1 [verified] One size per photo.** `photos.rs` stores a single 1,600 px JPEG. The Kept list and the year page load full images for thumbnails. Store a 400 px variant beside it and use `srcset`.
- **D2 [verified] The weather lookup sits in the request path and holds a lock across the network call.** `Weather::tonight` keeps its mutex while fetching, with a 2-second timeout, and is called by the jar page, every live filter change (`/match`) and every pick. When Open-Meteo is slow, each of those waits. Refresh in the background and always answer from the cache.
- **D3 [verified] Signed links depend on the login key.** `url_key()` falls back to SHA-256 of `PASETO_KEY` when `DATES_URL_KEY` is unset, so rotating the login key breaks every calendar subscription and photo link. Set `DATES_URL_KEY`.
- **D4 [verified] `src/joy/db.rs` is 2,188 lines** holding slips, history, photos, budget, savings, vetoes, tasks, tokens and regulars. Split along those lines.
- **D5 [verified] Three places hold "saving up" and "who owes whom":** the date savings jar (`joy_savings`), money goals, and `joy_settlements`. A settle-up never changes an account balance; money paid from the jar never appears in Goals. Fold the jar into Goals as a shared goal.

### 5.7 People, Health, Work, reminders, export (`src/handlers/people.rs`, `followups.rs`, `facts.rs`, `diet.rs`, `work.rs`, `reminders.rs`, `export.rs`)

Sound: every table has CHECK constraints and `ON DELETE CASCADE`; the calendar feed hides names and amounts by default.

- **R1 [verified] The export leaves out data.** `export.rs` lists tables by hand and has no entry for `followups`, `person_facts`, `rewards`, `reward_claims` or `reward_settings`, all added after it was written. Photos are not included either. Fix: build the list from `sqlite_master` (every table with a `user_id` or `couple_id` column, minus an explicit deny list) and add a test that fails when a new table is neither exported nor denied.
- **R2 [verified] There is no import.** The export cannot be loaded back, so it is not a backup. Add restore-from-export, and test export → wipe → import → export gives the same file.
- **R3 [verified] People belongs to one user; Dates belongs to the couple; money belongs to one user.** A couple's shared family and friends must be entered twice. Decide the sharing rule once: let a person, a goal or an account be marked "ours".
- **R4 [verified] `people.rs` (2,076 lines) and `diet.rs` (1,435 lines)** hold routes, SQL and rules together. Same split as I5 and D4.

### 5.8 Architecture and conventions

- **G1 [verified] Two layering styles.** The planner and picker are pure modules with handlers that load inputs. The newer areas (People, Health, ingest) put SQL, validation and rules in one handler file. Adopt the first style everywhere: `handlers/x.rs` (HTTP), `store/x.rs` (SQL), `planner/x.rs` (rules).
- **G2 [verified] Errors are plain text.** `AppError` answers with a status and a string. The web shows that string or guesses the field from its wording (`errorField` in `web/src/joy/form.ts` matches on the message). Return `{code, message, field}` JSON and switch the web to codes.
- **G3 [verified] Dates returns finished strings** ("₹1,200", "Mon 2 Nov, 7:00 pm", button labels) because it was ported from server-rendered templates, while the money API returns paise and dates. Leave it until P1, then return data and format in the web.
- **G4 [verified] Migration file names are ahead of the calendar.** The newest is `20261119000002` and today is 15 Nov. A migration named with today's date would sort before ones already applied. Number every new migration after the newest existing one.
- **G5 [verified] The old names are still in the running system:** "Starting Flinderax application" in the log, `FLINDERAX_UTC_OFFSET_MINUTES`, the `fx-` cache prefix in `sw.js`, the `flinderax-whatif-v1` storage key, `flinderax.db` locally.
- **G6 [verified] The container runs as root and base images float** (`oven/bun:1`, `cargo-chef:latest-rust-1`, `@types/bun: latest`). Add a non-root user, pin image digests and the type package.
- **G7 [verified] There is no guide for an agent or a new contributor.** No `CLAUDE.md`, no architecture note. Add one page: the layering rule, the money units, the sealed-surprise rule, the release order, how to add a migration and a query.

### 5.9 Web app beyond the slip pages

- **W4 [verified] 13 of 20 pages have no page-level test:** Account, Accounts, Auth, CardDetails, CreateCard, Dashboard, Money, Plan, Review, Spending, Week, WhatIf, Working. Their components are tested; the wiring is not.
- **W5 [verified] One error boundary for the whole app** (`web/src/main.tsx`). A crash in one card blanks the page. Add a boundary per route and per dashboard panel.
- **W6 [verified] Development has no live reload.** `bun run dev` rebuilds and the page is refreshed by hand.
- **W7 [carried] Not re-checked:** `utils/joy.ts` slices a UTC timestamp as a local date; `joy/plan.ts` picks 01:00 the next day for "Tonight" after 23:00; stale full-object commitment updates can race.

Bundle size is fine: 102 chunks, 1.1 MB raw and 336 KB compressed in total, loaded by route.

## 6. Enhancements for the slip and the draw

**E1 [proposal] Replace tag-taste with a small learned model, per person.**
Keep it explainable and bounded as today, but learn from more than tags:

- Features per slip: tags, setting, cost band, energy, duration, distance band, indoor/outdoor, weekday or weekend.
- Signals, strongest first: veto, rating, "kept" straight from a draw, put-back with reason "not my thing", actual date happened.
- Model: a Beta-Bernoulli score per feature value per person with a decay half-life of about six months, combined by averaging as now. Draw by Thompson sampling (sample each score from its Beta, then weight) instead of using the mean, so uncertain kinds of date get tried.
- Choose the prior on purpose. A uniform Beta(1,1) over-explores new arms; the current `PRIOR = 3.0` on each side is a sensible start.
- Combine the two people by the lower of their two scores, so the draw favours what both like.
- Benchmark against the current picker and pure random on recorded history before switching; at this data size a random baseline is hard to beat.

**E2 [proposal] Both-want-it matching.** Each partner privately marks slips "want", "fine" or "not for me". A slip both want gets a clear boost and a badge. Neither sees the other's "no". The app already has this privacy pattern in "Meet in the middle"; current couples apps (Duo Lists, Connected, DateMatch) are built around it.

**E3 [proposal] Say why this slip.** Return reasons on the pick card: "never done", "you both rated cooking dates 5", "fits ₹1,500 and 20 km", "back in season this month". The picker already computes every input.

**E4 [proposal] Capture from where ideas come from.**

- A share target in the manifest, so "Share → joy" from Instagram, Maps or a browser opens the slip form prefilled.
- Server-side expansion of `maps.app.goo.gl` short links (`maplink.ts` cannot do it in the browser) with an allow-list of hosts and no redirects off that list.
- Optional: paste any text or link and have Claude draft the slip (title, cost, hours, tags, booking) for review. Use `claude-haiku-5-5` for this, behind a per-couple daily cap, and send only the pasted text.

**E5 [proposal] The date budget inside the draw.** Show "₹2,300 left for dates this month" on the card and mark a pick that would go over, using the same number the dashboard holds back.

**E6 [proposal] Close the loop after the date.** The morning after: one screen asking did it happen, how was it (stars), what did it cost (prefilled from the linked transaction), add a photo. This is what turns S1's `planned` into `did_it` and feeds E1.

**E7 [proposal] Freshness.** Flag slips whose hours or cost were last checked over six months ago; offer "still right?" on the pick card.

**E8 [proposal] Variety.** Damp slips that share the setting and main tag of the last two dates, and add a "something new" draw that only picks never-done slips.

## 7. Enhancements for the platform

- **N1 Notifications.** Add the manifest, then Web Push with VAPID keys: bill due tomorrow, date tomorrow with the leave-by time, booking task due, partner checked in for the middle, birthday in three days. Ask permission from a button, inside the installed app. Keep payloads free of amounts and names, as the calendar feed already does.
- **N2 One "coming up" list.** Bills, planned dates, birthdays, follow-ups and booking tasks in one timeline on Today, and one calendar feed.
- **N3 Offline writes.** Queue slip saves, check-ins and manual transactions in IndexedDB and replay them; requires the idempotency keys from M2.
- **N4 Shared money view for the couple.** Money is per person and Dates is per couple. For the stated goals (a wedding, one child) add couple-level goals that both can see and fund.
- **N5 Wedding and child plans as first-class life-line choices** with their own budget lines, since those are what the life line is for in this household.
- **N6 Passkeys** for sign-in, with the password kept as a fallback.

## 8. What must be true to call it S tier

1. No single failure loses data: off-site, tested, automatic backups of the database and photos.
2. Every money-changing request is idempotent and every money value is an integer.
3. A slip's life is modelled truthfully (idea → planned → happened or cancelled), and everything learned comes from what happened.
4. The draw is decided by the server and can explain itself.
5. `master` deploys itself after green CI that includes clippy, format, audit, generated-type drift and browser tests.
6. The app reaches out (notifications) instead of waiting to be opened, and installs like an app.
7. One unit of money, one settings store, one navigation, one definition of "today".
8. Nothing private is in public history.
9. Nothing arrives and vanishes: an unreadable bank alert is kept and shown.
10. The export holds everything and can be loaded back.
11. Long-range numbers show their range and their assumptions, and the assumptions can be changed.

## 9. Things not to break

- The picker is pure and deterministic under a seeded RNG. Keep IO out of `picker.rs` and `taste.rs`.
- "Meet in the middle" never reveals one partner's answers: not in the view, the card state or a hint.
- Sealed surprises: `visible_list`, `visible_get` and `unsealed` are the only doors to a slip by id.
- Logs record route templates, never real paths (tokens live in paths).
- Enrichment only fills blanks and never overwrites what a person typed.

## 10. Roadmap

| Phase                                    | Goal                                      | Items                                                                                                               |
| ---------------------------------------- | ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| 0. Stop the bleeding (days)              | Data cannot be lost; history is clean     | O1, X1, O3 (health check), O2 (deploy token, clippy and fmt in CI), R1, R2, D3, G4 (note it in the agent guide), G7 |
| 1. Truthful slips (1–2 weeks)            | The model matches reality                 | S1, S2, S3, S4, S6, S7, S8, S10, then E6                                                                            |
| 2. Integer, idempotent money (1–2 weeks) | No float, no double posts, no silent gaps | M1 with C1, C2, M2, P1, I1, the "still present" list in M3, then the "not re-checked" list one test at a time       |
| 3. A smarter jar (2 weeks)               | The draw learns and explains              | S5, S13, S14/E1, S15, S16, S17, E2, E3, E8, S12, D2                                                                 |
| 4. Reach out (1–2 weeks)                 | Installable, notifying, stays signed in   | A1, W1, N1, N2, E4, E5, E7, D1                                                                                      |
| 5. One app (2–3 weeks)                   | The seams are gone                        | P2, P3, P4, P5, O5, S9, X2, D5, R3, L3, G2, G3, G5, K1                                                              |
| 6. Structure (2 weeks, can interleave)   | Every area is built the same way          | G1 with I5, D4, R4; C3, A3, A4, I3, G6                                                                              |
| 7. Honest long-range numbers (1–2 weeks) | The life line shows its uncertainty       | L1, L2, L4, K2                                                                                                      |
| 8. Proof (ongoing)                       | It stays S                                | T1, T2, T3, T4, W4, W5, O4, A2, I2, I4, N3, N4, N5, N6                                                              |

Phases 0 and 1 are independent and can run in parallel. Phase 3 depends on phase 1 (E1 needs the `planned`/`did_it` split and the peeks table). N3 depends on M2. Phase 6 is refactoring with no behaviour change, so do each file split as its own commit with the tests untouched.

## Sources

- [Litestream: Replicating to Tigris (Fly.io)](https://litestream.io/guides/tigris/)
- [Fly.io: Litestream, revamped](https://fly.io/blog/litestream-revamped/)
- [Stanford CS224R project: cold-start recommendation as a contextual bandit](https://cs224r.stanford.edu/projects/pdfs/Ela%20Naz%20Sigin%20Anastasiya%20Masalava%20Eva%20Casto%20submission_416288591/CS224R_Final_Paper.pdf)
- [Dynamic Prior Thompson Sampling for Cold-Start Exploration](https://arxiv.org/html/2602.00943v1)
- [Apple: Sending web push notifications in web apps and browsers](https://developer.apple.com/tutorials/data/documentation/usernotifications/sending-web-push-notifications-in-web-apps-and-browsers.md)
- [Pushpad: iOS special requirements for web push](https://pushpad.xyz/blog/ios-special-requirements-for-web-push-notifications)
- [Connected: date night feature](https://www.connectedcouples.app/features/date-night)
- [Duo Lists couples app](https://www.trendingtopics.eu/duo-lists-vienna-couples-app/)

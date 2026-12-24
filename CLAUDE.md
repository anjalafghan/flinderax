# joy: guide for agents and new contributors

A private life-planning app for one household: money (Flinderax) plus the date jar (Joy). One Rust (axum 0.8, SQLite via sqlx) server serves the JSON API and the built React 19 SPA in `web/`; the MCP connector in `mcp/` runs inside the same image. Bun bundles and tests the web and the connector.

> **History.** This tree was `next/`, the money-first rebuild, until 21 Dec 2026. The old app (root `src/`, `web/`, `mcp/`), the old-vs-new checker (`next/compare`) and the one-time cutover import were removed then; all of it is in git at `2a00d4a7`. Older docs (`docs/history/`, `docs/superpowers/`) still say `next/...` for what is now the root, and `bun run next:...` for what is now `bun run ...`. The cutover's rollback (old image + `/data/joy-app.db`) is in `docs/history/CUTOVER.md` §7.

## Working with the owner

- Work through to the end without check-ins; settle unclear points yourself and record them as rulings in `docs/superpowers/rulings/`. A maths or logic error in money is the thing to fear most.
- Ask only before an outward step (push, deploy). "Release it" is that yes: commit to `develop`, then run `bun run release --wait` (Release order below).
- Keep updates short and in plain words, at milestones. When asked "how do I…", give the page and the taps.
- For plans about the owner's own habits or life, ask what happened with the last plan first, and keep to one small step at a time.

## Layout and layering

- `src/rules/`: pure rules (money in `rules/money/`). No IO, `today` is passed in. Keep it that way.
- `src/db/`: SQL helpers (money in `db/money/`, bank texts and statements in `db/ingest/`).
- `src/http/`: HTTP handlers and the route table (`http/mod.rs`). New code: handler in `http/x.rs`, SQL in `db/x.rs`, rules in `rules/x.rs`.
- `src/jar/`: the Date Jar. `jar/picker.rs` and `jar/taste.rs` are pure and deterministic under a seeded RNG; keep IO out. All Dates SQL is in `jar/db/`, its handlers in `jar/api/`.
- `web/src/`: SPA. Dates lives in `web/src/joy/`.
- `mcp/`: the MCP connector (TypeScript, Bun, its own `bun.lock`). The image ships it bundled into one file (`/app/mcp/http.js`, no `node_modules`); `src/http/mcp_proxy.rs` starts it as a loopback child on the first `/mcp` request (when `JOY_MCP_ENTRY` is set), forwards `/mcp` to it, and stops it after 10 idle minutes. It only calls Joy's own API with the caller's scoped token.
- `scripts/`: check, release, deploy, pull-prod, backups (`pull-backup.sh` and the launchd job in `backup-job/` run on the owner's Mac). `e2e/`: Playwright. `docs/`: design, rulings, plans, history.

## Design

The look is the approved 7 Dec mockups ("Technical Grotesque"), written down in `docs/design.md`: monochrome bordered bento cards, the current place as an inverted pill, outlined pill buttons, Red Hat Display headings, Instrument Sans body, IBM Plex Sans figures, Geist Mono amounts, colour only in data; the Date Jar adds Chewy, Sniglet and blush. Tokens and the type scale live in `web/src/index.css`; use the Tailwind names, never hex. Motion is plain CSS (180ms state changes, `.surface-enter` for things that appear); there is no animation library, so no Magic UI and no `motion`. Behaviour comes from the shadcn/ui primitives in `web/src/components/ui`. Fonts are self-hosted (the CSP allows no font or image host). Read the design doc before restyling a page.

## Rules that must keep holding

- Money is integer paise everywhere, Dates included. Rupees typed into a form become paise only through `validate::paise_from_text`; form fields are filled with `validate::plain_rupees`; the Date Jar formats for display with `jar::ctx::Ctx::money`. Never add float money.
- A slip sealed as a surprise answers **404, never 403**, to the partner it is for. `jar::db::visible_list`, `visible_get` and `jar::api::unsealed` are the only doors to a slip by id; lists filter through `jar::db::sealed_ids`. One deliberate exception: a *kept* sealed date (`jar::api::history::open_row`) answers 403, because Kept shows the partner a sealed card for it; its photos (`open_photo_row`) still answer 404. A surprise only stays sealed while its date is `did_it`: a cancelled one gives the slip back.
- "Meet in the middle" (`jar/api/middle.rs`) never reveals one partner's answers; a middle draw's reasons never quote the merged budget or reach (`decide.rs` `card`). The duplicate-title check and the venue fill (`jar::db::duplicate_of`, `jar::enrich::run_one`) skip slips sealed from the caller.
- Logs record route templates, never real paths (tokens live in paths).
- Security (ruling `2026-12-23-security.md`): a guess is counted before it is checked (`RateLimiter::take`, then `give_back` when right); a route that works without a session sets a small body limit; `/mcp` needs a live API token before Bun starts; the server posts notifications only to the push services named in `http::push::is_push_service`.
- Backups are made on the owner's Mac, never by the server (`docs/backups.md`): no on-volume copies, no backup routes, no backup token. The Mac job runs `joy snapshot <path>` and `joy errors [--days N]` over `fly ssh`; both only read `DATABASE_URL` / `JOY_DB_FILE` (no migration, never create a database).
- The server has 256 MB (about 214 usable). `memory::give_back_what_is_freed` must stay the first call in `main`: without it glibc keeps every photo's memory after it is freed (41 to 153 MB from one look through the photos; it stopped answering on 23 Dec 2026). A page shows a photo through `thumbOf` / `printOf` (`web/src/joy/photo.ts`); only the full-screen viewer loads the full one. Photos and their copies are stored as WebP (`jar/photos.rs`; quality 82 for the one kept, compared by eye); ones from before 23 Dec 2026 stay JPEG, and `photos::kind_of` says which.
- The server listens on `HOST` (default `127.0.0.1`); `Dockerfile`, `Dockerfile.prebuilt` and `fly.toml` set `0.0.0.0`. Keep a new way of running the image setting it too.
- A person's week, treats, people and health are theirs alone. One thing crosses over: a day *both* partners ticked, and only while both have said yes (`habit_shares`, `POST /api/week/share`); the partner's own ticks never show.
- Enrichment only fills blanks.
- A 3D keepsake belongs to a kept date, not its slip (`joy_keepsakes`, ruling `2026-12-23-made-keepsakes.md`): made in Blender (`tools/keepsakes3d`, skill `improve-the-kept`), put live with `joy keepsake` over `fly ssh`, never for a sealed surprise. The app shows finished pictures (`keepsakes/MadeArt.tsx`): never WebGL, and nothing may run while it is at rest.
- Signed links (photos, calendar, envelopes) use `DATES_URL_KEY`. Set it as a Fly secret; without it the key derives from `PASETO_KEY`, and rotating the login key breaks every link. To set it without breaking links already sent, pin today's key: `DATES_URL_KEY=hex:<sha256 of PASETO_KEY>`.
- Anything a user owns must be in `GET /api/export` (`http/export.rs`, `USER_TABLES`, parent before child) or on the deny list in `tests/api/lifecycle.rs`; that test fails when a new table is neither. A scoped-token export leaves out the tables behind routes `TOKEN_DENIED` blocks (`TOKEN_HIDDEN`), and a partner's line on a kept date only once the caller has written theirs. There is no import route.
- Session tokens are PASETO v4 (`rusty_paseto`). `PasetoParser::default()` checks `exp`/`nbf` itself; never add `.check_claim(ExpirationClaim::default())` (since 0.10.2 it demands exp == 2019-01-01 and refuses every token). `http::auth::tests::a_minted_token_parses_back` and `tests/api/jar.rs` (a token from an older crate version still parses) guard sign-in across crate updates.

## Migrations and SQL

- Never edit an existing migration (checksummed, applied in production). Add a new one.
- **Numbering:** the newest migration is dated ahead of the calendar (`20270101…`). Name new ones after the newest existing file, not today's date, or they sort before ones already applied.
- After changing any SQL: `cargo sqlx prepare -- --bin joy` and commit `.sqlx/`. Use sqlx-cli 0.9 (`cargo install sqlx-cli --version 0.9.1 --no-default-features --features sqlite --locked`). It needs a migrated database; use a scratch one: `DATABASE_URL=sqlite:///tmp/prep.db?mode=rwc cargo sqlx database setup && DATABASE_URL=... cargo sqlx prepare -- --bin joy`.
- Dynamic SQL (`format!`, a `&str` parameter) must be wrapped in `sqlx::AssertSqlSafe(...)`; only wrap text built from constants or schema names, never from request input.

## How the draw and the history work (read before touching slips)

- Putting a slip back is unlimited. Each one is a row in `joy_peeks` (optional reason; only `not_my_thing` teaches taste), never in `joy_history`.
- A kept date is `joy_history.outcome = 'did_it'` from the moment it is kept, but it only _counts_ once its day has passed (`times_done` is derived in `jar::db::COLS`). `last_done_at` includes planned dates so a booked slip is not drawn again. "Did it happen?" (`POST /history/{id}/happened`) confirms or cancels (`outcome = 'cancelled'`).
- A slip can be kept or planned only through `jar::db::drawable_get` (not archived, not passed on, not sealed).
- Envelope links expire (`share_expires_at`); unsharing clears them.
- A date paid from the savings jar (`from_savings`) puts the money back when it is cancelled or deleted, once.

## Money rules (read before touching `rules/money`)

- Safe to spend (`cash.rs`, ruling `2026-12-22-left-to-spend.md`): spending all of it must break nothing. Cash goes to what is owed first (fixed payments, card money, and the card money and bills the reserve can't pay, worked out per account), then this month's savings, then Dates, then personal. Making the month's move never changes what is left. Money on its way back counts in "Can I afford…?" only for what it adds once it lands. `plan.standing` (`standing.rs`) counts every rupee in the accounts once; the web never adds it up itself.
- One label (`spending.rs`, ruling `2026-12-22-one-label.md`): Myself is your own payments that are not a date's (`DatesIn::own_paid`). Never work it out by taking what Dates cost off what was spent: Dates counts each linked payment on the day it was paid (`jar::db::DATE_COSTS`) and also holds costs you did not pay. With `calendar_cutover` (setting `calendar_months`) every budget runs from the 1st.
- The bank says (`cash.rs`, `db/money/settle.rs`, ruling `2026-12-23-bank-says.md`): an account whose bank texts reach joy (`AccountIn.bank_fed`) is never moved by the calendar: no expected pay, no expected bill. A bill not seen leaving stays held until the bank's balance is from more than 2 days after its day. Payee rules (`alerts::rules_for`) can hold up to an amount or say `uncategorized` ("ask me"); tagging one payment never changes such a rule, and a one-word rule matches only a name that starts with it.
- Entered twice (`duplicates.rs`, ruling `2026-12-22-duplicates.md`): every handler that adds or renames something the plan counts calls `http::money::duplicates::guard` first (422 `code: "duplicate"`; `X-Add-Anyway: 1` saves it and remembers both are real). A new kind of record joins `RecordKind` and `db::money::duplicates::records`. Never work around a duplicate in the maths, and never merge or delete one unasked.
- Daily spending (`daily.rs`, ruling `2026-12-21-daily-money.md`): never add an overrun to a cash gap. Card activity after a bank reading changes the forecast, leaving the bank reading intact. Cover from unassigned savings requires a fresh offer and creates a reversible set-aside, never a payment.

- A commitment every few months (a perfume every 4) is `frequency = 'monthly'` with `every_months` 2-11 and a `first_month`; the `frequency` CHECK is not widened. Read it through `Freq::from_columns` (`rules/money/calendar.rs`), never by comparing the strings.
- Which card a payment was for (`card_payment.rs`, `db/money/card_payments.rs`, ruling `2026-12-24-which-card.md`): a bill paid through CRED names no card, so joy asks and suggests the closest bill; nothing comes off a card until the person answers. The answer is a link (`card_payments`), read by `db::money::cards::activity`; the bank's figures are never rewritten, newer figures win, and a payment the card's own bank reports counts once.
- Transfers into the reserve (`db/money/transfers.rs`, `transfer_cover.rs`): a reserve credit counts as own money only when a spending-account debit (same amount, ±3 days) or an "I moved" tap lines up. A matched tap is linked (`to_txn_id` / `from_txn_id`) and the bank rows must not move the balance again; one tap paid as several credits, or as more than was tapped, takes every own-money credit within ±3 days once they add up to at least the tap (cover rows with `tap_id`, which never count as money or move a balance); an untapped one becomes `source = 'bank'` (never adjusts balances). An alert without "Avl Bal" moves the balance by its amount unless a tap or an auto-posting already did. Spending-account debits count against the allowance (`bank_spent`, `rules/money/spending.rs`), except transfers, income, investments, refunds, bills, rent, EMIs and fees.
- A fixed payment paid in bits through the month (`commitments.spread`, monthly only) is paid down by the spending account's debits of its category, oldest first, up to its amount; those debits are not spending, only what goes past it is. It never matches one debit of its full amount.
- Spare money in the reserve (`rules/money/spare.rs`, `http/money/spare.rs`, `GET /api/plan/surplus`, `POST /api/plan/spare/apply`): what the reserve holds beyond card money, set-asides, its floor and goal money goes first to the next yearly bill it pays within 90 days (all it still needs), then to goals that are behind by priority; on-track goals get nothing extra, the rest stays as savings. Applying only records it and never moves a balance; it refuses a stale `spare_paise` with 409.
- Goals (`rules/money/goals.rs`, `db/money/goals.rs`): needs fill from savings by priority, wants from the wants allowance. A goal can be skipped for one pay period (`goal_skips`); `hold = 'keep'` keeps a goal's share in the spending account; `repeat_months` goals start over when bought.
- Funded money (`rules/money/funding.rs`, `funding_ahead.rs`, ruling `2026-12-21-funded-money.md`): an earmark is *allocated*; it is *funded* only as far as its own account's cash reaches after everything ranked above it (card money, committed bills and take backs, the emergency fund, planned needs and envelopes, other safety money, then shares of what is left). Never show awaiting money as available, never fund across accounts, and never write a record to make funding add up. A goal's completion month comes from the month walk (`plan.funding.goals[].forecast`), never from one month's share; "behind this month" is not "late". Callers that read only a budget use `plan_unforecast`.
- Emergency and safety-net goals require an explicit named withdrawal. A skipped need stays in plain savings. A skipped want restores its allowance. Only later contributions repay a draw, oldest first. A health debit has no automatic emergency funding.
- Financial review (`rules/money/planning.rs`, `/api/money/planning`, `money_planning`) uses backed Emergency earmarks and user-selected accessible deposits. A positive tax estimate after credits is held before voluntary transfers. Projection inputs never post cash. Check the full term of a proposed EMI, up to 24 months. See `docs/superpowers/rulings/2026-12-21-household-planning.md`.
- An RD / FD with `accounts.purpose = 'dates'` is kept for Dates: payments into it come out of the Dates pot, never out of savings.
- Bank texts the parser can't read are kept 30 days in `unrecognized_alerts`.

## Sign-in, tokens, offline, notifications

- Web sign-in is an HttpOnly `joy_session` cookie (SameSite=Strict). Unsafe requests authenticated by the cookie must carry `X-Joy: 1`. The page keeps only a harmless `s_…` id under `localStorage.token` (it names the offline cache; never the token). Bearer tokens still work for scripts.
- Scoped API tokens (`api_tokens`, `/api/tokens`, used by the MCP): every write, and every write refused, is a row in the audit log (by route template); reads only update `last_used_at`. Scopes are decided per path prefix in `http/tokens/scopes.rs` (`required_scopes`, `TOKEN_DENIED`); `tests/api/tokens.rs::every_api_route_has_a_token_decision` fails until a new route has one. Tokens never reach import, push, token management or couple membership.
- Every authenticated POST accepts an `Idempotency-Key` header and is then done once (`http/idempotency.rs`): a success is replayed, a failure frees the key, a request still running answers 409 (the outbox keeps it and retries), and a claim left unanswered for 2 minutes can be taken over. Use the header for new POSTs, not a body field (moves still read the old `idempotency_key` body field for older clients). The web outbox (`web/src/offline.ts`) relies on it.
- Notifications (`http/push.rs`, `db/push.rs`, `docs/notifications.md`): a morning and an evening digest of counts only (never names or amounts), sent by a scheduled call to `/api/internal/push/run` (`.github/workflows/notify.yml`). New nudge kinds must keep that rule.

- Slow lines (`web/public/sw.js`, `web/src/services/saved.ts`): a kept read shows its saved copy after 2 s and says so; the live answer is never dropped, the page collects it when it lands (`{type: "late"}`). A copy asked for before the last write is never shown while the live one can still come. A new address in the worker's `KEEP` needs a line in `queryOf`. The "from 09:12" mark is per address (`useOffline` is the plan's), so another read's live answer cannot make old money look fresh.

## Testing on real data

`bun run pull-prod` copies production (a `joy snapshot` of `/data/next.db`, and photos) into `local-data/prod-next.db` (git-ignored); `bun run dev` serves a fresh copy of it at http://localhost:3300 (the server listens on `127.0.0.1` only: `HOST` defaults to loopback, and the image and `fly.toml` set `0.0.0.0`). Every password in the copy becomes `local-pass-123`, and push subscriptions are dropped. Check UI changes there rather than on a new empty database, at phone width (375px) as well as desktop: nothing may wrap mid-word or run off the screen, and every control is at least 44px tall. Start the server with the Terminal panel, not the preview runner: macOS blocks the runner from reading `~/Documents`. Automated tests keep their own throwaway databases.

## Checks (all must be clean before merging)

`bun run check` (`scripts/check.sh`; add `-- --e2e` for the browser tests too; that is the release gate). It runs every check every time, side by side: Rust tests, clippy (in its own `target/clippy`, because cargo holds a target folder's lock for a whole `cargo test`), web typecheck / lint / test, mcp, the scripts' tests and, with `--e2e`, Playwright, which starts as soon as the Rust tests' build has made `target/debug/joy`. Each check's output is in `target/check-logs/<name>.log`, printed in full when it fails; `CHECK_SERIAL=1` runs them one at a time. The browser tests run on half the cores (`NEXT_E2E_WORKERS`, default `50%`); every test signs up its own people, so a new test must not share state with another, and must wait for a save before navigating away.

Rust tests: unit tests live beside the code and get a migrated database from `crate::test_support` (a copy of one template). API tests are one binary, `tests/api/` (one module per area, shared harness in `tests/api/common.rs`); add new ones there, not as new `tests/*.rs` files. `tests/api/read_routes.rs` calls every signed-in GET route on a new account and fails on any 5xx (a new route file joins its `ROUTE_FILES`). `tests/api/route_contract.rs` checks that every `/api/...` path written in `web/src` and `mcp/src` reaches a server route, so renaming a route means updating its callers in the same change. Web tests sit next to the code (`web/src/**/x.test.ts(x)`).

Every user-facing feature has a line in `e2e/reach.spec.ts`: it is reached from Today by taps only, at phone width. A feature that is not in that test is not done.

`target/` and the release folder's are cleaned by `scripts/tidy-target.sh` after a successful release when one passes 40 GB or 14 days (`bun run tidy`, `--force` to clean now).

`cargo fmt` is not enforced: the code base is not rustfmt-formatted, so do not run it over files you are not otherwise changing. Don't run prettier over golden snapshots (`*_golden.json`, `tests/golden/`) or `web/index.html` (the inline theme script's hash is pinned in the CSP, `src/http/headers.rs`).

API types the web shares with Rust are generated (`src/ts_bindings.rs` → `web/src/services/generated.ts`, ts-rs): derive `ts_rs::TS` on the struct, list it there, run `UPDATE_GOLDEN=1 cargo test ts_bindings`, and import it in the web instead of writing an interface.

## Release order

Commit to `develop`, then `bun run release` (`scripts/release.sh`; `RELEASE_DRY_RUN=1` does all but the push and the deploy, `--skip-checks` leaves out the gate, `--no-follow` returns at once). It ships local `develop`'s commit from a worktree beside the checkout (`../flinderax-release`, so uncommitted files never ship; **kept between releases** with its build folder, so only what changed is compiled: don't delete it to tidy up, `bun run tidy --force` does that), runs `bash scripts/check.sh --e2e` with the Linux server compiling beside it, pushes that exact commit to `origin/develop` (fast-forward only), builds and deploys, checks `/healthz` and that every machine runs the new image, then runs `scripts/tidy-target.sh` and prints how long each step took. It logs to `logs/deploys/`; `bun run deploy:status` / `deploy:log` read it.

**Agents release with one call and no polling:** run `bun run release --wait` once with Bash `run_in_background`. It prints nothing while it runs and, when it ends, a short summary (result, Fly version, time taken, and on a failure the step it stopped at and the log's last 40 lines), exiting 0 or 1; the exit notifies you. Never poll `deploy:status`, never use Monitor for it, never start it in the Terminal panel and watch from outside. The owner can watch the same release live with `bun run deploy:log` in the Terminal panel.

Underneath it is the deploy step alone, `bun run deploy`, which builds from the checkout it runs in, so uncommitted work there would ship: use it only from a clean checkout. `scripts/build-prebuilt.sh` cross-compiles the server (release profile: thin LTO, ~32 MB) with cargo-zigbuild, builds the web and bundles the connector on the Mac into `target/deploy-stage`, then `fly deploy --depot=false` there with `Dockerfile.prebuilt`, a copy-only image. `bun run deploy:source` builds everything in Docker from the root (`Dockerfile`, ~20 min), the fallback; keep `Dockerfile.prebuilt`'s runtime stage in step with `Dockerfile`'s. Config `fly.toml`, Fly app `joy`, https://joy.fly.dev. `bun run image-smoke` boots the image on a copy of production. `master` is not part of releases. CI runs on push. `/healthz` runs `SELECT 1` and is the Fly health check.

## Known open work

See `OPEN_ITEMS.md` (local, git-ignored) for the prioritised list.

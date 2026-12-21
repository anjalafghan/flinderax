# joy: guide for agents and new contributors

> **Production runs `next/`** since the money-first cutover (`next/CUTOVER.md`). `/src`, `/web`, `/mcp`, `fly.old-app.toml` and `scripts/release.sh` are the old app, kept unchanged for the rollback only until the 30-day rollback window ends; then they are deleted and `next/` moves to the root. next's rules are in `next/` (`STAGE*_NOTES.md`, `CUTOVER.md`) and `docs/superpowers/rulings/`.

A private life-planning app for one household: money (Flinderax) plus the date jar (Joy). One Rust (axum 0.8, SQLite via sqlx) server serves the JSON API and the built React 19 SPA in `web/`. Bun bundles and tests the web.

## Working with the owner

- Work through to the end without check-ins; settle unclear points yourself and record them as rulings in `docs/superpowers/rulings/`. A maths or logic error in money is the thing to fear most.
- Ask only before an outward step (push, deploy). "Release it" is that yes: commit to `develop`, then run `bun run next:release` in the owner's Terminal panel (Release order below).
- Keep updates short and in plain words, at milestones. When asked "how do I…", give the page and the taps.
- For plans about the owner's own habits or life, ask what happened with the last plan first, and keep to one small step at a time.

## Layout and layering

- `src/planner/`: pure rules. No IO, `today` is passed in. Keep it that way.
- `src/joy/picker.rs`, `src/joy/taste.rs`: pure and deterministic under a seeded RNG. Keep IO out.
- `src/handlers/`, `src/joy/api/`: HTTP. Newer files still mix SQL and rules; new code should follow `handlers/x.rs` (HTTP), SQL helpers, `planner/x.rs` (rules).
- `src/joy/db/`: all Dates SQL (`mod.rs` plus submodules).
- `src/routes/`: route tables (which path goes to which handler).
- `web/src/`: SPA. Dates lives in `web/src/joy/`.
- `mcp/`: the MCP connector (TypeScript, Bun, its own `bun.lock`). It ships inside the Joy image: `src/mcp_proxy.rs` starts it as a loopback child on the first `/mcp` request (when `JOY_MCP_ENTRY` is set), forwards `/mcp` to it, and stops it after 10 idle minutes. It only calls Joy's own API with the caller's scoped token.

## Design

The look is the approved 7 Dec 2026 mockups ("Technical Grotesque"), written down in `docs/design.md`: monochrome bordered bento cards, the current place as an inverted pill, outlined pill buttons, Red Hat Display headings, Instrument Sans body, IBM Plex Sans figures, Geist Mono amounts, colour only in data; the Date Jar adds Chewy, Sniglet and blush. Tokens and the type scale live in `web/src/index.css`; use the Tailwind names (`card`, `raised`, `separator`, `accent-red`, `text-section-title`...), never hex. Building blocks are in `web/src/components/ui/panel.tsx`. Motion is plain CSS (180ms `ease-state` for state changes, `.surface-enter` for things that appear); there is no animation library, so no Magic UI and no `motion`. Behaviour comes from the shadcn/ui primitives in `components/ui`. Fonts are self-hosted (the CSP allows no font or image host). Read the design doc before restyling a page.

## Rules that must keep holding

- Money is integer paise everywhere, Dates included. Rupees typed into a form become paise only through `validate::paise_from_text`; form fields are filled with `validate::plain_rupees`; `Ctx::money` formats for display. Never add float money.
- A slip sealed as a surprise answers **404, never 403**, to the partner it is for. `visible_list`, `visible_get` and `unsealed` are the only doors to a slip by id; lists filter through `db::sealed_ids`. One deliberate exception: a *kept* sealed date (`history::open_row`) answers 403, because Kept shows the partner a sealed card for it; its photos (`open_photo_row`) still answer 404. A surprise only stays sealed while its date is `did_it`: a cancelled one gives the slip back.
- "Meet in the middle" never reveals one partner's answers.
- Logs record route templates, never real paths (tokens live in paths).
- Enrichment only fills blanks.
- Signed links (photos, calendar, envelopes) use `DATES_URL_KEY`. Set it as a Fly secret; without it the key derives from `PASETO_KEY`, and rotating the login key breaks every link. To set it without breaking links already sent, pin today's key: `DATES_URL_KEY=hex:<sha256 of PASETO_KEY>`.
- Anything a user owns must be in `GET /api/export` or on the deny list in `tests/api/lifecycle.rs`; that test fails when a new table is neither.

## Migrations and SQL

- Never edit an existing migration (checksummed). Add a new one.
- **Numbering:** the newest migration is dated ahead of the calendar (`20261119…`). Name new ones after the newest existing file, not today's date, or they sort before ones already applied.
- After changing any SQL: `cargo sqlx prepare -- --bin joy` and commit `.sqlx/`. Use sqlx-cli 0.9 (`cargo install sqlx-cli --version 0.9.1 --no-default-features --features sqlite --locked`) to match the library.
- Dynamic SQL (`format!`, a `&str` parameter) must be wrapped in `sqlx::AssertSqlSafe(...)`; only wrap text built from constants or schema names, never from request input.

## How the draw and the history work (read before touching slips)

- Putting a slip back is unlimited. Each one is a row in `joy_peeks` (optional reason; only `not_my_thing` teaches taste), never in `joy_history`.
- A kept date is `joy_history.outcome = 'did_it'` from the moment it is kept, but it only _counts_ once its day has passed (`times_done` is derived in `db::COLS`). `last_done_at` includes planned dates so a booked slip is not drawn again. "Did it happen?" (`POST /history/{id}/happened`) confirms or cancels (`outcome = 'cancelled'`).
- A slip can be kept or planned only through `db::drawable_get` (not archived, not passed on, not sealed).
- Envelope links expire (`share_expires_at`); `unshare` clears them.
- A date paid from the savings jar (`from_savings`) puts the money back when it is cancelled ("did it happen?" no) or deleted, once. Saving for or keeping from the jar goes through `drawable_get` too.
- A commitment every few months (a perfume every 4) is `frequency = 'monthly'` with `every_months` 2-11 and a `first_month`; the `frequency` CHECK is not widened. Read it through `Freq::from_columns`, never by comparing the strings, so the planner, bills, year view, auto-post and tax all agree.
- Quiet marks (`joy_wants`): a person only ever sees their own, plus `both_want`. Never return or export the partner's level; the draw only turns them into weights.
- `POST /api/import` loads an export back (money and people; Dates is left alone). New user tables join `export::USER_TABLES` in parent-before-child order, and the round-trip test in `tests/api/auth_integration.rs` should cover them.
- Web sign-in is an HttpOnly `joy_session` cookie (SameSite=Strict). Unsafe requests authenticated by the cookie must carry `X-Joy: 1`. The page keeps only a harmless `s_…` id under `localStorage.token` (it names the offline cache; never the token). Bearer tokens still work for scripts and older logins.
- Notifications (`src/push.rs`, `docs/notifications.md`): a morning and an evening digest of counts only (never names or amounts), sent by a scheduled call to `/api/internal/push/run`. New nudge kinds must keep that rule.
- Scoped API tokens (`api_tokens`, `/api/tokens`, used by the MCP): every write, and every write refused, is a row in the audit log (by route template); reads only update `last_used_at`. Scopes are decided per path prefix in `app.rs::required_scopes`; a new `.nest("/api/...")` needs a scope there or an entry in `TOKEN_DENIED`, and `every_api_prefix_has_a_token_decision` fails until it has one. Tokens never reach import, push, token management or couple membership.
- Every authenticated POST accepts an `Idempotency-Key` header and is then done once (`src/idempotency.rs`): a success is replayed, a failure frees the key, a request still running answers 409 (the outbox keeps it and retries), and a claim left unanswered for 2 minutes can be taken over. Use the header for new POSTs, not a body field (moves still read the old `idempotency_key` body field for older clients). The web outbox (`web/src/offline.ts`) relies on it.
- Bank texts the parser can't read are kept 30 days in `unrecognized_alerts`.
- Transfers into the reserve (`handlers/transfers.rs`, `planner/transfers.rs`): a reserve credit counts as own money only when a spending-account debit (same amount, ±3 days) or an "I moved" tap lines up. A matched tap is linked (`moves.to_txn_id` / `from_txn_id`) and the bank rows must not move the balance again; one tap paid as several credits, or as more than was tapped, takes every own-money credit within ±3 days once they add up to at least the tap (`cover_taps`: zero-amount cover rows with `tap_id`, which never count as money or move a balance); an untapped one becomes `moves.source = 'bank'` (never adjusts balances), split savings first, then card bills. An alert without "Avl Bal" moves the balance by its amount unless a tap or an auto-posting already did. Spending-account debits count against the allowance (`PlanInput.bank_spent`), except transfers, income, investments, refunds, bills, rent, EMIs and fees.
- A fixed payment paid in bits through the month (`commitments.spread`, monthly only: the Ketto donation's daily autopays, office travel fares) is paid down by the spending account's debits of its category (`planner::spend::spend_paid_spread`), oldest first, up to its amount; those debits are not spending, only what goes past it is. What is still unpaid is held back from the spending account until payday, and it is never late. It never matches one debit of its full amount (that was how a ₹2,000 RD passed for office travel).
- Spare money in the reserve (`planner/spare.rs`, `GET /api/plan/surplus` → `reserve`, `POST /api/plan/spare/apply`): what the reserve holds beyond card money, set-asides, its floor and goal money goes first to the next yearly bill it pays within 90 days (all it still needs), then to goals that are behind by priority; on-track goals get nothing extra, the rest stays as savings. Applying only records it (`bill_set_asides` for one due date, `goal_contributions`) and never moves a balance; it refuses a stale `spare_paise` with 409.
- Goals (`planner/goals.rs`, `handlers/goals.rs`): needs fill from savings by priority, wants from the wants allowance (30% of your own pay; a partner's share joins Dates on top). A goal can be skipped for one pay period (`goal_skips`, `POST /api/goals/skip`): it takes nothing, its date moves a month, and its share is yours to spend (a skipped need's is not handed to the next goal). Once a `move` goal's money has gone to the reserve this period it can't be skipped. `hold = 'keep'` keeps a goal's share in the spending account (set aside, not part of the move). `repeat_months` goals start over on `POST /api/goals/bought` (a negative "Bought" contribution, date moved on).
- An RD / FD with `accounts.purpose = 'dates'` is kept for Dates: payments into it are `Bucket::Dates` in the planner (stored as savings), taken out of the Dates pot, never out of savings. The partner's old "straight to savings" part (`COVERS_SAVINGS_*`) is gone.
- Reward fund (`planner/reward_fund.rs`, `handlers/reward_fund.rs`, `GET /api/rewards/fund`): each finished month is scored across money 40% / health / relationships / future 20% each, against targets learned from the user's own last six months, and pays up to ₹2,000, never more than spending came in under the allowance. A month is settled once into `reward_months` and never rewritten. Payouts build a wallet; a claim with a cost comes out of it (`reward_claims.from_wallet = 1`). New signals must count things done in the month and be capped.

## SQL, offline data and local databases

`cargo sqlx prepare` needs a migrated database. Use a scratch one, not your dev database:
`DATABASE_URL=sqlite:///tmp/prep.db?mode=rwc cargo sqlx database setup && DATABASE_URL=... cargo sqlx prepare -- --bin joy`.
After new migrations, run tests with `SQLX_OFFLINE=true` until your `.env` database is migrated too.

## Testing on real data

`bun run pull-prod` copies production (database and photos) into `local-data/` (git-ignored). Since the cutover it pulls `/data/next.db` into `local-data/prod-next.db` (`bun run next:dev -- --pulled` serves a fresh copy of it at http://localhost:3300); `--old` still pulls the old app's frozen `/data/joy-app.db` into `local-data/joy.db`. Every password in the copy becomes `local-pass-123`, and push subscriptions are dropped. `bun run dev:prod` serves it at http://localhost:3200. Check UI changes there rather than on a new empty database, at phone width (375px) as well as desktop: nothing may wrap mid-word or run off the screen, and every control is at least 44px tall. Run pull-prod again to reset it. Start the server with the Terminal panel, not the preview runner: macOS blocks the runner from reading `~/Documents`. Automated tests keep their own throwaway databases.

## Checks (all must be clean before merging)

```
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
bun run typecheck
bun run --cwd web lint
bun run --cwd web test
bun run --cwd mcp test
bun run e2e
```

**next's gate** is `bash next/scripts/check.sh` (add `--e2e` for the browser tests too; that is the release gate). It runs every check every time, side by side: Rust tests, clippy (in its own `next/target/clippy`, because cargo holds a target folder's lock for a whole `cargo test`), `next/compare`, web typecheck / lint / test, mcp, the scripts' tests and, with `--e2e`, Playwright, which starts as soon as the Rust tests' build has made `target/debug/joy` (serve.sh then skips its own cargo build: `NEXT_E2E_BUILT=1`). Each check's output is in `next/target/check-logs/<name>.log`, printed in full when it fails; `CHECK_SERIAL=1` runs them one at a time in the terminal. The browser tests run on half the cores (`NEXT_E2E_WORKERS`, default `50%`; every test signs up its own people from addresses and names that carry the worker's index, so a new test must not share state with another, and must wait for a save before navigating away). Warm on the 12-core Mac: ~165s one after another, ~50s side by side. Not worth it (measured): opt-level 1 for the crate (all deps rebuild, API tests 15s -> 14s), line-tables-only debug info (incremental 11s -> 11s), nextest (one process per test would migrate a template per test). A fresh worktree builds everything cold (~4 min); cloning a warm `next/target` with `cp -c -R` (APFS, instant) made only joy-next rebuild (66s).

`bun run typecheck` covers `web/` and `mcp/` (run `bun install --cwd mcp` once). Web tests sit next to the code they test (`web/src/**/x.test.ts(x)`); there is no `web/tests/` any more.

Rust tests: unit tests live beside the code and get a migrated database from `crate::test_support` (a copy of one template, never `migrate!()` per test). API tests are one binary, `tests/api/` (one module per area, shared harness in `tests/api/common.rs`); add new ones there, not as new `tests/*.rs` files, which each cost a link. Only tests that change process-wide state stay separate (`backup_restore`, `log_privacy`). `tests/api/read_routes.rs` calls every signed-in GET route on a new account and fails on any 5xx (a new route file joins its `ROUTE_FILES`). `tests/api/route_contract.rs` checks that every `/api/...` path written in `web/src` and `mcp/src` reaches a server route, so renaming a route means updating its callers in the same change. The whole Rust suite takes ~5 s warm; if it gets slow again, look for contention first (`sample` on the test process), not test count.

Every user-facing feature has a line in `next/e2e/reach.spec.ts`: it is reached from Today by taps only, at phone width. A feature that is not in that test is not done.

Browser tests: `bun run e2e` (Playwright; builds the web app and the server and drives them against a throw-away database). Each test gets its own client address because sign-ups are rate-limited per address.

`target/`, `next/target/` and `next/compare/target/` are each cleaned by `scripts/tidy-target.sh` after a successful release when one passes 40 GB or 14 days (`bun run tidy`, `--force` to clean now); it also drops the staged image in `next/target/deploy-stage`.

`cargo fmt` is not enforced: the code base is not rustfmt-formatted, so do not run it over files you are not otherwise changing.

## Release order

Commit to `develop`, then `bun run next:release` (`next/scripts/release.sh`; `RELEASE_DRY_RUN=1` does all but the push and the deploy, `--skip-checks` leaves out the gate, `--no-follow` returns at once). It ships local `develop`'s commit from a temporary worktree beside the checkout (`../flinderax-release`, with `next/target` and `next/compare/target` cloned in, so the build is warm and uncommitted files never ship), runs `bash next/scripts/check.sh --e2e`, pushes that exact commit to `origin/develop` (fast-forward only), builds and deploys, checks `/healthz` and that every machine runs the new image, then removes the worktree, runs `scripts/tidy-target.sh` and lists other worktrees with their size (never removing them). It logs to `logs/deploys/`; `bun run deploy:status` / `deploy:log` read it. Underneath it is the deploy step alone, `bun run next:deploy`, which builds from the checkout it runs in, so uncommitted work there would ship: use it only from a clean checkout. (`next/scripts/build-prebuilt.sh` cross-compiles the server and builds the web on the Mac into `next/target/deploy-stage`, reusing `next/target`, then `fly deploy --depot=false` there with `next/Dockerfile.prebuilt`, a copy-only image; `bun run next:deploy:source` is the old all-in-Docker build, ~20 min, the fallback; config `next/fly.toml`, Fly app `joy`, https://joy.fly.dev). Never add `-e JOY_CUTOVER_IMPORT=1`: that was the cutover's one-time import. `master` is not part of releases. CI runs on push. `/healthz` runs `SELECT 1` and is the Fly health check. next's migrations are applied in production now, so they are immutable like the old app's: add a new one. Rollback, and a second cutover after one, follow `next/CUTOVER.md` only.

The old app's release script below is retired (`bun run release` refuses); kept for the record. It was: commit to `develop`, then `bun run release` (add `--skip-checks` if you just ran them). It works in a temporary worktree (never touches your checkout), runs the checks, pushes `develop`, runs `fly deploy --depot=false` and waits for `/healthz`. `bun run deploy:status` says where the latest one is ("Deployed 22252c8 2 min ago", "Failed at checks: lint"); `bun run deploy:log` follows it live; `bun run deploy:status -a` lists recent ones. Logs live in `logs/deploys/` (git-ignored). `RELEASE_DRY_RUN=1` does everything but push and deploy. The checks are skipped on their own when GitHub CI's `rust`, `web`, `mcp` and `e2e` jobs passed on the same commit; otherwise the server is cross-compiled while they run.

Images: `Dockerfile` cross-compiles natively (build stages run on `$BUILDPLATFORM`, cargo-zigbuild targets amd64), so never let a heavy stage run under emulation on the Mac. `Dockerfile.prebuilt` is the release's copy-only image; keep its runtime stage in step with `Dockerfile`'s, layers ordered least to most often changed.

Don't run prettier over golden snapshots (`*_golden.json`, `tests/golden/`): the tests compare them byte for byte. Nor over `web/index.html`: the inline theme script's hash is pinned in the CSP (`src/headers.rs`).

API types the web shares with Rust are generated (`src/ts_bindings.rs` → `web/src/services/generated.ts`, ts-rs): derive `ts_rs::TS` on the struct, list it there, run `UPDATE_GOLDEN=1 cargo test ts_bindings`, and import it in the web instead of writing an interface. The test fails while the file is stale.

## Known open work

See `OPEN_ITEMS.md` (local, git-ignored) for the prioritised list.

# Tech debt todo (4 Dec 2026, develop d4e3818)

Local only, keep out of git (names security items). Replaces the 26 Nov list: its Phase 1 (WS-A to WS-F) shipped in `f5ee121`. This pass rechecks what was left and adds the debt from the 9 commits since (remote MCP sidecar, scoped API tokens + audit log, daily brief).

Priority = (Impact + Risk) x (6 - Effort). Each is scored 1-5; a lower Effort means a higher priority.

## Status 4 Dec 2026 (develop `ae50f32`, not merged to master, not deployed)

Done and committed on `develop`, all checks green (cargo test, clippy, typecheck web+mcp, lint, web 669 tests, mcp 24 tests, e2e 18/18; envelope e2e flaked once on first navigation, then 3/3):

| ID | Commit | What |
|---|---|---|
| N1 | ae56ca7 | MCP tests + `tsc` in CI (`mcp` job), root `test`/`typecheck`, `release.sh` |
| N6 | 0713bbb, c255947 | CLAUDE.md: `mcp/`, sidecar, token scopes, sqlx-cli 0.9, `AssertSqlSafe` rule |
| N2 | 38c162a | `every_api_prefix_has_a_token_decision` + `TOKEN_DENIED` in `app.rs` |
| N3 | 0713bbb | `tests/api_tokens.rs`: validation, hash-only storage, cross-user revoke, token can't manage tokens, brief |
| K1 (code) | 70dd2af | `DATES_URL_KEY=hex:<64 hex>` pins today's derived key |
| M1 | efd217f | Card API sends `*_paise`; web uses them; rupee floats kept as deprecated for cached clients |
| G6/N4 | 948419c | `joy` user + `docker-entrypoint.sh` (chown /data, setpriv). **Image not built locally (Docker daemon off).** |
| O1 | 38c162a | `/api/internal/backup/photos[/{name}]` + `scripts/pull-backup.sh` |
| O3 | 38c162a | `server_errors` table (5xx + panics per route/day, 30 days), `/api/internal/errors`, printed by the puller |
| D6 | 3f132b5 | sha2 0.11, tower-http 0.7, rusty_paseto 0.10 (0.9 token pinned in `tests/paseto_compat.rs`) |
| D1 | c255947 | sqlx 0.9 + libsqlite3-sys 0.40 (RUSTSEC-2026-0459); paseto trimmed to v4.local (drops curve25519-dalek); stale rsa ignore removed |
| T2 | ae50f32 | `web/src/pages/smoke.test.tsx`: 24 untested pages, loading + all-failing |
| I3 | - | Stale: user rules already live in `merchant_rules`; the seed stays in code on purpose |

Found on the way:
- **Fly has no `BACKUP_RUN_TOKEN` / `PUSH_RUN_TOKEN`**: the off-volume pull and the scheduled push digest both 404 today. Nothing is backed up off the volume.
- **`DATES_URL_KEY` is not set on Fly.** Pin it before any `PASETO_KEY` rotation:
  `fly ssh console -a joy -C 'sh -c "printf %s \"$PASETO_KEY\" | sha256sum"'` -> `fly secrets set DATES_URL_KEY=hex:<that hash> -a joy`.
- `AWS_*` / `BUCKET_NAME` secrets are unused (docs/backups.md says so); unset or reuse as the puller's destination.

Still open:
- D2: crypto-bigint 0.5 (RUSTSEC-2026-0387) via web-push-native 0.5 -> jwt-simple 0.12; no newer web-push-native. Upstream, or replace the crate. `cargo audit` (CI) fails on it.
- T4 generated API types; R8/G1, R16/W8 splits: Phase C, only when touched.
- After one release with the paise fields live, drop the deprecated card rupee floats.

### X1 runbook (needs your go-ahead: rewrites public history)

`flinderax.db` is in 19 blobs across history (b75165d .. 87a7067, deleted in f309713). The last copy has 2 `users` rows **with `user_password` hashes**, 4 cards, 8 card events, 33 deferred-payment rows. The repo is PUBLIC with 35 remote branches.
1. Treat it as already leaked: change both passwords (if they were reused anywhere, change those too).
2. Optional but simplest: make the repo private (GitHub settings).
3. Rewrite: `git filter-repo --invert-paths --path flinderax.db` on a fresh mirror clone, then force-push every branch. Old forks, PR refs (`refs/pull/*`) and GitHub's caches keep the blobs until GitHub Support purges them.
4. Everyone re-clones; delete stale remote branches first to cut the push.

## Snapshot

| Measure | Now |
|---|---|
| Rust in `src/` | 58.5k lines; 15 files over 1,000 lines (largest `joy/db/mod.rs` 1,686, `handlers/ingest/mod.rs` 1,685) |
| Web in `web/src/` (non-test) | 61.8k lines; 5 files over 1,000 (`PlanPage`, `JarPage`, `Slip`, `StatementImport`, `LifePage`) |
| Files in `handlers/` + `joy/api/` that hold SQL | 61 |
| Page tests | 11 of 24 money/life pages; 0 of 11 `joy/pages/` (Dates has 16 tests elsewhere) |
| `mcp/` (Bun MCP server, ships in the prod image) | 5 test files; **not run or typechecked by CI or by `bun run test`** |
| TODO/FIXME markers | 0 |
| `libsqlite3-sys` | still 0.30.1 (sqlx 0.8.6) |
| Runtime container | no `USER`, runs as root, and now starts Bun as a child, also as root |

## Prioritised list

| # | ID | Type | Item | I | R | E | Pri |
|---|---|---|---|---|---|---|---|
| 1 | X1 | Security | `flinderax.db` is still in public git history (`f309713`, `87a7067`, `bb418cf`). History rewrite plus rotation of any key or password it held. | 3 | 5 | 3 | 24, **do first regardless** |
| 2 | N1 | Test/Infra | The MCP server (`mcp/`) ships to prod inside the Joy image but CI never runs its tests or a typecheck. Add a CI job (`bun install --cwd mcp`, `bun test`, `tsc --noEmit`) and add it to the root `test` script. | 3 | 4 | 1 | **35** |
| 3 | K1 | Ops | `DATES_URL_KEY`: confirm it is set as a Fly secret (`fly secrets list -a joy`). Without it, rotating `PASETO_KEY` (needed for X1) breaks every photo, calendar and envelope link. | 2 | 4 | 1 | **30** |
| 4 | N6 | Docs | CLAUDE.md does not mention `mcp/`, the `/mcp` sidecar (`src/mcp_proxy.rs`, `JOY_MCP_ENTRY`), scoped tokens (`app.rs::required_scopes`) or the audit log. Its "Checks" list misses the MCP tests. | 2 | 2 | 1 | 20 |
| 5 | N2 | Architecture | Token scopes live in a hand-kept prefix list in `src/app.rs:207`, apart from the route tables in `src/routes/`. Unknown paths fail closed, which is safe, but every new route silently 403s for tokens until someone edits two places. Add a test that walks the router and asserts each `/api` route has an explicit scope decision (or move the scope next to the route). | 2 | 3 | 2 | 20 |
| 6 | D1 | Dependency | libsqlite3-sys CVE: upgrade sqlx (breaking) and regenerate `.sqlx/`. A change on its own. | 2 | 4 | 2 | 24 |
| 7 | O1 | Infra | Photos have no off-volume backup (`src/backup.rs` covers the DB only). Needs a destination and retention. | 2 | 4 | 2 | 24 |
| 8 | O3 | Infra | No error reporting: panics and 5xx are only in Fly logs. Pick a service, or a daily count of 5xx in the push digest. | 3 | 3 | 2 | 24 |
| 9 | G6/N4 | Security | Container runs as root, and now so does the Bun sidecar. Add a `joy` user; the Fly volume (`/data`) needs a one-time `chown`. | 2 | 4 | 3 | 18 |
| 10 | T4 | Code | `web/src/services/types.ts` (829 lines) mirrors Rust structs by hand; the MCP client is a third copy. Generate with ts-rs, starting with the types the MCP and the web share. | 3 | 3 | 3 | 18 |
| 11 | N3 | Test | `handlers/api_tokens.rs` and `handlers/brief.rs` have no unit tests. Scope denial, revocation and expiry are covered by `tests/dates_sealed.rs` and `tests/lifecycle.rs`; token create/list/revoke edge cases (name length, scope list validation, revoking another user's token) are not. | 2 | 2 | 2 | 16 |
| 12 | M1 | Code | Legacy card API still takes and returns `f64` rupees (`handlers/card.rs:43-56, 275`), against the integer-paise rule. Response shape change, so the web and MCP move with it. | 2 | 2 | 2 | 16 |
| 13 | T2 | Test | Pages without a smoke test: 13 money/life pages and all 11 Dates pages. Add one when a page is next touched (pattern: existing `*Page.test.tsx`). | 2 | 3 | 3 | 15 |
| 14 | D6 | Dependency | Major bumps waiting: rusty_paseto 0.10 (tokens), tower-http 0.7, sha2 0.11, plus the web majors from the last list. Do rusty_paseto with X1's key rotation. | 2 | 3 | 3 | 15 |
| 15 | I3 | Code | Merchant rules are Rust constants; move to a table so a new merchant is not a deploy. | 2 | 2 | 3 | 12 |
| 16 | R8/G1 | Architecture | SQL in 61 HTTP files. Move it out with the golden-snapshot method only when a file is already being changed. | 3 | 2 | 4 | 10 |
| 17 | R16/W8 | Code | 20 files over 1,000 lines. Split only when touched, snapshot first. | 3 | 2 | 4 | 10 |

### Needs a product decision, not engineering

- Settlement totals show both partners' categorised totals. Decide the privacy line (sits next to the "never reveal one partner's answers" rule).
- Server-authoritative draw state: the client still sends `used`/`excluded`.
- `joy/travel.rs` float fare estimates (11 `f64`): money or estimate? If money, paise.

## Phased plan (alongside feature work)

**Phase A: this week, small, no decisions.** About a day in total.
N1 (MCP in CI), K1 (check the Fly secret), N6 (CLAUDE.md), N2 (route-scope test). They stop the newest code from drifting and are prerequisites for safe key rotation.

**Phase B: one focused change each, needs an ops step.** One per week alongside features.
1. X1 + D6 (rusty_paseto): rewrite history, rotate `PASETO_KEY` (with `DATES_URL_KEY` already set, links survive), bump the token crate in the same window.
2. D1: sqlx upgrade on its own branch, `.sqlx/` regenerated, full e2e.
3. O1 + O3: photo backup and error reporting, both "know when prod is wrong".
4. G6/N4: non-root image plus volume `chown`.

**Phase C: when touching the area (boy-scout rule).**
T4 types when next adding an API field the MCP also reads. T2 page test with any page change. M1 when the cards screen is next worked on. R8/G1 and R16/W8 only with golden snapshots first. I3 when the next bank or merchant is added.

## Done (for history)

26 Nov Phase 1 (`f5ee121`): pinned CI actions and toolchain, DB errors no longer leak, unwraps on user input removed, one date parser / month key / rupee formatter, picker NaN-safe, sealed-checked fetch helper, N+1s removed, 13 unused web components deleted, integer-safe web money parser, SMS golden fixtures, shared test harness.

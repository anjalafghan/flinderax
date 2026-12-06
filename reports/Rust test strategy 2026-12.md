# Rust tests: review and speed-up (2026-12-06)

## Result

| | Before | After |
|---|---|---|
| `cargo test --all-targets`, warm | **≈127 s** | **4.3 s** |
| Same, after editing a `src/` file (rebuild + run) | ≈140 s | 12.8 s |
| Lib unit tests (928) | 42.3 s | 0.85 s |
| API tests | 13 binaries, ≈80 s | 1 binary (171 tests), 2.7 s |
| Test binaries linked per change | 15 | 5 |
| Clean build of the test profile | n/a | 98 s, once |
| `target/` | 68 GB (89 GiB freed by the clean) | cleaned automatically |

All 1,103 Rust tests pass, five runs in a row. Clippy, typecheck, lint, web tests (673) and MCP tests (28) also pass.

## What was slow, and the fix

1. **SQLite's global allocation lock.** Every test migrated a new in-memory database (70 migrations), and the bundled SQLite takes one process-wide mutex on every allocation to keep memory statistics. On 12 threads the unit tests spent 383 s of system time waiting on it, and ran slower than on one thread.
   - **Fix:** `.cargo/config.toml` builds SQLite with `SQLITE_DEFAULT_MEMSTATUS=0`, which SQLite itself recommends; nothing reads those statistics.
   - The `Dockerfile` sets the same flag before `cargo chef cook`, so every build of the server matches and the Docker cache stays valid.
2. **Migrating per test.**
   - **Fix:** the migrations now run once per test binary into a template. Each test's database is a copy of it, using sqlx's `serialize`/`deserialize` through the `sqlite-deserialize` feature, which is enabled only for tests.
   - The copy happens in `after_connect`, so a pool that reconnects still gets the full schema rather than an empty database.
   - Where it lives: `src/test_support.rs` for unit tests and `tests/api/common.rs` for API tests.
   - It replaced 29 hand-copied "connect + migrate + signing key" helpers in `src/` and 8 in `tests/`.
3. **Unoptimised dependencies.** argon2 (every sign-up and sign-in), SQLite and image decoding are very slow at opt-level 0.
   - **Fix:** `[profile.dev.package."*"] opt-level = 2`. Only dependencies are optimised, so incremental rebuilds of `joy` are unchanged.
4. **One binary per test file.** Each of the 13 files linked the whole crate, and on macOS each new binary is scanned on its first launch.
   - **Fix:** they are now modules of one binary, `tests/api/`, sharing one environment setup, one sign-up counter (client addresses must not collide, because the rate limiter is process-wide) and the template database.
   - Two files stay separate because they change process-wide state:
     - `backup_restore` points `JOY_PHOTOS_DIR` and `BACKUP_DIR` at its own folders.
     - `log_privacy` captures logs. tracing caches per call site, process-wide, whether anyone is listening, so it flaked once while running alongside the other modules.
5. **The forecast simulation in handler tests.** One check-in test took 4.3 s because it ran the full Monte-Carlo forecast plus the lever searches in unoptimised code.
   - **Fix:** the lever search now uses 3 in 10 of the forecast's paths. At the app's 1,000 paths that is still 300, so app behaviour is unchanged.
   - Handler unit tests run the forecast at 100 paths. The simulation's own numbers are still tested at `DEFAULT_PATHS` in `planner::forecast`.
   - The determinism test uses 200 paths, which is enough to check determinism.

## Test changes

- **Kept everything.** No test was redundant enough to delete. `sms_fixtures` overlaps the per-bank SMS goldens. Its fixture format differs and folding it in would mean inventing expectations, and as a module it now costs nothing, so it stays.
- **Flake-proofed:** `the_forecast_is_fast_enough_for_a_thousand_paths_of_five_goals` keeps its 2 s budget for optimised builds and gets 10 s in debug builds, where it shares the CPU with the rest of the suite.
- **New: `tests/api/wedding.rs`** (4 tests). The wedding budget routes had no test at all. The new tests check:
  - rupees typed as text become paise;
  - both partners see the same budget;
  - six kinds of invalid item are refused;
  - a milestone paid twice records one contribution, and a future date is refused;
  - another couple gets 404 on every budget route, and someone in no couple is refused.
- **New: `tests/api/read_routes.rs`.** It reads the route tables (`src/app.rs`, `src/routes/*.rs`), calls every signed-in GET route without a path parameter (71 today) for a brand-new account (once alone, once in a couple), and fails on any 5xx. New routes join it automatically.
  - Today 135 of 142 calls answer 200; the other 7 are Dates refusing someone who isn't in a couple (403), as they should.
  - A guard fails the test if most calls stop answering, so the sweep can't pass vacuously.
- **New in `src/headers.rs`:**
  - every inline `<script>` in `web/index.html` must have its hash in the CSP (until now only a comment said so);
  - which files get cached for good and which revalidate.
- **Already covered (my first pass was wrong):** the moves idempotency key, card and commitment validation, reconcile, streaks, road and brief all had tests in `auth_integration`. My earlier grep missed them.

## Housekeeping

- `scripts/tidy-target.sh` (`bun run tidy`, with `--force` to clean now) runs `cargo clean` when `target/` passes 40 GB or 14 days since the last clean.
  - Both limits can be changed with `JOY_TARGET_MAX_GB` and `JOY_TARGET_MAX_DAYS`.
  - `scripts/release.sh` runs it after a successful deploy, never before, so a cold build never slows a release. If the tidy fails, the release result is unaffected.
  - It skips the clean while cargo is running.
- `Cargo.lock` was already tracked; the `.gitignore` line for it did nothing, so I removed it.
- CLAUDE.md documents the test layout and the tidy, and the paths that moved (`tests/api/lifecycle.rs`, `tests/api/auth_integration.rs`) are updated there and in the docs.

## Not done

- **macOS developer-tool exemption:** System Settings → Privacy & Security → Developer Tools, add the terminal or app that runs cargo. It removes the scan of each new binary on first launch, which is part of the 12.8 s after an edit. Only you can change it.
- **`[[bin]] test = false`:** tried and reverted. `--all-targets` builds the binary's test harness anyway.
- **cargo-nextest:** not worth adding now. With 5 binaries and 4 s warm there is little left for it to parallelise.
- **Older API modules still carry their own request helpers** (`T`, `call`, `couple`) on top of the shared harness. They now share the database, environment and counter, and new modules should use `common::TestApp`. Rewriting the old ones would be churn with no speed gain.
- **The Docker image build was not run.** The only Dockerfile change is the `ENV` line.

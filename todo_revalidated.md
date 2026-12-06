# Revalidated Flinderax/Joy todo (2026-11-25)

This replaces the old `tasks.md` as the active work list. `tasks.md` describes the original standalone Flinderax MVP and is archival for the merged Joy application. Revalidation was against HEAD `22252c8`; local pre-existing changes were preserved.

## Code issues addressed

- [x] Bound account balances, card snapshot values, and EMI inputs with the shared paise/month limits; use wide intermediate EMI arithmetic. Regression tests cover negative/oversized inputs and extreme legacy values.
- [x] Reject same-account transfers and reject a reused move idempotency key when its payload differs. Integration regressions cover both.
- [x] Bind offline queued writes to the session that created them; flush only the current session and retain writes on 401. Tests cover account isolation and expired-session retry.
- [x] Synchronize auth state across tabs and clear account-scoped query data after another tab changes sessions. Regression test covers the switch.
- [x] Multipart statement uploads now adopt renewed credentials and clear expired sessions consistently with other API calls. Regression test covers renewal and multipart headers.
- [x] A service-worker cache write failure no longer converts a successful live API response into stale data. Regression test covers quota failure.
- [x] Paired slip acceptance is transactional; a failed second insert rolls back the first. Regression test covers rollback.
- [x] A failed daily backup attempt can be retried that day. Regression test covers retry eligibility.
- [x] Future planned dates are already excluded from completed counts and taste learning, while still reserved from repeat draws. Added a regression test; no production behavior change was needed.
- [x] Startup history-backfill finding was stale: `backfill_visit_history` only runs through the explicit CLI command. The alert snapshot backfill has a completion guard.

## Still open (needs product or operational action)

- [ ] Historical `flinderax.db` data remains in Git history. Remediation needs a coordinated history rewrite and credential rotation; this was not performed.
- [ ] Photos do not have an off-volume backup. Choose retention, destination, and restore expectations.
- [x] Backup pull now streams the snapshot file; endpoint and restore regressions pass.
- [ ] Settlement totals expose both partners' categorized totals. Decide the intended privacy boundary before changing API/UI.
- [ ] Settlement and shared-goal accounting semantics need a product decision.
- [ ] Server-authoritative bounded draw state is a game-rule/security design change; the current request supplies `used`/`excluded` lists.
- [ ] Set a dedicated `DATES_URL_KEY` in deployment and decide link rotation behavior; code currently falls back to a key derived from `PASETO_KEY`.
- [ ] Legacy card compatibility APIs still use rupee `f64`; consolidation is a larger compatibility change.

## Fixed or stale; do not reopen without a new reproducer

Old JWT MVP tasks; missing PWA manifest/notifications/E2E; raw-token storage for new cookie sessions; general amount caps; envelope expiry/revocation; custom-slip validation/archive handling; pass undo; refund-as-income; the old transaction `INSERT OR IGNORE` claim; partial commitment updates; and the boot-time visit-history backfill claim.

## Verification

- [x] Focused Rust and web regressions for the addressed items.
- [x] `SQLX_OFFLINE=true cargo test --all-targets` (880 library tests, 57 auth integration tests, plus backup and Dates integration suites all passed at that run).
- [x] `SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings`
- [x] `bun run typecheck`
- [x] `bun run --cwd web lint`
- [x] `bun run --cwd web test` (latest full run: 551 passed, 0 failed).
- [x] `bun run e2e` (18 passed).

Keep this file local; it contains security findings and is not intended for commit.

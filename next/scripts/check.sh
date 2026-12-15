#!/usr/bin/env bash
# Every check the rebuilt app must pass before merging. Runs from anywhere; works in next/.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "cargo test --all-targets"
cargo test --all-targets
step "cargo clippy --all-targets -- -D warnings"
cargo clippy --all-targets -- -D warnings
# The side-by-side checker (its own crate: links the old app and next as libraries). Its unit tests
# run here; the run on the production copy is `bun run next:compare` (STAGE2_NOTES.md).
step "compare: cargo test, clippy (next/compare)"
(cd compare && SQLX_OFFLINE=true cargo test && SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings)

if [ -f web/package.json ]; then
  step "web typecheck"; bun run --cwd web typecheck
  step "web lint"; bun run --cwd web lint
  step "web test"; bun run --cwd web test
else
  step "web checks skipped (no next/web yet)"
fi

# The Claude connector (next/mcp, served at /mcp by http/mcp_proxy.rs).
if [ -f mcp/package.json ]; then
  step "mcp typecheck"; bun run --cwd mcp typecheck
  step "mcp test"; bun run --cwd mcp test
fi

# The cutover scripts' reading of `fly logs` (final review M-4), against a real log's line shape.
step "cutover scripts"
bash scripts/cutover-scripts-test.sh

# The owner's daily backup job (launchd), with fakes for the keychain, curl and launchctl. macOS only.
if command -v plutil > /dev/null 2>&1; then
  step "backup job"
  bash scripts/backup-job/backup_job_test.sh
else
  step "backup job skipped (no plutil: not macOS)"
fi

printf '\nAll checks passed.\n'

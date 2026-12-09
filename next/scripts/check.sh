#!/usr/bin/env bash
# Every check the rebuilt app must pass before merging. Runs from anywhere; works in next/.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "cargo test --all-targets"
cargo test --all-targets
step "cargo clippy --all-targets -- -D warnings"
cargo clippy --all-targets -- -D warnings

if [ -f web/package.json ]; then
  step "web typecheck"; bun run --cwd web typecheck
  step "web lint"; bun run --cwd web lint
  step "web test"; bun run --cwd web test
else
  step "web checks skipped (no next/web yet)"
fi

printf '\nAll checks passed.\n'

#!/usr/bin/env bash
# Every check the rebuilt app must pass before merging. Runs from anywhere; works in next/.
#
#   bash next/scripts/check.sh          every check
#   bash next/scripts/check.sh --e2e    every check and the browser tests (bun run next:e2e): the
#                                       release gate in one command
#   CHECK_SERIAL=1 bash next/scripts/check.sh   one check at a time, output straight to the terminal
#
# The checks are independent, so they run side by side; each writes its own log under
# target/check-logs/ (printed in full when it fails), and the script fails when any check fails.
# Nothing is skipped: every run runs every check. Why it is shaped like this: CLAUDE.md, "Checks".
set -uo pipefail
cd "$(dirname "$0")/.."
NEXT="$PWD"

E2E=
for arg in "$@"; do
  case "$arg" in
    --e2e) E2E=1 ;;
    *) echo "check.sh: unknown argument $arg (only --e2e)" >&2; exit 2 ;;
  esac
done

LOGS="$NEXT/target/check-logs"
rm -rf "$LOGS" && mkdir -p "$LOGS"

# ---- the checks (each one a function; a failing command fails it) ----

# The Rust tests. Compiling first, on its own, marks the moment the server binary (target/debug/joy,
# built for the API tests) is ready, so the browser tests can start while the Rust tests run.
rust_tests() {
  cargo test --all-targets --no-run || return 1
  touch "$LOGS/.rust-built"
  cargo test --all-targets
}

# Clippy in a target folder of its own: cargo holds a folder's lock for a whole `cargo test`,
# running included, so in the shared one clippy would wait for the tests. Clippy's artifacts are
# separate from the test build's anyway (check, not build), so this costs only disk.
rust_clippy() {
  CARGO_TARGET_DIR="$NEXT/target/clippy" cargo clippy --all-targets -- -D warnings
}

# The side-by-side checker (its own crate: links the old app and next as libraries). Its unit tests
# run here; the run on the production copy is `bun run next:compare` (STAGE2_NOTES.md).
compare() {
  (cd compare && SQLX_OFFLINE=true cargo test && SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings)
}

web_typecheck() { bun run --cwd web typecheck; }
web_lint() { bun run --cwd web lint; }
web_test() { bun run --cwd web test; }

# The Claude connector (next/mcp, served at /mcp by http/mcp_proxy.rs).
mcp() { bun run --cwd mcp typecheck && bun run --cwd mcp test; }

scripts() {
  # The cutover scripts' reading of `fly logs` (final review M-4), against a real log's line shape.
  bash scripts/cutover-scripts-test.sh || return 1
  # The owner's daily backup job (launchd), with fakes for the keychain, curl and launchctl. macOS only.
  if command -v plutil > /dev/null 2>&1; then
    bash scripts/backup-job/backup_job_test.sh
  else
    echo "backup job skipped (no plutil: not macOS)"
  fi
}

# The browser tests, on the server binary the Rust tests built (serve.sh skips its own cargo build:
# cargo would wait for the Rust tests' lock). Waits for that build, not for the tests.
e2e() {
  while [ ! -e "$LOGS/.rust-built" ]; do
    if [ -e "$LOGS/rust-tests.status" ]; then echo "the Rust build failed: see rust-tests.log"; return 1; fi
    sleep 1
  done
  (cd .. && NEXT_E2E_BUILT=1 bun run next:e2e)
}

CHECKS=(rust_tests rust_clippy compare)
if [ -f web/package.json ]; then CHECKS+=(web_typecheck web_lint web_test); else echo "web checks skipped (no next/web yet)"; fi
if [ -f mcp/package.json ]; then CHECKS+=(mcp); fi
CHECKS+=(scripts)
if [ -n "$E2E" ]; then CHECKS+=(e2e); fi

# ---- running them ----

name_of() { echo "${1//_/-}"; }

if [ -n "${CHECK_SERIAL:-}" ]; then
  for c in "${CHECKS[@]}"; do
    printf '\n== %s\n' "$(name_of "$c")"
    start=$(date +%s)
    "$c" || { printf '\n%s failed.\n' "$(name_of "$c")"; exit 1; }
    printf '(%ss)\n' $(( $(date +%s) - start ))
  done
  printf '\nAll checks passed.\n'
  exit 0
fi

# Ctrl-C stops every check (and what they started).
trap 'trap - INT TERM; kill 0 2>/dev/null; exit 130' INT TERM

T0=$(date +%s)
for c in "${CHECKS[@]}"; do
  n=$(name_of "$c")
  (
    start=$(date +%s)
    "$c" > "$LOGS/$n.log" 2>&1
    rc=$?
    echo "$rc $(( $(date +%s) - start ))" > "$LOGS/$n.status.tmp" && mv "$LOGS/$n.status.tmp" "$LOGS/$n.status"
  ) &
done
echo "Running ${#CHECKS[@]} checks side by side (logs: $LOGS)"

# Report each check as it finishes.
left=("${CHECKS[@]}")
failed=()
while [ ${#left[@]} -gt 0 ]; do
  still=()
  for c in "${left[@]}"; do
    n=$(name_of "$c")
    if [ -e "$LOGS/$n.status" ]; then
      read -r rc secs < "$LOGS/$n.status"
      if [ "$rc" = 0 ]; then
        printf '  ok    %-14s %4ss\n' "$n" "$secs"
      else
        printf '  FAIL  %-14s %4ss  (%s)\n' "$n" "$secs" "$LOGS/$n.log"
        failed+=("$n")
      fi
    else
      still+=("$c")
    fi
  done
  left=(${still[@]+"${still[@]}"})
  if [ ${#left[@]} -gt 0 ]; then sleep 1; fi
done
wait

if [ ${#failed[@]} -gt 0 ]; then
  for n in "${failed[@]}"; do
    printf '\n==== %s failed; its log (%s):\n' "$n" "$LOGS/$n.log"
    cat "$LOGS/$n.log"
  done
  printf '\nFailed: %s (%ss in all)\n' "${failed[*]}" $(( $(date +%s) - T0 ))
  exit 1
fi
printf '\nAll checks passed (%ss).\n' $(( $(date +%s) - T0 ))

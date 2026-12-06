#!/usr/bin/env bash
# Keep target/ from growing without end: every build profile, toolchain bump and dependency update
# leaves old artifacts behind (it reached 68 GB). Runs `cargo clean` when target/ is over
# JOY_TARGET_MAX_GB (default 40) or was last cleaned over JOY_TARGET_MAX_DAYS ago (default 14).
# The next build after a clean is a cold one (a few minutes), so release.sh calls this only after a
# successful deploy. Run it by hand with `bun run tidy` (add --force to clean now).
set -euo pipefail

ROOT="$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
STAMP="$TARGET/.joy-cleaned-at"
MAX_GB="${JOY_TARGET_MAX_GB:-40}"
MAX_DAYS="${JOY_TARGET_MAX_DAYS:-14}"

[[ -d "$TARGET" ]] || { echo "tidy: no $TARGET yet"; exit 0; }
now="$(date +%s)"
# The first run starts the clock instead of cleaning on age alone.
[[ -f "$STAMP" ]] || echo "$now" > "$STAMP"
size_gb=$(( $(du -sk "$TARGET" | cut -f1) / 1024 / 1024 ))
age_days=$(( (now - $(cat "$STAMP")) / 86400 ))

reason=
if [[ "${1:-}" == "--force" ]]; then reason="asked to"
elif (( size_gb > MAX_GB )); then reason="${size_gb} GB is over ${MAX_GB} GB"
elif (( age_days >= MAX_DAYS )); then reason="last cleaned ${age_days} days ago"
fi
if [[ -z "$reason" ]]; then
  echo "tidy: target/ is ${size_gb} GB, cleaned ${age_days} days ago; nothing to do"
  exit 0
fi
# Don't pull the floor out from under a build or test run that is going on right now.
if pgrep -x cargo >/dev/null || pgrep -f 'cargo-zigbuild|rustc ' >/dev/null; then
  echo "tidy: would clean ($reason), but cargo is running; next time"
  exit 0
fi
echo "tidy: cleaning target/ ($reason)"
CARGO_TARGET_DIR="$TARGET" cargo clean --manifest-path "$ROOT/Cargo.toml"
mkdir -p "$TARGET" && date +%s > "$STAMP"
echo "tidy: done; the next build starts cold"

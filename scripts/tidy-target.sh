#!/usr/bin/env bash
# Keep the cargo build folders from growing without end: every build profile, toolchain bump and
# dependency update leaves old artifacts behind (one reached 68 GB). For each folder below, runs
# `cargo clean` when it is over JOY_TARGET_MAX_GB (default 40) or was last cleaned over
# JOY_TARGET_MAX_DAYS ago (default 14):
#   target/               the old app (only while it is kept for the rollback)
#   next/target/          next: tests, clippy, the deploy build
#   next/compare/target/  the old-vs-new checker
# It also drops next/target/deploy-stage, the last release's staged image, which nothing reads again.
# The next build after a clean is a cold one (a few minutes), so next/scripts/release.sh calls this
# only after a successful deploy. By hand: `bun run tidy` (add --force to clean every folder now).
set -euo pipefail

ROOT="$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)"
MAX_GB="${JOY_TARGET_MAX_GB:-40}"
MAX_DAYS="${JOY_TARGET_MAX_DAYS:-14}"
FORCE=; [[ "${1:-}" == "--force" ]] && FORCE=1

rm -rf "$ROOT/next/target/deploy-stage"

# Don't pull the floor out from under a build or test run that is going on right now.
if pgrep -x cargo >/dev/null || pgrep -f 'cargo-zigbuild|rustc ' >/dev/null; then
  busy=1
fi

tidy() { # <target folder> <Cargo.toml it belongs to>
  local target="$1" manifest="$2" name="${1#"$ROOT"/}"
  [[ -d "$target" ]] || return 0
  local stamp="$target/.joy-cleaned-at" now size_gb age_days reason=
  now="$(date +%s)"
  # The first run starts the clock instead of cleaning on age alone.
  [[ -f "$stamp" ]] || echo "$now" > "$stamp"
  size_gb=$(( $(du -sk "$target" | cut -f1) / 1024 / 1024 ))
  age_days=$(( (now - $(cat "$stamp")) / 86400 ))
  if [[ -n "$FORCE" ]]; then reason="asked to"
  elif (( size_gb > MAX_GB )); then reason="${size_gb} GB is over ${MAX_GB} GB"
  elif (( age_days >= MAX_DAYS )); then reason="last cleaned ${age_days} days ago"
  fi
  if [[ -z "$reason" ]]; then
    echo "tidy: $name is ${size_gb} GB, cleaned ${age_days} days ago; nothing to do"
  elif [[ -n "${busy:-}" ]]; then
    echo "tidy: would clean $name ($reason), but cargo is running; next time"
  else
    echo "tidy: cleaning $name ($reason)"
    CARGO_TARGET_DIR="$target" cargo clean --manifest-path "$manifest"
    mkdir -p "$target" && date +%s > "$stamp"
  fi
}

tidy "$ROOT/target" "$ROOT/Cargo.toml"
tidy "$ROOT/next/target" "$ROOT/next/Cargo.toml"
tidy "$ROOT/next/compare/target" "$ROOT/next/compare/Cargo.toml"

#!/usr/bin/env bash
# A throw-away server of the rebuilt app for the browser tests: a fresh database, the built
# next/web, port 3124 (the old app's e2e uses 3123).
set -euo pipefail
cd "$(dirname "$0")/.."
rm -rf e2e/.tmp && mkdir -p e2e/.tmp
bun run --cwd web build >/dev/null
# check.sh --e2e has just built the binary (with the Rust tests, whose cargo lock it would wait for).
if [ -z "${NEXT_E2E_BUILT:-}" ]; then SQLX_OFFLINE=true cargo build --bin joy; fi
export PORT="${NEXT_E2E_PORT:-3124}"
export DATABASE_URL="sqlite://$PWD/e2e/.tmp/e2e.db?mode=rwc"
export JOY_PHOTOS_DIR="$PWD/e2e/.tmp/photos"
export PASETO_KEY="$(head -c 32 /dev/zero | base64)"
export SIGNUP_CODE="e2e-code"
export TZ="Asia/Kolkata"
export STATIC_DIR="$PWD/web/dist"
exec "${CARGO_TARGET_DIR:-target}/debug/joy" serve

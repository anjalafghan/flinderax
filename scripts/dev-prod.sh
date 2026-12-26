#!/usr/bin/env bash
# The app on the local copy of production, at http://localhost:3300. `bun run pull-prod` pulls
# /data/next.db into local-data/prod-next.db; `bun run dev -- --pulled` serves a fresh copy of
# it (the pulled file itself is never written, so re-running resets it). Builds web/, signs in
# as anyone in the copy with the password pull-prod set (local-pass-123). Writes go to
# local-data/next.db and local-data/photos only. The server listens on this Mac only (127.0.0.1: HOST
# defaults to loopback), never on the Wi-Fi: the copy holds real data and a published password.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
case "${1:-}" in
  --pulled|"") ;;
  *) echo "usage: dev-prod.sh [--pulled]" >&2; exit 1 ;;
esac
[[ -f local-data/prod-next.db ]] || { echo "no local-data/prod-next.db yet: run bun run pull-prod" >&2; exit 1; }

# Compile against the checked-in query data (.sqlx), not the database named below.
export SQLX_OFFLINE=true
echo "--> building the server"
cargo build --bin joy
BIN="${CARGO_TARGET_DIR:-target}/debug/joy"

rm -f local-data/next.db local-data/next.db-wal local-data/next.db-shm
echo "--> copying local-data/prod-next.db (pulled from production) to local-data/next.db"
cp local-data/prod-next.db local-data/next.db

echo "--> building web/"
bun run --cwd web build >/dev/null

export PORT="${PORT:-3300}"
# The Date Jar reads days through the process time zone and the rest through JOY_UTC_OFFSET_MINUTES
# (default +330); the server refuses to start when they differ.
export TZ="Asia/Kolkata"
export DATABASE_URL="sqlite://local-data/next.db"
export STATIC_DIR="web/dist"
export JOY_PHOTOS_DIR="local-data/photos"
export PUBLIC_URL="http://localhost:$PORT"
# A fixed dev key, so the copy's signed links agree between runs.
export PASETO_KEY="AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="
echo "--> serving http://localhost:$PORT (sign in with local-pass-123)"
exec "$BIN" serve

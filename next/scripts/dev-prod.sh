#!/usr/bin/env bash
# The rebuilt app on the local copy of production (made by `bun run pull-prod`), at
# http://localhost:3300. Every run imports local-data/joy.db afresh into local-data/next.db (the old
# copy is only read), builds next/web and serves it. Sign in as anyone in the copy with the password
# pull-prod set (local-pass-123). Writes go to local-data/next.db and local-data/photos only.
#
# After the cutover production is next itself: `bun run pull-prod` then pulls /data/next.db into
# local-data/prod-next.db, and `bun run next:dev -- --pulled` serves a fresh copy of that instead of
# importing the old database (the pulled file itself is never written, so re-running resets it).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
PULLED=""
case "${1:-}" in
  --pulled) PULLED=1 ;;
  "") ;;
  *) echo "usage: dev-prod.sh [--pulled]" >&2; exit 1 ;;
esac
if [[ -n "$PULLED" ]]; then
  [[ -f local-data/prod-next.db ]] || { echo "no local-data/prod-next.db yet: run bun run pull-prod (after the cutover)" >&2; exit 1; }
else
  [[ -f local-data/joy.db ]] || { echo "no local-data/joy.db yet: run bun run pull-prod" >&2; exit 1; }
fi

# Compile against the checked-in query data (.sqlx), not the database named below.
export SQLX_OFFLINE=true
echo "--> building the server"
cargo build --manifest-path next/Cargo.toml --bin joy
BIN="${CARGO_TARGET_DIR:-next/target}/debug/joy"

rm -f local-data/next.db local-data/next.db-wal local-data/next.db-shm
if [[ -n "$PULLED" ]]; then
  echo "--> copying local-data/prod-next.db (pulled from production) to local-data/next.db"
  cp local-data/prod-next.db local-data/next.db
else
  echo "--> importing local-data/joy.db into local-data/next.db"
  "$BIN" import --from local-data/joy.db --to local-data/next.db --archive local-data/backups/next
fi

echo "--> building next/web"
bun run --cwd next/web build >/dev/null

export PORT="${PORT:-3300}"
# The Date Jar reads days through the process time zone and the rest through JOY_UTC_OFFSET_MINUTES
# (default +330); the server refuses to start when they differ.
export TZ="Asia/Kolkata"
export DATABASE_URL="sqlite://local-data/next.db"
export STATIC_DIR="next/web/dist"
export JOY_PHOTOS_DIR="local-data/photos"
export PUBLIC_URL="http://localhost:$PORT"
# The same key as the old app's dev:prod (scripts/dev-prod.sh), so the copy's signed links agree.
export PASETO_KEY="AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="
echo "--> serving http://localhost:$PORT (sign in with local-pass-123)"
exec "$BIN" serve

#!/usr/bin/env bash
# Serve the local copy of production (made by scripts/pull-prod.sh) at http://localhost:3200, with
# the built web app from web/dist. Writes go to local-data/ only; run pull-prod again to reset it.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
[[ -f "$ROOT/local-data/joy.db" ]] || { echo "no local-data/joy.db yet: run bun run pull-prod" >&2; exit 1; }
cd "$ROOT"
export DATABASE_URL="sqlite://$ROOT/local-data/joy.db?mode=rwc"
export JOY_PHOTOS_DIR="$ROOT/local-data/photos"
export STATIC_DIR="$ROOT/web/dist"
export PORT="${PORT:-3200}" PUBLIC_URL="http://localhost:${PORT:-3200}"
export PASETO_KEY="AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="
export SQLX_OFFLINE=true
exec cargo run --bin joy

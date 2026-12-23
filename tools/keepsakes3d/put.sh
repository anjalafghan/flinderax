#!/usr/bin/env bash
# Puts a packed keepsake on its date: bash put.sh <date id> <piece> [--local]
# --local writes to the copy `bun run dev` serves (local-data/). Without it, it goes to the live app over
# flyctl's own sign-in, like the backups: no token and no upload route. `bash put.sh list [--local]` shows the
# dates one can be made for (never one that is still a sealed surprise).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; HERE="$ROOT/tools/keepsakes3d"; APP="${FLY_APP:-joy}"
ENTRY=/usr/local/bin/docker-entrypoint.sh; DB="env DATABASE_URL=sqlite:///data/next.db JOY_PHOTOS_DIR=/data/joy-photos"
LOCAL=0; ARGS=(); for a in "$@"; do [[ "$a" == --local ]] && LOCAL=1 || ARGS+=("$a"); done
export DATABASE_URL="sqlite://$ROOT/local-data/next.db" JOY_PHOTOS_DIR="$ROOT/local-data/photos"
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/debug/joy"
if [[ "${ARGS[0]:-}" == list ]]; then
  if [[ $LOCAL == 1 ]]; then "$BIN" keepsakes; else fly ssh console -q -a "$APP" -C "$DB $ENTRY keepsakes"; fi
  exit
fi
ID="${ARGS[0]:?usage: put.sh <date id> <piece> [--local]}" PIECE="${ARGS[1]:?usage: put.sh <date id> <piece> [--local]}"
[[ "$ID" =~ ^[0-9]+$ ]] || { echo "the date id must be a number" >&2; exit 1; }
FROM="$HERE/out/$PIECE/put"
[[ -f "$FROM/frames.pack" ]] || { echo "nothing packed for $PIECE: run full.sh and pack.py first" >&2; exit 1; }
if [[ $LOCAL == 1 ]]; then exec "$BIN" keepsake "$ID" "$FROM"; fi
curl -fsS -o /dev/null --max-time 60 "https://$APP.fly.dev/healthz" # wake it
TMP="/tmp/joy-keepsake-$ID-$$"
trap 'fly ssh console -q -a "$APP" -C "rm -rf $TMP" >/dev/null 2>&1 || true' EXIT
fly ssh console -q -a "$APP" -C "mkdir -m 755 $TMP"
for f in meta.json still.webp frames.pack; do fly ssh sftp put -q -a "$APP" "$FROM/$f" "$TMP/$f" --mode 0644 >/dev/null; done
fly ssh console -q -a "$APP" -C "$DB $ENTRY keepsake $ID $TMP"

#!/usr/bin/env bash
# Puts packed pictures on a bank card: bash put-card.sh <card id> <piece> [--local]
# `bash put-card.sh list [--local]` shows the cards. --local writes to the copy `bun run dev` serves
# (DATABASE_URL and JOY_PHOTOS_DIR point it at another one). Without it, it goes to the live app as put.sh does.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; HERE="$ROOT/tools/keepsakes3d"; APP="${FLY_APP:-joy}"
ENTRY=/usr/local/bin/docker-entrypoint.sh; DB="env DATABASE_URL=sqlite:///data/next.db JOY_PHOTOS_DIR=/data/joy-photos"
LOCAL=0; ARGS=(); for a in "$@"; do [[ "$a" == --local ]] && LOCAL=1 || ARGS+=("$a"); done
export DATABASE_URL="${DATABASE_URL:-sqlite://$ROOT/local-data/next.db}" JOY_PHOTOS_DIR="${JOY_PHOTOS_DIR:-$ROOT/local-data/photos}"
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/debug/joy"
if [[ "${ARGS[0]:-}" == list ]]; then
  if [[ $LOCAL == 1 ]]; then "$BIN" cards; else fly ssh console -q -a "$APP" -C "$DB $ENTRY cards"; fi
  exit
fi
ID="${ARGS[0]:?usage: put-card.sh <card id> <piece> [--local]}" PIECE="${ARGS[1]:?usage: put-card.sh <card id> <piece> [--local]}"
[[ "$ID" =~ ^[A-Za-z0-9_-]+$ ]] || { echo "that is not a card id" >&2; exit 1; }
FROM="$HERE/out/$PIECE/put"
[[ -f "$FROM/frames.pack" ]] || { echo "nothing packed for $PIECE: run full.sh and pack.py first" >&2; exit 1; }
if [[ $LOCAL == 1 ]]; then exec "$BIN" card-art "$ID" "$FROM"; fi
curl -fsS -o /dev/null --max-time 60 "https://$APP.fly.dev/healthz" # wake it
# One file, two connections, and only when there is room (put.sh says why).
TMP="/tmp/joy-card-$$"; TAR="$(mktemp)"; trap 'rm -f "$TAR"' EXIT
COPYFILE_DISABLE=1 tar --no-xattrs -cf "$TAR" -C "$FROM" meta.json still.webp frames.pack
fly ssh sftp put -a "$APP" "$TAR" "$TMP.tar" >/dev/null
fly ssh console -q -a "$APP" -C "sh -c 'trap \"rm -rf $TMP $TMP.tar\" EXIT; free=\$(sed -n \"s/MemAvailable: *\([0-9]*\).*/\1/p\" /proc/meminfo); [ \$free -gt 30000 ] || { echo \"only \$free kB free on the server: try again in a while\" >&2; exit 1; }; mkdir -m 755 $TMP && tar -xf $TMP.tar -C $TMP --no-same-owner && $DB $ENTRY card-art $ID $TMP'"
curl -fsS -o /dev/null --max-time 20 "https://$APP.fly.dev/healthz" || { echo "the app is slow to answer after this: wait before the next one" >&2; exit 1; }

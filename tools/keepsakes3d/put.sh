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
# The server is small (256 MB) and each connection costs it memory: one file, two connections, and only when there is room.
# (Six connections per piece, while it was making photo copies, once left it unable to answer for three minutes.)
TMP="/tmp/joy-keepsake-$ID-$$"; TAR="$(mktemp)"; trap 'rm -f "$TAR"' EXIT
COPYFILE_DISABLE=1 tar --no-xattrs -cf "$TAR" -C "$FROM" meta.json still.webp frames.pack
fly ssh sftp put -a "$APP" "$TAR" "$TMP.tar" >/dev/null
fly ssh console -q -a "$APP" -C "sh -c 'trap \"rm -rf $TMP $TMP.tar\" EXIT; free=\$(sed -n \"s/MemAvailable: *\([0-9]*\).*/\1/p\" /proc/meminfo); [ \$free -gt 30000 ] || { echo \"only \$free kB free on the server: try again in a while\" >&2; exit 1; }; mkdir -m 755 $TMP && tar -xf $TMP.tar -C $TMP --no-same-owner && $DB $ENTRY keepsake $ID $TMP'"
curl -fsS -o /dev/null --max-time 20 "https://$APP.fly.dev/healthz" || { echo "the app is slow to answer after this: wait before the next one" >&2; exit 1; }

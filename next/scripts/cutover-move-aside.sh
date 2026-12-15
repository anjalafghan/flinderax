#!/usr/bin/env bash
# Move next's files on the volume aside (kept, never deleted) after a rollback, so a later cutover
# starts from a fresh import (Task 11 review m1). Without this, a second `-e JOY_CUTOVER_IMPORT=1`
# deploy would find the first cutover's /data/next.db and serve it, stale, without importing; and
# with next.db gone but the marker left, it would refuse to import.
#
#   bash next/scripts/cutover-move-aside.sh <cutover day YYYY-MM-DD>           # prints the plan only
#   bash next/scripts/cutover-move-aside.sh <cutover day YYYY-MM-DD> --run     # does it on Fly
#   bash next/scripts/cutover-move-aside.sh <day> --local <dir>                # does it in <dir> (tests)
#
# Moves into /data/next-moved-<UTC time>/ (on the same volume, so each move is a rename):
#   next.db, next.db-wal, next.db-shm, any next.db.importing* left by a killed import,
#   the marker next.cutover-done, the import copy folder next-import-src if one is left,
#   and the cutover day's next-archive/*-<day>.json (a same-day re-run would overwrite them).
# Needs a running machine on the volume (after the rollback deploy, the old app). Never touches
# joy-app.db, /data/backups, /data/backups-next or /data/joy-photos.
set -euo pipefail
DAY="${1:?usage: cutover-move-aside.sh <cutover day YYYY-MM-DD> [--run | --local <dir>]}"
MODE="${2:-plan}"
APP="${FLY_APP:-joy}"
[[ "$DAY" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || { echo "the day must be YYYY-MM-DD" >&2; exit 1; }

# The remote part: POSIX sh. $D is the data folder.
snippet='set -eu
D="${DATA:-/data}"
TO="$D/next-moved-$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$TO/next-archive"
moved=0
for f in "$D/next.db" "$D/next.db-wal" "$D/next.db-shm" "$D"/next.db.importing* "$D/next.cutover-done" "$D/next-import-src"; do
  if [ -e "$f" ]; then mv "$f" "$TO/"; echo "moved $(basename "$f")"; moved=$((moved + 1)); fi
done
for f in "$D"/next-archive/*-DAY.json; do
  if [ -e "$f" ]; then mv "$f" "$TO/next-archive/"; echo "moved next-archive/$(basename "$f")"; moved=$((moved + 1)); fi
done
echo "$moved item(s) moved to $TO"
ls -la "$D"'
snippet="${snippet//DAY/$DAY}"

case "$MODE" in
  plan)
    echo "Would run on $APP (add --run to do it):"
    echo "$snippet"
    ;;
  --run)
    # Sent base64-encoded, so newlines and quoting survive `fly ssh console -C` unchanged.
    b64="$(printf '%s\n' "$snippet" | base64 | tr -d '\n')"
    fly ssh console -a "$APP" -C "sh -c 'echo $b64 | base64 -d | sh'"
    ;;
  --local)
    DIR="${3:?--local needs a folder}"
    DATA="$DIR" sh -c "$snippet"
    ;;
  *) echo "unknown mode $MODE" >&2; exit 1 ;;
esac

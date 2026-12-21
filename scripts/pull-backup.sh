#!/usr/bin/env bash
# Pull a backup of production onto this Mac: a fresh, integrity-checked snapshot of the database and
# any photos not pulled before, over flyctl's own sign-in (no token, no public backup route: the
# server exposes nothing for this). Ends with the last week's server-error counts.
#
#   bash scripts/pull-backup.sh ~/joy-backups
#
# How: `fly ssh console` runs `joy snapshot` on the machine (as the joy user, through the image's
# entrypoint, so no root-owned file ever lands beside the database), `fly ssh sftp get` fetches it,
# and the remote copy is removed. The copy is checked here with `PRAGMA integrity_check`, renamed
# into $DEST/db/next-YYYY-MM-DD.db, and the newest $KEEP are kept (default 30). Photos sit one
# folder per couple on the volume and are kept the same way: $DEST/photos/<couple>/<file>. A
# photo's name is never reused, so a file already here with the listed size is skipped. Nothing
# local is ever deleted but old database copies. Safe to re-run; run it once a day (backup-job/).
#
# Needs flyctl signed in (`fly auth login`) with access to the app. Settings (environment):
#   FLY_APP=joy  KEEP=30  FLY=<path to flyctl>  REMOTE_DB=/data/next.db  REMOTE_PHOTOS=/data/joy-photos
set -Eeuo pipefail
umask 077 # the copies hold everything, password hashes included: this user only
DEST="${1:?usage: pull-backup.sh <destination folder>}"
APP="${FLY_APP:-joy}"
KEEP="${KEEP:-30}"
[[ "$KEEP" =~ ^[1-9][0-9]*$ ]] || { echo "KEEP must be a whole number of at least 1, not '$KEEP'" >&2; exit 1; }
REMOTE_DB="${REMOTE_DB:-/data/next.db}"
REMOTE_PHOTOS="${REMOTE_PHOTOS:-/data/joy-photos}"
# A name of its own per run: a copy left by an earlier run (or a run at the same time) can never be
# taken for today's.
REMOTE_TMP="/tmp/joy-snapshot-$(date +%s)-$$.db"
ENTRY=/usr/local/bin/docker-entrypoint.sh
FLY="${FLY:-$(command -v fly || command -v flyctl || true)}"
[[ -n "$FLY" ]] || { echo "flyctl not found on PATH (install it, then run: fly auth login)" >&2; exit 1; }

mkdir -p "$DEST/db" "$DEST/photos"
day="$(date +%F)"
part="$DEST/db/.next-$day.db.part"

# Up to three tries: a suspended machine or a dropped connection often works the second time.
retry() {
  local n
  for n in 1 2 3; do
    "$@" && return 0
    [[ "$n" == 3 ]] || { echo "    (attempt $n failed; trying again)" >&2; sleep "${RETRY_SLEEP:-5}"; }
  done
  return 1
}
remote() { "$FLY" ssh console -q -a "$APP" -C "$1"; }
cleanup() { rm -f "$part"; [[ -z "${remote_made:-}" ]] || remote "rm -f $REMOTE_TMP $REMOTE_TMP.part" > /dev/null 2>&1 || true; }
trap cleanup EXIT

echo "--> waking $APP"
retry curl -fsS -o /dev/null --max-time 60 "https://$APP.fly.dev/healthz"

echo "--> database"
remote_made=1
retry remote "env DATABASE_URL=sqlite://$REMOTE_DB $ENTRY snapshot $REMOTE_TMP" > /dev/null
rm -f "$part"
retry "$FLY" ssh sftp get -q -a "$APP" "$REMOTE_TMP" "$part" > /dev/null
check="$(sqlite3 "$part" 'PRAGMA integrity_check;')"
if [[ "$check" != "ok" ]]; then
  echo "integrity_check failed: $check" >&2
  exit 1
fi
mv "$part" "$DEST/db/next-$day.db"
remote "rm -f $REMOTE_TMP" > /dev/null 2>&1 && remote_made=""
# Keep the newest $KEEP copies (names sort by date). `sort -r | tail -n +N`, not `head -n -N`,
# which macOS's head refuses.
ls -1 "$DEST/db"/next-*.db | sort -r | tail -n "+$((KEEP + 1))" | while read -r old; do rm -f "$old"; done

echo "--> photos"
# "<couple>/<file><TAB><size>" per regular file (links are not files to find), or "<file><TAB><size>" for one loose in the folder.
list="$(retry remote "sh -c 'cd $REMOTE_PHOTOS 2>/dev/null && find . -maxdepth 2 -type f -printf \"%P\\t%s\\n\"; true'" | tr -d '\r')"
new=0 skipped=0
while IFS=$'\t' read -r name size; do
  [[ -n "$name" ]] || continue
  # Only the shapes the server writes: never a leading slash, "..", or a deeper path. Anything else is ignored.
  if [[ "$name" == *..* || ! "$size" =~ ^[0-9]+$ ]] \
    || ! [[ "$name" =~ ^([A-Za-z0-9_-]+/)?[A-Za-z0-9][A-Za-z0-9._-]*$ ]]; then
    echo "    ignoring an unexpected remote name: $name" >&2
    continue
  fi
  have="$DEST/photos/$name"
  if [[ -f "$have" && "$(stat -f%z "$have" 2> /dev/null || stat -c%s "$have")" == "$size" ]]; then
    continue
  fi
  mkdir -p "$(dirname "$have")"
  rm -f "$have.part"
  retry "$FLY" ssh sftp get -q -a "$APP" "$REMOTE_PHOTOS/$name" "$have.part" > /dev/null
  if [[ "$(stat -f%z "$have.part" 2> /dev/null || stat -c%s "$have.part")" != "$size" ]]; then
    rm -f "$have.part"; skipped=$((skipped + 1)) # changed while it was copied: next run takes it
    continue
  fi
  mv "$have.part" "$have"
  new=$((new + 1))
done <<< "$list"
[[ "$skipped" == 0 ]] || echo "    $skipped photo file(s) changed while copying; the next run takes them"
echo "--> done: next-$day.db, $new new photo file(s) in $DEST"

# Server errors (5xx and panics) counted per route over the last 7 days; details are in `fly logs`.
echo "--> server errors"
remote "env DATABASE_URL=sqlite://$REMOTE_DB $ENTRY errors --days 7" || echo "    (could not read the error counts)"

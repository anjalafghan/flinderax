#!/usr/bin/env bash
# Pull an off-volume backup of production (next/) onto this machine: today's database snapshot
# (checked with PRAGMA integrity_check, last $KEEP kept) and any photos not pulled before (photo names
# are never reused, so a name already here is already complete). Ends with the last week's
# server-error counts. Ported from the old app's scripts/pull-backup.sh.
#
# Photos sit in one folder per couple on the volume; here they are flat, named `<couple id>~<file>`
# (http/internal.rs). To restore one: joy-photos/<couple id>/<file>, splitting at the first `~`.
#
#   BACKUP_RUN_TOKEN=... bash next/scripts/pull-backup.sh ~/joy-backups
#
# The token must match the BACKUP_RUN_TOKEN Fly secret (fly secrets set BACKUP_RUN_TOKEN=...). Keep it
# out of the repo: export it from your keychain, e.g.
#   BACKUP_RUN_TOKEN="$(security find-generic-password -s joy-backup -w)" bash scripts/pull-backup.sh ...
# Run it from cron or launchd once a day; it is safe to re-run.
set -Eeuo pipefail
DEST="${1:?usage: pull-backup.sh <destination folder>}"
URL="${JOY_URL:-https://joy.fly.dev}"
KEEP="${KEEP:-30}"
: "${BACKUP_RUN_TOKEN:?set BACKUP_RUN_TOKEN}"
AUTH="Authorization: Bearer $BACKUP_RUN_TOKEN"

mkdir -p "$DEST/db" "$DEST/photos"
day="$(date +%F)"
tmp="$DEST/db/.next-$day.db.part"

echo "--> database"
curl -fsS --retry 3 --max-time 300 -X POST -H "$AUTH" "$URL/api/internal/backup/run" -o "$tmp"
check="$(sqlite3 "$tmp" 'PRAGMA integrity_check;')"
if [[ "$check" != "ok" ]]; then
  echo "integrity_check failed: $check" >&2
  rm -f "$tmp"
  exit 1
fi
mv "$tmp" "$DEST/db/next-$day.db"
# Keep the newest $KEEP copies (names sort by date). `sort -r | tail -n +N`, not `head -n -N`,
# which macOS's head refuses (the old script's line failed there).
ls -1 "$DEST/db"/next-*.db | sort -r | tail -n "+$((KEEP + 1))" | while read -r old; do rm -f "$old"; done

echo "--> photos"
list="$(curl -fsS --retry 3 -X POST -H "$AUTH" "$URL/api/internal/backup/photos")"
new=0
while IFS=$'\t' read -r name size; do
  [[ -z "$name" ]] && continue
  have="$DEST/photos/$name"
  if [[ -f "$have" && "$(stat -f%z "$have" 2>/dev/null || stat -c%s "$have")" == "$size" ]]; then
    continue
  fi
  curl -fsS --retry 3 -X POST -H "$AUTH" "$URL/api/internal/backup/photos/$name" -o "$have.part"
  mv "$have.part" "$have"
  new=$((new + 1))
done < <(printf '%s' "$list" | python3 -c 'import json,sys; [print(p["name"] + "\t" + str(p["size"])) for p in json.load(sys.stdin)]')
echo "--> done: next-$day.db, $new new photo file(s) in $DEST"

# Server errors (5xx and panics) counted per route over the last 7 days; details are in `fly logs`.
errs="$(curl -fsS --retry 3 -X POST -H "$AUTH" "$URL/api/internal/errors?days=7" \
  | python3 -c 'import json,sys; [print("  %s  %s  x%s  %s" % (r["day"], r["status"], r["count"], r["route"])) for r in json.load(sys.stdin)]')"
if [[ -n "$errs" ]]; then
  echo "--> server errors in the last 7 days:"
  echo "$errs"
else
  echo "--> no server errors in the last 7 days"
fi

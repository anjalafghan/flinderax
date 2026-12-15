#!/usr/bin/env bash
# Copy production (database and photos) into local-data/ for testing against real data.
#
#   bun run pull-prod                  # refresh local-data/ from joy.fly.dev
#   bun run dev:prod                   # serve it at http://localhost:3200 (the old app)
#   bun run next:dev -- --pulled       # after the cutover: serve the pulled next database
#
# Which database: production runs next/ once the cutover is done (/data/next.cutover-done is on the
# volume). Then this pulls /data/next.db into local-data/prod-next.db (fallback: the newest daily copy
# in /data/backups-next) and leaves local-data/joy.db alone (the old app's file, frozen since the
# cutover). Before the cutover, or after a rollback that moved next's files aside, it pulls
# /data/joy-app.db into local-data/joy.db as it always did. --old or --next picks one by hand.
#
# Every account's password becomes $LOCAL_PASSWORD (default local-pass-123) in the copy, so any user
# can sign in locally. Push subscriptions are dropped so the copy can never notify a real phone.
# The copy is git-ignored and never leaves this machine. Needs flyctl signed in to the `joy` app.
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/local-data"
APP="${FLY_APP:-joy}"
PASS="${LOCAL_PASSWORD:-local-pass-123}"
NEW="$DEST/.incoming"
MODE="${1:-auto}"
case "$MODE" in auto | --old | --next) ;; *) echo "usage: pull-prod.sh [--old | --next]" >&2; exit 1 ;; esac

rm -rf "$NEW" && mkdir -p "$NEW" "$DEST"
curl -fsS -o /dev/null --max-time 30 "https://$APP.fly.dev/healthz" # wake the machine

if [[ "$MODE" == "auto" ]]; then
  if [[ "$(fly ssh console -q -a "$APP" -C "sh -c 'test -f /data/next.cutover-done && test -f /data/next.db && echo next || echo old'" | tr -d '\r\n')" == "next" ]]; then
    MODE="--next"
  else
    MODE="--old"
  fi
fi
if [[ "$MODE" == "--next" ]]; then
  REMOTE=/data/next.db BACKUPS=/data/backups-next LOCAL=prod-next.db
else
  REMOTE=/data/joy-app.db BACKUPS=/data/backups LOCAL=joy.db
fi

echo "--> database ($REMOTE)"
fly ssh sftp get -q -a "$APP" "$REMOTE" "$NEW/$LOCAL" >/dev/null
# The WAL is usually empty (the app checkpoints); when it isn't, take it so recent writes come along.
fly ssh sftp get -q -a "$APP" "$REMOTE-wal" "$NEW/$LOCAL-wal" >/dev/null 2>&1 || true
sqlite3 "$NEW/$LOCAL" 'PRAGMA wal_checkpoint(TRUNCATE);' >/dev/null
if [[ "$(sqlite3 "$NEW/$LOCAL" 'PRAGMA integrity_check;')" != "ok" ]]; then
  # A write landed mid-copy. Fall back to today's consistent VACUUM INTO snapshot.
  echo "    live copy failed integrity_check; using the newest daily snapshot"
  latest="$(fly ssh console -q -a "$APP" -C "sh -c 'ls -1 $BACKUPS/*.db | tail -n1'" | tr -d '\r\n')"
  rm -f "$NEW/$LOCAL"*
  fly ssh sftp get -q -a "$APP" "$latest" "$NEW/$LOCAL" >/dev/null
  [[ "$(sqlite3 "$NEW/$LOCAL" 'PRAGMA integrity_check;')" == "ok" ]] || { echo "snapshot failed integrity_check" >&2; exit 1; }
fi

echo "--> photos"
fly ssh sftp get -q -R -a "$APP" /data/joy-photos "$NEW/photos" >/dev/null

echo "--> local passwords"
hash="$(PASS="$PASS" bun -e 'console.log(await Bun.password.hash(process.env.PASS, { algorithm: "argon2id" }))')"
sqlite3 "$NEW/$LOCAL" "UPDATE users SET user_password = '$hash';"
for t in push_subscriptions; do
  if [[ -n "$(sqlite3 "$NEW/$LOCAL" "SELECT name FROM sqlite_master WHERE type='table' AND name='$t';")" ]]; then
    sqlite3 "$NEW/$LOCAL" "DELETE FROM $t;"
  fi
done

rm -rf "$DEST/$LOCAL" "$DEST/$LOCAL-wal" "$DEST/$LOCAL-shm" "$DEST/photos"
mv "$NEW/$LOCAL" "$DEST/$LOCAL" && mv "$NEW/photos" "$DEST/photos" && rm -rf "$NEW"
date '+%F %T' >"$DEST/pulled-at"
echo "$REMOTE" >>"$DEST/pulled-at"

echo "--> done: $DEST/$LOCAL ($(du -h "$DEST/$LOCAL" | cut -f1)), $(find "$DEST/photos" -type f | wc -l | tr -d ' ') photo files"
echo "    sign in as any of: $(sqlite3 "$DEST/$LOCAL" "SELECT group_concat(user_name, ', ') FROM users;")"
echo "    password: $PASS"
if [[ "$LOCAL" == "prod-next.db" ]]; then echo "    serve it with: bun run next:dev -- --pulled"; fi

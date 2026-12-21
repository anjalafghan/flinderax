#!/usr/bin/env bash
# Copy production (database and photos) into local-data/ for testing against real data.
#
#   bun run pull-prod                  # refresh local-data/ from joy.fly.dev
#   bun run next:dev -- --pulled       # serve the pulled database at http://localhost:3300
#
# Pulls /data/next.db into local-data/prod-next.db (fallback: the newest daily copy in
# /data/backups-next). The old app's frozen /data/joy-app.db is no longer pulled (it was removed
# with the old app; `git show 2a00d4a7:scripts/pull-prod.sh` still has --old).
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
[[ $# -eq 0 ]] || { echo "usage: pull-prod.sh" >&2; exit 1; }

rm -rf "$NEW" && mkdir -p "$NEW" "$DEST"
curl -fsS -o /dev/null --max-time 30 "https://$APP.fly.dev/healthz" # wake the machine

REMOTE=/data/next.db BACKUPS=/data/backups-next LOCAL=prod-next.db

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
echo "    serve it with: bun run next:dev -- --pulled"

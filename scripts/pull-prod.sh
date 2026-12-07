#!/usr/bin/env bash
# Copy production (database and photos) into local-data/ for testing against real data.
#
#   bun run pull-prod                  # refresh local-data/ from joy.fly.dev
#   bun run dev:prod                   # serve it at http://localhost:3200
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

rm -rf "$NEW" && mkdir -p "$NEW" "$DEST"
curl -fsS -o /dev/null --max-time 30 "https://$APP.fly.dev/healthz" # wake the machine

echo "--> database"
fly ssh sftp get -q -a "$APP" /data/joy-app.db "$NEW/joy.db" >/dev/null
# The WAL is usually empty (the app checkpoints); when it isn't, take it so recent writes come along.
fly ssh sftp get -q -a "$APP" /data/joy-app.db-wal "$NEW/joy.db-wal" >/dev/null 2>&1 || true
sqlite3 "$NEW/joy.db" 'PRAGMA wal_checkpoint(TRUNCATE);' >/dev/null
if [[ "$(sqlite3 "$NEW/joy.db" 'PRAGMA integrity_check;')" != "ok" ]]; then
  # A write landed mid-copy. Fall back to today's consistent VACUUM INTO snapshot.
  echo "    live copy failed integrity_check; using the newest daily snapshot"
  latest="$(fly ssh console -q -a "$APP" -C "sh -c 'ls -1 /data/backups | tail -n1'" | tr -d '\r\n')"
  rm -f "$NEW"/joy.db*
  fly ssh sftp get -q -a "$APP" "/data/backups/$latest" "$NEW/joy.db" >/dev/null
  [[ "$(sqlite3 "$NEW/joy.db" 'PRAGMA integrity_check;')" == "ok" ]] || { echo "snapshot failed integrity_check" >&2; exit 1; }
fi

echo "--> photos"
fly ssh sftp get -q -R -a "$APP" /data/joy-photos "$NEW/photos" >/dev/null

echo "--> local passwords"
hash="$(PASS="$PASS" bun -e 'console.log(await Bun.password.hash(process.env.PASS, { algorithm: "argon2id" }))')"
sqlite3 "$NEW/joy.db" "UPDATE users SET user_password = '$hash';"
for t in push_subscriptions; do
  if [[ -n "$(sqlite3 "$NEW/joy.db" "SELECT name FROM sqlite_master WHERE type='table' AND name='$t';")" ]]; then
    sqlite3 "$NEW/joy.db" "DELETE FROM $t;"
  fi
done

rm -rf "$DEST/joy.db" "$DEST/joy.db-wal" "$DEST/joy.db-shm" "$DEST/photos"
mv "$NEW/joy.db" "$DEST/joy.db" && mv "$NEW/photos" "$DEST/photos" && rm -rf "$NEW"
date '+%F %T' >"$DEST/pulled-at"

echo "--> done: $DEST/joy.db ($(du -h "$DEST/joy.db" | cut -f1)), $(find "$DEST/photos" -type f | wc -l | tr -d ' ') photo files"
echo "    sign in as any of: $(sqlite3 "$DEST/joy.db" "SELECT group_concat(user_name, ', ') FROM users;")"
echo "    password: $PASS"

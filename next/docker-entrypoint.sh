#!/bin/sh
# The next image's entrypoint (next/Dockerfile). Runs as root only long enough to hand the Fly volume
# to the `joy` user, then drops to it, as the old app's entrypoint does.
#
# next serves /data/next.db ($JOY_DB_FILE). The old app's /data/joy-app.db ($JOY_OLD_DB_FILE) is
# only ever read: it is the rollback, and the source of the one-time cutover import.
#
# The import runs once, on the cutover boot only: when $JOY_DB_FILE is missing and the deploy passed
# JOY_CUTOVER_IMPORT=1 (`fly deploy -e JOY_CUTOVER_IMPORT=1`; fly.toml never sets it). It writes to
# "$DB.importing" and renames that to $DB only after the import succeeded, so an import that is
# killed or fails never leaves a $DB that a later boot would serve, empty (preflight F-C2). Without
# $DB and without the flag the app refuses to start: never an empty app.
set -eu

DB="${JOY_DB_FILE:-/data/next.db}"
OLD="${JOY_OLD_DB_FILE:-/data/joy-app.db}"
ARCHIVE="${JOY_IMPORT_ARCHIVE:-/data/next-archive}"
TMP="$DB.importing"

# Runs a command as joy (a plain call: `exec` cannot run a shell function, F-I1).
as_joy() {
  if [ "$(id -u)" = "0" ]; then
    setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all "$@"
  else
    "$@"
  fi
}

if [ "$(id -u)" = "0" ]; then
  mkdir -p /data
  find /data ! -user joy -exec chown joy:joy {} + 2>/dev/null || true
fi

# Any other command (`import ...`, a one-off) runs as given, without the cutover logic.
if [ "$#" -gt 0 ] && [ "$1" != "serve" ]; then
  if [ "$(id -u)" = "0" ]; then
    exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy "$@"
  fi
  exec /usr/local/bin/joy "$@"
fi

if [ ! -f "$DB" ]; then
  if [ "${JOY_CUTOVER_IMPORT:-}" != "1" ]; then
    echo "no database at $DB: refusing to start an empty app (the one-time cutover import needs JOY_CUTOVER_IMPORT=1)" >&2
    exit 1
  fi
  if [ ! -f "$OLD" ]; then
    echo "cutover import: no old database at $OLD: refusing to start an empty app" >&2
    exit 1
  fi
  # A leftover from an import that was killed: start again from nothing. A -wal or -shm with no $DB
  # beside it belongs to no database, and must not be read into the new one.
  rm -f "$TMP" "$TMP-wal" "$TMP-shm" "$TMP-journal" "$DB-wal" "$DB-shm"
  echo "cutover import: $OLD -> $DB (through $TMP)" >&2
  if ! as_joy /usr/local/bin/joy import --from "$OLD" --to "$TMP" --archive "$ARCHIVE"; then
    rm -f "$TMP" "$TMP-wal" "$TMP-shm" "$TMP-journal"
    echo "cutover import failed; $OLD is untouched and $DB was not made" >&2
    exit 1
  fi
  # The import closed its database, so its -wal was checkpointed and removed. Should one remain, it
  # moves first, so $DB never appears without the rows still in it; the -shm is rebuilt on open.
  rm -f "$TMP-shm"
  if [ -f "$TMP-wal" ]; then mv "$TMP-wal" "$DB-wal"; fi
  mv "$TMP" "$DB"
  sync
  echo "cutover import done: serving $DB" >&2
fi

# The last line execs the real binary (as joy when started as root), never a shell function.
if [ "$(id -u)" = "0" ]; then
  exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy serve
fi
exec /usr/local/bin/joy serve

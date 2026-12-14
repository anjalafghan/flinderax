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
# $DB and without the flag the app refuses to start: never an empty app. The import reads a copy of
# the old database (T11-I1), and once it is done /data/next.cutover-done stops any second import,
# even with the flag still set (T11-I2).
set -eu

DB="${JOY_DB_FILE:-/data/next.db}"
OLD="${JOY_OLD_DB_FILE:-/data/joy-app.db}"
ARCHIVE="${JOY_IMPORT_ARCHIVE:-/data/next-archive}"
TMP="$DB.importing"
# Written once the cutover import has made $DB: no second import, ever.
DONE="${JOY_CUTOVER_DONE_FILE:-/data/next.cutover-done}"
# The copy of the old database the import reads (never the original).
SRC_DIR="${JOY_IMPORT_SRC_DIR:-/data/next-import-src}"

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

# What the old database is, for the log: size and sha256 of the main file and its -wal.
fingerprint() {
  for f in "$OLD" "$OLD-wal"; do
    if [ -f "$f" ]; then
      echo "  $(wc -c < "$f" | tr -d ' ') bytes  $(sha256sum "$f" | cut -d' ' -f1)  $f"
    else
      echo "  (none)  $f"
    fi
  done
}

if [ ! -f "$DB" ]; then
  if [ "${JOY_CUTOVER_IMPORT:-}" != "1" ]; then
    echo "no database at $DB: refusing to start an empty app (the one-time cutover import needs JOY_CUTOVER_IMPORT=1)" >&2
    exit 1
  fi
  # Import only once (T11-I2): the flag stays in the machine config until the next deploy, so a
  # missing $DB after the cutover must never bring the frozen old data back.
  if [ -f "$DONE" ]; then
    echo "cutover already done ($DONE exists) but $DB is missing: refusing to import again; restore $DB from /data/backups-next, or deploy without JOY_CUTOVER_IMPORT" >&2
    exit 1
  fi
  if [ ! -f "$OLD" ]; then
    echo "cutover import: no old database at $OLD: refusing to start an empty app" >&2
    exit 1
  fi
  # A leftover from an import that was killed: start again from nothing. A -wal or -shm with no $DB
  # beside it belongs to no database, and must not be read into the new one.
  rm -f "$TMP" "$TMP-wal" "$TMP-shm" "$TMP-journal" "$DB-wal" "$DB-shm"
  # The import reads a copy (T11-I1): the old database and its -wal (never its -shm, which is only
  # an index SQLite rebuilds) are copied to $SRC_DIR, so no SQLite handle ever opens the original,
  # whatever state the old app left it in. The copy is removed afterwards, success or not.
  rm -rf "$SRC_DIR"
  as_joy mkdir -p "$SRC_DIR"
  SRC="$SRC_DIR/$(basename "$OLD")"
  echo "cutover import: the old database before copying:" >&2
  BEFORE="$(fingerprint)"
  echo "$BEFORE" >&2
  as_joy cp "$OLD" "$SRC"
  if [ -f "$OLD-wal" ]; then as_joy cp "$OLD-wal" "$SRC-wal"; fi
  # A -journal is copied too, so the importer sees it and refuses a half-written file.
  if [ -f "$OLD-journal" ]; then as_joy cp "$OLD-journal" "$SRC-journal"; fi
  sync
  echo "cutover import: $OLD -> $DB (from the copy $SRC, through $TMP)" >&2
  if ! as_joy /usr/local/bin/joy import --from "$SRC" --to "$TMP" --archive "$ARCHIVE"; then
    rm -f "$TMP" "$TMP-wal" "$TMP-shm" "$TMP-journal"
    rm -rf "$SRC_DIR"
    echo "cutover import failed; $OLD is untouched and $DB was not made" >&2
    exit 1
  fi
  # The old database must not have changed while it was copied and imported: if it did, something
  # still writes it, and the copy may miss rows. Then nothing is made, and the boot fails.
  AFTER="$(fingerprint)"
  echo "cutover import: the old database after the import:" >&2
  echo "$AFTER" >&2
  if [ "$BEFORE" != "$AFTER" ]; then
    rm -f "$TMP" "$TMP-wal" "$TMP-shm" "$TMP-journal"
    rm -rf "$SRC_DIR"
    echo "cutover import failed: $OLD changed during the import (is the old app still running?); $DB was not made" >&2
    exit 1
  fi
  echo "cutover import: the old database is unchanged" >&2
  # The import closed its database, so its -wal was checkpointed and removed. Should one remain, it
  # moves first, so $DB never appears without the rows still in it; the -shm is rebuilt on open.
  rm -f "$TMP-shm"
  if [ -f "$TMP-wal" ]; then mv "$TMP-wal" "$DB-wal"; fi
  mv "$TMP" "$DB"
  sync
  as_joy sh -c 'printf "%s\n%s\n" "$1" "$2" > "$3"' _ "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$BEFORE" "$DONE"
  sync
  rm -rf "$SRC_DIR"
  echo "cutover import done: serving $DB" >&2
fi

# The last line execs the real binary (as joy when started as root), never a shell function.
if [ "$(id -u)" = "0" ]; then
  exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy serve
fi
exec /usr/local/bin/joy serve

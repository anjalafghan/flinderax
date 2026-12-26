#!/bin/sh
# The image's entrypoint (Dockerfile). Runs as root only long enough to hand the Fly volume
# to the `joy` user, then drops to it.
#
# The app serves /data/next.db ($JOY_DB_FILE). With no database file it refuses to start, never an
# empty app: restore it from the Mac copy (docs/backups.md).
set -eu

DB="${JOY_DB_FILE:-/data/next.db}"

if [ "$(id -u)" = "0" ]; then
  mkdir -p /data
  find /data ! -user joy -exec chown joy:joy {} + 2>/dev/null || true
fi

# Any other command (a one-off such as `snapshot <path>` or `errors`) runs as given, as joy, so
# it never leaves root-owned files beside the database.
if [ "$#" -gt 0 ] && [ "$1" != "serve" ]; then
  if [ "$(id -u)" = "0" ]; then
    exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy "$@"
  fi
  exec /usr/local/bin/joy "$@"
fi

if [ ! -f "$DB" ]; then
  echo "no database at $DB: refusing to start an empty app; restore it from the Mac copy (see docs/backups.md)" >&2
  exit 1
fi

# The last line execs the real binary (as joy when started as root), never a shell function.
if [ "$(id -u)" = "0" ]; then
  exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy serve
fi
exec /usr/local/bin/joy serve

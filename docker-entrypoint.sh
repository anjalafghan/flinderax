#!/bin/sh
# Runs as root only long enough to hand the Fly volume to the `joy` user, then drops to it.
# The volume was created when the server ran as root, and `fly ssh console` sessions (restores,
# one-off commands) still run as root, so anything there not owned by joy is handed over on every boot.
set -eu
if [ "$(id -u)" = "0" ]; then
  mkdir -p /data
  find /data ! -user joy -exec chown joy:joy {} + 2>/dev/null || true
  exec setpriv --reuid=joy --regid=joy --init-groups --inh-caps=-all /usr/local/bin/joy "$@"
fi
exec /usr/local/bin/joy "$@"

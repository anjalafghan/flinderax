#!/usr/bin/env bash
# The owner's daily backup (run by launchd, see install.sh): reads the token from the keychain item
# `joy-backup`, runs pull-backup.sh (beside it once installed) into $JOY_BACKUP_DEST (default ~/joy-backups, outside
# ~/Documents so launchd needs no Full Disk Access), appends "<ISO time> ok|failed: <reason>" to
# ~/Library/Logs/joy-backup.log, exits 1 on any failure and leaves no .part file. The token is never
# printed or logged.
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
DEST="${JOY_BACKUP_DEST:-$HOME/joy-backups}"
LOG="$HOME/Library/Logs/joy-backup.log"
# Installed, the two scripts sit side by side; in the repo pull-backup.sh is one folder up.
PULL="$HERE/pull-backup.sh"; [[ -f "$PULL" ]] || PULL="$HERE/../pull-backup.sh"
mkdir -p "$(dirname "$LOG")"
RUN="$(mktemp)"
trap 'rm -f "$RUN"' EXIT

log() { printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*" >> "$LOG"; }
tidy() { find "$DEST/db" "$DEST/photos" -name '*.part' -delete 2> /dev/null || true; }
fail() { tidy; log "failed: $*"; exit 1; }

token="$(security find-generic-password -s joy-backup -w 2> /dev/null)" || token=""
[[ -n "$token" ]] || fail "keychain item joy-backup not found or empty"

if BACKUP_RUN_TOKEN="$token" bash "$PULL" "$DEST" > "$RUN" 2>&1; then
  :
else
  code=$?
  reason="$(grep -v '^-->' "$RUN" 2> /dev/null | tail -n 1 | tr -d '\r' | cut -c1-200)"
  fail "pull-backup.sh exit $code${reason:+ ($reason)}"
fi
tidy
log "ok: $(grep -m1 '^--> done' "$RUN" | sed 's/^--> //')"

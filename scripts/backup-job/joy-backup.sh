#!/usr/bin/env bash
# The owner's daily backup (run by launchd, see install.sh): runs pull-backup.sh (beside it once
# installed) into $JOY_BACKUP_DEST (default ~/joy-backups, outside ~/Documents so launchd needs no
# Full Disk Access) over flyctl's own sign-in, appends "<ISO time> ok|failed: <reason>" to
# ~/Library/Logs/joy-backup.log, exits 1 on any failure and leaves no .part file.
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

command -v fly > /dev/null 2>&1 || command -v flyctl > /dev/null 2>&1 || fail "flyctl not found on PATH ($PATH)"

if bash "$PULL" "$DEST" > "$RUN" 2>&1; then
  :
else
  code=$?
  reason="$(grep -v '^-->' "$RUN" 2> /dev/null | tail -n 1 | tr -d '\r' | cut -c1-200)"
  fail "pull-backup.sh exit $code${reason:+ ($reason)}"
fi
tidy
log "ok: $(grep -m1 '^--> done' "$RUN" | sed 's/^--> //')"
# The week's server errors, once, so the log shows them too.
sed -n '/^--> server errors/,$p' "$RUN" | sed 1d | while IFS= read -r line; do log "  $line"; done

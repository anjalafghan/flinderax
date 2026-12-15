#!/usr/bin/env bash
# Install (or --uninstall) the owner's daily backup job: a launchd agent, dev.joy.backup, at 10:30.
#   bash next/scripts/backup-job/install.sh [--dest DIR] [--uninstall]
# Needs the keychain item `joy-backup` (the BACKUP_RUN_TOKEN value). Never reads or prints the token.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
DEST="$HOME/joy-backups"
UNINSTALL=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dest) DEST="${2:?--dest needs a folder}"; shift 2 ;;
    --uninstall) UNINSTALL=1; shift ;;
    *) echo "usage: install.sh [--dest DIR] [--uninstall]" >&2; exit 2 ;;
  esac
done
PLIST="$HOME/Library/LaunchAgents/dev.joy.backup.plist"
DOMAIN="gui/$(id -u)"

if [[ "$UNINSTALL" == 1 ]]; then
  launchctl bootout "$DOMAIN" "$PLIST" 2> /dev/null || true
  rm -f "$PLIST"
  echo "Removed dev.joy.backup (backups in $DEST are kept)."
  exit 0
fi

# Attributes only (no -w): this check never reads the secret.
if ! security find-generic-password -s joy-backup > /dev/null 2>&1; then
  cat >&2 <<MSG
The keychain item joy-backup is missing. Add it (it asks for the token; paste your BACKUP_RUN_TOKEN):

  security add-generic-password -s joy-backup -a joy -w

Then run this installer again.
MSG
  exit 1
fi

mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs" "$DEST"
sed -e "s|@REPO@|$REPO|g" -e "s|@DEST@|$DEST|g" -e "s|@HOME@|$HOME|g" "$HERE/dev.joy.backup.plist.in" > "$PLIST"
plutil -lint "$PLIST" > /dev/null
launchctl bootout "$DOMAIN" "$PLIST" 2> /dev/null || true
launchctl bootstrap "$DOMAIN" "$PLIST"
echo "Installed dev.joy.backup: daily at 10:30 into $DEST; log: ~/Library/Logs/joy-backup.log"

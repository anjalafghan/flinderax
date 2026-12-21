#!/usr/bin/env bash
# Install (or --uninstall) the owner's daily backup job: a launchd agent, dev.joy.backup, at 10:30.
#   bash scripts/backup-job/install.sh [--dest DIR] [--uninstall]
# launchd runs copies of the two scripts kept in ~/Library/Application Support/joy-backup (refreshed on
# every install), never the repo: a background job can't read ~/Documents, and the repo may move or change branch.
# Needs flyctl on PATH and signed in (`fly auth login`): the job uses flyctl's own sign-in (~/.fly), so
# there is nothing to store. The folder flyctl is in is written into the job's PATH.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
APP="$HOME/Library/Application Support/joy-backup"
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
  echo "Removed dev.joy.backup (backups are kept where they were; the copies in $APP are left)."
  exit 0
fi

FLYBIN="$(command -v fly || command -v flyctl || true)"
if [[ -z "$FLYBIN" ]]; then
  echo "flyctl is not on PATH. Install it (https://fly.io/docs/flyctl/install/), then run this installer again." >&2
  exit 1
fi
if ! "$FLYBIN" auth whoami > /dev/null 2>&1; then
  printf 'flyctl is not signed in. Run:\n\n  fly auth login\n\nThen run this installer again.\n' >&2
  exit 1
fi
FLYDIR="$(cd "$(dirname "$FLYBIN")" && pwd)"

mkdir -p "$HOME/Library/LaunchAgents" "$HOME/Library/Logs" "$DEST" "$APP"
DEST="$(cd "$DEST" && pwd)" # launchd starts in /, so a relative folder would point nowhere
cp "$HERE/joy-backup.sh" "$HERE/../pull-backup.sh" "$APP/"
# Values go into XML and a sed replacement: escape & < > and the sed specials.
esc() { local v="$1"; v="${v//&/&amp;}"; v="${v//</&lt;}"; v="${v//>/&gt;}"; printf '%s' "$v" | sed 's/[\\&|]/\\&/g'; }
sed -e "s|@APP@|$(esc "$APP")|g" -e "s|@DEST@|$(esc "$DEST")|g" -e "s|@HOME@|$(esc "$HOME")|g" -e "s|@FLYDIR@|$(esc "$FLYDIR")|g" "$HERE/dev.joy.backup.plist.in" > "$PLIST"
plutil -lint "$PLIST" > /dev/null
launchctl bootout "$DOMAIN" "$PLIST" 2> /dev/null || true
launchctl bootstrap "$DOMAIN" "$PLIST"
echo "Installed dev.joy.backup: daily at 10:30 into $DEST; log: ~/Library/Logs/joy-backup.log"

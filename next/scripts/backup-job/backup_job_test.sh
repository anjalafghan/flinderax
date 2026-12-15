#!/usr/bin/env bash
# Tests the owner's daily backup job (Stage 5 T8) with fakes only: `security`, `curl`, `sqlite3` and
# `launchctl` come from a temp bin dir on PATH, HOME is a temp dir. Nothing touches the real keychain,
# launchd or the network. Run by check.sh (skipped where `plutil` is missing, i.e. not macOS).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
FAILS=0
ok() { printf 'ok    %s\n' "$*"; }
bad() { printf 'FAIL  %s\n' "$*"; FAILS=$((FAILS + 1)); }

mkdir -p "$T/bin" "$T/home/Library/LaunchAgents" "$T/home/Library/Logs"
FAKE_BIN="$T/bin"
# security: succeeds (item present) unless FAKE_NO_ITEM=1; prints a fake token for -w.
cat > "$FAKE_BIN/security" <<'S'
#!/usr/bin/env bash
[[ "${FAKE_NO_ITEM:-}" == 1 ]] && exit 44
for a in "$@"; do [[ "$a" == -w ]] && { echo fake-token; exit 0; }; done
exit 0
S
# curl: FAKE_CURL_FAIL=1 leaves a partial file at -o and fails; else writes a db stub / empty JSON list.
cat > "$FAKE_BIN/curl" <<'S'
#!/usr/bin/env bash
out=""; url=""
while [[ $# -gt 0 ]]; do case "$1" in -o) out="$2"; shift 2;; -*) shift;; *) url="$1"; shift;; esac; done
if [[ "${FAKE_CURL_FAIL:-}" == 1 ]]; then [[ -n "$out" ]] && echo partial > "$out"; exit 7; fi
if [[ -n "$out" ]]; then echo "stub-db" > "$out"; else echo "[]"; fi
S
echo 'echo ok' > "$FAKE_BIN/sqlite3"
echo 'echo "$@" >> "$LAUNCHCTL_CALLS"' > "$FAKE_BIN/launchctl"
chmod +x "$FAKE_BIN"/*
export HOME="$T/home" LAUNCHCTL_CALLS="$T/launchctl.calls"
export PATH="$FAKE_BIN:$PATH"
PLIST="$HOME/Library/LaunchAgents/dev.joy.backup.plist"
LOG="$HOME/Library/Logs/joy-backup.log"
DEST="$T/joy-backups"

echo "== install"
out="$(FAKE_NO_ITEM=1 bash "$HERE/install.sh" 2>&1)"; code=$?
[[ $code == 1 ]] && ok "no keychain item: exit 1" || bad "no keychain item: exit $code"
[[ "$out" == *"security add-generic-password -s joy-backup -a joy -w"* ]] && ok "prints the add command" || bad "add command missing: $out"
[[ ! -e "$PLIST" && ! -e "$LAUNCHCTL_CALLS" ]] && ok "nothing written or loaded" || bad "plist or launchctl call without the item"

bash "$HERE/install.sh" --dest "$DEST" > "$T/install.out" 2>&1 && ok "installs with the item" || { bad "install failed"; cat "$T/install.out"; }
[[ -f "$PLIST" ]] && plutil -lint "$PLIST" > /dev/null && ok "plist passes plutil -lint" || bad "plist missing or invalid"
APP="$HOME/Library/Application Support/joy-backup"
grep -qF "$APP/joy-backup.sh" "$PLIST" && ok "plist runs the installed copy" || bad "installed script path missing: $(cat "$PLIST")"
grep -qF "$REPO" "$PLIST" && bad "plist names a repo path" || ok "plist names no repo path"
cmp -s "$HERE/joy-backup.sh" "$APP/joy-backup.sh" && cmp -s "$HERE/../pull-backup.sh" "$APP/pull-backup.sh" && ok "both scripts copied" || bad "copies missing or different"
echo "# stale" >> "$APP/joy-backup.sh"; echo "# stale" >> "$APP/pull-backup.sh"
bash "$HERE/install.sh" --dest "$DEST" > /dev/null 2>&1
cmp -s "$HERE/joy-backup.sh" "$APP/joy-backup.sh" && cmp -s "$HERE/../pull-backup.sh" "$APP/pull-backup.sh" && ok "re-running install refreshes the copies" || bad "copies not refreshed"
mkdir -p "$T/rel" && (cd "$T/rel" && bash "$HERE/install.sh" --dest rel-dest > /dev/null 2>&1)
grep -qF "$T/rel/rel-dest" "$PLIST" && ok "a relative --dest is written absolute" || bad "relative dest in plist"
bash "$HERE/install.sh" --dest "$DEST" > /dev/null 2>&1
grep -q "$DEST" "$PLIST" && ok "names the destination" || bad "destination missing"
[[ "$(plutil -extract StartCalendarInterval.Hour raw "$PLIST")" == 10 && "$(plutil -extract StartCalendarInterval.Minute raw "$PLIST")" == 30 ]] && ok "daily at 10:30" || bad "schedule wrong"
[[ "$(plutil -extract RunAtLoad raw "$PLIST")" == false ]] && ok "RunAtLoad false" || bad "RunAtLoad"
grep -q "bootstrap gui/$(id -u) $PLIST" "$LAUNCHCTL_CALLS" && grep -q bootout "$LAUNCHCTL_CALLS" && ok "bootout then bootstrap" || bad "launchctl calls: $(cat "$LAUNCHCTL_CALLS" 2>&1)"
grep -q fake-token "$T/install.out" "$PLIST" && bad "token leaked" || ok "token never printed or written"

echo "== joy-backup.sh"
FAKE_CURL_FAIL=1 JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 1 ]] && ok "curl failing: exit 1" || bad "curl failing: exit $code"
[[ "$(grep -c 'failed:' "$LOG")" == 1 && "$(grep -c 'failed:' "$T/run.out")" == 0 ]] && ok "one failed: line logged, none echoed" || bad "log: $(cat "$LOG" 2>&1)"
grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]+Z failed: ' "$LOG" && ok "line is dated (ISO)" || bad "log not dated"
[[ -z "$(find "$DEST" -name '*.part' 2>/dev/null)" ]] && ok "no .part left" || bad ".part left: $(find "$DEST" -name '*.part')"
grep -q fake-token "$LOG" "$T/run.out" && bad "token in log" || ok "token not logged"

: > "$LOG"
JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 0 ]] && ok "success: exit 0" || { bad "success: exit $code"; cat "$T/run.out"; }
grep -qE ' ok$| ok: ' "$LOG" && ok "ok line logged" || bad "log: $(cat "$LOG")"
ls "$DEST"/db/next-*.db > /dev/null 2>&1 && ok "database copy saved" || bad "no db copy"

: > "$LOG"
FAKE_NO_ITEM=1 JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 1 ]] && grep -q 'failed: .*keychain' "$LOG" && ok "missing keychain item: exit 1, logged" || bad "missing item: exit $code, log: $(cat "$LOG")"

echo "== uninstall"
: > "$LAUNCHCTL_CALLS"
bash "$HERE/install.sh" --uninstall > /dev/null 2>&1 && ok "uninstall exits 0" || bad "uninstall failed"
[[ ! -e "$PLIST" ]] && ok "plist removed" || bad "plist still there"
grep -q bootout "$LAUNCHCTL_CALLS" && ok "bootout called" || bad "no bootout"

echo
if [[ "$FAILS" -eq 0 ]]; then echo "backup job: all passed"; else echo "backup job: $FAILS failed"; exit 1; fi

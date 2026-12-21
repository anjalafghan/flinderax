#!/usr/bin/env bash
# Tests the owner's daily backup job with fakes only: `fly`, `curl`, `sqlite3` and `launchctl` come
# from a temp bin dir on PATH, HOME is a temp dir. Nothing touches flyctl, launchd or the network. Run by check.sh (skipped where `plutil` is missing, i.e. not macOS).
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
FAILS=0
ok() { printf 'ok    %s\n' "$*"; }
bad() { printf 'FAIL  %s\n' "$*"; FAILS=$((FAILS + 1)); }

mkdir -p "$T/bin" "$T/home/Library/LaunchAgents" "$T/home/Library/Logs"
FAKE_BIN="$T/bin"
# fly: a fake flyctl. `auth whoami` fails when FAKE_NOT_SIGNED_IN=1. `ssh console -C <cmd>` logs the
# command and answers: a photo list for `find`, a line for `errors`, nothing otherwise (FAKE_SNAPSHOT_FAIL=1
# fails `snapshot`). `ssh sftp get <remote> <local>` logs and writes 5 bytes ("stub-db" for the database).
cat > "$FAKE_BIN/fly" <<'S'
#!/usr/bin/env bash
echo "fly $*" >> "$FLY_CALLS"
if [[ "$1 $2" == "auth whoami" ]]; then [[ "${FAKE_NOT_SIGNED_IN:-}" == 1 ]] && exit 1; echo me@example.com; exit 0; fi
if [[ "$1 $2" == "ssh console" ]]; then
  cmd=""; while [[ $# -gt 0 ]]; do [[ "$1" == -C ]] && { cmd="$2"; break; }; shift; done
  case "$cmd" in
    *snapshot*) [[ "${FAKE_SNAPSHOT_FAIL:-}" == 1 ]] && { echo "no database file" >&2; exit 1; }; exit 0 ;;
    *find*) printf 'cplA/12-aa.jpg\t5\nloose.jpg\t5\n../evil.jpg\t5\n/abs.jpg\t5\na/b/c.jpg\t5\ncplA/..\t5\ncplA/odd name.jpg\t5\n' ;;
    *errors*) printf 'server errors in the last 7 days:\n  2026-12-15  500  x2  /api/x\n' ;;
  esac
  exit 0
fi
if [[ "$1 $2 $3" == "ssh sftp get" ]]; then
  remote="${@: -2:1}"; local="${@: -1}"
  [[ "$remote" == */joy-snapshot-*.db ]] && echo "stub-db" > "$local" || printf 'abcde' > "$local"
  exit 0
fi
exit 0
S
# curl: FAKE_CURL_FAIL=1 fails like an unreachable server; else succeeds silently.
cat > "$FAKE_BIN/curl" <<'S'
#!/usr/bin/env bash
[[ "${FAKE_CURL_FAIL:-}" == 1 ]] && exit 7
exit 0
S
echo 'echo ok' > "$FAKE_BIN/sqlite3"
echo 'echo "$@" >> "$LAUNCHCTL_CALLS"' > "$FAKE_BIN/launchctl"
chmod +x "$FAKE_BIN"/*
export HOME="$T/home" LAUNCHCTL_CALLS="$T/launchctl.calls" FLY_CALLS="$T/fly.calls" RETRY_SLEEP=0
export PATH="$FAKE_BIN:$PATH"
PLIST="$HOME/Library/LaunchAgents/dev.joy.backup.plist"
LOG="$HOME/Library/Logs/joy-backup.log"
DEST="$T/joy-backups"

echo "== install"
out="$(FAKE_NOT_SIGNED_IN=1 bash "$HERE/install.sh" 2>&1)"; code=$?
[[ $code == 1 ]] && ok "flyctl not signed in: exit 1" || bad "not signed in: exit $code"
[[ "$out" == *"fly auth login"* ]] && ok "tells how to sign in" || bad "sign-in hint missing: $out"
[[ ! -e "$PLIST" && ! -e "$LAUNCHCTL_CALLS" ]] && ok "nothing written or loaded" || bad "plist or launchctl call while not signed in"
out="$(PATH="/usr/bin:/bin" bash "$HERE/install.sh" 2>&1)"; code=$?
[[ $code == 1 && "$out" == *"flyctl is not on PATH"* ]] && ok "no flyctl: exit 1 with a hint" || bad "no flyctl: exit $code: $out"

bash "$HERE/install.sh" --dest "$DEST" > "$T/install.out" 2>&1 && ok "installs when signed in" || { bad "install failed"; cat "$T/install.out"; }
[[ -f "$PLIST" ]] && plutil -lint "$PLIST" > /dev/null && ok "plist passes plutil -lint" || bad "plist missing or invalid"
APP="$HOME/Library/Application Support/joy-backup"
grep -qF "$APP/joy-backup.sh" "$PLIST" && ok "plist runs the installed copy" || bad "installed script path missing: $(cat "$PLIST")"
grep -qF "$REPO" "$PLIST" && bad "plist names a repo path" || ok "plist names no repo path"
grep -qF "$FAKE_BIN:/usr/bin" "$PLIST" && ok "plist PATH starts with flyctl's folder" || bad "flyctl folder not in PATH: $(grep -A1 PATH "$PLIST")"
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
grep -qiE 'keychain|BACKUP_RUN_TOKEN|security ' "$HERE/joy-backup.sh" "$HERE/install.sh" "$HERE/../pull-backup.sh" "$PLIST" && bad "a token or keychain is still mentioned" || ok "no token or keychain anywhere"

echo "== joy-backup.sh"
: > "$FLY_CALLS"
FAKE_SNAPSHOT_FAIL=1 JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 1 ]] && ok "snapshot failing: exit 1" || bad "snapshot failing: exit $code"
[[ "$(grep -c 'failed:' "$LOG")" == 1 && "$(grep -c 'failed:' "$T/run.out")" == 0 ]] && ok "one failed: line logged, none echoed" || bad "log: $(cat "$LOG" 2>&1)"
grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]+Z failed: ' "$LOG" && ok "line is dated (ISO)" || bad "log not dated"
[[ -z "$(find "$DEST" -name '*.part' 2>/dev/null)" ]] && ok "no .part left" || bad ".part left: $(find "$DEST" -name '*.part')"
[[ "$(grep -c 'entrypoint.sh snapshot' "$FLY_CALLS")" == 3 ]] && ok "the snapshot is tried three times" || bad "snapshot calls: $(grep -c 'entrypoint.sh snapshot' "$FLY_CALLS")"

: > "$LOG"
FAKE_CURL_FAIL=1 JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 1 ]] && grep -q 'failed:' "$LOG" && ok "app unreachable: exit 1, logged" || bad "unreachable: exit $code"

: > "$LOG"; : > "$FLY_CALLS"
JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > "$T/run.out" 2>&1; code=$?
[[ $code == 0 ]] && ok "success: exit 0" || { bad "success: exit $code"; cat "$T/run.out"; }
grep -qE ' ok: ' "$LOG" && ok "ok line logged" || bad "log: $(cat "$LOG")"
grep -q 'x2  /api/x' "$LOG" && ok "the week's server errors are logged" || bad "errors not logged: $(cat "$LOG")"
ls "$DEST"/db/next-*.db > /dev/null 2>&1 && ok "database copy saved" || bad "no db copy"
grep -q 'ssh console .*snapshot /tmp/joy-snapshot-[0-9]*-[0-9]*\.db' "$FLY_CALLS" && grep -q 'docker-entrypoint.sh snapshot' "$FLY_CALLS" && ok "snapshot runs through the entrypoint (as joy)" || bad "snapshot call: $(grep snapshot "$FLY_CALLS")"
grep -q 'rm -f /tmp/joy-snapshot-[0-9]*-[0-9]*\.db' "$FLY_CALLS" && ok "the remote copy is removed" || bad "remote copy left"
[[ -f "$DEST/photos/cplA/12-aa.jpg" && -f "$DEST/photos/loose.jpg" ]] && ok "photos keep the per-couple layout" || bad "photos: $(find "$DEST/photos" -type f)"
[[ "$(find "$DEST/photos" -type f | wc -l | tr -d ' ')" == 2 ]] && ok "unsafe or odd names are ignored" || bad "unexpected files: $(find "$DEST/photos" -type f)"
[[ ! -e "$T/evil.jpg" && ! -e "$DEST/evil.jpg" && ! -e /abs.jpg ]] && ok "nothing written outside the photos folder" || bad "escaped the folder"
grep -q 'sftp get.*joy-photos/cplA/12-aa.jpg' "$FLY_CALLS" && ok "photos are fetched over sftp" || bad "no photo get"

: > "$FLY_CALLS"
JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > /dev/null 2>&1
[[ "$(grep -c 'sftp get.*joy-photos' "$FLY_CALLS")" == 0 ]] && ok "a second run fetches no photo again" || bad "photos fetched again: $(grep 'sftp get.*joy-photos' "$FLY_CALLS")"

for i in 01 02 03; do touch "$DEST/db/next-2020-01-$i.db"; done
KEEP=2 JOY_BACKUP_DEST="$DEST" bash "$APP/joy-backup.sh" > /dev/null 2>&1
[[ "$(ls "$DEST"/db/next-*.db | wc -l | tr -d ' ')" == 2 ]] && ok "only the newest KEEP copies stay" || bad "kept: $(ls "$DEST"/db)"

: > "$LOG"
PATH="$FAKE_BIN:/usr/bin:/bin" bash -c 'hash -r; PATH=/usr/bin:/bin JOY_BACKUP_DEST="'"$DEST"'" bash "'"$APP"'/joy-backup.sh"' > /dev/null 2>&1; code=$?
[[ $code == 1 ]] && grep -q 'failed: flyctl not found' "$LOG" && ok "no flyctl: exit 1, logged" || bad "no flyctl: exit $code, log: $(cat "$LOG")"

echo "== uninstall"
: > "$LAUNCHCTL_CALLS"
bash "$HERE/install.sh" --uninstall > /dev/null 2>&1 && ok "uninstall exits 0" || bad "uninstall failed"
[[ ! -e "$PLIST" ]] && ok "plist removed" || bad "plist still there"
grep -q bootout "$LAUNCHCTL_CALLS" && ok "bootout called" || bad "no bootout"

echo
if [[ "$FAILS" -eq 0 ]]; then echo "backup job: all passed"; else echo "backup job: $FAILS failed"; exit 1; fi

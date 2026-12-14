#!/usr/bin/env bash
# Tests the cutover scripts' reading of `fly logs` (final review M-4): the import report and the
# fingerprint are read out of a log whose lines have the exact shape of a real `fly logs -a joy
# --no-tail` sample (testdata/fly-logs-sample.txt: colour codes, app/proxy/runner sources; the
# machine ids are blanked, the messages are Fly's own). Run by check.sh.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=cutover-lib.sh
source "$HERE/cutover-lib.sh"
SAMPLE="$HERE/testdata/fly-logs-sample.txt"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT

FAILS=0
ok() { printf 'ok    %s\n' "$*"; }
bad() { printf 'FAIL  %s\n' "$*"; FAILS=$((FAILS + 1)); }
expect_exit() { # <want> <label> <command…>
  local want="$1" label="$2"; shift 2
  local got=0
  "$@" > "$T/out.txt" 2>&1 || got=$?
  if [[ "$got" == "$want" ]]; then ok "$label (exit $got)"; else bad "$label: exit $got, want $want"; sed 's/^/      /' "$T/out.txt"; fi
}

# The real prefix of an app line, and two of Fly's own lines, from the sample.
APP_PREFIX="$(grep -m1 'Virtual machine has been suspended' "$SAMPLE" | sed 's/Virtual machine has been suspended$//')"
PROXY_LINE="$(grep -m1 'Starting machine' "$SAMPLE")"
RUNNER_LINE="$(grep -m1 'runner\[' "$SAMPLE")"
[[ -n "$APP_PREFIX" && -n "$PROXY_LINE" && -n "$RUNNER_LINE" ]] || { echo "the sample lacks an app, proxy or runner line" >&2; exit 2; }
[[ "$APP_PREFIX" == *$'\x1b['* ]] || { echo "the sample has no colour codes: not the real shape" >&2; exit 2; }

SHA_MAIN="$(printf 'a%.0s' {1..64})"
# A local import's report, as `joy import` prints it (ImportReport's Display).
cat > "$T/local.txt" <<'EOF'
Imported /tmp/src/joy-app.db into /tmp/local-next.db

  table                old      new
  users                  2        2
  transactions        1234     1234
  joy_history           56       56

Removed features and dropped columns, archived to /tmp/archive/removed-20261215.json
  push_subscriptions     3

Waiting for later stages, recorded in /tmp/archive/pending-20261215.json
  server_errors          9

Repairs (rows changed while copying)
  card snapshot days     4

Checks on the new database
  foreign_key_check: ok
  integrity_check: ok

Notes
  - accounts.balance_source: estimate 1, sms 3; 0 account(s) changed after their latest snapshot keep that snapshot's time as balance_as_of
EOF

# The cutover boot's log: Fly's lines before it, the entrypoint's fingerprint, the report with a
# proxy and a runner line landing inside its table, then the serve line. $1 = keep empty lines.
fly_log() {
  {
    grep -v 'Virtual machine' "$SAMPLE"
    for line in "cutover import: the old database before copying:" \
      "  123456 bytes  $SHA_MAIN  /data/joy-app.db" "  (none)  /data/joy-app.db-wal" \
      "cutover import: /data/joy-app.db -> /data/next.db (from the copy /data/next-import-src/joy-app.db, through /data/next.db.importing)"; do
      printf '%s%s\n' "$APP_PREFIX" "$line"
    done
    sed 's#/tmp/src/#/data/next-import-src/#; s#/tmp/local-next.db#/data/next.db.importing#; s#/tmp/archive/#/data/next-archive/#' "$T/local.txt" | {
      i=0
      while IFS= read -r line; do
        i=$((i + 1))
        if [[ -z "$line" && "$1" != keep ]]; then continue; fi
        printf '%s%s\n' "$APP_PREFIX" "$line"
        if [[ $i == 4 ]]; then echo "$PROXY_LINE"; echo "$RUNNER_LINE"; fi
      done
    }
    printf '%s%s\n' "$APP_PREFIX" "cutover import: the old database is unchanged" "$APP_PREFIX" "cutover import done: serving /data/next.db"
  }
}
fly_log keep > "$T/fly.txt"
fly_log drop > "$T/fly-no-blanks.txt"

echo "== fly_log_clean"
fly_log_clean "$T/fly.txt" > "$T/clean.txt"
if grep -q $'\x1b' "$T/clean.txt"; then bad "colour codes left"; else ok "colour codes gone"; fi
if grep -qE '(proxy|runner)\[|Starting machine|Machine started' "$T/clean.txt"; then bad "Fly's own lines left"; else ok "proxy and runner lines dropped"; fi
if grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:]+Z +app\[' "$T/clean.txt"; then bad "app prefixes left"; else ok "app prefixes gone"; fi
if [[ "$(fly_log_clean "$T/local.txt")" == "$(cat "$T/local.txt")" ]]; then ok "a local report passes unchanged"; else bad "a local report was changed"; fi

echo "== logged_fingerprint"
fp="$(logged_fingerprint "$T/clean.txt")"
if [[ "$fp" == "/data/joy-app.db $SHA_MAIN"$'\n'"/data/joy-app.db-wal (none)" ]]; then ok "sha256 and (none) read"; else bad "fingerprint read as: $fp"; fi

echo "== report_section"
for f in fly fly-no-blanks; do
  fly_log_clean "$T/$f.txt" > "$T/$f-clean.txt"
  for part in tables repairs; do
    a="$(report_section "$T/$f-clean.txt" "$part")"; b="$(report_section "$T/local.txt" "$part")"
    if [[ -n "$a" && "$a" == "$b" ]]; then ok "$f: $part equal the local report's ($(grep -c . <<<"$a") lines)"; else bad "$f: $part differ: [$a] vs [$b]"; fi
  done
done

echo "== cutover-report-diff.sh"
expect_exit 0 "the real log shape agrees with the local report" bash "$HERE/cutover-report-diff.sh" "$T/fly.txt" "$T/local.txt"
expect_exit 0 "also when Fly drops the empty lines" bash "$HERE/cutover-report-diff.sh" "$T/fly-no-blanks.txt" "$T/local.txt"
sed 's/^  transactions        1234     1234$/  transactions        1234     1235/' "$T/local.txt" > "$T/local-diff.txt"
expect_exit 1 "a count that differs" bash "$HERE/cutover-report-diff.sh" "$T/fly.txt" "$T/local-diff.txt"
sed 's/1234     1234$/1234     1233  MISMATCH/' "$T/fly.txt" > "$T/fly-mismatch.txt"
expect_exit 1 "a MISMATCH in production" bash "$HERE/cutover-report-diff.sh" "$T/fly-mismatch.txt" "$T/local.txt"
expect_exit 2 "a log with no report" bash "$HERE/cutover-report-diff.sh" "$SAMPLE" "$T/local.txt"

echo
if [[ "$FAILS" -eq 0 ]]; then echo "cutover scripts: all passed"; else echo "cutover scripts: $FAILS failed"; exit 1; fi

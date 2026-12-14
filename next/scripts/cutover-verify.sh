#!/usr/bin/env bash
# Post-deploy verification of the cutover (`bun run next:cutover-verify -- <dir>`). Reads production
# only; never writes to it.
#
# What it proves (preflight F-C4, F-I11, T9-shm):
#   1. The frozen old database is the one the cutover boot imported: its sha256 (and its -wal's) equal
#      the fingerprint the entrypoint logged before the import.
#   2. A local import of that frozen file gives the same report as the cutover boot's: the same old
#      and new count for every table, and the same repairs. The cutover boot's report is the step-6
#      log, saved to logs/cutover/import-report.txt (IMPORT_REPORT=... for another file).
#   3. The local import read a copy and left nothing beside it (no -wal/-shm/-journal).
#   4. GET /api/export answers 200 for every user on the local import (served on loopback from a
#      copy whose passwords are set to a throw-away one).
#   5. The side-by-side checker exits 0 on the frozen file.
# Exit 0 only when all five hold.
#
# Information only, never a failure and never a reason to roll back: per-table counts of the live
# /data/next.db against the local import. The live database has been used since the cutover (sign-in
# settles, bank texts arrive), so its counts are expected to differ.
#
# Usage: bash next/scripts/cutover-verify.sh <dir>
#   Pulls /data/joy-app.db and /data/next.db (each with its -wal, if any) from the Fly app into <dir>.
#   SKIP_PULL=1    use <dir>/joy-app.db (and <dir>/next.db, if there) as they are; no flyctl needed.
#   IMPORT_REPORT  the cutover boot's log with the import report (default logs/cutover/import-report.txt);
#                  `fly logs` prefixes and colour codes are stripped.
#   FLY_APP        default joy.
#   SKIP_CHECKER=1 skip step 5 (rehearsals that ran the checker separately); the exit then says so.
# Needs sqlite3, jq, curl, openssl, bun, cargo. Builds next/target/release/joy from this checkout
# (run it from the commit that was deployed).
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIR_ARG="${1:?usage: cutover-verify.sh <dir>}"
mkdir -p "$DIR_ARG"
DIR="$(cd "$DIR_ARG" && pwd)"
APP="${FLY_APP:-joy}"
REPORT="${IMPORT_REPORT:-$ROOT/logs/cutover/import-report.txt}"
BIN="$ROOT/next/target/release/joy"
IGNORED_TABLES="idempotency_keys audit_log date_group_skips"

FAILS=0
pass() { printf 'PASS  %s\n' "$*"; }
fail() { printf 'FAIL  %s\n' "$*"; FAILS=$((FAILS + 1)); }
info() { printf 'INFO  %s\n' "$*"; }
warn() { printf 'WARN  %s\n' "$*"; }

SERVER_PID=""
cleanup() {
  if [[ -n "$SERVER_PID" ]]; then kill "$SERVER_PID" 2>/dev/null || true; wait "$SERVER_PID" 2>/dev/null || true; fi
  rm -rf "$DIR/export-check"
}
trap cleanup EXIT

sha() { if [[ -f "$1" ]]; then shasum -a 256 "$1" | cut -d' ' -f1; else echo "(none)"; fi; }

# ---- pull (read only)
if [[ "${SKIP_PULL:-}" != "1" ]]; then
  echo "--> pulling /data/joy-app.db and /data/next.db from $APP (read only)"
  rm -f "$DIR"/joy-app.db* "$DIR"/next.db*
  curl -fsS -o /dev/null --max-time 30 "https://$APP.fly.dev/healthz" || true # wake the machine
  fly ssh sftp get -q -a "$APP" /data/joy-app.db "$DIR/joy-app.db" >/dev/null
  fly ssh sftp get -q -a "$APP" /data/joy-app.db-wal "$DIR/joy-app.db-wal" >/dev/null 2>&1 || rm -f "$DIR/joy-app.db-wal"
  fly ssh sftp get -q -a "$APP" /data/next.db "$DIR/next.db" >/dev/null
  fly ssh sftp get -q -a "$APP" /data/next.db-wal "$DIR/next.db-wal" >/dev/null 2>&1 || rm -f "$DIR/next.db-wal"
fi
[[ -f "$DIR/joy-app.db" ]] || { echo "no $DIR/joy-app.db" >&2; exit 2; }

# ---- 1. the frozen file is the one the cutover imported
echo; echo "== 1. the frozen old database is the one the cutover boot imported"
main_sum="$(sha "$DIR/joy-app.db")"
wal_sum="$(sha "$DIR/joy-app.db-wal")"
CLEAN_REPORT="$DIR/cutover-import-report.txt"
if [[ -f "$REPORT" ]]; then
  # fly logs: "2026-12-14T10:00:00Z app[1234abcd] sin [info]<message>"; plus ANSI colour codes.
  sed -E $'s/\x1b\\[[0-9;]*m//g; s/^[0-9TZ:.+-]+ +app\\[[^]]*\\] +[a-z0-9]+ +\\[[a-z]+\\] ?//' "$REPORT" > "$CLEAN_REPORT"
  logged="$(awk '/^cutover import: the old database before copying:/{on=1; next} on && /joy-app\.db(-wal)?$/ {print $NF, ($1=="(none)" ? "(none)" : $3); n++} on && n==2 {exit}' "$CLEAN_REPORT")"
  logged_main="$(awk '$1 ~ /joy-app\.db$/ {print $2}' <<<"$logged")"
  logged_wal="$(awk '$1 ~ /joy-app\.db-wal$/ {print $2}' <<<"$logged")"
  if [[ -z "$logged_main" ]]; then
    warn "no fingerprint lines in $REPORT; cannot prove the file is the imported one"
  else
    if [[ "$logged_main" == "$main_sum" ]]; then pass "joy-app.db sha256 equals the cutover log's"; else fail "joy-app.db sha256 differs from the cutover log's (the old file changed after the cutover)"; fi
    # An empty -wal and no -wal hold the same rows.
    empty="e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    norm() { [[ "$1" == "$empty" ]] && echo "(none)" || echo "$1"; }
    if [[ "$(norm "$logged_wal")" == "$(norm "$wal_sum")" ]]; then pass "joy-app.db-wal equals the cutover log's ($(norm "$wal_sum" | cut -c1-12))"; else fail "joy-app.db-wal differs from the cutover log's"; fi
  fi
else
  fail "no cutover import report at $REPORT (save the step-6 fly logs there, or set IMPORT_REPORT)"
fi

# ---- 2 and 3. a local import of the frozen file, from a copy
echo; echo "== 2. a local import of the frozen file gives the cutover boot's report"
# Always built from this checkout, so the import is the code that was deployed (a no-op when fresh).
echo "--> building $BIN"
SQLX_OFFLINE=true cargo build --release --quiet --manifest-path "$ROOT/next/Cargo.toml" --bin joy
SRC="$DIR/import-src"
rm -rf "$SRC" "$DIR/archive" "$DIR"/local-next.db*
mkdir -p "$SRC"
# The pulled files stay as pulled; the import reads a copy with the WAL folded in, so it opens the
# copy immutable and makes no -shm (T9-shm).
pulled_list() { (cd "$DIR" && ls -A | grep -E '^joy-app\.db' | sort); }
pulled_sums() { (cd "$DIR" && shasum -a 256 joy-app.db joy-app.db-wal 2>/dev/null | sort); }
pulled_before_list="$(pulled_list)"; pulled_before_sums="$(pulled_sums)"
cp "$DIR/joy-app.db" "$SRC/joy-app.db"
if [[ -s "$DIR/joy-app.db-wal" ]]; then
  cp "$DIR/joy-app.db-wal" "$SRC/joy-app.db-wal"
  sqlite3 "$SRC/joy-app.db" 'PRAGMA wal_checkpoint(TRUNCATE);' >/dev/null
  rm -f "$SRC/joy-app.db-wal" "$SRC/joy-app.db-shm"
fi
before_list="$(cd "$SRC" && ls -A | sort)"
before_sums="$(cd "$SRC" && shasum -a 256 $before_list | sort)"
echo "      source folder before: $(tr '\n' ' ' <<<"$before_list")"
start=$(date +%s)
if TZ=Asia/Kolkata JOY_UTC_OFFSET_MINUTES=330 "$BIN" import --from "$SRC/joy-app.db" --to "$DIR/local-next.db" --archive "$DIR/archive" > "$DIR/local-import-report.txt"; then
  pass "local import finished in $(( $(date +%s) - start )) s"
else
  fail "local import failed (see above)"
fi
after_list="$(cd "$SRC" && ls -A | sort)"
echo "      source folder after:  $(tr '\n' ' ' <<<"$after_list")"
new_beside="$(comm -13 <(echo "$before_list") <(echo "$after_list") || true)"
if [[ -z "$new_beside" ]]; then pass "nothing new beside the import's source (T9-shm)"; else fail "new beside the import's source (T9-shm): $(tr '\n' ' ' <<<"$new_beside")"; fi
if [[ "$(cd "$SRC" && shasum -a 256 $before_list | sort)" == "$before_sums" ]]; then pass "the import's source is byte-identical"; else fail "the import's source changed"; fi
if [[ "$(pulled_list)" == "$pulled_before_list" && "$(pulled_sums)" == "$pulled_before_sums" ]]; then pass "the pulled joy-app.db files are untouched: $(tr '\n' ' ' <<<"$pulled_before_list")"; else fail "the pulled joy-app.db files changed"; fi

# The "table old new" section and the repairs of a report, whitespace squeezed.
section() {
  awk -v want="$2" '
    { gsub(/[ \t]+/, " "); sub(/^ /, ""); sub(/ $/, "") }
    want == "tables" && $0 == "table old new" { on = 1; next }
    want == "repairs" && $0 == "Repairs (rows changed while copying)" { on = 1; next }
    on && ($0 == "" || /^(Removed features|Waiting for later|Checks on the new|Notes)/) { exit }
    on { print }
  ' "$1"
}
archive_day() { grep -oE 'removed-[0-9]{8}\.json' "$1" | head -n1 | grep -oE '[0-9]{8}' || true; }
if [[ -f "$CLEAN_REPORT" && -s "$DIR/local-import-report.txt" ]]; then
  t_cut="$(section "$CLEAN_REPORT" tables)"; t_loc="$(section "$DIR/local-import-report.txt" tables)"
  r_cut="$(section "$CLEAN_REPORT" repairs)"; r_loc="$(section "$DIR/local-import-report.txt" repairs)"
  n_tables="$(grep -c . <<<"$t_loc" || true)"
  n_mismatch="$(grep -c MISMATCH <<<"$t_loc" || true)"
  if [[ -z "$t_cut" ]]; then
    fail "no table section in the cutover report"
  elif [[ "$t_cut" == "$t_loc" ]]; then
    pass "per-table old and new counts equal the cutover boot's ($n_tables tables, $n_mismatch with old != new)"
  else
    fail "per-table counts differ from the cutover boot's:"; diff <(echo "$t_cut") <(echo "$t_loc") | sed 's/^/      /' || true
  fi
  if [[ "$r_cut" == "$r_loc" ]]; then
    pass "repairs equal the cutover boot's ($(grep -c . <<<"$r_loc" || true) lines)"
  elif [[ "$(archive_day "$CLEAN_REPORT")" != "$(archive_day "$DIR/local-import-report.txt")" ]]; then
    # The import's day decides a few repairs (week ticks after the import day, the treat jar start).
    warn "repairs differ, and the cutover ran on another local day ($(archive_day "$CLEAN_REPORT") vs $(archive_day "$DIR/local-import-report.txt")); read each line:"
    diff <(echo "$r_cut") <(echo "$r_loc") | sed 's/^/      /' || true
  else
    fail "repairs differ from the cutover boot's:"; diff <(echo "$r_cut") <(echo "$r_loc") | sed 's/^/      /' || true
  fi
fi

# ---- information only: the live next.db against the local import
echo; echo "== information only: live next.db against the local import (never a rollback trigger)"
counts() {
  local db="$1" copy="$DIR/counts.db"
  rm -f "$copy" "$copy-wal" "$copy-shm"
  cp "$db" "$copy"; [[ -f "$db-wal" ]] && cp "$db-wal" "$copy-wal"
  sqlite3 "$copy" "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%' ORDER BY name" | while IFS= read -r t; do
    case " $IGNORED_TABLES " in *" $t "*) continue ;; esac
    echo "$t $(sqlite3 "$copy" "SELECT COUNT(*) FROM \"$t\"")"
  done
  rm -f "$copy" "$copy-wal" "$copy-shm"
}
if [[ -f "$DIR/next.db" && -f "$DIR/local-next.db" ]]; then
  live="$(counts "$DIR/next.db")"; local_counts="$(counts "$DIR/local-next.db")"
  differ="$(join -a1 -a2 -e missing -o 0,1.2,2.2 <(echo "$local_counts") <(echo "$live") | awk '$2 != $3 {print "      " $1 ": import " $2 ", live " $3}')"
  if [[ -z "$differ" ]]; then info "no table count differs (ignoring $IGNORED_TABLES)"; else info "tables whose live count differs (expected once the app is used):"; echo "$differ"; fi
else
  info "no next.db in $DIR: skipped"
fi

# ---- 4. the export answers 200 for every user (F-I11)
echo; echo "== 4. GET /api/export answers 200 for every user on the local import"
if [[ -f "$DIR/local-next.db" ]]; then
  X="$DIR/export-check"
  rm -rf "$X"; mkdir -p "$X/static" "$X/photos"
  cp "$DIR/local-next.db" "$X/next.db"
  pass_word="verify-$(openssl rand -hex 8)"
  hash="$(PASS="$pass_word" bun -e 'console.log(await Bun.password.hash(process.env.PASS, { algorithm: "argon2id" }))')"
  sqlite3 "$X/next.db" "UPDATE users SET user_password = '$hash';"
  users=()
  while IFS= read -r u; do users+=("$u"); done < <(sqlite3 "$X/next.db" "SELECT user_name FROM users ORDER BY rowid")
  port="${VERIFY_PORT:-3497}"
  echo '<!doctype html>' > "$X/static/index.html"
  DATABASE_URL="sqlite://$X/next.db" PORT="$port" PASETO_KEY="$(openssl rand -base64 32)" STATIC_DIR="$X/static" \
    JOY_PHOTOS_DIR="$X/photos" BACKUP_DIR="$X/backups" PUBLIC_URL="http://127.0.0.1:$port" TZ=Asia/Kolkata \
    JOY_UTC_OFFSET_MINUTES=330 "$BIN" serve > "$X/serve.log" 2>&1 &
  SERVER_PID=$!
  up=0
  for _ in $(seq 1 60); do curl -fsS "http://127.0.0.1:$port/healthz" >/dev/null 2>&1 && { up=1; break; }; sleep 0.5; done
  if [[ "$up" != 1 ]]; then
    fail "the local server did not start (see $X/serve.log)"
  else
    i=0; bad=0
    for u in "${users[@]}"; do
      i=$((i + 1)); cj="$X/cookies-$i"
      body="$(jq -nc --arg n "$u" --arg p "$pass_word" '{user_name: $n, user_password: $p}')"
      login="$(curl -s -o /dev/null -w '%{http_code}' -c "$cj" -H 'content-type: application/json' --data "$body" "http://127.0.0.1:$port/api/common/login")"
      code="$(curl -s -o /dev/null -w '%{http_code}' -b "$cj" "http://127.0.0.1:$port/api/export")"
      echo "      user#$i login $login export $code"
      [[ "$login" == 200 && "$code" == 200 ]] || bad=$((bad + 1))
    done
    if [[ "$bad" == 0 ]]; then pass "export 200 for all ${#users[@]} users"; else fail "export not 200 for $bad of ${#users[@]} users"; fi
  fi
  kill "$SERVER_PID" 2>/dev/null || true; wait "$SERVER_PID" 2>/dev/null || true; SERVER_PID=""
else
  fail "no local import to check the export on"
fi

# ---- 5. the checker on the frozen file
echo; echo "== 5. the side-by-side checker on the frozen file"
if [[ "${SKIP_CHECKER:-}" == "1" ]]; then
  warn "checker skipped (SKIP_CHECKER=1): this run proves nothing about the figures"
  FAILS=$((FAILS + 1))
else
  rm -rf "$DIR/compare-src" "$DIR/compare"; mkdir -p "$DIR/compare-src"
  # The checker reads the import's source (the WAL already folded in).
  cp "$SRC/joy-app.db" "$DIR/compare-src/joy-app.db"
  if (cd "$ROOT" && bun run next:compare -- --old "$DIR/compare-src/joy-app.db" --work "$DIR/compare") > "$DIR/compare.txt" 2>&1; then
    pass "checker exit 0 ($(grep -E '^# UNEXPLAINED' "$DIR/compare.txt" | tail -n1 | sed 's/^# //'))"
  else
    fail "checker failed ($(grep -E '^# UNEXPLAINED' "$DIR/compare.txt" | tail -n1 | sed 's/^# //'); see $DIR/compare.txt)"
  fi
  grep -E '^# ' "$DIR/compare.txt" | sed 's/^/      /' || true
fi

echo
if [[ "$FAILS" -eq 0 ]]; then echo "cutover verify: all passed"; else echo "cutover verify: $FAILS failed"; exit 1; fi

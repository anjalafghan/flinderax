#!/usr/bin/env bash
# The next image, built and booted the way Fly boots it (`bun run next:image-smoke`). Never deploys.
#
# Builds next/Dockerfile for linux/amd64, then runs it with fly.toml's [env] against a temp folder
# mounted as /data, holding a fresh COPY of local-data/joy.db as joy-app.db (the original is only
# copied, never mounted). Cases:
#   1. cutover boot (JOY_CUTOVER_IMPORT=1, a stale next.db.importing left from a killed import): the
#      import runs, serves /healthz; joy is PID 1 (the entrypoint exec'd the binary), runs as `joy`;
#      the connector answers /mcp; the source is byte-identical with no new -wal/-shm beside it.
#   2. a later boot without the flag serves next.db and does not import again.
#   3. no next.db, only a stale next.db.importing, no flag: refuses within 10 s with the refusal line.
#   4. the flag with an import that fails: exits non-zero, leaves neither next.db nor .importing.
#   5. an import killed mid-way: a boot without the flag then refuses (or, if the import had
#      finished, serves a complete next.db). Never an empty app.
# Prints PASS/FAIL per check and exits non-zero on any FAIL. Stops only the containers it started.
# Env: SMOKE_SKIP_BUILD=1 reuses joy-next:smoke; SMOKE_PORT (default 3399); SMOKE_SOURCE_DB (default
# local-data/joy.db, e.g. the main checkout's copy when run from a worktree).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

IMAGE=joy-next:smoke
PORT="${SMOKE_PORT:-3399}"
SRC="${SMOKE_SOURCE_DB:-local-data/joy.db}"
[[ -f "$SRC" ]] || { echo "no $SRC: run bun run pull-prod first" >&2; exit 1; }
[[ -f next/fly.toml ]] || { echo "no next/fly.toml" >&2; exit 1; }

FAILS=0
pass() { printf 'PASS  %s\n' "$*"; }
fail() { printf 'FAIL  %s\n' "$*"; FAILS=$((FAILS + 1)); }
check() { local what="$1"; shift; if "$@"; then pass "$what"; else fail "$what"; fi; }

if [[ "${SMOKE_SKIP_BUILD:-}" != "1" ]]; then
  echo "--> building $IMAGE (linux/amd64)"
  start=$(date +%s)
  docker buildx build --platform linux/amd64 -t "$IMAGE" --load next/
  echo "--> built in $(( $(date +%s) - start )) s"
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/joy-next-smoke.XXXXXX")"
# Every container started here, one id per line (run_detached runs in a subshell, so not an array).
STARTED="$WORK/containers"
: > "$STARTED"
cleanup() {
  while IFS= read -r c; do docker rm -f "$c" >/dev/null 2>&1 || true; done < "$STARTED"
  rm -rf "$WORK"
}
trap cleanup EXIT

# fly.toml's [env], as `-e KEY=value` arguments: the image is run with exactly what Fly gives it.
ENV_ARGS=()
while IFS= read -r kv; do ENV_ARGS+=(-e "$kv"); done < <(
  awk '/^\[env\]/{on=1; next} /^\[/{on=0} on && /^[A-Z_]+ = '\''/ { k=$1; v=$0; sub(/^[^'\'']*'\''/, "", v); sub(/'\''.*$/, "", v); print k "=" v }' next/fly.toml
)
# The secret the dev copy uses (next/scripts/dev-prod.sh), never a production one.
PASETO_KEY="$(sed -n 's/^export PASETO_KEY="\(.*\)"$/\1/p' next/scripts/dev-prod.sh)"
[[ -n "$PASETO_KEY" ]] || { echo "no PASETO_KEY in next/scripts/dev-prod.sh" >&2; exit 1; }
ENV_ARGS+=(-e "PASETO_KEY=$PASETO_KEY")

# A folder like the volume: a fresh copy of the old database as joy-app.db (F-I13). A non-empty
# -wal beside the source is copied too and checkpointed into the copy, so the copy is complete.
make_volume() {
  local dir="$1"
  mkdir -p "$dir"
  cp "$SRC" "$dir/joy-app.db"
  if [[ -s "$SRC-wal" ]]; then
    cp "$SRC-wal" "$dir/joy-app.db-wal"
    sqlite3 "$dir/joy-app.db" 'PRAGMA wal_checkpoint(TRUNCATE);' >/dev/null
    rm -f "$dir/joy-app.db-wal" "$dir/joy-app.db-shm"
  fi
}

# Starts the image on <dir> (detached) with extra args; prints the container id.
run_detached() {
  local dir="$1"; shift
  local id
  id="$(docker run -d --platform linux/amd64 -p "127.0.0.1:$PORT:3000" -v "$dir:/data" "${ENV_ARGS[@]}" "$@" "$IMAGE")"
  echo "$id" >> "$STARTED"
  echo "$id"
}

running() { [[ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" == "true" ]]; }

# Waits up to <secs> for /healthz to answer 200 while the container runs.
wait_healthy() {
  local id="$1" secs="$2" i
  for ((i = 0; i < secs * 2; i++)); do
    curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && return 0
    running "$id" || return 1
    sleep 0.5
  done
  return 1
}

# Waits up to <secs> for the container to exit; prints its exit code (or "running").
wait_exit() {
  local id="$1" secs="$2" i
  for ((i = 0; i < secs * 2; i++)); do
    running "$id" || { docker inspect -f '{{.State.ExitCode}}' "$id"; return 0; }
    sleep 0.5
  done
  echo running
}

stop() { docker stop -t 10 "$1" >/dev/null 2>&1 || true; }

# SQLite's integrity check of <db>, on a copy (with its -wal, if any): a read-only open of a WAL
# database cannot make the -shm it needs, and the check must not write beside the file it checks.
integrity() {
  local copy="$WORK/integrity.db"
  rm -f "$copy" "$copy-wal" "$copy-shm"
  cp "$1" "$copy"
  if [[ -f "$1-wal" ]]; then cp "$1-wal" "$copy-wal"; fi
  sqlite3 "$copy" 'PRAGMA integrity_check;' 2>&1 || true
  rm -f "$copy" "$copy-wal" "$copy-shm"
}

# ---- 1. the cutover boot
echo; echo "== 1. cutover boot: import once, then serve"
V1="$WORK/volume"
make_volume "$V1"
printf 'left by a killed import' > "$V1/next.db.importing"
before_sum="$(shasum -a 256 "$V1/joy-app.db" | cut -d' ' -f1)"
before_list="$(cd "$V1" && ls -A | sort)"
c1="$(run_detached "$V1" -e JOY_CUTOVER_IMPORT=1)"
check "serves /healthz after the import" wait_healthy "$c1" 120
log1="$(docker logs "$c1" 2>&1)"
check "the import ran and reported its tables" grep -q "^Imported /data/joy-app.db into /data/next.db.importing" <<<"$log1"
tables="$(awk '/^  table +old +new/{on=1; next} on && NF==0 {exit} on {n++} END {print n+0}' <<<"$log1")"
mismatches="$(grep -c 'MISMATCH' <<<"$log1" || true)"
echo "      import report: $tables tables, $mismatches with old != new (counts only)"
pid1="$(docker exec "$c1" cat /proc/1/cmdline 2>/dev/null | tr '\0' ' ' || true)"
# Under emulation on a Mac, Rosetta shows as the interpreter in front: only the tail is compared.
check "PID 1 is the joy binary itself (exec, not a shell function): ${pid1% }" bash -c '[[ "$1" == *"/usr/local/bin/joy serve" && "$1" != *entrypoint* && "$1" != *setpriv* ]]' _ "${pid1% }"
check "joy runs as the joy user" test "$(docker exec "$c1" stat -c %U /proc/1 2>/dev/null || true)" = "joy"
mcp="$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: localhost:3000' -X POST -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' --data '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' "http://127.0.0.1:$PORT/mcp" || true)"
check "the connector (Bun + next/mcp) answers /mcp without a token: 401 (got $mcp)" test "$mcp" = "401"
stop "$c1"
after_sum="$(shasum -a 256 "$V1/joy-app.db" | cut -d' ' -f1)"
check "the source joy-app.db is byte-identical" test "$before_sum" = "$after_sum"
after_list="$(cd "$V1" && ls -A | sort)"
new_beside="$(comm -13 <(echo "$before_list") <(echo "$after_list") | grep -E '^joy-app\.db-(wal|shm|journal)$' || true)"
check "no new -wal/-shm/-journal beside the source (T9-shm)${new_beside:+: $new_beside}" test -z "$new_beside"
check "next.db is there and the .importing file is gone" test -f "$V1/next.db" -a ! -e "$V1/next.db.importing"
check "next.db passes integrity_check" test "$(integrity "$V1/next.db")" = "ok"

# ---- 2. a later boot
echo; echo "== 2. a later boot without the flag serves next.db and does not import"
c2="$(run_detached "$V1")"
check "serves /healthz" wait_healthy "$c2" 60
check "did not import again" bash -c '! docker logs "$1" 2>&1 | grep -q "cutover import"' _ "$c2"
stop "$c2"
check "the source joy-app.db is still byte-identical" test "$(shasum -a 256 "$V1/joy-app.db" | cut -d' ' -f1)" = "$before_sum"

# ---- 3. a stale .importing and no flag
echo; echo "== 3. no next.db (a stale .importing only), no flag: refuses"
rm -f "$V1/next.db" "$V1/next.db-wal" "$V1/next.db-shm"
printf 'left by a killed import' > "$V1/next.db.importing"
c3="$(run_detached "$V1")"
code3="$(wait_exit "$c3" 10)"
check "exits non-zero within 10 s (got $code3)" test "$code3" != "running" -a "$code3" != "0"
check "says it refuses to start an empty app" bash -c 'docker logs "$1" 2>&1 | grep -q "refusing to start an empty app"' _ "$c3"
check "made no next.db" test ! -e "$V1/next.db"

# ---- 4. an import that fails
echo; echo "== 4. the flag, and an import that fails: nothing is left to serve"
V4="$WORK/failing"
mkdir -p "$V4"
head -c 65536 /dev/urandom > "$V4/joy-app.db"
printf 'left by a killed import' > "$V4/next.db.importing"
c4="$(run_detached "$V4" -e JOY_CUTOVER_IMPORT=1)"
code4="$(wait_exit "$c4" 30)"
check "exits non-zero (got $code4)" test "$code4" != "running" -a "$code4" != "0" -a "$code4" != "127"
check "says the import failed" bash -c 'docker logs "$1" 2>&1 | grep -q "cutover import failed"' _ "$c4"
check "left neither next.db nor next.db.importing" test ! -e "$V4/next.db" -a ! -e "$V4/next.db.importing" -a ! -e "$V4/next.db.importing-wal"

# ---- 5. an import killed mid-way
echo; echo "== 5. an import killed mid-way, then a boot without the flag"
V5="$WORK/killed"
make_volume "$V5"
c5="$(run_detached "$V5" -e JOY_CUTOVER_IMPORT=1)"
for ((i = 0; i < 100; i++)); do
  docker logs "$c5" 2>&1 | grep -q "^cutover import: " && break
  sleep 0.1
done
docker kill "$c5" >/dev/null 2>&1 || true
if [[ -e "$V5/next.db" ]]; then
  echo "      (the import finished before the kill)"
  check "the next.db it left is complete" test "$(integrity "$V5/next.db")" = "ok"
  c5b="$(run_detached "$V5")"
  check "a boot without the flag serves it" wait_healthy "$c5b" 60
  stop "$c5b"
else
  echo "      (killed during the import)"
  c5b="$(run_detached "$V5")"
  code5="$(wait_exit "$c5b" 10)"
  check "a boot without the flag refuses (got $code5)" test "$code5" != "running" -a "$code5" != "0"
  check "made no next.db" test ! -e "$V5/next.db"
fi

echo
if [[ "$FAILS" -eq 0 ]]; then echo "image smoke: all passed"; else echo "image smoke: $FAILS failed"; exit 1; fi

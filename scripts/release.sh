#!/usr/bin/env bash
# Ship develop to production in one command (CLAUDE.md "Release order"):
#
#   bun run release                 start the release and follow its log here. Ctrl-C stops
#                                        watching, not the release.
#   bun run release --no-follow     start it and return at once
#   bun run release --wait          for agents and scripts: print nothing while it runs, then one
#                                   short summary (and the log's tail if it failed); exits 0 or 1.
#                                   Run it once in the background and read the summary when it
#                                   exits: no polling of deploy:status needed.
#   bun run release --skip-checks   leave out the gate (only when check.sh --e2e just passed on
#                                        this same commit)
#   RELEASE_DRY_RUN=1 bun run release   everything except the push and the deploy
#   bun run deploy:status                where it is: running / deployed / failed, and when
#   bun run deploy:log                   follow the latest release's log
#
# What it does, in order, all in the background:
#   1. the release folder beside the checkout (../<repo>-release, a worktree), put on local develop's
#      commit, so only committed work ships and your checkout (uncommitted files, branch, running
#      servers) is never touched. It is kept between releases with its build folder: only files that
#      changed are rewritten, so cargo rebuilds only what they touch. (Until 22 Dec 2026 it was deleted
#      each time, and every release compiled all ~300 libraries again.) The first one clones target/.
#   2. packages (bun install --frozen-lockfile; bun's cache makes it seconds)
#   3. the gate: scripts/check.sh --e2e, with the Linux server compiling beside it. Nothing is pushed
#      or deployed unless every check passes.
#   4. push that exact commit to origin/develop (fast-forward only; refuses if GitHub moved on)
#   5. scripts/build-prebuilt.sh, then fly deploy --depot=false from its staging folder
#   6. /healthz answers, and every machine runs the image this deploy made
#   7. after a deploy, scripts/tidy-target.sh cleans the two build folders (yours and the release's) if
#      they are over their size or age limit. Then where the time went is printed.
#
# Logs: logs/deploys/<time>.log; logs/deploys/latest.log and latest.status point at the newest (the
# files deploy:status reads).
set -Eeuo pipefail

# The main checkout, even when run from a worktree, so every release logs to one place.
ROOT="$(dirname "$(git -C "$(dirname "$0")/.." rev-parse --path-format=absolute --git-common-dir)")"
DIR="$ROOT/logs/deploys"
APP="${JOY_FLY_APP:-joy}"
APP_URL="${JOY_APP_URL:-https://joy.fly.dev}"

status_set() { # key=value pairs, rewritten whole so readers never see half a file
  local tmp="$DIR/latest.status.tmp" keys
  keys="$(printf '%s|' "${@%%=*}")"
  { grep -v -E "^(${keys%|})=" "$DIR/latest.status" 2>/dev/null || true; printf '%s\n' "$@"; } > "$tmp"
  mv "$tmp" "$DIR/latest.status"
}
act() { if [[ -n "${RELEASE_DRY_RUN:-}" ]]; then echo "(dry run) would run: $*"; else "$@"; fi; }
STEPS=
step() { echo; echo "==> [$(date '+%H:%M:%S')] $*"; status_set "step=$*"; STEPS="$STEPS$(date +%s) $*"$'\n'; }
took() { # how long each step was, from the times step() kept
  printf '%s%s end\n' "$STEPS" "$(date +%s)" | awk '{t=$1; $1=""; if (n != "") printf "  %4ds %s\n", t-p, n; p=t; n=$0}'
}
stamp() { perl -MPOSIX -ne '$| = 1; print strftime("%H:%M:%S ", localtime), $_'; }
gb() { du -sk "$@" 2>/dev/null | awk '{s+=$1} END {printf "%.1f GB", s/1048576}'; }

# ---------------- background part ----------------
if [[ "${1:-}" == "--run" ]]; then
  SHA="$2" SKIP_CHECKS="${3:-}"
  # Beside the checkout, on the same disk, so the build folders can be cloned rather than copied.
  WT="$(dirname "$ROOT")/$(basename "$ROOT")-release"
  server=
  # A process and everything it started: stopping only the script would leave cargo and rustc running.
  stop_tree() { local c; for c in $(pgrep -P "$1" || true); do stop_tree "$c"; done; kill "$1" 2>/dev/null || true; }
  cleanup() {
    cd "$ROOT"
    # The server build beside the checks, and what it started, when something else failed first.
    if [[ -n "$server" ]] && kill -0 "$server" 2>/dev/null; then stop_tree "$server"; fi
    server=
    rm -rf "$WT/target/deploy-stage"
  }
  fail() {
    echo; echo "==> RESULT FAILED at: $(grep '^step=' "$DIR/latest.status" | cut -d= -f2-)"
    status_set "state=failed" "finished=$(date +%s)"; cleanup; exit 1
  }
  trap fail ERR
  trap 'echo "==> stopped"; status_set "state=failed" "step=stopped" "finished=$(date +%s)"; cleanup; exit 1' INT TERM
  # A sleeping Mac drops the connection to Fly mid-deploy: stay awake until this script exits.
  command -v caffeinate >/dev/null && { caffeinate -is -w $$ & }

  step "release folder at ${SHA:0:8}"
  # Exactly the commit and nothing else, or the folder is made again. Only the build folder and the
  # packages (checked against the lock files below) are carried over from the last release.
  same() { [[ "$(git -C "$WT" rev-parse HEAD)" == "$SHA" && -z "$(git -C "$WT" status --porcelain)" ]]; }
  reuse() {
    [[ -e "$WT/.git" ]] && git -C "$WT" reset -q --hard && git -C "$WT" checkout -q --detach "$SHA" &&
      git -C "$WT" clean -ffdxq -e target -e node_modules && same
  }
  if reuse; then
    echo "kept from the last release ($(gb "$WT/target") of build)"
  else
    git -C "$ROOT" worktree remove --force "$WT" >/dev/null 2>&1 || rm -rf "$WT"
    git -C "$ROOT" worktree prune
    git -C "$ROOT" worktree add --detach "$WT" "$SHA"
    # -c clones on APFS; elsewhere the copy fails and the build simply starts cold.
    if [[ -d "$ROOT/target" ]]; then cp -c -R "$ROOT/target" "$WT/target" 2>/dev/null || rm -rf "${WT:?}/target"; fi
    same
  fi
  rm -rf "$WT/target/deploy-stage" "$WT/target/check-logs"
  cd "$WT"

  step "packages"
  bun install --frozen-lockfile
  bun install --frozen-lockfile --cwd web
  bun install --frozen-lockfile --cwd mcp

  # The Linux server, beside the checks: most of its time is one core linking. Only the server: the web
  # build would replace web/dist under the browser tests. `nice` and a third of the cores, so the tests
  # come first: with all of them a cold build made a 5 s web test time out (22 Dec 2026).
  mkdir -p target
  CARGO_BUILD_JOBS=$(( ($(getconf _NPROCESSORS_ONLN) + 2) / 3 )) nice bash scripts/build-prebuilt.sh --server-only > target/server-build.log 2>&1 &
  server=$!

  if [[ "$SKIP_CHECKS" == "--skip-checks" ]]; then
    echo; echo "(checks skipped: --skip-checks)"
  else
    step "checks: scripts/check.sh --e2e (the server compiles beside them)"
    bash scripts/check.sh --e2e
  fi

  step "push ${SHA:0:8} to origin/develop"
  act git push origin "$SHA:refs/heads/develop"

  step "build on this Mac"
  rc=0; wait "$server" || rc=$?
  server=
  grep -v Compiling target/server-build.log | tail -n 40
  [[ "$rc" == 0 ]]
  bash scripts/build-prebuilt.sh "$WT/target/deploy-stage"

  step "fly deploy"
  (cd "$WT/target/deploy-stage" && act fly deploy --depot=false -a "$APP" 2>&1 | stamp)

  step "health check"
  ok=
  for i in $(seq 1 12); do
    if curl -fsS --max-time 10 "$APP_URL/healthz" >/dev/null; then ok=1; break; fi
    echo "healthz not ready yet ($i/12)"; sleep 5
  done
  [[ -n "$ok" ]] || { echo "healthz never answered"; false; }
  if [[ -z "${RELEASE_DRY_RUN:-}" ]]; then
    rel="$(fly releases -a "$APP" --json | jq -r '.[0] | "\(.Version) \(.Status) \(.ImageRef)"')"
    read -r version rstatus image <<< "$rel"
    tag="${image##*:}"
    echo "Fly release v$version: $rstatus, image $tag"
    [[ "$rstatus" == complete ]] || { echo "the release is $rstatus, not complete"; false; }
    machines="$(fly status -a "$APP" --json | jq -r '.Machines[] | "\(.id) \(.state) \(.image_ref.tag)"')"
    echo "$machines"
    if echo "$machines" | awk -v t="$tag" '$2 != "started" || $3 != t' | grep -q .; then
      echo "a machine is not started on $tag"; false
    fi
    status_set "release=v$version"
  fi

  trap - ERR
  SHIP="$(git rev-parse --short HEAD)"
  cleanup
  if [[ -n "${RELEASE_DRY_RUN:-}" ]]; then
    status_set "state=dry-run" "step=done" "finished=$(date +%s)"
    echo; echo "==> RESULT OK (dry run, nothing pushed or deployed): $SHIP at $(date '+%Y-%m-%d %H:%M:%S')"
  else
    status_set "state=deployed" "step=done" "finished=$(date +%s)"
    echo; echo "==> RESULT OK: deployed $SHIP (Fly v$version) to $APP_URL at $(date '+%Y-%m-%d %H:%M:%S')"
  fi
  echo; echo "Where the time went:"; took
  # After the deploy, never before it: a clean makes the next build a cold one. Its failure doesn't
  # change the release's result.
  echo; bash "$ROOT/scripts/tidy-target.sh" || echo "tidy: failed (the release is fine)"
  # Other worktrees are someone's work: report them, never remove them here.
  others="$(git -C "$ROOT" worktree list --porcelain | awk '/^worktree /{print $2}' | grep -vx -e "$ROOT" -e "$WT" || true)"
  if [[ -n "$others" ]]; then
    echo; echo "Other worktrees (not touched; remove one with git worktree remove <path> once its work is merged):"
    while read -r w; do echo "  $(gb "$w")  $w"; done <<< "$others"
  fi
  exit 0
fi

# ---------------- foreground part: start, then follow ----------------
FOLLOW=1 SKIP= WAIT=
for arg in "$@"; do
  case "$arg" in
    --no-follow) FOLLOW= ;;
    --wait) WAIT=1 FOLLOW= ;;
    --skip-checks) SKIP=--skip-checks ;;
    *) echo "release.sh: unknown argument $arg (--no-follow, --wait, --skip-checks)" >&2; exit 2 ;;
  esac
done

# The end of a release in a few lines: what happened, where it stopped, how long it took, and on a
# failure the log's last lines (the gate prints a failing check's whole log there).
summary() {
  local st="$DIR/latest.status" state step rel started finished
  state="$(grep '^state=' "$st" | cut -d= -f2-)"; step="$(grep '^step=' "$st" | cut -d= -f2-)"
  rel="$(grep '^release=' "$st" | cut -d= -f2- || true)"
  started="$(grep '^started=' "$st" | cut -d= -f2-)"; finished="$(grep '^finished=' "$st" | cut -d= -f2- || date +%s)"
  echo
  echo "==== release summary ===="
  grep -E '^==> RESULT' "$LOG" | tail -n 1 || echo "==> RESULT unknown (no result line in the log)"
  echo "state: $state${rel:+ ($rel)}   commit: ${SHA:0:8}   took: $(( (${finished:-$(date +%s)} - started) / 60 )) min $(( (${finished:-$(date +%s)} - started) % 60 )) s"
  sed -n '/^Where the time went:/,/^$/p' "$LOG"
  echo "log: $LOG"
  if [[ "$state" != deployed && "$state" != dry-run ]]; then
    echo "stopped at: $step"
    echo "---- last 40 lines of the log ----"
    tail -n 40 "$LOG"
  fi
}

mkdir -p "$DIR"
if [[ -f "$DIR/latest.status" ]] && grep -qx 'state=running' "$DIR/latest.status"; then
  pid="$(grep '^pid=' "$DIR/latest.status" | cut -d= -f2)"
  if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
    echo "A release is already running (pid $pid). Watch it with: bun run deploy:log"; exit 1
  fi
fi
for c in fly jq bun cargo-zigbuild zig curl; do
  command -v "$c" >/dev/null || { echo "$c not found (build-prebuilt.sh says how to install the build tools)"; exit 1; }
done
git -C "$ROOT" fetch -q origin develop
# Refuse to ship over work that only exists on GitHub.
if ! git -C "$ROOT" merge-base --is-ancestor origin/develop develop; then
  echo "origin/develop has commits your local develop doesn't. Pull them first (git pull --ff-only on develop)."; exit 1
fi

SHA="$(git -C "$ROOT" rev-parse develop)"
TS="$(date '+%Y-%m-%d_%H-%M-%S')"
LOG="$DIR/$TS.log"
ln -sfn "$TS.log" "$DIR/latest.log"
printf 'state=running\nstep=starting\nstarted=%s\nlog=%s\ncommit=%s\n' "$(date +%s)" "$LOG" "${SHA:0:8}" > "$DIR/latest.status"
{ echo "joy release $TS"; echo "develop: $(git -C "$ROOT" log -1 --format='%h %s' "$SHA")"; } > "$LOG"

RELEASE_DRY_RUN="${RELEASE_DRY_RUN:-}" JOY_APP_URL="$APP_URL" JOY_FLY_APP="$APP" \
  nohup bash "$0" --run "$SHA" "$SKIP" >> "$LOG" 2>&1 < /dev/null &
pid=$!
echo "pid=$pid" >> "$DIR/latest.status"
disown

echo "Releasing develop $(git -C "$ROOT" log -1 --format='%h %s' "$SHA")"
dirty="$(git -C "$ROOT" status --porcelain | wc -l | tr -d ' ')"
[[ "$dirty" == 0 ]] || echo "Note: $dirty uncommitted or untracked files in your checkout are not part of this release."
echo "  status: bun run deploy:status    log: bun run deploy:log    ($LOG)"
if [[ -n "$WAIT" ]]; then
  # The background part is disowned, so it can't be `wait`ed: watch its pid instead.
  while kill -0 "$pid" 2>/dev/null; do sleep 2; done
  sleep 1
  summary
  grep -qE '^state=(deployed|dry-run)$' "$DIR/latest.status"
  exit
fi
[[ -n "$FOLLOW" ]] || exit 0

echo "Following the log (Ctrl-C stops watching; the release carries on)."
echo
tail -n +1 -f "$LOG" &
tailpid=$!
trap 'kill $tailpid 2>/dev/null; echo; echo "Stopped watching. The release carries on: bun run deploy:status"; exit 0' INT
while kill -0 "$pid" 2>/dev/null; do sleep 2; done
sleep 1; kill "$tailpid" 2>/dev/null || true; wait "$tailpid" 2>/dev/null || true
summary
grep -qE '^state=(deployed|dry-run)$' "$DIR/latest.status"

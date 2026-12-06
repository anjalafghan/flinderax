#!/usr/bin/env bash
# Ship develop: checks -> merge develop into master -> push both -> fly deploy -> /healthz.
#
#   bun run release                 start a release in the background and return at once
#   bun run release --skip-checks   same, without the test/lint suite (use when you just ran it;
#                                   it is skipped on its own when GitHub CI passed them on this commit)
#   bun run deploy:status           where the latest release is ("deployed 2 min ago", "failed at checks")
#   bun run deploy:log              follow the latest release's log live
#
# It works in its own temporary git worktree, so it never switches branches or touches uncommitted
# files in your checkout. Commit what you want shipped to develop first; only committed work ships.
# RELEASE_DRY_RUN=1 does everything except push, move master and fly deploy (it prints those instead).
# Logs: logs/deploys/<time>.log, with logs/deploys/latest.log and latest.status pointing at the newest.
set -Eeuo pipefail

# The main checkout, even when run from a worktree, so every release logs to one place.
ROOT="$(dirname "$(git -C "$(dirname "$0")/.." rev-parse --path-format=absolute --git-common-dir)")"
DIR="$ROOT/logs/deploys"
APP_URL="${JOY_APP_URL:-https://joy.fly.dev}"

status_set() { # key=value pairs, rewritten whole so readers never see half a file
  local tmp="$DIR/latest.status.tmp"
  { cat "$DIR/latest.status" 2>/dev/null | grep -v -E "^($(printf '%s|' "${@%%=*}" | sed 's/|$//'))=" || true
    printf '%s\n' "$@"; } > "$tmp"
  mv "$tmp" "$DIR/latest.status"
}
act() { if [[ -n "${RELEASE_DRY_RUN:-}" ]]; then echo "(dry run) would run: $*"; else "$@"; fi; }
step() { echo; echo "==> [$(date '+%H:%M:%S')] $*"; status_set "step=$*"; }

# ---------------- background part ----------------
if [[ "${1:-}" == "--run" ]]; then
  shift
  SKIP_CHECKS="${1:-}"
  WT="$(mktemp -d "${TMPDIR:-/tmp}/joy-release.XXXXXX")"
  # The background server build (started while the checks run): stop it and everything it started.
  killtree() { local c; for c in $(pgrep -P "$1" 2>/dev/null); do killtree "$c"; done; kill "$1" 2>/dev/null || true; }
  stop_build() { if [[ -n "${BUILD_PID:-}" ]]; then killtree "$BUILD_PID"; wait "$BUILD_PID" 2>/dev/null || true; BUILD_PID=; fi; }
  cleanup() { stop_build; git -C "$ROOT" worktree remove --force "$WT" >/dev/null 2>&1 || rm -rf "$WT"; git -C "$ROOT" worktree prune; }
  fail() {
    echo; echo "==> RESULT FAILED at: $(grep '^step=' "$DIR/latest.status" | cut -d= -f2-)"
    status_set "state=failed" "finished=$(date +%s)"; cleanup; exit 1
  }
  trap fail ERR
  trap 'echo "==> stopped"; status_set "state=failed" "step=stopped" "finished=$(date +%s)"; cleanup; exit 1' INT TERM
  # Keep the Mac awake until this script exits: a sleeping Mac drops the connection to the builder and
  # the deploy hangs. -i stops idle sleep; -s also stops system sleep while on power.
  command -v caffeinate >/dev/null && { caffeinate -is -w $$ & }

  step "worktree"
  git -C "$ROOT" worktree add --detach "$WT" develop
  cd "$WT"
  ln -s "$ROOT/node_modules" node_modules
  ln -s "$ROOT/web/node_modules" web/node_modules
  ln -s "$ROOT/mcp/node_modules" mcp/node_modules
  export SQLX_OFFLINE=true CARGO_TARGET_DIR="$ROOT/target"

  # Images are built with local Docker only. Fly's remote builder keeps a 50 GB disk on the account
  # (about $7.50 a month) once it exists, so a release never falls back to it (docs/adr/0001-hosting-cost.md).
  step "docker"
  if ! docker info >/dev/null 2>&1; then
    echo "Docker isn't running. Start Docker Desktop (or OrbStack/colima) and run the release again."
    fail
  fi

  # Fast path: compile on this Mac (deps cached in target/) and ship a copy-only image.
  # Slow path, when cargo-zigbuild isn't installed: local Docker builds the full Dockerfile from source
  # (it cross-compiles natively too, so a couple of minutes, not the half hour it took under emulation).
  # (`cargo zigbuild --version` is rejected by cargo-zigbuild 0.24, so look for the binary itself.)
  FAST=; command -v zig >/dev/null && command -v cargo-zigbuild >/dev/null && FAST=1
  STAGE="$WT/.prebuilt"
  BUILT=

  # Skip the checks when GitHub CI already ran the same ones (jobs rust, web, mcp, e2e) green on this commit.
  if [[ "$SKIP_CHECKS" != "--skip-checks" ]] && command -v gh >/dev/null; then
    DEV_SHA="$(git rev-parse develop)"
    RUN_ID="$(gh run list --workflow ci.yml --commit "$DEV_SHA" --limit 1 --json databaseId -q '.[0].databaseId' 2>/dev/null || true)"
    if [[ -n "$RUN_ID" ]]; then
      GREEN="$(gh run view "$RUN_ID" --json jobs -q '[.jobs[] | select((.name == "rust" or .name == "web" or .name == "mcp" or .name == "e2e") and .conclusion == "success")] | length' 2>/dev/null || true)"
      if [[ "$GREEN" == 4 ]]; then
        echo "CI already passed the checks (rust, web, mcp, e2e) on ${DEV_SHA:0:7}: run $RUN_ID"
        SKIP_CHECKS=--skip-checks
      fi
    fi
  fi

  if [[ "$SKIP_CHECKS" != "--skip-checks" ]]; then
    # The server build doesn't need the checks' answer: run it alongside them, deploy only if both pass.
    # Each uses its own folders under target/ (debug vs x86_64-.../deploy), so they don't wait on each other.
    if [[ -n "$FAST" ]]; then
      step "build on this Mac (in the background, while the checks run)"
      BUILT="$(git rev-parse HEAD)"
      bash "$ROOT/scripts/build-prebuilt.sh" "$STAGE" > "$WT/.build.log" 2>&1 &
      BUILD_PID=$!
    fi
    step "checks: cargo test";   cargo test --all-targets
    step "checks: clippy";       cargo clippy --all-targets -- -D warnings
    step "checks: typecheck";    bun run typecheck
    step "checks: lint";         bun run --cwd web lint
    step "checks: web tests";    bun run --cwd web test
    step "checks: mcp tests";    bun run --cwd mcp test
    step "checks: browser tests"; bun run e2e
  else
    echo "(checks skipped)"
  fi

  step "merge develop into master"
  git checkout --detach master
  if git merge-base --is-ancestor develop HEAD; then
    echo "master already has develop; nothing to merge"
  else
    git merge --no-ff develop -m "Merge develop: $(git log -1 --format=%s develop)"
  fi
  SHIP="$(git rev-parse --short HEAD)"
  status_set "commit=$SHIP"

  step "push develop and master"
  act git push origin develop "HEAD:refs/heads/master"
  # Move the local master branch too, unless a checkout is sitting on it (then: git pull there).
  if git -C "$ROOT" worktree list --porcelain | grep -qx 'branch refs/heads/master'; then
    echo "note: master is checked out in a worktree; run 'git pull --ff-only' there to catch up"
  else
    act git -C "$ROOT" branch -f master HEAD
  fi

  if [[ -n "$FAST" ]]; then
    if [[ -n "${BUILD_PID:-}" ]]; then
      step "build on this Mac (waiting for the background build)"
      rc=0; wait "$BUILD_PID" || rc=$?
      BUILD_PID=
      cat "$WT/.build.log"
      [[ "$rc" == 0 ]] || { echo "background build failed (exit $rc)"; false; }
    fi
    # The build ran from develop before the merge; if the merge changed any file, build what ships.
    if [[ -z "$BUILT" ]] || ! git diff --quiet "$BUILT" HEAD; then
      step "build on this Mac"
      bash "$ROOT/scripts/build-prebuilt.sh" "$STAGE"
    fi
    step "fly deploy (prebuilt, --local-only)"
    (cd "$STAGE" && act fly deploy --depot=false --local-only --dns-checks=false)
  else
    echo "note: cargo-zigbuild not found, so local Docker compiles from source (slow)."
    echo "      For fast deploys: brew install zig && cargo install cargo-zigbuild --locked"
    step "fly deploy (--local-only)"
    act fly deploy --depot=false --local-only --dns-checks=false
  fi

  step "health check"
  for i in $(seq 1 12); do
    if curl -fsS --max-time 10 "$APP_URL/healthz" >/dev/null; then ok=1; break; fi
    echo "healthz not ready yet ($i/12)"; sleep 5
  done
  [[ "${ok:-}" == 1 ]] || { echo "healthz never answered"; false; }

  trap - ERR
  cleanup
  if [[ -n "${RELEASE_DRY_RUN:-}" ]]; then
    status_set "state=dry-run" "step=done" "finished=$(date +%s)"
    echo; echo "==> RESULT OK (dry run, nothing pushed or deployed): $SHIP at $(date '+%Y-%m-%d %H:%M:%S')"
  else
    status_set "state=deployed" "step=done" "finished=$(date +%s)"
    echo; echo "==> RESULT OK: deployed $SHIP to $APP_URL at $(date '+%Y-%m-%d %H:%M:%S')"
    # After the deploy, never before it: a clean makes the next build a cold one. Its failure
    # doesn't touch the release's result.
    echo; bash "$ROOT/scripts/tidy-target.sh" || echo "tidy: failed (the deploy is fine)"
  fi
  exit 0
fi

# ---------------- foreground part: start and return ----------------
mkdir -p "$DIR"
if [[ -f "$DIR/latest.status" ]] && grep -qx 'state=running' "$DIR/latest.status"; then
  pid="$(grep '^pid=' "$DIR/latest.status" | cut -d= -f2)"
  if kill -0 "$pid" 2>/dev/null; then
    echo "A release is already running (pid $pid). Watch it with: bun run deploy:log"; exit 1
  fi
fi
command -v fly >/dev/null || { echo "fly CLI not found"; exit 1; }
git -C "$ROOT" fetch -q origin
# Refuse to ship over work that only exists on GitHub.
for b in develop master; do
  if ! git -C "$ROOT" merge-base --is-ancestor "origin/$b" "$b"; then
    echo "origin/$b has commits your local $b doesn't. Pull them first (git fetch; merge into $b)."; exit 1
  fi
done

TS="$(date '+%Y-%m-%d_%H-%M-%S')"
LOG="$DIR/$TS.log"
ln -sfn "$TS.log" "$DIR/latest.log"
printf 'state=running\nstep=starting\nstarted=%s\nlog=%s\ndevelop=%s\n' \
  "$(date +%s)" "$LOG" "$(git -C "$ROOT" rev-parse --short develop)" > "$DIR/latest.status"
{ echo "joy release $TS"; echo "develop: $(git -C "$ROOT" log -1 --format='%h %s' develop)"; } > "$LOG"

RELEASE_DRY_RUN="${RELEASE_DRY_RUN:-}" JOY_APP_URL="$APP_URL" nohup bash "$0" --run "${1:-}" >> "$LOG" 2>&1 < /dev/null &
echo "pid=$!" >> "$DIR/latest.status"
disown
echo "Release started in the background (develop $(git -C "$ROOT" rev-parse --short develop))."
echo "  status: bun run deploy:status"
echo "  live:   bun run deploy:log"

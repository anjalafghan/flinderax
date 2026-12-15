#!/usr/bin/env bash
# Runbook step 2.4 (next/CUTOVER.md): switch the repository's release tooling to next/. Run it once, in
# the main checkout on develop, right after the cutover merge and before any deploy (final review I-1:
# until then `bun run release` or a root `fly deploy` would put the old app back over next), and only
# after the owner's final yes. It edits files and stages them; it does not commit, push or deploy.
#
#   bash next/scripts/cutover-tooling.sh
#
# What it does (D18, preflight F-I9, F-I10, M11):
#   - git mv fly.toml fly.old-app.toml, with a "rollback only" header and a 30 s kill_timeout (so a
#     later stop of the old app, at a second cutover, checkpoints its WAL);
#   - scripts/release.sh refuses to run ("joy now deploys from next/: bun run next:deploy");
#   - CLAUDE.md: a "production runs next/" note at the top, every token *write* is audited (M11),
#     "Testing on real data" names the pulled next database, and "Release order" is next's.
# Refuses (exit 1, nothing changed) when any expected text is missing, or the switch is already done.
set -euo pipefail
ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"
[[ -f fly.toml && ! -e fly.old-app.toml ]] || { echo "fly.toml is gone or fly.old-app.toml exists: already switched?" >&2; exit 1; }
[[ -f next/fly.toml ]] || { echo "next/fly.toml is missing: is the rebuild merged?" >&2; exit 1; }

python3 - <<'PY'
import pathlib, sys

def edit(path, pairs):
    p = pathlib.Path(path)
    s = p.read_text()
    for old, new in pairs:
        if s.count(old) != 1:
            sys.exit(f"{path}: expected text not found exactly once: {old[:70]!r}")
        s = s.replace(old, new)
    return p, s

edits = []

edits.append(edit("fly.toml", [
    ("# fly.toml for joy: the one production app,",
     "# THE OLD APP, FOR ROLLBACK ONLY. Production runs next/ (next/fly.toml, `bun run next:deploy`) since\n"
     "# the money-first cutover. This file is used only by the rollback in next/CUTOVER.md:\n"
     "#   fly deploy --depot=false -c fly.old-app.toml --image \"$(cat logs/cutover/rollback.txt)\"\n"
     "# Never deploy it by habit, and never add JOY_CUTOVER_IMPORT here.\n"
     "#\n"
     "# fly.toml for joy: the one production app,"),
    ("app = 'joy'\nprimary_region = 'sin'\n",
     "app = 'joy'\nprimary_region = 'sin'\n"
     "# A stop sends SIGTERM and waits this long, so the pool closes and checkpoints the WAL (Fly's\n"
     "# default is 5 s).\n"
     "kill_signal = 'SIGTERM'\nkill_timeout = '30s'\n"),
]))

edits.append(edit("scripts/release.sh", [
    ("#!/usr/bin/env bash\n",
     "#!/usr/bin/env bash\n"
     "# Retired at the money-first cutover: this shipped the old app from the repository root. joy now\n"
     "# deploys from next/ (CLAUDE.md \"Release order\"); the old app is redeployed only by the rollback\n"
     "# in next/CUTOVER.md.\n"
     "echo \"joy now deploys from next/: bun run next:deploy\" >&2\n"
     "exit 1\n"),
]))

edits.append(edit("CLAUDE.md", [
    ("# joy: guide for agents and new contributors\n\n",
     "# joy: guide for agents and new contributors\n\n"
     "> **Production runs `next/`** since the money-first cutover (`next/CUTOVER.md`). `/src`, `/web`, `/mcp`, "
     "`fly.old-app.toml` and `scripts/release.sh` are the old app, kept unchanged for the rollback only until "
     "the 30-day rollback window ends; then they are deleted and `next/` moves to the root. next's rules are "
     "in `next/` (`STAGE*_NOTES.md`, `CUTOVER.md`) and `docs/superpowers/rulings/`.\n\n"),
    ("used by the MCP): every use is a row in the audit log.",
     "used by the MCP): every write, and every write refused, is a row in the audit log (by route template); "
     "reads only update `last_used_at`."),
    ("`bun run pull-prod` copies production (database and photos) into `local-data/` (git-ignored).",
     "`bun run pull-prod` copies production (database and photos) into `local-data/` (git-ignored). "
     "Since the cutover it pulls `/data/next.db` into `local-data/prod-next.db` (`bun run next:dev -- --pulled` "
     "serves a fresh copy of it at http://localhost:3300); `--old` still pulls the old app's frozen "
     "`/data/joy-app.db` into `local-data/joy.db`."),
    ("Commit to `develop`, push `develop`, then deploy from it: `fly deploy --depot=false`. `master` is not part of releases for now (it is left as it is) (Fly app `joy`, https://joy.fly.dev). CI runs on push; the deploy workflow only runs after green CI and needs the `FLY_API_TOKEN` secret. `/healthz` runs `SELECT 1` and is the Fly health check.",
     "Commit to `develop`, run `bash next/scripts/check.sh && bun run next:e2e`, push `develop`, then deploy next from it: "
     "`bun run next:deploy` (`cd next && fly deploy --depot=false`; config `next/fly.toml`, Fly app `joy`, https://joy.fly.dev). "
     "Never add `-e JOY_CUTOVER_IMPORT=1`: that was the cutover's one-time import. `master` is not part of releases. "
     "CI runs on push. `/healthz` runs `SELECT 1` and is the Fly health check. next's migrations are applied in "
     "production now, so they are immutable like the old app's: add a new one. Rollback, and a second cutover after "
     "one, follow `next/CUTOVER.md` only."),
    ("One command does all of it in the background: commit to `develop`, then `bun run release`",
     "The old app's release script below is retired (`bun run release` refuses); kept for the record. It was: "
     "commit to `develop`, then `bun run release`"),
]))

for p, s in edits:
    p.write_text(s)
print("edited: fly.toml, scripts/release.sh, CLAUDE.md")
PY

git mv fly.toml fly.old-app.toml
git add fly.old-app.toml scripts/release.sh CLAUDE.md
echo "staged. Check with: git diff --cached --stat; bash scripts/release.sh (must refuse)"

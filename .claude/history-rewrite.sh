#!/usr/bin/env bash
# Remove flinderax.db and .env from every branch and tag of the public GitHub repo (finding X1).
# Local only, not in git.
#
#   bash .claude/history-rewrite.sh         dry run: rewrites a fresh mirror and shows what it would push
#   bash .claude/history-rewrite.sh --go    the same, then force-pushes every branch and tag
#
# What was exposed (checked 6 Dec 2026):
#   - flinderax.db (19 versions): 2 users rows with password hashes, cards, card events, deferred payments.
#   - .env (2 versions): a PASETO_KEY and a SECRET_KEY. Neither matches production's PASETO_KEY or
#     SESSION_SECRET (compared by SHA-256), so no production key needs rotating for this.
#
# Before --go:
#   1. Change both joy passwords (and anywhere else either password was reused). Treat the hashes as leaked.
#   2. Commit or stash local work: afterwards your checkout's develop and master are rewritten too.
# After --go, in your checkout (keeps untracked files; stash tracked changes first):
#   git stash && git fetch origin && git checkout develop && git reset --hard origin/develop \
#     && git branch -f master origin/master && git stash pop
# Then ask GitHub Support to purge cached views and the read-only refs/pull/* refs, which still hold
# the old commits (https://support.github.com, "Remove sensitive data"). Give them the repo and the
# file paths flinderax.db and .env. Until they do, those commits stay reachable by their SHAs.
set -euo pipefail

REPO="https://github.com/anjalafghan/flinderax.git"
WORK="$(mktemp -d -t joy-history)"
GO="${1:-}"
command -v git-filter-repo >/dev/null || { echo "Install git-filter-repo first (pip install git-filter-repo)."; exit 1; }

echo "==> Mirror clone into $WORK"
git clone --quiet --mirror "$REPO" "$WORK/repo.git"
cd "$WORK/repo.git"
before=$(git rev-list --all --objects | grep -cE ' (flinderax\.db|\.env)$' || true)
echo "    copies of the two files in history: $before"

echo "==> Rewrite"
git filter-repo --quiet --force --invert-paths --path flinderax.db --path .env
after=$(git rev-list --all --objects | grep -cE ' (flinderax\.db|\.env)$' || true)
[[ "$after" == 0 ]] || { echo "Still $after copies after the rewrite; stopping."; exit 1; }
echo "    copies left: 0"

# filter-repo drops the remote; refs/pull/* are GitHub's and cannot be pushed, so only branches and tags go.
git remote add origin "$REPO"
REFS=('refs/heads/*:refs/heads/*' 'refs/tags/*:refs/tags/*')
echo "==> Branches that would change:"
git push --dry-run --force --porcelain origin "${REFS[@]}" 2>/dev/null | grep -E '^\+' | awk '{print "    " $2}' | sed 's#:refs/heads/# -> #' || true

if [[ "$GO" != "--go" ]]; then
  echo
  echo "Dry run only. Nothing was pushed. Run again with --go to force-push."
  exit 0
fi

read -r -p "Force-push every branch and tag of $REPO? Type 'rewrite' to go on: " answer
[[ "$answer" == "rewrite" ]] || { echo "Stopped. Nothing pushed."; exit 1; }
git push --force origin "${REFS[@]}"
echo
echo "Done. Now update your checkout (see the top of this file) and contact GitHub Support."

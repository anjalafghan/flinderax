#!/usr/bin/env bash
# Record the rollback point before the cutover (runbook step R in next/CUTOVER.md). Read-only on Fly:
# it lists machines, releases and volumes, and changes nothing.
#
#   bash next/scripts/cutover-rollback-point.sh            # from the main checkout, before the merge
#
# Writes, under logs/cutover/ (git-ignored):
#   rollback.txt         the running image reference, one line, nothing else (preflight F-I2), so
#                        `fly deploy --image "$(cat logs/cutover/rollback.txt)"` works as it is
#   rollback-commit.txt  the commit develop is at now: the old app's source, to rebuild it if the
#                        image is ever gone from Fly's registry
#   machines.txt         id, state and volume of each machine (no secrets)
#   volumes.txt          id, name and attached machine of each volume
# Refuses (exit 1) unless there is exactly one machine, it mounts joy_data, and the image reference
# from the machine agrees with the newest release's.
set -euo pipefail
APP="${FLY_APP:-joy}"
ROOT="$(git rev-parse --show-toplevel)"
OUT="$ROOT/logs/cutover"
mkdir -p "$OUT"
command -v jq >/dev/null || { echo "needs jq" >&2; exit 1; }
fly auth whoami >/dev/null 2>&1 || { echo "flyctl is not signed in: run 'fly auth login' first" >&2; exit 1; }

machines="$(fly machines list -a "$APP" --json)"
n="$(jq 'length' <<<"$machines")"
jq -r '.[] | "\(.id)  \(.state)  volume=\([.config.mounts[]? | .volume // .name] | join(","))  region=\(.region)"' <<<"$machines" | tee "$OUT/machines.txt"
[[ "$n" == "1" ]] || { echo "expected exactly one machine on $APP, found $n: stop and sort that out first" >&2; exit 1; }

volumes="$(fly volumes list -a "$APP" --json)"
jq -r '.[] | "\(.id)  \(.name)  attached=\(.attached_machine_id // "none")  \(.size_gb) GB  \(.region)"' <<<"$volumes" | tee "$OUT/volumes.txt"
vol="$(jq -r '[.[] | select(.name == "joy_data")] | if length == 1 then .[0].id else "" end' <<<"$volumes")"
[[ -n "$vol" ]] || { echo "expected exactly one volume named joy_data" >&2; exit 1; }
machine="$(jq -r '.[0].id' <<<"$machines")"
attached="$(jq -r --arg v "$vol" '.[] | select(.id == $v) | .attached_machine_id // ""' <<<"$volumes")"
[[ "$attached" == "$machine" ]] || { echo "joy_data ($vol) is not attached to the one machine ($machine)" >&2; exit 1; }

# The image the machine runs, and the image of the newest release: they must name the same thing.
from_machine="$(jq -r '.[0].config.image // empty' <<<"$machines")"
from_release="$(fly releases -a "$APP" --image --json 2>/dev/null | jq -r '.[0] | (.ImageRef // .imageRef // .image_ref // .Image // empty)' || true)"
echo "image on the machine:     ${from_machine:-(none)}"
echo "image of the newest release: ${from_release:-(not shown)}"
[[ -n "$from_machine" ]] || { echo "could not read the machine's image reference" >&2; exit 1; }
case "$from_machine" in
  registry.fly.io/"$APP"[:@]*) ;;
  *) echo "the machine's image ($from_machine) is not a registry.fly.io/$APP image" >&2; exit 1 ;;
esac
if [[ -n "$from_release" && "$from_release" != "$from_machine" && "$from_release" != */"$from_machine" && "$from_machine" != */"$from_release" ]]; then
  echo "the machine and the newest release name different images: decide which is live before going on" >&2
  exit 1
fi

printf '%s\n' "$from_machine" > "$OUT/rollback.txt"
git -C "$ROOT" rev-parse develop > "$OUT/rollback-commit.txt"
echo
echo "rollback image  -> logs/cutover/rollback.txt:        $(cat "$OUT/rollback.txt")"
echo "rollback source -> logs/cutover/rollback-commit.txt: $(cat "$OUT/rollback-commit.txt")"
echo "volume joy_data: $vol (attached to $machine)"

#!/usr/bin/env bash
# Every frame of the pieces named, one after another (they share the one graphics chip): bash full.sh <piece>...
set -euo pipefail; cd "$(dirname "$0")"
B="${BLENDER:-/Applications/Blender.app/Contents/MacOS/Blender}"
for p in "$@"; do
  [[ -n "${ONLY:-}" ]] || rm -rf "out/$p/full" # ONLY=m or ONLY=t: just the moment or the turn again
  "$B" -b -P render.py --python-exit-code 1 -- "$p" full "${PX:-640}" "${SAMPLES:-72}" > "out/$p.full.log" 2>&1 || { rg -A12 'Traceback|Error' "out/$p.full.log"; exit 1; }
  echo "$p: $(ls "out/$p/full" | wc -l | tr -d ' ') frames"
done

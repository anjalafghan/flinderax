#!/usr/bin/env bash
# Four quick pictures of a piece on one sheet: bash look.sh <piece> [px] [samples]  →  out/<piece>.jpg
set -euo pipefail; cd "$(dirname "$0")"
B="${BLENDER:-/Applications/Blender.app/Contents/MacOS/Blender}"
"$B" -b -P render.py --python-exit-code 1 -- "$1" look "${2:-560}" "${3:-40}" > "out/$1.log" 2>&1 || { rg -A12 'Traceback|Error' "out/$1.log"; exit 1; }
magick montage "out/$1/look/"*.png -background '#e9e2d6' -geometry +4+4 -tile 2x "out/$1.jpg"

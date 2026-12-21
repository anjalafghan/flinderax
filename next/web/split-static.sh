#!/bin/sh
# Moves the web build's rarely-changing files (drawings, fonts, the PDF worker, icons) out of <dist>
# into <static dir> and pins their times, so the image puts them in their own layer and that layer has
# the same bytes from one release to the next: Fly's registry then skips it instead of re-uploading ~7 MB.
# The runtime copies both folders into /app/dist. Used by Dockerfile and scripts/build-prebuilt.sh.
#   sh web/split-static.sh <dist> <static dir>
set -eu
DIST="$1"
OUT="$2"
rm -rf "$OUT"
mkdir -p "$OUT"
for f in keepsakes fonts joy-fonts pdf-worker.mjs og-image.png apple-touch-icon.png badge-96.png icon-192.png icon-512.png; do
  if [ -e "$DIST/$f" ]; then mv "$DIST/$f" "$OUT/$f"; fi
done
# A fixed time (works with GNU and BSD touch): a rebuild with the same files gives the same layer.
find "$OUT" -exec touch -h -t 200001010000 {} +

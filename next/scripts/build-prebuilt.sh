#!/usr/bin/env bash
# Builds what next/Dockerfile.prebuilt ships, natively on this Mac, into a staging folder, ready for
# `fly deploy` there:   bash next/scripts/build-prebuilt.sh [staging dir]
# Cross-compiles the server for x86_64 Linux (Fly's machines) with cargo-zigbuild into next/target,
# so dependencies stay compiled between releases (the Docker build compiled them all every time, ~20
# min); builds the web app with bun; copies both, the connector's source, the entrypoint, the
# Dockerfile and fly.toml into the folder.
# Needs once: brew install zig && cargo install cargo-zigbuild --locked && rustup target add x86_64-unknown-linux-gnu
set -Eeuo pipefail
NEXT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$NEXT/target/deploy-stage}"
TARGET=x86_64-unknown-linux-gnu
cd "$NEXT"

command -v zig >/dev/null && command -v cargo-zigbuild >/dev/null || {
  echo "cargo-zigbuild or zig missing: brew install zig && cargo install cargo-zigbuild --locked" >&2; exit 1; }
rustup target list --installed | grep -qx "$TARGET" || {
  echo "rustup target add $TARGET" >&2; exit 1; }

start=$(date +%s)
echo "--> web build"
( cd web && bun install --frozen-lockfile >/dev/null && bun run build )

echo "--> server build ($TARGET, release profile: fat LTO)"
# The repo root's .cargo/config.toml sets LIBSQLITE3_FLAGS, as next/Dockerfile does.
SQLX_OFFLINE=true cargo zigbuild --release --bin joy --target "$TARGET"

rm -rf "$OUT"
mkdir -p "$OUT/mcp"
cp -R web/dist "$OUT/dist"
# Rarely-changing files in their own image layer (web/split-static.sh says why).
sh web/split-static.sh "$OUT/dist" "$OUT/dist-static"
cp "target/$TARGET/release/joy" "$OUT/joy"
# The connector, bundled into one file (pure JavaScript: the same on any platform), so the image
# carries no node_modules.
( cd mcp && bun install --frozen-lockfile >/dev/null && bun build src/http.ts --target=bun --minify-syntax --minify-whitespace --outfile "$OUT/mcp/http.js" )
cp Dockerfile.prebuilt "$OUT/Dockerfile"
cp docker-entrypoint.sh "$OUT/docker-entrypoint.sh"
cp fly.toml "$OUT/fly.toml"
echo "--> staged in $OUT ($(du -sh "$OUT/joy" | cut -f1) binary, $(( $(date +%s) - start )) s)"

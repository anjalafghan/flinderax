#!/usr/bin/env bash
# Builds what Dockerfile.prebuilt ships, natively on this Mac, into a staging folder, ready for
# `fly deploy` there:   bash scripts/build-prebuilt.sh [staging dir]
# Cross-compiles the server for x86_64 Linux (Fly's machines) with cargo-zigbuild into target/,
# so dependencies stay compiled between releases (the Docker build compiled them all every time, ~20
# min); builds the web app with bun; copies both, the connector's source, the entrypoint, the
# Dockerfile and fly.toml into the folder.
# Needs once: brew install zig && cargo install cargo-zigbuild --locked && rustup target add x86_64-unknown-linux-gnu
set -Eeuo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# --server-only compiles the server and stops (release.sh runs that beside the checks).
SERVER_ONLY=; [[ "${1:-}" == "--server-only" ]] && { SERVER_ONLY=1; shift; }
OUT="${1:-$ROOT/target/deploy-stage}"
TARGET=x86_64-unknown-linux-gnu
cd "$ROOT"

command -v zig >/dev/null && command -v cargo-zigbuild >/dev/null || {
  echo "cargo-zigbuild or zig missing: brew install zig && cargo install cargo-zigbuild --locked" >&2; exit 1; }
rustup target list --installed | grep -qx "$TARGET" || {
  echo "rustup target add $TARGET" >&2; exit 1; }

start=$(date +%s)
[[ -n "$SERVER_ONLY" ]] || echo "--> web build"
[[ -n "$SERVER_ONLY" ]] || ( cd web && bun install --frozen-lockfile >/dev/null && bun run build )

echo "--> server build ($TARGET, release profile: thin LTO)"
# The repo root's .cargo/config.toml sets LIBSQLITE3_FLAGS, as Dockerfile does.
SQLX_OFFLINE=true cargo zigbuild --release --bin joy --target "$TARGET"
[[ -z "$SERVER_ONLY" ]] || { echo "--> server built ($(( $(date +%s) - start )) s)"; exit 0; }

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

# The next image: one Rust binary serving the API and the built web app, plus the Claude connector
# (next/mcp) under Bun. The build context is next/ (`cd next && fly deploy --depot=false`).
#
# Fly runs linux/amd64. Every build stage runs on the machine doing the build ($BUILDPLATFORM) and
# cross-compiles for the target, so on an Apple-silicon Mac nothing heavy runs under emulation.
# Only the runtime stage and the small `bun` stage (which provides the amd64 bun binary) are the
# target platform.

# The web app, built with Bun. Its output is the same on any platform.
# Pinned so a rebuild is the same build; bump on purpose (bun matches the local bun.lock writer).
FROM --platform=$BUILDPLATFORM oven/bun:1.4.5 AS frontend
WORKDIR /app/web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web/ ./
RUN bun run build && sh split-static.sh dist dist-static

# The Claude connector (mcp/src/http.ts): joy runs it under Bun on loopback and forwards /mcp to it.
# Bundled into one file, so the image carries no node_modules (26 MB -> 0.4 MB). Same on any platform.
FROM --platform=$BUILDPLATFORM oven/bun:1.4.5 AS mcp
WORKDIR /app/mcp
COPY mcp/package.json mcp/bun.lock ./
RUN bun install --frozen-lockfile
COPY mcp/src ./src
RUN bun build src/http.ts --target=bun --minify-syntax --minify-whitespace --outfile http.js

# The bun binary that runs it: target platform on purpose, so it is the one that runs on Fly.
FROM oven/bun:1.4.5 AS bun

# The Rust server. Rust matches the local toolchain; bookworm matches the runtime image below.
FROM --platform=$BUILDPLATFORM lukemathwalker/cargo-chef:0.1.78-rust-1.99.1-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# The cross-compiler: zig as the linker, through cargo-zigbuild.
FROM chef AS builder
ARG BUILDARCH
ARG TARGETARCH
# The URLs and hashes below are for this version: bump them together (same pins as the root Dockerfile).
ARG ZIG_VERSION=0.17.1
ARG CARGO_ZIGBUILD_VERSION=0.24.1
# Zig comes from its PyPI wheel (served by a fast CDN), pinned by hash.
RUN set -eu; \
    case "$BUILDARCH" in \
      arm64) url=https://files.pythonhosted.org/packages/91/72/bb7c4f098ba3e535fa2ebefd9f26327ba63fb0672562959255cb5dd37aff/ziglang-$ZIG_VERSION-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64.whl; \
             sum=b7c5f02fccd40f89b999ee16a1f5ddced56e6182370f8affe494bcf8a28cf07e ;; \
      amd64) url=https://files.pythonhosted.org/packages/59/e3/2a34676370a11c36b7cd04ffb2439c1089c0530cf4b01408c77cf7f8d9c3/ziglang-$ZIG_VERSION-py3-none-manylinux_2_12_x86_64.manylinux2010_x86_64.musllinux_1_1_x86_64.whl; \
             sum=ea6cc5d87b033cf0aedfbc8f9549a908cae6c50ac31f1698188fa48a74524b54 ;; \
      *) echo "no zig for build arch $BUILDARCH"; exit 1 ;; \
    esac; \
    curl -fsSL -o /tmp/zig.whl "$url"; \
    echo "$sum  /tmp/zig.whl" | sha256sum -c -; \
    python3 -m zipfile -e /tmp/zig.whl /opt/ && rm /tmp/zig.whl; \
    chmod +x /opt/ziglang/zig && ln -s /opt/ziglang/zig /usr/local/bin/zig && zig version
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo install cargo-zigbuild --version "$CARGO_ZIGBUILD_VERSION" --locked
RUN case "$TARGETARCH" in \
      amd64) echo x86_64-unknown-linux-gnu ;; \
      arm64) echo aarch64-unknown-linux-gnu ;; \
      *) echo "unsupported target arch $TARGETARCH" >&2; exit 1 ;; \
    esac > /rust-target \
    && rustup target add "$(cat /rust-target)"

# The SQLite build flag the repo root's .cargo/config.toml gives local builds (next/ has no
# .cargo/ of its own, and the build context is next/), set here before `cook` so the cached
# dependency layer matches.
ENV LIBSQLITE3_FLAGS=-DSQLITE_DEFAULT_MEMSTATUS=0
COPY --from=planner /app/recipe.json recipe.json
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/root/.cache \
    cargo chef cook --release --zigbuild --target "$(cat /rust-target)" --recipe-path recipe.json

COPY . .
# Compile-time SQL checks use the committed .sqlx data.
ENV SQLX_OFFLINE=true
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/root/.cache \
    cargo zigbuild --release --bin joy --target "$(cat /rust-target)" \
    && cp "target/$(cat /rust-target)/release/joy" /app/joy

# Final image. Layers go from least to most often changed, so a release only pushes the last ones.
FROM debian:bookworm-20261104-slim AS runtime
WORKDIR /app
# tzdata: TZ=Asia/Kolkata decides local dates. ca-certificates: HTTPS to the weather API (rustls).
RUN apt-get update \
    && apt-get install -y --no-install-recommends tzdata ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /home/joy --shell /usr/sbin/nologin joy \
    && mkdir -p /data && chown joy:joy /data
ENV JOY_MCP_ENTRY=/app/mcp/http.js
ENV JOY_MCP_BUN=/usr/local/bin/bun
ENV STATIC_DIR=/app/dist
ENV TZ=Asia/Kolkata
EXPOSE 3000
# Starts as root to fix /data ownership, then runs joy (and its Bun child) as the joy user.
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
COPY --from=mcp /app/mcp/http.js ./mcp/http.js
COPY --from=frontend /app/web/dist-static ./dist
COPY --from=frontend /app/web/dist ./dist
COPY --from=builder /app/joy /usr/local/bin/joy

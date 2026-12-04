# One image, one server: the Rust binary serves the API and the built web app.

# Stage 1: build the web app with Bun
# Pinned so a rebuild is the same build; bump on purpose (bun matches the local bun.lock writer).
FROM oven/bun:1.4.1 AS frontend
WORKDIR /app
COPY package.json bun.lock ./
COPY web/package.json web/
RUN bun install --frozen-lockfile
COPY web/ web/
RUN bun run --cwd web build

# The remote MCP server (mcp/src/http.ts): Joy runs it under Bun on loopback and forwards /mcp to it.
FROM oven/bun:1.4.1 AS mcp
WORKDIR /app/mcp
COPY mcp/package.json mcp/bun.lock ./
RUN bun install --production --frozen-lockfile
COPY mcp/src ./src

# Stage 2: build the Rust server
# Rust matches the local toolchain; bookworm matches the runtime image below.
FROM lukemathwalker/cargo-chef:0.1.78-rust-1.99.1-bookworm AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo chef cook --profile deploy --recipe-path recipe.json

COPY . .
# Compile-time SQL checks use the committed .sqlx data (run `cargo sqlx prepare` after changing queries).
ENV SQLX_OFFLINE=true
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    cargo build --profile deploy --bin joy

# Final image
FROM debian:bookworm-20261104-slim AS runtime
WORKDIR /app
# tzdata: TZ=Asia/Kolkata decides local dates. ca-certificates: HTTPS to the weather API (rustls).
RUN apt-get update \
    && apt-get install -y --no-install-recommends tzdata ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /home/joy --shell /usr/sbin/nologin joy \
    && mkdir -p /data && chown joy:joy /data
COPY --from=builder /app/target/deploy/joy /usr/local/bin
COPY --from=frontend /app/web/dist ./dist
COPY --from=mcp /usr/local/bin/bun /usr/local/bin/bun
COPY --from=mcp /app/mcp ./mcp
ENV JOY_MCP_ENTRY=/app/mcp/src/http.ts
ENV STATIC_DIR=/app/dist
ENV TZ=Asia/Kolkata
EXPOSE 3000
# Starts as root to fix /data ownership, then runs joy (and its Bun child) as the joy user.
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]

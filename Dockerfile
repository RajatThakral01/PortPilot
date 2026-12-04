# syntax=docker/dockerfile:1.7
# LPM image: Rust server + built React UI. Runs services as sibling containers
# through the mounted Docker socket (LPM_RUNTIME=docker).

# ---- web UI -------------------------------------------------------------
FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

# ---- server ---------------------------------------------------------------
FROM rust:1-bookworm AS builder
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p lpm-server --bin lpm \
 && cp target/release/lpm /usr/local/bin/lpm

# ---- runtime --------------------------------------------------------------
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/bin/lpm /usr/local/bin/lpm
COPY --from=web /web/dist /app/web
ENV LPM_RUNTIME=docker \
    LPM_HOST=0.0.0.0 \
    LPM_PORT=7878 \
    LPM_DATA_DIR=/data \
    LPM_WEB_DIR=/app/web \
    LPM_CONTAINER_WORKSPACE_PATH=/workspace
VOLUME ["/data"]
EXPOSE 7878
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s \
  CMD curl -fsS http://127.0.0.1:7878/healthz || exit 1
ENTRYPOINT ["/usr/local/bin/lpm", "serve"]

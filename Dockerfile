# syntax=docker/dockerfile:1.7

FROM node:22-bookworm-slim AS web-builder
WORKDIR /src
RUN corepack enable && corepack prepare pnpm@10 --activate
COPY web/package.json web/pnpm-lock.yaml web/
RUN pnpm --dir web install --frozen-lockfile
COPY web web
RUN pnpm --dir web run build

FROM rust:1-bookworm AS rust-builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY --from=web-builder /src/web/dist web/dist
RUN cargo build --release -p xmedia --bin xmedia-server --all-features

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl ffmpeg tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 1000 xmedia \
    && useradd --system --uid 1000 --gid 1000 --create-home --home-dir /data xmedia

COPY --from=rust-builder /src/target/release/xmedia-server /usr/local/bin/xmedia-server

ENV XMEDIA_BIND=0.0.0.0:8090 \
    XMEDIA_DATA_DIR=/data

WORKDIR /data
VOLUME ["/data"]
EXPOSE 8090

USER xmedia

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8090/api/v1/ping >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/xmedia-server"]

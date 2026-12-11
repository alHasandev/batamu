# syntax=docker/dockerfile:1

FROM rust:slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    ca-certificates \
    cmake \
    lld \
    pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /usr/src/backend

COPY Cargo.toml Cargo.lock build.rs ./
COPY database ./database
COPY public ./public
COPY src ./src

ENV CARGO_BUILD_JOBS=1 \
    CARGO_PROFILE_RELEASE_OPT_LEVEL=0 \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=32 \
    CARGO_PROFILE_RELEASE_DEBUG=0 \
    CARGO_PROFILE_RELEASE_STRIP=symbols \
    RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=-Wl,--threads=1"

RUN cargo build --release --locked --bin backend

FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /app --shell /usr/sbin/nologin appuser

WORKDIR /app

COPY --from=builder /usr/src/backend/target/release/backend /app/backend
COPY --from=builder /usr/src/backend/public /app/public
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

RUN chmod +x /app/backend /usr/local/bin/docker-entrypoint.sh \
    && mkdir -p /app/storage/logs /app/storage/app/private \
    && chown -R appuser:appuser /app

USER appuser

ENV SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    RUST_LOG=info

EXPOSE 8000

HEALTHCHECK --interval=10s --timeout=5s --start-period=15s --retries=6 \
    CMD curl -fsS http://127.0.0.1:8000/up || exit 1

ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["serve"]

# bledi.tn accounts backend Dockerfile
# Build context is the repository root (see docker-compose.yml) so the shared
# bledi-common crate at services/common is available to the workspace.
FROM rust:1.99-slim-bookworm AS builder

WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libssl-dev libpq-dev \
    && rm -rf /var/lib/apt/lists/*

# Manifests: the workspace, its five crates, and the shared crate.
COPY services/accounts/Cargo.toml services/accounts/Cargo.lock* services/accounts/
COPY services/accounts/bledi-domain/Cargo.toml services/accounts/bledi-domain/
COPY services/accounts/bledi-application/Cargo.toml services/accounts/bledi-application/
COPY services/accounts/bledi-postgres/Cargo.toml services/accounts/bledi-postgres/
COPY services/accounts/bledi-http/Cargo.toml services/accounts/bledi-http/
COPY services/accounts/bledi-server/Cargo.toml services/accounts/bledi-server/
COPY services/common/Cargo.toml services/common/

WORKDIR /app/services/accounts

# Dummy sources to warm the dependency cache.
RUN for crate in bledi-domain bledi-application bledi-postgres bledi-http; do \
        mkdir -p $crate/src && echo "pub fn placeholder() {}" > $crate/src/lib.rs; \
    done \
    && mkdir -p bledi-server/src && echo "fn main() {}" > bledi-server/src/main.rs \
    && mkdir -p ../common/src && echo "pub fn placeholder() {}" > ../common/src/lib.rs
RUN cargo build --release || true

# Actual sources (the migrations are embedded at compile time).
COPY services/accounts/bledi-domain/src bledi-domain/src
COPY services/accounts/bledi-application/src bledi-application/src
COPY services/accounts/bledi-postgres/src bledi-postgres/src
COPY services/accounts/bledi-http/src bledi-http/src
COPY services/accounts/bledi-server/src bledi-server/src
COPY services/common/src ../common/src
COPY services/accounts/migrations migrations

RUN touch */src/*.rs ../common/src/*.rs \
    && cargo build --release -p bledi-server

FROM debian:bookworm-slim

RUN apt-get update \
    && apt-get upgrade -y --no-install-recommends \
    && apt-get install -y --no-install-recommends \
        libpq5 ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

RUN groupadd --system --gid 10001 bledi \
    && useradd --system --uid 10001 --gid bledi --no-create-home --shell /usr/sbin/nologin bledi

WORKDIR /app

COPY --from=builder /app/services/accounts/target/release/bledi-server /usr/local/bin/bledi-server

RUN mkdir -p /app/media && chown bledi:bledi /app/media

# No baked-in DATABASE_URL or JWT_SECRET (see the original Dockerfile notes).
ENV RUST_LOG=info \
    MEDIA_ROOT=/app/media

USER bledi

EXPOSE 3000

HEALTHCHECK --interval=10s --timeout=5s --retries=5 --start-period=30s \
  CMD ["curl", "-f", "http://localhost:3000/api/v1/health"]

CMD ["bledi-server"]

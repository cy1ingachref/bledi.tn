# Build from the repository root (needs data/ and services/common):
#   docker build -f services/transit-rs/Dockerfile -t bledi-transit-rs .
FROM rust:1-bookworm AS builder
WORKDIR /build

# Shared crate (path dep: ../../common from workspace members).
COPY services/common/Cargo.toml services/common/
RUN mkdir -p services/common/src && echo "pub fn _placeholder() {}" > services/common/src/lib.rs

# Workspace manifests first for a dependency cache layer.
COPY services/transit-rs/Cargo.toml services/transit-rs/Cargo.lock services/transit-rs/
COPY services/transit-rs/bledi-transit-domain/Cargo.toml services/transit-rs/bledi-transit-domain/
COPY services/transit-rs/bledi-transit-application/Cargo.toml services/transit-rs/bledi-transit-application/
COPY services/transit-rs/bledi-transit-graph/Cargo.toml services/transit-rs/bledi-transit-graph/
COPY services/transit-rs/bledi-transit-http/Cargo.toml services/transit-rs/bledi-transit-http/
COPY services/transit-rs/bledi-transit-server/Cargo.toml services/transit-rs/bledi-transit-server/

WORKDIR /build/services/transit-rs
RUN for crate in bledi-transit-domain bledi-transit-application bledi-transit-graph bledi-transit-http; do \
        mkdir -p "$crate/src" && echo "pub fn _placeholder() {}" > "$crate/src/lib.rs"; \
    done \
    && mkdir -p bledi-transit-server/src && echo "fn main() {}" > bledi-transit-server/src/main.rs
RUN cargo build --release -p bledi-transit-server || true

# Real sources.
COPY services/common/src /build/services/common/src
COPY services/transit-rs/bledi-transit-domain/src bledi-transit-domain/src
COPY services/transit-rs/bledi-transit-application/src bledi-transit-application/src
COPY services/transit-rs/bledi-transit-graph/src bledi-transit-graph/src
COPY services/transit-rs/bledi-transit-http/src bledi-transit-http/src
COPY services/transit-rs/bledi-transit-server/src bledi-transit-server/src

RUN touch bledi-transit-domain/src/lib.rs bledi-transit-application/src/lib.rs \
      bledi-transit-graph/src/lib.rs bledi-transit-http/src/lib.rs \
      bledi-transit-server/src/main.rs /build/services/common/src/lib.rs \
    && cargo build --release -p bledi-transit-server

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get upgrade -y --no-install-recommends \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN groupadd --system --gid 10001 bledi \
    && useradd --system --uid 10001 --gid bledi --no-create-home --shell /usr/sbin/nologin bledi

COPY --from=builder /build/services/transit-rs/target/release/bledi-transit-server /usr/local/bin/bledi-transit-server

# Runtime data: seed + geometry/overlay/catalog files the Rust service reads.
# road_graph.npz is not committed (153 MB): mount it and set BLEDI_DATA_DIR.
COPY data/seed_all_tunisia_routes.tagged.json \
     data/seed_routes_destination_tunis.json \
     data/route_geometry.json \
     data/walk_geometry.json \
     data/taxi_geometry.json \
     data/map_rail.geojson \
     data/map_roads.geojson \
     data/louage_links.json \
     data/transport_encyclopedia.json \
     data/rail_graph.npz \
     /app/data/
COPY data/osm_overpass/taxi_louage_stations.json /app/data/osm_overpass/

ENV BLEDI_DATA_DIR=/app/data \
    PORT=8000 \
    RUST_LOG=info

USER bledi
EXPOSE 8000

HEALTHCHECK --interval=10s --timeout=5s --retries=5 --start-period=20s \
  CMD ["curl", "-f", "http://localhost:8000/api/v1/health"]

CMD ["bledi-transit-server"]
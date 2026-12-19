# BLEDI.TN — Tunisia public transport routing

Route buses, metro, trains, louages and taxis across Tunisia, with a Rust
accounts service for memories, favorites and location sharing.

## Quick start

```bash
git lfs install && git lfs pull   # data/road_graph.npz is a Git LFS object
cp .env.example .env              # generate the three secrets with: openssl rand -hex 32
docker compose up --build
```

Run `python scripts/check_lfs.py` after cloning: it fails with setup
instructions if an LFS file is still a pointer. See
[docs/quick-start.md](docs/quick-start.md).

Open `http://localhost:8080`. Only the web gateway is published; PostgreSQL
and the services stay on the compose network. The default `transit` service is
the **Rust** implementation; the Python FastAPI service remains available for
parity/reference with `docker compose --profile python up`. See
[docs/quick-start.md](docs/quick-start.md) for running parts individually.

### Live leg geometry (opt-in)

The default compose stack runs in **degraded geometry mode**: the transit image
does not copy `data/road_graph.npz` (a 153 MB Git LFS object), so ride/taxi legs
fall back to cached geometry and `/api/v1/health` reports
`geometry_mode: "degraded"`. Pedestrian legs still follow the main-road overlay
from the shipped `data/map_roads.geojson`. `/api/v1/health` reports
`foot_overlay: "loaded"` once that foot graph is built at startup, `"missing"`
when the overlay is needed but not built, and `"not_needed"` when the full road
graph is loaded. To enable live road geometry, pull the LFS object
(`git lfs pull`, checked by
`python scripts/check_lfs.py`) and start with:

```bash
docker compose -f docker-compose.yml -f docker-compose.geometry.yml up -d
```

The override mounts `data/road_graph.npz` read-only at `/app/data/road_graph.npz`
and sets `ROAD_GRAPH_PATH`. Health then reports `road_graph: "loaded"` and
`geometry_mode: "live"`. With the compact graph and catalog, the live service
measured about **334 MB resident working set** (337 MB private, 347 MB peak)
after the golden benchmark, plus the 153 MB file on disk; the degraded profile
is about 164 MB at ready. The number of concurrent road-A* scratch tables is
bounded by `BLEDI_ROAD_BUFFERS` (default 2). CI stays in degraded mode.

Deployments that require live geometry should set
`BLEDI_REQUIRE_LIVE_GEOMETRY=1` and run
`python scripts/check_deployment_geometry.py` after starting the stack. It
fails when the LFS object is missing/pointer or when `/api/v1/health` does not
report `geometry_mode: "live"`. Degraded installations need no flag.

## Architecture

```
                 ┌──────────────┐
   browser ─────▶│ web :8080    │  React + Vite, nginx gateway
   Flutter app ─▶│ (gateway)    │
                 └──────┬───────┘
          ┌──────────────┴──────────────┐
          ▼                             ▼
  transit :8000                  accounts :3000
  Python FastAPI                Rust + Postgres
  (reference)
          └──────────────┬──────────────┘
                         ▼
                    data/ seeds + geometry
```

The old `services/routing` router is a prototype behind the compose `prototype`
profile, not part of the live stack. The gateway returns **410 Gone** for
`/routing` and `/routing/`.

Python remains the reference transit service while the Rust migration
(`services/transit-rs`) is built with proven parity. Tracking is planned.
[docs/architecture.md](docs/architecture.md) has the rules each service follows;
[docs/rust_routing_port_plan.md](docs/rust_routing_port_plan.md) has the port plan.

## Services

| Service | Path | Stack | Role |
|---|---|---|---|
| Web / gateway | `apps/web-react` | React, Vite, MapLibre, nginx | UI + single published entry point |
| Mobile | `apps/mobile` | Flutter | iOS/Android client |
| Transit | `services/transit` | Python FastAPI | Reference routing, stations, lines, maps, geocoding |
| Accounts | `services/accounts` | Rust axum, PostgreSQL | Users, memories, favorites, friendships, location shares |
| Routing | `services/routing` | Rust axum | Prototype only (`--profile prototype`), not routed by the gateway (410) |

## API

Everything is under `/api/v1` on the gateway. The accounts service owns
`auth/`, `users/`, `memories`, `favorites`, `friendships` and
`location-shares`; transit owns the rest: `/health`, `/stations`,
`/stations/near`, `/stations/{id}`, `/lines`, `/lines/{id}`, `/network`,
`/map/rail`, `/map/roads`, `/map/overlays`, `/louage/links`, `/cities`,
`/search`, `/encyclopedia`, `/route/plan`, `/route/transit`, `/geocode`.

OpenAPI: `/api/v1/openapi.json` on a running transit service.

## Tests

```bash
(cd services/transit && PYTHONPATH=src:tests python -m pytest -q)
(cd services/accounts && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test)
(cd apps/web-react && npm run check && npm test -- --run)
```

Accounts tests need a `DATABASE_URL` to a throwaway PostgreSQL database.
CI runs on PRs per touched path: `transit.yml`, `accounts.yml`, `web.yml`,
`mobile.yml`, `data-pipeline.yml`, `security.yml`, and `e2e.yml` (opt-in label).

### Parity corpora

`tests/parity/{degraded,live}/` are the canonical, geometry-tagged recordings
(93 real requests each, gzip-compressed JSONL; >200 KB bodies fingerprinted).
Each manifest records the source `commit_sha`, `DATA_PROFILE=legacy`, geometry
mode and `recorded_at`. The old `tests/parity/` corpus is kept as the R0
baseline. Replay a set with:

```bash
python scripts/compare_parity.py --base-url http://127.0.0.1:8000 --corpus tests/parity/live
```

The mode is read from the manifest; in `live` mode polylines are compared by
exact endpoints and path length within 1%, not point-by-point, and differences
are classified. See [decision 0004](docs/decisions/0004-rust-migration.md#q1c-two-geometry-tagged-corpora-2026-12-01).

## Data profiles

`DATA_PROFILE=legacy|open` selects the seed profile (default `legacy`). The
default `legacy` profile is built from third-party sources whose reuse terms
are not yet confirmed. Open data is rebuilt from ODbL-licensed OSM sources;
official Transtu timetables arrive as an overlay, never by editing pinned
seeds. The Rust service loads the matching graph and catalog seed for the
selected profile; an unsupported value fails startup instead of silently
using legacy data. Sources and status live in [data/SOURCES.md](data/SOURCES.md);
env overrides are documented there.

## Data and licensing

The code is MIT ([LICENSE](LICENSE)). The dataset's sources, terms and
pilot-provenance acceptance are documented in
[docs/provenance.md](docs/provenance.md) and
[ADR 0007](docs/decisions/0007-data-licence-acceptance.md), with credits in
[docs/ATTRIBUTION.md](docs/ATTRIBUTION.md). General redistribution is still
settled ([LICENSE.TODO](LICENSE.TODO)). OSM-derived data is © OpenStreetMap
contributors (ODbL); official Transtu timetable data is credited when used.

## Contributing and security

Small PRs, one task each; see [docs/agent-brief.md](docs/agent-brief.md) and
the owner decisions in `docs/decisions/`. Report security issues privately via
GitHub vulnerability reporting — no public issues with secrets.

## Status and roadmap

Not deployed; Greater Tunis is the pilot region (see [docs/roadmap.md](docs/roadmap.md)).
Rust migration, privacy/terms, production hosting and observability are open
work: [docs/roadmap.md](docs/roadmap.md) and
[docs/rust_routing_port_plan.md](docs/rust_routing_port_plan.md).

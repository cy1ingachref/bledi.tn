# Decision 0004 — Rust migration and launch readiness

Status: accepted plan, execution in progress. Date: 2026-11-29.

Based on `docs/rust_routing_port_plan.md` and the handoff
`bledi-rust-migration-and-quality-handoff.md` (basis `origin/main` 4cd3140).

## Plan decisions

1. **Parity before speed.** The Python transit service stays behind the gateway
   until the Rust service reproduces its responses on a recorded corpus
   (R0). Python is frozen to bug fixes only during the migration.
2. **No big-bang rewrite.** Build `services/transit-rs` (five crates mirroring
   `services/accounts`), replay the corpus, canary with a configurable split,
   then cut over. Rollback is one config line.
3. **io_uring is optional, off by default** (`tokio-uring` as a feature).
   Routing is CPU-bound; startup reads are one-off; graph files load with
   `memmap2`.
4. **Shared `bledi-common`** crate: CORS (no `*`), fixed-window rate limiter,
   trust-proxy client-IP logic, error type, env helpers. Accounts and transit
   use it; no duplicated code.
5. **Contract-first.** OpenAPI generated from Rust (`utoipa`) diffed against
   FastAPI's `openapi.json` in CI; `/api/v1` paths and JSON shapes unchanged.
6. **Data profiles and overlay from day one:** `DATA_PROFILE=legacy|open`,
   `TIMETABLE_SEASON` overlay, `estimated` flag, `mode_defaults`. Tunis light
   rail and TGM use mode **metro** (owner decision, Nov 2026).
7. **Retire the `services/routing` prototype** once `transit-rs` covers it,
   including the nginx `/routing/` route and its Dockerfile.
8. **PR order:** Track C README + D9 doc drift (this decision's first PR),
   then R0 baseline/corpus, R1 scaffold + common, R2-R5 ports with parity
   evidence, R6 replay/canary, R7 cutover, R8 performance. Track B/D items
   interleaved so each PR stays small.

## Owner gates (still open — do not guess)

- Performance targets in handoff section 2 — **accepted 2026-11-29** (no longer a gate).
- Canary length and cutover approval.
- Production hosting target (single VM or Kubernetes).
- Legal drafts: who reviews privacy policy and terms.
- Data-license stance — **accepted for the Greater Tunis pilot 2026-12-19**
  (ADR 0007; the 76 unknown-source stops and inferred official citations are
  accepted as unverified/provisional). General/public redistribution and
  cutover thresholds still need owner sign-off.
- Tracking-service privacy parameters.

### Owner decision 2026-12-19: compose runtime

The owner approved switching the **default `docker compose` transit service**
from the Python FastAPI implementation to the Rust axum service. The Python
service is retained under the `python` compose profile as the parity/reference
implementation; it remains authoritative for fixture generation until the full
production cutover gates above are signed off.

## Performance targets (handoff section 2 — ACCEPTED by owner, 2026-11-29)

Confirmed by the owner after R0: the targets below are **accepted as written**.
The table values are unchanged from the handoff; the column label records the
original proposal wording.

| Metric | Python today (port plan / this R0 run) | Proposed Rust target |
|---|---|---|
| Warm `/route/plan` p90 | ~0.5 s (this run: 0.555 s cross) | <= 50 ms |
| Cold `/route/plan` (new coords, long pair) | 2.3-5.8 s (this fresh-process run: 3.3-17.6 s) | <= 800 ms (ported A*), <= 100 ms (precomputed geometry) |
| Startup to ready | 3-4 s (road graph load 2.9 s; this run 3.6 s) | <= 1 s (raw mmap'd graph) |
| Resident memory (graph loaded) | ~530 MB graph (this run RSS ~844 MiB) | <= 350 MB after parity (f32 lengths, drop unused flags) |
| Parity on the corpus | n/a | 100% structurally identical, or accepted diff list |
| Rust service code | n/a | <= 5k lines excluding tests, clippy -D warnings clean |
| Docker image | Python image | <= 60 MB, non-root, healthcheck without curl |

### R8 status (2026-12-17)

Measured with `scripts/bench_api.py` against a **release** `bledi-transit-server`
(debug numbers are not representative): 54 golden `/route/plan` requests, one
cold call plus 10 warm calls each, no itinerary-result cache. Before geometry
work, per-request warm p90 was 0.0164 s at the median and 0.0689 s at the 90th
percentile of requests, maximum 0.108 s. With deterministic geometry caches it
was 0.0643 s / 0.0992 s; running the eight independent strategy searches in
parallel reduced it to 0.0504 s / 0.0642 s. Reusing Dijkstra scratch arrays via
a bounded, generation-stamped buffer pool (default three buffers,
`BLEDI_ROUTE_BUFFERS`) brought repeated release runs to 0.0137–0.0162 s median,
0.0162–0.0300 s at the 90th percentile of requests and 0.033 s worst. All 54
requests are now under the accepted <= 50 ms warm p90 target, so **R8 latency is
met**. No planner-result caching was added.

Resident memory is now within the accepted <= 350 MB gate after the compact
storage pass (see "Memory compaction" below): the live profile measured
~251 MB working set / ~254 MB private at ready (281 MB peak) and ~333 MB
working set / ~339 MB private after the 54-request golden benchmark (334 MB
peak). Over the full 93-request parity replay (which adds the large map
payload endpoints) the live working set was ~331 MB with a ~393 MB peak and
~445 MB private bytes: the extra committed memory is the Windows allocator
retaining freed response-serialisation buffers, not resident graph data. The
degraded profile measured ~164 MB working set / ~199 MB private at ready
(200 MB peak) and ~183 MB working set / ~270 MB private after the replay
(246 MB peak). All three buffers are allocated lazily, so an idle server pays
no routing-scratch cost at all.

### Memory compaction (2026-12-18)

The 1.41 GB live working set came from three duplicated representations, all
removed without changing any response body:

- **Road graph** (`bledi-transit-graph::road_graph`): coordinates are
  `i32` scaled by 1e7 (bit-exact round-trip for all 6,308,873 nodes); the
  stored 104.7 MB `elen` column is dropped and edge lengths are recomputed
  with the build radius `6371008.8` (bit-exact vs `elen` on sampled edges);
  both profiles share one stable-by-`eu` CSR with 4-bit speed codes (car in
  the low nibble, foot in the high nibble) and the twin edge derived as
  `eu[e ^ 1]`; 24-bit `U24` arrays hold CSR offsets/destinations and the
  grid's node list; component labels are `u16` with a singleton sentinel and
  an equality helper that treats two singletons as equal only for the same
  node. The snap grid is the union of car-active and foot-active nodes,
  filtered by per-profile bitsets while preserving the ascending-node
  candidate order. A* uses a sparse, pooled open-addressing table and
  reconstructs the node path instead of allocating 82 MB of dense scratch
  per call. A second bounded pool (default two tables, `BLEDI_ROAD_BUFFERS`)
  gives parallel strategy searches independent A* scratch: one shared table
  had serialised all live road lookups and dominated cold cross-city requests.
  Idle tables are trimmed back to a small size. NPZ members are streamed directly into their final arrays.
- **Catalog map layers** (`bledi-transit-graph::map_layer`): the two GeoJSON
  overlays are parsed one feature at a time into flat coordinate arrays, a
  string arena and compact property entries; a borrowed `Serialize` view
  emits the same `[lat, lon]` response shape that `/api/v1/map/*` produced
  from whole `serde_json::Value` trees. This removed ~418 MB of resident
  parsed JSON and the per-request whole-layer clone. The degraded foot
  overlay now uses the same streaming feature parser, cutting its startup
  peak from ~597 MB to ~200 MB.
- **Profiles**: `OverlayFootGraph` is skipped when the live road graph is
  loaded (the road graph already serves every foot leg); the Dijkstra buffer
  pool allocates its three `Buffers` lazily and each now keeps only `dist`,
  `prev` and a one-bit settled map, resetting just the states it touched
  instead of holding two dense generation arrays per buffer.

Warm latency stayed under the accepted gate: golden p50 median 0.0005 s
(max 0.019 s), p90 median 0.014 s (max 0.0327 s); all 54 golden requests
remain under 50 ms warm p90. The live cold long-pair call is now 0.69 s (G01),
inside the separate <= 800 ms cold target; pooling A* scratch removed the
serialisation that had made it 3.3 s.

## R0 status (this PR)

- `scripts/record_parity_corpus.py` recorded 93 real request/response pairs
  (54 golden, 5 port-plan queries, 19 edge cases, 15 catalog endpoints) into
  `tests/parity/` (734 KB gzipped). Bodies over 200 KB (the two map endpoints)
  are stored as deterministic fingerprints (byte size + SHA-256 + top-level
  shape) so the corpus stays small without inventing data.
- `scripts/compare_parity.py`: structural comparison, dict key order ignored,
  float tolerance **1e-6** (relative+absolute, stated explicitly); volatile
  timing/hash fields excluded. Python against itself: **93 identical, 0
  accepted-diff, 0 regression**.
- `scripts/bench_api.py` + `docs/reports/perf-baseline-python.md`: real cold
  and warm p50/p90/p99 from a fresh local process and a warm container.
  Full startup-to-ready was not re-measured on this host (a second concurrent
  instance did not become healthy); the roadmap figure stands.

## Q1c — two geometry-tagged corpora (2026-12-01)

The R0 corpus at `tests/parity/` is retained as the historical baseline. The
canonical corpora are now two freshly recorded, tagged sets under
`tests/parity/`, both from `DATA_PROFILE=legacy` and source commit
`b7e864cdd16d8a6d3f0cc17ca2337638823c0d6e`:

| Set | Manifest `geometry` | `recorded_at` | Size | Recording source |
|---|---|---|---|---|
| `tests/parity/degraded/` | `degraded`, road `missing`, rail `loaded` | 2026-12-01T16:04:17Z | 710,514 B gzipped | no-graph service on `:8011` |
| `tests/parity/live/` | `live`, road `loaded`, rail `loaded` | 2026-12-01T16:08:30Z | 849,174 B gzipped | compose + `docker-compose.geometry.yml` through `:8080` |

Both manifests record `commit_sha`, `data_profile`, `geometry` and `recorded_at`.
No response was fabricated and no large payload was expanded: gzipped JSONL per
group, with >200 KB bodies kept as structural fingerprints. Real self-replay:
**degraded 93 identical / 0 accepted / 0 regressions**; **live 91 identical /
2 accepted / 0 regressions** (two resampled polylines with identical endpoints
and length inside 1%, one 0.1 s derived-timing rounding drift).

**Correction to earlier geometry figures.** The earlier claim that roughly 27
of the 54 golden pairs had incomplete geometry came from a **degraded-mode**
recording (road graph absent). It describes the recording environment, not a
property of the dataset or of the live service. Measured on the tagged corpora:

| Mode | Plan itineraries recorded | `geometry_complete: true` | incomplete | Golden requests (54): all options complete / any incomplete / no itinerary |
|---|---|---|---|---|
| degraded | 142 | 38 | 104 | 7 / 41 / 6 |
| live | 133 | 121 | 12 | 41 / 4 / 9 |

The remaining 12 live itineraries have gaps on very long ride legs (for
example 259,625 m), not walk legs; they are not fixed by loading the road graph
and are not silently drawn as straight lines.

`scripts/compare_parity.py` now infers the mode from the manifest. For `live`,
polylines compare by **exact endpoints** (within the stated 1e-6 float
tolerance) and **path length within 1%**, never point-by-point. Different
intermediate vertices with the same endpoints and length are accepted and
classified `intermediate_points_differ`; geometry-derived scalars inherit the
1% tolerance (`geometry-derived`); endpoint or length drift is a regression
(`endpoint_mismatch`, `path_length_drift`). All differences are tallied in
`diff_classes`. Comparing a degraded corpus against a live service is not a
parity gate: the itinerary sets differ (measured 26 identical / 2 accepted /
65 regressions, mostly `list length`).

## Non-goals

No Rust code is added here; this PR only lands the R0 scripts, corpus, baseline
report and this decision update. R1 is a separate PR and is not started.

## R3c parity status

Planner presentation parity (fastest objective, 54 golden pairs), now measured
against `fixtures/planner/plan_fastest.json` (the merged, ranked and presented
`planner.plan` output, i.e. what `/api/v1/route/plan` returns): **54/54
structural, 54/54 first-itinerary duration**. The planner was rewired from the
bare `Search::dijkstra` onto `route::Router::route` per strategy, mirroring
Python `planner.plan`:

- per-strategy route call with the user-allowed base set intersected with the
  bus/rural/rail/metro/louage/taxi subsets;
- pure-walk deferral (`MAX_PURE_WALK_MIN`) and the excessive-walk filter;
- direct-walk last resort, signature dedup and objective ranking;
- `_present` metadata (mode, duration, fare, transfers, `searched_for`,
  `modes_used`, ride legs/steps).

The only remaining difference was a rounding tie in the fare total
(`round(1.075, 2)`): Python rounds the exact binary value to 1.07, while
`(x*100).round()/100` scales first and yields 1.08. `fares::round_dec` now uses
correctly-rounded fixed-precision formatting so `fare_for_leg` and
`fare_for_itinerary` match Python bit for bit; all 11 domain fare parity cases
still pass.

`BLEDI_REQUIRE_PARITY=1` passes for `tests/planner_parity.rs`.

## R3b parity status (historical measurement)

Core Dijkstra path parity against the 54-pair x 9-strategy fixture. The
fixtures now record `Router.route` output (access/egress walks, fallbacks), so
the *raw search* comparison is no longer like-for-like and is superseded by the
R4 route-level test. It still prints its measurement but only fails when
explicitly opted in with `BLEDI_REQUIRE_R3B_PARITY=1`:

| strategy | identical | diff | total |
|---|---:|---:|---:|
| fastest | 9 | 45 | 54 |
| fewest_transfers | 8 | 46 | 54 |
| bus_preferred | 31 | 23 | 54 |
| rail_preferred | 12 | 42 | 54 |
| metro_preferred | 33 | 21 | 54 |
| train_only | 12 | 42 | 54 |
| louage_only | 20 | 34 | 54 |
| taxi_only | 33 | 21 | 54 |
| walk_only | 33 | 21 | 54 |

These raw-search diffs are not cutover gates: `route_parity.rs` exercises the
same fixtures at the `Router.route` level and is green (below).

## R4 route parity status

`tests/route_parity.rs` compares the Rust `Router::route`
(`bledi-transit-application/src/route.rs`) against the same 54-pair x
9-strategy fixtures on the full route result: mode, ride stations/lines, ride
leg shape, per-leg distance/time/wait, total duration and direct-taxi fare.
The fixtures were regenerated with `scripts/gen_router_fixtures.py` against the
current Python router because the committed copies predated the bus-only
`require_ride` fix and the inter-governorate gate.

| strategy | structural match | duration diff | fare diff | leg numeric diff |
|---|---:|---:|---:|---:|
| fastest | 54/54 | 0 | 0 | 0/474 |
| fewest_transfers | 54/54 | 0 | 0 | 0/489 |
| bus_preferred | 54/54 | 0 | 0 | 0/350 |
| rail_preferred | 54/54 | 0 | 0 | 0/635 |
| metro_preferred | 54/54 | 0 | 0 | 0/274 |
| train_only | 54/54 | 0 | 0 | 0/438 |
| louage_only | 54/54 | 0 | 0 | 0/29 |
| taxi_only | 54/54 | 0 | 0 | 0/0 |
| walk_only | 54/54 | 0 | 0 | 0/0 |

Measured 2026-12-12; `BLEDI_REQUIRE_PARITY=1` passes for this test. The R4 port
covers the start/end snap caps, the 3 km bus start gate, the 100 km served
drop-off fallback, the end-walk objective, transit-only `require_ride`
fallback, the direct walk/taxi ladder, the inter-governorate taxi gate and an
`expand_path` equivalent for ride legs and timing.

Residual gaps (not accepted, still blocking cutover): geometry-derived leg
geometry and durations (fixtures use `NoPathGeometry`; Python can substitute
cached road geometry), and `_geometry_report`/`geometry_complete`/`gaps`, which
the route and planner fixtures do not carry yet. The R3b table remains the
historical core-search baseline for `tests/router_parity.rs`; the route-level
and planner-level tests are the parity signal for cutover.

## HTTP surface status

`bledi-transit-http` now serves the routing slice of the Python `/api/v1`
surface with `axum`:

| path | status |
|---|---|
| `/api/v1/health` | Python-shaped body: `status, version, service, seed_file, stations_count, lines_count, road_graph, rail_graph, geometry_mode, foot_overlay`. The three geometry fields deliberately report `missing`/`degraded` because live geometry is not ported. |
| `/api/v1/` | Python catalog root body (`service, version, description, docs, endpoints`). |
| `/api/v1/route/plan` | `planner.plan` port: coordinate/objective/cap validation, mode resolution, Python `query` echo, walk-only 1 km cap message, `_no_route_message`, and the full itinerary presentation. |
| `/api/v1/route/transit` | `transit_itinerary` envelope (`source`, `best_fastest`, `legs`). |
| `/api/v1/stations` | Python `StationsResponse` GeoJSON collection (`type, features, metadata`), filtered/paged like `Catalog.stations`. |
| `/api/v1/stations/near` | `{near, query}`; `dist_m` is emitted as a float, matching `NearStation`. |
| `/api/v1/stations/overpass-taxi-louage` | pass-through of `data/osm_overpass/taxi_louage_stations.json`. |
| `/api/v1/stations/{id}` | `Catalog.station_detail`: `id, name, lat, lon, city, modes, lines, count, lines_known`, 404 `Station '...' not found`. |
| `/api/v1/network` | `Catalog.track`: `segments` + `metadata{count,by_mode,missing_geometry,available_modes}`, mode/bbox/simplify filters, 400 for malformed `bbox`, 503 `{error,detail,segments}` when `route_geometry.json` is absent. |
| `/api/v1/map/rail`, `/api/v1/map/roads`, `/api/v1/map/overlays` | `Catalog.map_layer`: `LineString` features with `[lat,lon]` coordinates, `kind` and merged `metadata.returned`; `overlays` nests `rail`/`roads` and reports a missing layer as `{"features": [], "error": ...}`. |
| `/api/v1/lines` | `{lines, count}`, sorted like Python `_by_count`. |
| `/api/v1/lines/{identifier}` | `Catalog.line`: stops, stitched cached geometry, `geometry_complete`/`gaps`; 404 `Line '...' not found`. |
| `/api/v1/cities` | `{cities, count}` sorted by `-station_count`, first-encountered `by_mode` order. |
| `/api/v1/search` | `{results, query, count}`; folded-name stop merge, `(score, kind_rank, dist, name)` ranking, `score` stripped. |
| `/api/v1/louage/links`, `/api/v1/encyclopedia` | pass-through of the resolved data files. |
| `/health`, `/ready` | scaffold liveness/readiness, unchanged. |

`/api/v1/geocode` is ported in Rust (`reqwest`, `NOMINATIM_CONTACT`, 1 req/s
throttle, TTL + short negative-cache, bounded LRU, 503 on upstream outage,
local catalog fallback when upstream returns no match). Its declared query
constraints now share the FastAPI 422 validation path described below.

Every other catalog path is byte-for-byte identical to a live Python instance
built in the degraded (no road graph) profile, compared on 2026-12-14 over the
full response bodies of: `/`, `stations`, `stations?limit=10000`,
`stations/near`, `stations/{id}`, `lines`, `lines/bus_700_23`, `cities`,
`search` (three queries), `network` (unfiltered plus train/multi-mode with bbox
and simplify), `map/rail`, `map/roads`, `map/overlays`, `louage/links`,
`encyclopedia`, `stations/overpass-taxi-louage`, and the 404/400 error bodies.
Python's FastAPI response models reorder/coerce some catalog output; the Rust
handlers apply the same model defaults (`StationGeoJSON.type`, the seven
`StopInfo` fields, float `dist_m`) so the serialized bytes agree.

Rail line detail is now stitched from the live track graph: when the cached
station-pair geometry misses, `lines/{id}` asks the rail graph for real track
geometry and uses Python's 95%-of-straight acceptance rule. The full
`lines/train_1_sncft` body matches a fresh degraded Python response in
`fixtures/line_detail_train.json`. Bus/louage/rural/taxi pairs still lack the
full OSM road graph, so those line details remain cache-only with honest gaps.

Like-for-like replay on 2026-12-17 against a current degraded Python instance
(road graph absent, rail graph and road overlay present) and the Rust service
over all 93 `scripts/parity_requests.py` requests progressed from **26 identical /
0 accepted / 67 regressions** before geometry work, to **37 / 0 / 56** after the
pedestrian overlay, to **91 identical / 2 accepted / 0 regressions** after the
rail-track port. The two accepted entries are raw-byte SHA-256 hints on
fingerprinted map payloads whose parsed shape and counts match; they are not
semantic response differences. This is measured against current Python, unlike
the older tagged corpus which is stale relative to the current planner. The same
comparison now runs in `.github/workflows/http-parity.yml` on Python or Rust
changes as a non-blocking job, with the full report uploaded as an artefact.

`bledi-transit-server` resolves the seed through `BLEDI_DATA_DIR` or the nearest
ancestor `data/` directory, loads it with `load_legacy`, and keeps serving
health when the graph fails; the routing endpoints then answer 503.

Real comparison (2026-12-14) against Python built with `NoPathGeometry`, i.e.
the same geometry mode as the fixtures, for G01 (Tunis Marine → Marsa Plage,
metro), B01 (Médenine → Djerba, taxi) and one mixed short case: both
`/route/plan` and `/route/transit` bodies are structurally identical (0 diffs at
1e-6), including the `query` echo, `message`, labels and durations. The earlier
label mismatch was the `48.5 → 48` rounding tie, fixed below.

Error envelopes follow the Python `AppError` mapping: 400 `{"detail": ...}`,
503 `{"detail": ...}`, 500 `{"error": "internal"}`.

### FastAPI request-validation parity

Declared `Query` validation now runs before the Rust handler and mirrors
FastAPI/Pydantic: 422 `{"detail":[...]}` with `type`, `loc`, `msg`, `input` and
`ctx` (for example `{"le":0.01}`), in declaration order. Missing required
parameters emit `missing`; non-numeric query strings emit `float_parsing` or
`int_parsing`; out-of-range values emit `less_than_equal`,
`greater_than_equal`, `greater_than`, `string_too_short` or `string_too_long`.
`input` stays the raw query string, as Pydantic reports it. Python's permissive
integer parsing is also matched (`1.0`, `+2`, ` 2 ` and `1_0` are accepted;
`1.5` and `1e0` are not).

This covers `simplify` on `/network`, `lat`/`lon`/`limit` on `/stations/near`,
`q`/`limit`/`near_lat`/`near_lon` on `/search`, `q`/`limit` on `/geocode`, the
four coordinates plus `max_transfers`, `max_walk_m` and `max_itineraries` on
`/route/plan`, and the four coordinates on `/route/transit`. The previous
Rust-only `stations/near limit < 1` rejection was removed: Python has no such
constraint, and `limit=0`/negative values keep its slice semantics. Runtime
`ValueError`/`AppError` checks still return 400 with the Python detail string
(out-of-range coordinates and unknown objective).

### OpenAPI contract gate

`bledi-transit-http` now derives its OpenAPI document from the axum handlers with
`utoipa`; `scripts/export_fastapi_openapi.py` exports FastAPI's `openapi.json`,
and `scripts/compare_openapi.py` diffs the two in `.github/workflows/contract.yml`.
The gate checks path/method presence, parameter name, location, requiredness,
type and declared constraints (`minimum`, `maximum`, `exclusiveMinimum`,
`minLength`, `maxLength`, `default`, `enum`), and declared response status
codes. `anyOf: [T, null]` is normalised to `T`. Descriptions and response body
schemas are not compared: several Python endpoints are untyped, and their real
bodies remain covered by the parity corpus. Measured at this change: 19 paths,
19 operations, 0 differences.

### Graph sanitation and regenerated fixtures

Rust graph loading now mirrors Python `SeedFileNetwork._sanitize`: unreferenced
stations with null coordinates are dropped and repeated stops inside a line are
de-duplicated. Lines are also read from `stops` when `stations` is absent, as
the open profile seeds only `stops`; `stations` still wins when both exist. That changed the built graph (7436 stations, 260 lines, 6115
nodes, 45436 edges), so `fixtures/router/*.json` and
`fixtures/planner/plan_fastest.json` were regenerated from Python with
`scripts/gen_router_fixtures.py`, and `fixtures/router/graph_structure.json` with
`scripts/gen_graph_fixtures.py`. Fixtures are never hand-edited.

### Overlay foot graph port (graph layer)

`bledi-transit-graph::overlay_foot` now ports Python's `map_roads.geojson`
pedestrian overlay: node quantisation, non-foot highway exclusion, grid snapping,
A* with Python's queue tie-break, Douglas-Peucker simplification and the
float32 walk-speed value. Twelve real cases generated from
`overlay_foot_route()` in `fixtures/overlay_foot.json` match exactly at 1e-6
(geometry, distance and duration), including the cases where no overlay route
exists.

The server now loads that overlay at startup and passes it to the router; start,
intermediate and end walk legs use Python's 95%-of-straight acceptance rule,
falling back to cached geometry and then a straight line. Overlay lookups are
memoised in a bounded cache (routes are deterministic for an immutable graph),
not planner results. Release warm p90 stayed essentially unchanged: 66.8 ms at
the 90th percentile of requests and 102.9 ms worst, with the same six long
metro/TGM cases above 50 ms.

### Rail-track port

`bledi-transit-graph::npz` reads the numeric members of `rail_graph.npz`
(little-endian C-order arrays; pickled name arrays are skipped), and
`bledi-transit-graph::rail_graph` ports Python's 900 m snap, A* over the rail
profile (`espec > 0`, speed `espec/10`) and 95%-of-straight acceptance. Snapping
and A* now live in the shared `track_search` module used by both graphs. Ten real
cases from `track_between()` in `fixtures/rail_track.json` match Python at 1e-6
for geometry and distance, including the no-track pairs.

The server loads the rail graph at startup and passes it to both the router and
the catalog. Train, metro and tram ride legs prefer real track geometry and are
re-timed from its distance, with the cached segment as fallback. Rail line
detail uses the same graph to stitch missing station pairs. Python's presentation
detail was also matched: egress-gap taxi steps omit `mode`, while direct taxi
steps keep it.

### Road graph port (graph layer)

`bledi-transit-graph::road_graph` ports Python's 250 m snap, component-label
short-circuit, A* fallback ladder and Douglas-Peucker simplification for the
`car` and `foot` profiles of `road_graph.npz`. The NPZ reader can select members,
so the large name and unused bike arrays are never decoded; directed indices are
`u32` and only the two needed speed columns (in tenths of m/s) plus the two
component arrays are kept. Twelve real cases from `road_route()` in
`fixtures/road_route.json` match Python at 1e-6 for geometry, distance and
duration.

This was graph-layer only: the server did not load the 153 MB road graph at
that step, so HTTP geometry and resident memory were unchanged by it. The
server wiring is the next section.

### Road integration and live-profile parity

The server now loads `data/road_graph.npz` at startup (skipping a Git LFS
pointer with a warning) and passes it to the router and catalog. Health reports
`road_graph: loaded`, `geometry_mode: live`, `foot_overlay: not_needed` exactly
like Python's live profile. `road_route.json` gained a real `None` route case
(G01 access-walk pair in disconnected foot components), 13 cases matching
Python at 1e-6.

Router integration mirrors Python:

- access walk uses live foot (road graph, or overlay when the road graph is
  absent) and otherwise a straight line, with the 95%-of-straight rule and no
  cached fallback or bridges;
- end walk picks `foot` up to `MAX_END_WALK_METERS` and `car` past it, same
  95% rule, straight line otherwise;
- intermediate walk legs use the full ladder: live foot → cached segment →
  `foot_bridges` (3 snap candidates per endpoint, `max_snap_m=1.0`, best
  candidate >= 0.5× straight and >= 0.95× straight accepted) → straight line;
- ride legs for `bus|louaj|taxi|rural` with straight distance >=
  `GEOMETRY_REQUIRED_M` prefer live `car` geometry (>= 95% of straight) and
  re-time from its distance; rail track precedence is unchanged;
- direct taxi uses live `car` geometry and road distance when accepted, else
  the cached `data/taxi_geometry.json` segments (new
  `bledi-transit-application::taxi_geometry` port of `taxi_key` /
  `road_geometry_for`, 8 cached pairs, travel-ordered), else the straight line.
  The top-level fare uses the straight distance and the step/label use the
  road distance, as in Python;
- catalog line detail stitches missing station pairs with `car` road geometry
  (`source: "osm-road"`) for non-rail modes when the cached segment is empty.

**Cache-key bug fix (Python and Rust).** `road_route_cached`,
`track_between_cached` and the Rust route caches previously quantised
coordinates to 5 decimal places (~1 m). Two nearby points — e.g. request
`36.794769,10.180381` and station `36.7947693,10.1803806` — shared one cache
entry, so whichever request ran first determined the geometry endpoints and
the other request got geometry belonging to the first point. This produced
order-dependent endpoint and 0.1 s timing differences (G17) between Python and
Rust. Both services now key these deterministic geometry caches at full float
precision (Rust `f64::to_bits`), so cached geometry always belongs to the
requested endpoints. Python's own suite still passes (360 tests) after the fix.

**Parity, live and degraded.** With both services running against the same
data (`scripts/compare_live_services.py`, all 93 requests):

| Profile | Identical | Accepted | Regressions |
|---|---|---|---|
| live (road + rail loaded) | 91 | 2 | 0 |
| degraded (rail + overlay, no road graph) | 91 | 2 | 0 |

The two accepted diffs are the fingerprinted map payloads (raw-byte SHA-256
hint; parsed shape matches).

**Latency and memory, live profile.** Release `scripts/bench_api.py --group
golden --warm-n 10`: warm p50 median 0.0005 s / max 0.019 s, warm p90 median
0.014 s / max 0.0327 s; all 54 golden requests are under the 50 ms warm p90
target. Cold calls are dominated by live road A*: after pooling A* scratch
only G01 exceeds 50 ms, at 0.69 s (inside the <= 800 ms cold target).
Resident memory with the road graph loaded is ~334 MB working set / ~337 MB
private (~347 MB peak) after the benchmark; the full 93-request replay ended
at ~259 MB working set (~367 MB peak during large map serialisation). The
compact layouts, lazy loading and bounded scratch pools are described in
"Memory compaction" above.

### Decimal rounding parity

Every presentation rounding that Python performs with `round(x)` now goes
through `round_dec(x, 0)` (correctly-rounded fixed precision, ties to even)
instead of `f64::round`, which rounds halves away from zero. This fixed the G01
label (`48 min`, not `49`) and matches Python for direct/walk/ride distances and
per-leg duration minutes. `round_dec` remains the single implementation in
`bledi-transit-domain::fares`.

Live road/rail geometry is now wired for route legs, direct taxi and line
detail, and the geometry report (`geometry_complete`/`gaps`) is ported in
presentation; the parity corpus confirms both profiles. The <= 350 MB
resident-memory target is now met; remaining cutover gaps are the owner gates
above and full-fidelity verification needing a local Git LFS checkout because
CI receives an LFS pointer for `road_graph.npz` (the road fixture test skips
on the pointer). The catalog queries themselves are ported; see the catalog
rows above for the per-endpoint status and the byte-level comparison.

## R2 status

Domain port complete with Python parity evidence: 181 generated cases across
10 fixture files, 11 Rust parity tests at 1e-9. The Python domain still maps
`light_rail` to bus (stale); this port implements the owner's final decision
(`metro`) and the fixture test records the difference explicitly rather than
silently changing the baseline.

## Supply-chain note (R1c, owner gate)

`cargo deny check` is a blocking CI gate. Advisories found on the current
dependency trees are temporarily ignored in `deny.toml` with their RUSTSEC ids;
upgrading the affected crates is a separate owner decision under D10. Cargo
audit runs informationally in the same job and currently reports real findings
(recorded below, not hidden). The ignore list must be re-reviewed before cutover.

Resolved by the supply-chain upgrades (accounts only, 2026-11-29):
tokio 1.53.3 (`RUSTSEC-2026-0386`), url 2.5.9 (`RUSTSEC-2026-0592`),
sqlx 0.8.6 (`RUSTSEC-2024-0363`), plus transitive rustix/paste advisories
that disappeared with those upgrades.

Only `RUSTSEC-2026-0543` remains ignored: chrono is unmaintained with no
patched release and only affects accounts. The ignore carries crate, reason
and a 2027-02-28 review date.

Cargo-audit additionally reports two advisories in lockfile entries that are
not in the accounts target build (`RUSTSEC-2026-0459` libsqlite3-sys,
`RUSTSEC-2023-0071` rsa). They are recorded here, not suppressed: owner
decision needed before cutover on whether to exclude unused lockfile targets
or upgrade/remove the dependents.

## Accepted diffs

None. Any itinerary difference found during R3 replay must be recorded here
with the owner's approval before cutover. R0 Python-vs-self has zero diffs.

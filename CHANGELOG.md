# Changelog

## Unreleased — test(web): committed live route QA (Q1)

- `e2e/route-qa.mjs` (Playwright) runs against a real compose stack and covers
  the recorded G01 and R08 cases, 1280/375/320 viewports, Arabic RTL,
  keyboard-only planning, and intercepted 500 / empty / malformed / offline /
  slow / timeout responses. It writes gitignored screenshots and `results.json`
  under `artifacts/qa/`; `npm run e2e:stack` runs it from `apps/web-react`.
- Runs in the existing `e2e` workflow's `csp-browser` job after the stack is
  healthy (opt-in with the `e2e` label).
- Fixes the defects the run exposed, each with a test:
  - the selected card for the TGM says `TGM` (from the ride leg's line), not
    `Métro`, and `Metro`/`Métro` in the API label is replaced, not repeated;
  - error/empty/progress states were hidden by the `routes.length === 0`
    branch that is meant only for the "same place" hint;
  - the Arabic panel was pinned to the wrong edge (`end` in RTL is the left);
  - autocomplete results with a city suffix (`Tunis Marine · Tunis`) are now
    selectable by the browser script.
- Report with real pass/fail: `docs/reports/frontend-long-distance-qa.md`.

## Unreleased — fix(web): P0b routing polish

- `RouteOption` now stores `primaryMode` and `legKinds` explicitly;
  `modeWord`/`cardLabel` no longer parse the stable id. LedBoard colours use
  the stored mode. `modeInfo` distinguishes Métro from TGM only when the line
  id contains `tgm`; SNCFT train remains Train.
- `planRoutes` has a 30 s AbortController timeout, a distinct `timeout` state,
  caller cancellation for stale requests, and an honest retry button that
  cannot create a duplicate concurrent request. Progress message after 3 s.
- All routing status strings localised in FR/AR/EN.
- Geometry is now one segment per leg (`legGeometries`), never a concatenated
  polyline; MapView draws each leg separately.
- 10 routing tests (8 written first, failing before the fix), 38 web tests
  total; tsc clean.

## Unreleased — fix(docker): accounts build context

- `services/accounts/Dockerfile` now builds from the repository root so the
  shared `bledi-common` crate (`services/common`, introduced in R1b) is in the
  build context. `docker-compose.yml`, `.github/workflows/e2e.yml` and
  `.github/workflows/docker-release.yml` use the root context. Added a
  path-filtered `accounts-image` job in `rust.yml` that actually builds the
  image when `services/accounts/**` or `services/common/**` changes.
- Root cause of the unbuildable image passing CI: #101/#102 only ran `cargo`
  checks (fmt/clippy/test/deny/audit). No workflow built the Docker image, so
  the missing `bledi-common` path dependency was invisible until a local
  `docker compose build accounts`.

## Unreleased — P0 frontend routing reliability (reported bugs)

- `apps/web-react/src/routing.ts`: removed `fallbackRoutes()` entirely. A
  failed/empty/malformed backend response now yields an explicit `error`/
  `empty` result, never an invented bus/taxi journey, time or fare. No
  `modes_include` hardcoded subset, so metro/TGM and louage are plannable.
  Louage is keyed by the API's real `louaj`, never shown as Bus; metro/TGM and
  train are labelled separately; no raw line id is displayed. Times/fares are
  null when the API omits them, and fares are marked estimates. Geometry is
  taken only from real leg geometry; a missing-geometry notice is exposed.
- `App.tsx`/`labels.ts`/`LedBoard.tsx`: adapted to the honest contract; stable
  itinerary ids, honest status messages, planning decoupled from the display
  clock (no re-plan every 20 s).
- `MapView.tsx`: guards degenerate `fitBounds` boxes — the direct cause of the
  white screen on long-distance trips with no cached geometry.
- Real API fixtures (G01/R05/R08, 40 KB) and 3 regression tests; the tests
  failed before the fix and pass after. All 31 web tests green.

## Unreleased — H1/H2 fresh-clone friction

- `docs/quick-start.md`: `apps/web` -> `apps/web-react`; `git lfs install &&
  git lfs pull` before compose/tests. README documents the same, plus
  `scripts/check_lfs.py` (fails with instructions on untouched LFS pointers).
- 2 tests in `test_lfs_check.py`.

## Unreleased — R3c planner, itinerary metadata and overlay

- `bledi-transit-application::planner`: nine strategies, signature dedup,
  per-objective ranking, presentation fields, fares charged once per boarded
  line, estimated flag, and official-overlay wait replacement (tested: overlay
  changes the TGM boarding wait without editing any pinned seed).
- Planner presentation parity is 16/54 on the fastest fixture; the 38 diffs
  are recorded in decision 0004 for owner approval, not silently accepted.
- No strategy parallelisation yet (per the handoff).

## Unreleased — R3b Dijkstra core with dense state ids

- `bledi-transit-application::router::Search`: dense `(station, line)` state
  ids, explicit `(cost, station_id, line_id)` heap tie-break and Python's
  `cost >= best_cost` early termination. Boarding wait paid only when boarding
  or changing lines; transfer penalty only on a line change.
- Router parity test loads the 486 Python fixtures and reports identical/diff
  counts per strategy. Current core-search parity is partial (9-33 of 54 per
  strategy); all differences are recorded in decision 0004 and require owner
  approval. R3c must close the gap before cutover.

## Unreleased — R3a graph port with exact Python parity

- `bledi-transit-graph`: JSON seed loader with `Loader` trait (legacy/open +
  official overlay that replaces departures without editing pinned seeds),
  CSR adjacency, grid-based walk edges with Python's span rule and
  `other <= sid` dedup, and louage/taxi transfers in Python's exact order.
- `scripts/gen_graph_fixtures.py` records real Python counts and a per-station
  adjacency SHA-256. Rust test matches: 7470 stations, 6140 nodes with edges,
  46126 edges, identical sha256 and per-mode counts.
- `scripts/gen_router_fixtures.py` records 486 station-level cases (54 golden
  pairs x 9 strategies) with snapped station ids, lines, cost proxies and legs.

## Unreleased — R2 domain port with Python parity fixtures

- `bledi-transit-domain` now ports all nine Python domain modules: modes,
  tunables, fares, geo, textnorm, cities, stations, mode_defaults, timetable.
  f64 haversine with EARTH_RADIUS_M = 6371000.0 and the same formula; raw seed
  modes drive speed, canonical_mode folds rail to train, and light_rail/TGM
  are metro per the owner's final decision.
- `scripts/gen_domain_fixtures.py` generates 181 real cases in 10 small JSON
  files under `services/transit-rs/fixtures/domain/` by calling the Python
  domain functions. Rust tests load them and compare floats at 1e-9.
- One documented exception: Python still folds `light_rail` to bus; the Rust
  test records the baseline and asserts the owner-decided `metro` override.
- 11 parity tests + Python-spirit unit test; fmt and clippy -D warnings clean.

## Unreleased — accounts supply-chain upgrades

- `tokio` 1.53.3, `url` 2.5.9 and `sqlx` 0.8.6 (>= 0.8.1) in the accounts
  workspace; no application code changes were needed and all non-DB tests stay
  green (CI supplies DATABASE_URL for the DB store tests).
- `deny.toml` keeps only `RUSTSEC-2026-0543` as an ignore, now with crate,
  reason and a 2027-02-28 review date; it affects accounts only.
- Decision 0004 records the resolved advisories and the two remaining
  cargo-audit findings (libsqlite3-sys / rsa in optional sqlx lock entries).

## Unreleased — R1c Rust CI

- New `.github/workflows/rust.yml`: fmt, `clippy --all-targets --all-features
  -D warnings`, `cargo test` for accounts, common and transit-rs on Linux;
  cargo-deny + cargo-audit supply-chain job; and the same checks on Windows
  (io_uring feature stays inert there). rust-cache on every leg.
- `deny.toml`: explicit permissive license allowlist, no unknown registries;
  four RUSTSEC advisories temporarily ignored with documented ids, pending an
  owner-approved dependency upgrade (recorded in decision 0004).
- All workspace crates now declare `license = "MIT"` (matches the repo LICENSE).
- Local equivalents all pass (fmt, clippy, tests) in the three workspaces.

## Unreleased — R1b shared bledi-common crate

- New `services/common` (`bledi-common`): CORS rules (no `*`), fixed-window
  rate limiter, trust-proxy client-IP logic, error JSON helpers, env helpers.
  CORS/limiter/trust-proxy code and tests were **moved** from accounts, not
  rewritten; 10 tests live in the shared crate.
- `services/accounts` now depends on `bledi-common` and re-exports
  `bledi_http::cors` / `rate_limit` paths, so handlers and test meaning are
  unchanged. Config uses the shared trust-proxy predicate; error rendering uses
  the shared internal/rate-limited bodies. All non-DB accounts tests green;
  the postgres store tests still require `DATABASE_URL` (environment-only).
- `services/transit-rs` HTTP layer uses the shared CORS rules too.
- fmt/clippy -D warnings clean in all three Rust workspaces.

## Unreleased — R1a transit-rs workspace scaffold

- New `services/transit-rs` workspace with five crates: `bledi-transit-domain`,
  `-application`, `-graph`, `-http`, `-server` (mirrors `services/accounts`).
- Env config (`PORT`, `DATA_PROFILE`, `CONCURRENCY_LIMIT`), JSON tracing with
  request ids, graceful shutdown, `TimeoutLayer`, `ConcurrencyLimitLayer`, body
  limit, `/health` and `/ready`, and a `--healthcheck` subcommand (no curl).
- `tokio-uring` is an optional feature, off by default and gated to `cfg(unix)`
  so Windows `--all-features` stays clean. Graph files use `memmap2`.
- 4 unit tests; fmt/clippy -D warnings clean.

## Unreleased — parity fingerprint comparison by parsed shape

- `scripts/compare_parity.py`: fingerprinted large payloads (`/map/roads`,
  `/map/overlays`, `/map/rail`, `/network`) now compare parsed shape/counts
  (key order ignored); SHA-256 is a hint only, since serialisation of equal
  data may differ byte-for-byte. Count/key drift remains a regression.
- 1 new test in `test_parity_tools.py` covering equal shape + different hash
  and a count regression.

## Unreleased — accept performance targets

- Owner confirmed the section-2 targets in
  `docs/decisions/0004-rust-migration.md` as accepted as written; status changed
  from PROPOSED to ACCEPTED (values unchanged). Removed from owner gates.

## Unreleased — R0 parity corpus, baseline and comparator

### Added
- `scripts/parity_requests.py`: shared request list (54 golden pairs, 5 port-plan
  queries, 19 edge cases, 15 catalog endpoints) = 93 requests.
- `scripts/record_parity_corpus.py`: records real request/response pairs into
  gzipped JSONL under `tests/parity/` (734 KB). Bodies >200 KB stored as
  deterministic fingerprints (bytes + SHA-256 + shape) to keep the corpus small.
- `scripts/compare_parity.py`: structural comparator, key order ignored, float
  tolerance **1e-6** (relative+absolute), volatile timing/hash fields excluded;
  counts identical / accepted-diff / regression. Python-vs-self: 93/0/0.
- `scripts/bench_api.py`: cold+warm p50/p90/p99 per endpoint, startup/RSS support.
- `docs/reports/perf-baseline-python.md`: real fresh-process cold/warm numbers,
  machine details and exact commands. `tests/parity/perf-*.json` raw outputs.
- `docs/decisions/0004-rust-migration.md`: section-2 targets recorded as
  **proposed** (owner gate), plus R0 status.
- 6 tests in `test_parity_tools.py`.

## Unreleased — Track C README rewrite + D9 doc drift

### Changed
- Rewrote README to one screen: pitch, quick start, architecture diagram,
  services table, API overview, tests, data profiles, contributing, security,
  status/roadmap. "Data and licensing" is now three lines: code MIT, data
  sources/terms/status in `docs/provenance.md` + `docs/ATTRIBUTION.md`, dataset
  license still settled in `LICENSE.TODO`; OSM (© OpenStreetMap contributors,
  ODbL) and Transtu credited when used. No third-party site names remain in the
  README — every name is preserved unchanged in the dedicated docs.
- Created `docs/ATTRIBUTION.md` with all real source names (Tunismapper,
  BizerteConnect, Transtu/Transtu PDF, SNCFT/ONCF, RFR, Wikipedia,
  destination-tunis.fr, sncft.com.tn, ctn.com.tn, tunisair.com).
- D9 drift: `docs/data-gaps-and-next-steps.md` no longer says Transtu is offline
  (WP1 fetched all timetables; extraction pending); `docs/roadmap.md` records
  the Greater Tunis pilot box from `scripts/geo_config.py`.
- `scripts/check_doc_links.py` + CI step: all relative README/docs links resolve.
- `docs/decisions/0004-rust-migration.md` records the accepted plan and owner
  gates; `docs/agent-brief.md` points to it.

## Unreleased — Transtu official timetables WP1 (fetch + legibility)

### Added
- `scripts/fetch_transtu_timetables.py`: polite client — checks robots.txt,
  extracts image links and station labels from the live winter 2026-27 page
  (no URL pattern guessing), fetches sequentially with >=3 s delay and the
  handoff User-Agent, percent-encodes non-ASCII paths, and caches by SHA-256 in
  gitignored `data/official/_raw/` (never commits images).
- `data/official/transtu/manifest.json`: 18 real images, each with URL, label,
  byte size, SHA-256 and 787x984 dimensions; page URL, retrieval time, UA.
- `docs/reports/transtu-timetable-legibility.md`: all 18 images legible for
  HH:MM times; no OCR confidence number (Tesseract not installed) — visual
  assessment only. No extraction applied.
- `docs/decisions/0003-official-timetables.md`: owner stance, live `transtu.tn`
  domain, no reuse terms visible as of 2026-11-29, images stay unpublished.
- Corrected stale "site offline / transtu.com.tn" text in
  `research/data_sources/official-sources.md` and `docs/roadmap.md`.
- `.gitignore`: `data/official/_raw/`. 4 tests in `test_transtu_fetch.py`
  (test fixture embeds a valid 1x1 JPEG as base64 so CI needs no Pillow).

## Unreleased — matcher upgrades, pilot region, polygon geography (PR2)

### Changed
- `scripts/geo_config.py`: shared polygon-based Tunisia test and the owner's
  Greater Tunis pilot box (36.60, 9.95, 36.95, 10.45). Polygon excludes eastern
  Algeria/Italy/Libya; verified against all export stations and 12 known points.
  Pilot box excludes Sfax and Cap Bon (36.45 < south 36.60) — reported, not changed.
- `scripts/open_coverage_report.py`: stations match on any of name/name_fr/
  name_ar/name_en with accent/case/generic-word insensitivity and a configurable
  mode-equivalence map (metro~tram, train~rail, louage~louaj); lines match on
  (mode, ref) or >=50% stop overlap with same/equivalent mode. Governorate table
  (and its "unknown" bucket) replaced by a pilot-region breakdown. Name-indexed
  matcher is O(n) instead of O(n²).
- `scripts/diff_bbox_route_relations.py` and `scripts/verify_open_seed.py` now
  use the polygon test instead of the rectangle.
- Reports regenerated from the real export: stations 23.9% matched, lines 3.7%;
  bbox diff unchanged (35 shared, 32 bbox-only).
- New `tests/test_osm_matcher_upgrade.py`.

## Unreleased — converter: metro decision, grouping, real-id tests (PR1)

### Changed (owner decisions)
- `MODE_MAP`: `light_rail` → `metro` (TGM/Tunis light rail matches the legacy
  seed); genuine `tram` stays `tram`. `MODE_FLAGS` gains `light_rail=yes`.
- Station modes follow the routes that reference them (preferring metro/train
  at interchanges). No service changes were needed: Rust already models metro
  at 30 km/h with a 420 s wait cap (tram is 22 km/h, bus-family), WP4 defaults
  give metro 300 s headway, and golden-route hints already say `metro`.
- Master-less relations are grouped by (mode, ref or normalised name,
  normalised operator) into one line with direction variants from `from`/`to`
  tags; exact duplicates (same ref/from/to/stops) are merged; a line's stops
  cover all directions. Relations with no name/ref/operator are counted in
  `drop_counts.low_quality`, not emitted.
- Operators normalised: Transtu/TRANSTU/شركة النقل بتونس/نقل تونس → Transtu,
  RFR, SNCFT. `tags["ref"]` is kept as the line number.
- Real-export result: 4,103 stations, 19 lines (8 bus/7 metro/3 train/1 ferry),
  1 duplicate merged. Drops: unnamed 290, short 5, out-of-bounds 3, merged 0.
- New `tests/test_osm_converter_real_ids.py` uses the 12 real relation ids.

## Unreleased — preserve OSM route mode on generated lines

### Fixed
- `scripts/rebuild_seed_from_osm.py`: standalone route lines were emitted with
  a hard-coded `mode="bus"`, turning the 14 TGM/light-rail and intercity train
  relations into bus lines. The route's mode is now carried on each variant and
  the standalone line; generated seed modes are 11 bus / 14 tram / 4 train /
  1 ferry (was 30 bus).
- Regenerated `data/seed_open_source.json` and `docs/reports/open-data-coverage.*`
  from the corrected seed. Drop counts unchanged: unnamed 290, short lines 5,
  out-of-bounds 3, duplicates merged 0; `verify_open_seed.py` OK.
- Regression test added.

## Unreleased — real open-data coverage report

### Changed
- Regenerated `docs/reports/open-data-coverage.{md,json}` from the REAL export
  manifest (no synthetic marker): 7,452 legacy vs 4,206 open stations, 525
  matched (7.0%); 379 legacy vs 30 open lines, 0 matched. Top-30 missing lines
  listed by stop count. The 0% line match reflects different line keys (open
  lines have empty `number` and Arabic/TGM names; legacy uses numbers/SNCFT
  labels) — reported as-is, not papered over.
- `.gitignore`: `data/open/` (generated profile files) is ignored like the raw
  export; rebuild with `scripts/open_pipeline.py`.

## Unreleased — OSM bbox vs export route diff (docs only)

### Added
- `scripts/diff_bbox_route_relations.py`: read-only matcher on OSM relation id
  between the bbox reference GeoJSON (`<Downloads>/67.geojson`) and the gitignored
  export; reports ids in both, ids only in each side (name/name:fr/ref/operator/
  route type/centre), centre-inside-Tunisia-box, and counts by route type.
- `docs/reports/osm-bbox-route-diff.{md,json}`: generated report. 67 bbox
  relations, 35 in the export, 35 in both, 32 only in the bbox (29 inside the
  Tunisia box), 0 only in the export. The report states plainly that many
  Tunisian relations missing from the area-based query means the query should
  change — the owner's decision.
- `.gitignore`: `data/osm_overpass/bbox_*` keeps reference exports out of git.

## Unreleased — OSM converter handles real Overpass Turbo GeoJSON export

### Fixed
- `scripts/rebuild_seed_from_osm.py`: `elements()` now normalises Overpass Turbo
  GeoJSON (flat tags on `properties`, `[lon,lat]` coordinates, `node/<id>`, route
  membership via `@relations`) to Overpass-shaped nodes/relations, so the real
  gitignored export can be converted without any manual rewrite.
- `MODE_MAP` now covers `light_rail`→tram (TGM) and `trolleybus`→bus, both in
  the owner-validated query. Previously 14 TGM/light-rail relations were
  silently dropped; 30 lines are built instead of 16.
- Unsupported route modes are now counted (`dropped_unsupported_mode:*`) instead
  of being silently dropped.
- All four named drop counters are always reported (including zeros): unnamed
  stops, one-stop lines, out-of-bounds nodes, duplicates merged.
- Added `data/seed_open_source.json`, the ODbL-licensed derived open seed
  (4206 stations, 30 lines) consumed by the provenance gate and open pipeline,
  and 3 converter regression tests.

### Real-export drop counts
`python scripts/rebuild_seed_from_osm.py` on `data/osm_overpass/tunisia_pt.json`:
unnamed stops 290; one-stop lines 5; out-of-bounds nodes 3; duplicates merged 0.
`python scripts/verify_open_seed.py`: OK, 4206 stations, 30 lines, all ODbL.

## Unreleased — Overpass query file, retryable errors, import mode

### Changed
- `scripts/overpass_query.ql` is now the single source of truth for the Overpass
  QL; `scripts/fetch_osm_export.py` and the manifest both read it. The query is
  the owner-validated Overpass Turbo query (route relations by mode, route
  members, station-type stops).
- `RETRYABLE_STATUS` now includes 502 and 503 (one retry with backoff, then the
  next endpoint); `OVERPASS_ENDPOINTS` (comma-separated) overrides the defaults.
- `--from-file PATH [--query-file PATH]` validates an existing export with the
  same checks as a live fetch (error remark, timestamp, min stop nodes/route
  relations), accepts Overpass JSON and Overpass Turbo GeoJSON, copies it to the
  gitignored export path and writes the manifest with the real query text,
  timestamp, counts, SHA-256 and `"source": "manual overpass-turbo"`. A rejected
  file never produces a manifest.
- Tests: endpoint override, 502/503 retry, from-file accept (real GeoJSON shape)
  and reject (old louage export shape), manifest contents.

## Unreleased — Overpass HTTP error handling fix

### Fixed
- `scripts/fetch_osm_export.py`: `HTTPError.status` is a read-only property;
  setting it raised `AttributeError` and aborted the fetch before the retry/fallback
  logic could run. `FetchError` now carries `status` explicitly, so a 502/504 is
  handled as a retryable endpoint failure and the next endpoint is tried.
- Added two regression tests (status carried on `FetchError`; `_fetch_once`
  wraps `urllib.error.HTTPError` without `AttributeError`).

## Unreleased — open-data cutover WP6 (golden routes + comparison)

### Added
- `tests/golden_routes.json`: 54 pairs (≥40) across TGM/metro/rail/louage/bus
  and mixed/edge cases, including Tunis Marine → Marsa Plage. Proposed by
  Claude, validated against the legacy seed (all 108 endpoints snap within
  150 m); still awaiting owner confirmation of the pair set.
- `scripts/compare_profiles.py`: runs every pair through two profile URLs and
  reports resolution, duration ratio, transfers and legacy-only failures.
- 3 tests in `services/transit/tests/test_compare_profiles.py`.

## Unreleased — open-data cutover WP5 (open profile, side by side)

### Added
- `docs/data-schemas.md`: exact file names/shapes read by the Rust and Python
  services, derived from `graph.rs`, `main.rs`, `seed_files.py` and the Dockerfiles.
- `scripts/open_pipeline.py`: converts `seed_open_source.json` into the mirrored
  `data/open/` files without switching any service.
- `scripts/check_provenance.py`: enforcing for `open` (zero `unknown-third-party`),
  informational for `legacy`; wired into `data-pipeline.yml`.
- `DATA_PROFILE` env (default `legacy`) passed to both services in compose.
- 6 tests in `services/transit/tests/test_open_pipeline.py`.

## Unreleased — open-data cutover WP4 (per-mode defaults + estimated flag)

### Added
- `services/transit/src/bledi_transit/domain/mode_defaults.py`: declarative
  per-mode headway/speed/fare defaults, every value marked `estimated: true`
  with its source; official-public lines override via explicit step markers.
- Itinerary API responses now carry `estimated`, surfaced as a small badge with
  localized text (FR/AR/EN) on route cards in the React UI.
- 5 tests in `services/transit/tests/test_mode_defaults.py`.

## Unreleased — open-data cutover WP3 (coverage report)

### Added
- `scripts/open_coverage_report.py`: reproducible legacy-vs-open station/line
  coverage report (configurable 150 m match, normalised names, same-mode
  station match, per-mode/governorate breakdowns, top-30 missing lines by stop
  proxy) writing `docs/reports/open-data-coverage.{md,json}`.
- 6 tests in `services/transit/tests/test_open_coverage_report.py`. The committed
  report was generated from a synthetic fixture and is explicitly marked as
  NOT a real coverage assessment (no Overpass export on disk).

## Unreleased — Overpass fetch hardening (open-data cutover STEP 1)

### Fixed
- `scripts/fetch_osm_export.py`: treat Overpass error/timeout/out-of-memory
  remarks as failures even on HTTP 200; require minimum stop-node/route-relation
  counts (50/10) before writing anything; narrow `node["railway"]` to station
  types; require `OVERPASS_CONTACT` for the User-Agent; one Retry-After-aware
  retry on 429/504 per endpoint; manifest written only on full success.
- Added 10 hardening tests in `services/transit/tests/test_osm_fetch_hardening.py`.

## Unreleased — open-data cutover WP2 (converter fixes + validator)

### Fixed / Added
- Rewrote `scripts/rebuild_seed_from_osm.py` per review findings 1–8: mode from
  standard OSM flags, stop_area duplicate merging with all OSM ids kept,
  complete `lines_served` via an index, route_master direction grouping,
  short-line dropping with counts, unnamed-stop flags, Tunisia bounds/type/duplicate
  sanity checks, and louage source metadata in the manifest.
- Added `scripts/verify_open_seed.py` (schema, unique ids, stop resolution,
  bounds, license allowlist `odbl`/`official-public`) and 15 new tests
  (8 converter + 7 validator) in `services/transit/tests/`.

## Unreleased — open-data cutover WP1 (reproducible fetch)

### Added
- `scripts/fetch_osm_export.py`: one-request Overpass fetch of Tunisia public
  transport by ISO code (with `route_master` and way recursion), retrying the
  Kumi and main endpoints, writing a gitignored export and a committed manifest
  (query, OSM base timestamp, element counts, SHA-256).
- `data/osm_overpass/manifest.json` template and `services/transit/tests/test_osm_fetch.py`
  (5 tests). No raw export is committed.

## Unreleased — cleanup M4 (retire legacy SvelteKit app)

### Changed
- `scripts/build_transport_catalog.py` now writes `data/derived/transport_catalog.json`
  (repo-relative `BASE`); moved the committed catalog there and repointed the
  CI type-checked `scripts/final-verify.py` at it.
- Archived the 17 one-off `data.ts`/repair scripts into `archive/scripts-oneoff/`.
- Moved `apps/web` to `archive/web-sveltekit/`; removed its `.gitignore` entries
  and updated `docs/architecture.md` and `docs/media-upload-design.md`.

## Unreleased — cleanup M2 (data audit and archive)

### Changed
- Added `scripts/audit_data_usage.py` (read-only reference report for every
  file under `data/`) and pasted its output in the PR.
- Deleted `data/stations_stops_bus_numbers.json` (12.9 MB, zero references).
- Archived the two obsolete seed snapshots into `archive/data-pipeline-history/`
  with a README, and documented the canonical seed chain in `data/SOURCES.md`.

## Unreleased — cleanup M6 (hard-coded paths)

### Changed
- Replaced hard-coded absolute Windows user paths in kept scripts and tools
  with repo-relative `Path(__file__).resolve().parents[1|2]` and
  `Path.home()/Downloads/...`; updated historical doc references too.
- Archived 17 one-off repair scripts (no CI references) into
  `archive/scripts-oneoff/` with a README.
- Added `scripts/check_no_local_paths.py` and wired it into `data-pipeline.yml`
  so a local path cannot return in tracked code/docs.

## Unreleased — cleanup M5 (root clutter)

### Changed
- Moved the historical phase/design reports from the repo root into
  `docs/reports/` (raw JSON snapshots into `docs/reports/data/`) and linked
  them from `docs/roadmap.md`. Updated `scripts/phase3a_trace.py` and
  `scripts/phase3c_verify.py` to write to the new locations.

## Unreleased — fixes handoff PR 4 (M1)

### Fixed
- Replaced wildcard `https:` in CSP `img-src`/`connect-src` with the exact
  Maptoolkit/Mapterhorn/Fonts hosts used by the dark style.
- Added `e2e/csp-smoke.mjs` and documented the allowlist in
  `docs/architecture.md`. `unsafe-inline` in `style-src` was tested and kept:
  the route UI uses inline style attributes.
- Extended browser verification with `e2e/csp-browser.mjs`: drives the map
  (load, zoom in/out, pan to Tunis/Sfax/Djerba), language switching FR/AR/EN,
  and a route draw/clear, asserting zero `securitypolicyviolation` events and
  console CSP errors. Wired into the opt-in `e2e` workflow as `csp-browser`.

## Unreleased — fixes handoff PR 5 (transit trust proxy)

### Fixed
- `docker-compose.yml`: `transit` now sets `TRUST_PROXY_HEADERS=1`, so its
  rate-limit backstop keys on the gateway-overwritten `X-Forwarded-For`
  instead of pooling every user behind the gateway container IP.
- `install_rate_limit` logs the effective `trust_proxy` value once at startup
  (`rate limit: trust_proxy=...`) so a misconfiguration is visible in logs.
- Docs clarified that `TRUST_PROXY_HEADERS` is not accounts-only.
- Added `services/transit/tests/test_compose_config.py` and expanded
  `test_rate_limit.py` with proxy trust, health-exemption and idle-key cases.
- Added `pyyaml` to the transit dev extras and regenerated the hashed dev
  lockfile so the compose-config guard also runs in CI.

## Unreleased — fixes handoff PR 3 (H4)

### Fixed
- Nominatim adapter: contact from `NOMINATIM_CONTACT` (fail startup in
  production when unset), lock-protected 1 s throttle, 5 s configurable
  timeout, LRU+TTL cache, and 30 s negative caching of failures.
- Removed unused `geocodePlaces()` from the React app so address search can
  never run as-you-type against the public Nominatim instance.
- Added `services/transit/tests/test_nominatim.py` (6 tests).

## Unreleased — fixes handoff PR 2 (H1)

### Fixed
- Transit rate limiter: per-IP buckets use `deque` with idle-key deletion
  instead of O(clients) list rebuilds; `X-Forwarded-For` is trusted only when
  `TRUST_PROXY_HEADERS=1`, taking the gateway-overwritten first entry.
- Health endpoints are exempt from both gateway and service rate limits.
- Gateway (`nginx.conf`) now rate-limits `/api/` at 10 r/s with burst 20,
  keyed on the real client IP, returning 429.
- Added `services/transit/tests/test_rate_limit.py` (5 tests).

## Unreleased — fixes handoff PR 1 (H2/L1/L2)

### Fixed
- `docker-compose.yml`: `transit-routing` is no longer published on host port
  8081 (`expose` only); `/routing/` still works through the web gateway.
- `services/transit/Dockerfile`: HEALTHCHECK now probes `/api/v1/health`,
  matching compose and the application.
- `docker-compose.yml`: removed `transit`'s `depends_on: db` (the transit
  service has no database dependency).
- Added `tests/test_infra_alignment.py` regression tests for all three.

## Unreleased — multi-objective routing, mode filters, station & line detail

Implements `ROUTING_FIX_INSTRUCTIONS.txt` (Parts A–F).

### Added

**`GET /api/v1/route/plan`** — the main routing endpoint. Multi-objective,
mode-filtered, returns up to 8 **distinct** labelled itineraries.

| Param | Default | Notes |
|---|---|---|
| `modes_include` | all | csv, e.g. `bus,metro,train` |
| `modes_exclude` | none | csv, e.g. `train,metro` — **hard filter** |
| `objective` | `fastest` | `fastest` \| `cheapest` \| `fewest_transfers` |
| `max_transfers` | unset | cap on line changes |
| `max_walk_m` | unset | caps access + egress walk |
| `max_itineraries` | `3` | 1..8, deduped |

**`GET /api/v1/stations/{id}`** — every line serving a stop, built from the
line→stops index (not the station's direction-oriented `lines_served`
fragments). 404 on unknown id.

**`GET /api/v1/lines/{id}`** — now returns ordered stops plus `geometry`,
`geometry_complete`, `geometry_segments[]` and `gaps[]`. A single straight line
across the country is never fabricated: missing track is reported per stop pair.

**Tests** — `tests/test_routing_objectives.py` (38 tests) and
`tests/test_api_endpoints.py` (23 tests), plus fixtures in `tests/fixtures/`.

### Changed

- **Mode taxonomy flattened.** `metro` was folded into `RAIL_MODES` with
  `train`, making "no metro, trains are fine" inexpressible. Modes are now flat
  and independently selectable: `bus`, `tram`, `metro`, `train`, `louaj`,
  `taxi`, `walk`. The legacy `FAMILIES` layer is retained for the older
  family-based endpoints.
- **Fare model documented** in `routing.FARE_DINARS` (base DT + DT/km), charged
  **once per boarded line**. It never returns `null`, so `cheapest` is always
  rankable.
- Steps now report the user-facing mode; speed/wait lookups still use the raw
  seed mode internally.

### Fixed

- **Fare was charged once per graph edge.** An itinerary expands one step per
  stop, so a 30-edge train ride was quoted at ~122 DT instead of ~7. A bus+train
  Tunis→Sousse trip now prices at 25.75 DT.
- **All three objectives returned the same single option.** Dedup keyed on
  every stop, so a journey never matched itself as "distinct". The planner now
  runs several *strategies* (unfiltered, high-transfer-penalty, bus-only,
  rail-only, metro-only, train-only) and merges distinct results — re-weighting
  one Dijkstra cannot produce a different journey when one option dominates
  every axis.
- **`modes_exclude` was ignored by the two unfiltered strategies**, so an
  excluded mode could still appear. Every strategy now derives from the user's
  filter.

### Known limitations

- Rail and long-distance bus **track geometry is still missing** from
  `data/route_geometry.json`; those legs report explicit `gaps[]` rather than a
  fabricated line. A metro+bus OD inside Tunis and Tunis→Sousse are the cases
  where multiple objectives are actually distinguishable — for purely
  intercity ODs, rail dominates and one option is genuinely correct.
- One 125 m walk in central Tunis still falls back to a two-point line: its
  endpoints land in two disconnected OSM foot fragments (pre-existing, from the
  road-routing work, unrelated to this ticket).

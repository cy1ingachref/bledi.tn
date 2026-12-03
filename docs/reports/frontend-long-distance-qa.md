# Frontend long-distance QA (Q1)

Real browser results against the local compose stack, not a fixture-only test.

| | |
|---|---|
| Code commit | `90d53e4ddbe5e0a3930b0f5490f01c3f748ddc5d` |
| Local run | 2026-11-30T21:31:27Z |
| Base | `http://127.0.0.1:8080` (gateway -> `bleditn-web-1`) |
| Node | v22.17.0 |
| Command | `cd apps/web-react && npm run e2e:stack` |
| Script | `e2e/route-qa.mjs` (Playwright, Chromium, headless) |
| Local result | **13/13 passed** |
| CI result | **13/13 passed** (`csp-browser` job, [run 46517676473](https://github.com/cy1ingachref/bledi.tn/actions/runs/46517676473)) |
| Q1b result | **14/14 degraded** and **14/14 live geometry** (see [Q1b](#q1b--live-geometry-in-the-compose-stack)) |

The stack was already running (`docker compose` services `web`, `transit`,
`transit-routing`, `accounts`, `db` all healthy). The script never reads the
recorded JSON fixtures: the happy-path assertions come from live
`/api/v1/search` and `/api/v1/route/plan` responses. Request interception is
used only for the failure cases.

Artefacts (screenshots, `results.json`, `summary.md`) are written to
`artifacts/qa/`, which is gitignored. The full run summary is reproduced below.

## Cases

| Case | Result | What was actually observed |
|---|---|---|
| G01 Tunis Marine -> Marsa Plage (recorded G01; queue calls it La Marsa) | PASS | Selected option `TGM · 1 h 01 · direct`; first step `Prenez le TGM ...`; no `Métro` label; no geometry notice; **17 real route segments drawn**. See the destination note below. |
| R08 Tunis Ville -> Sfax | PASS | Selected option `Louage · 2 h 55 · direct`; first step `Prenez le louage ...`; step names `Sfax - Gare Routière`; geometry notice visible; **0 route and 0 walk segments** (no straight line); no raw line id anywhere in the page text. |
| Viewport 1280x900 | PASS | No horizontal overflow before or after planning; departure input inside the viewport; route cards and steps rendered. |
| Viewport 375x812 | PASS | Same checks at mobile width; bottom sheet layout, no overflow. |
| Viewport 320x568 | PASS | Same checks at the narrowest supported width; no overflow. |
| Arabic RTL at 1280 | PASS | `html[dir=rtl]`, `html[lang=ar]`, panel `dir=rtl`, sidebar mirrored to the right edge, Arabic welcome text and Arabic route/steps. |
| Keyboard navigation | PASS | Tab reached both place inputs and a popular-trip button; Enter planned a real route. Six labelled controls were traversed in the sampled order (inputs + chip). |
| Failure: HTTP 500 | PASS | Server-error state shown; error text `Le service de routage a échoué`; one retry button; after removing the interception, retry rendered the live route. |
| Failure: empty itinerary | PASS | `Aucun itinéraire trouvé` shown; zero route cards. No invented taxi/walk fallback. |
| Failure: malformed JSON | PASS | `Réponse de routage invalide` shown; zero route cards. |
| Failure: offline | PASS | Network-error state shown; after going back online, retry rendered the live route. |
| Failure: slow network | PASS | After a 4.5 s held response, the 3 s progress message `Recherche du trajet…` was visible, then the real route rendered. |
| Failure: request timeout | PASS | Request held open; after the client's 30 s deadline, `Le routage a mis trop de temps à répondre` was shown and no route was rendered. |

## La Marsa vs Marsa Plage (recorded G01)

The queue names the case "Tunis Marine to La Marsa". The recorded G01 fixture
(`apps/web-react/src/__fixtures__/route-plan/G01.json`) ends at
`36.8830424, 10.333452`, which is the stop `Marsa Plage` (`marsa_plage`) in
the commune of La Marsa. The script selects that stop, so the assertion is
against the recorded response; it does not silently substitute the `La Marsa`
place.

For completeness, the literal popular chip (`tunis-marine` -> `la-marsa`,
`36.7997,10.1882` -> `36.8822,10.3240`) was queried during this work and does
**not** meet the "geometry complete" expectation:

- first itinerary `Metro · 1 h 18 · direct`, `geometry_complete: false`,
  2 gaps (`Marcher 416 m ... TUNIS MARINE`, `Marcher 846 m ... destination`);
- the `La Marsa` place (`36.8782,10.3247`) gives `Metro · 1 h 13 · direct`,
  `geometry_complete: false`, 1 gap.

The recorded G01 is the passing, recorded case. The un-curated `La Marsa`
place variant was a known geometry gap at Q1, was **not** asserted as passing,
and was not counted in the 13/13.

**Owner decision (Q1):** accept the recorded G01 (Marsa Plage stop) as the Q1
case. Q1b then made the literal chip a first-class, geometry-aware QA case in
both modes; its live-geometry result is recorded below. Nothing in the data was
edited to make either case pass.

## Console errors

The harness collects every `console.error` and `pageerror` per case and fails
the case on anything not explicitly expected.

- Happy-path cases (G01, R08, viewports, RTL, keyboard): **zero** console
  errors and **zero** `pageerror`.
- Failure cases: only the injected network/HTTP errors are allowed. No
  `pageerror` occurred in any case.

## Evidence before the fixes

The script is the failing test. Its first runs exposed real defects, which are
fixed in the same commit only after being reproduced:

```
FAIL  G01 Tunis Marine to Marsa Plage (TGM, complete geometry) — autocomplete has no stop named "Tunis Marine" for "Tunis"
FAIL  R08 Tunis Ville to Sfax (Louage, geometry gap, no straight line) — autocomplete has no stop named "Tunis Ville" for "Tunis"
FAIL  Arabic RTL at 1280 — sidebar is not mirrored to the right edge (x=16)
FAIL  Failure: HTTP 500, retry recovers — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: empty itinerary — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: malformed JSON — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: offline, retry recovers — locator.innerText: Timeout 30000ms exceeded.
```

Two were product defects, not test problems:

1. The selected G01 card said `Métro`; only the steps said `TGM`. The primary
   mode was taken from `modes_used` (`["metro"]`) instead of the ride leg's
   line id (`metro_56_tgm`). Fixed in `routing.ts`, with tests in
   `routing.test.ts` and `labels.test.ts`.
2. Every error/empty/progress state was hidden by a `routes.length === 0`
   branch intended for the "pick two different places" hint. Fixed in
   `App.tsx` by testing the same-place condition directly.

The RTL failure was also a product defect: the panel used `end-4` in RTL,
which is the left edge. It now uses `start-4`, which is left in LTR and right
in RTL.

The remaining failure was the QA harness itself: the autocomplete rows carry a
city suffix (`Tunis Marine · Tunis`), and the map style/sources load
asynchronously, so the first G01 run read the route source too early. The
matcher now accepts the suffix and the geometry assertions wait for the source.

## CI follow-up

The first CI run (at `dc7247d`) reached 12/13. The only failure was the
slow-network case:

```
FAIL  Failure: slow network shows progress then succeeds — locator.innerText: Timeout 30000ms exceeded.
  - waiting for locator('[data-testid="plan-progress"]')
```

The 4.5 s held response left too small a window to read the 3 s progress
message before the real response replaced it; the local machine won the race,
CI did not. The hold is now 9 s (`90d53e4ddbe5e0a3930b0f5490f01c3f748ddc5d`), and CI at that commit passed
13/13. This is why the final CI result above is cited separately from the
initial local run.

## Artefacts from the passing run

Gitignored, on the machine that ran the check:

- `artifacts/qa/g01-...--tgm.png`
- `artifacts/qa/r08-...--louage-gap.png`
- `artifacts/qa/viewport-{1280x900,375x812,320x568}--route.png`
- `artifacts/qa/arabic-rtl-at-1280--rtl-route.png`
- `artifacts/qa/keyboard-navigation-plans-a-trip--keyboard-route.png`
- `artifacts/qa/failure-{http-500,empty-itinerary,malformed-json,offline,slow-network,request-timeout}-...png`
- `artifacts/qa/results.json`, `artifacts/qa/summary.md`

## Scope and limits

- **CI.** The same script runs in the opt-in `End to end` workflow
  (`csp-browser` job) after the stack is healthy. The QA work landed on main as
  squash commit `90d53e4ddbe5e0a3930b0f5490f01c3f748ddc5d` (PR #112); the
  original branch commit `3029d1b` is not in main's history. The run passed
  13/13; the earlier `dc7247d` failure and its fix are recorded above.
- **Map hosts.** G01 reports `17 drawn segments` only after MapLibre loads the
  style and tile hosts the app already uses. On this machine the style took
  about 20 s per fresh browser context; the geometry wait is 90 s. Other cases
  do not wait for the map and do not depend on it.
- **Not run:** no case from the queue was skipped. No credentials, private
  hosts, or non-map third-party hosts were contacted.

## Q1b — live geometry in the compose stack

Owner decision: accept the recorded G01 (Marsa Plage stop) as the Q1 case; the
La Marsa chip gap is real and demo-blocking. Hard rules kept: no fabricated
data, no temp scripts, canonical results only, author Achref Ferjani
<cy1ingachref@gmail.com>, merge only on green CI, stop before Q2.

### 1. Root cause and the environment that recorded `tests/parity/`

Confirmed, not assumed:

- `services/transit/Dockerfile` copies `rail_graph.npz` but **not**
  `road_graph.npz` (153 MB LFS object). `docker-compose.yml` sets no
  `ROAD_GRAPH_PATH`. `Config.from_env()` therefore resolves the default
  `/app/data/road_graph.npz`, `load_graph()` returns `None`, and
  `GraphPathGeometry` runs with `_road is None`; road legs fall back to cached
  geometry (never a fabricated straight line).
- Transit startup log (compose container, degraded mode):

  ```
  WARNING:bledi.routing:road routing: no graph at /app/data/road_graph.npz; road legs fall back to straight lines. ...
  INFO:bledi.routing:rail geometry: rail_graph.npz loaded in 0.0s (26179 nodes, 55352 edges)
  ```

  So the road graph was **not** loaded in the compose stack; the rail graph was.
- `tests/parity/manifest.json` records `base_url: http://127.0.0.1:8000` at
  2026-11-29T08:40:58Z. The only log of a process on that exact address,
  `logs/backend-8000.log` (last written 2026-11-25T21:48Z), shows
  `graph road_graph.npz loaded in 4.8s` — but it predates the recording by four
  days and is a **different** local uvicorn process, so it is not proof of the
  recording environment.
- Direct replay of all 54 `corpus_golden` requests (comparing
  `geometry_complete` + `gaps`, key order canonicalised): **52/54 matched a
  no-graph container**, only 13/54 matched a graph-mounted container. The two
  mismatches against the no-graph container (R03, R16) have an empty recorded
  itinerary list and are unrelated to geometry flags. Conclusion:
  **`tests/parity/` was recorded with the road graph NOT loaded (degraded
  geometry mode)**; the rail graph was loaded.

### 2. Opt-in live geometry, visible health and startup warning

- New `docker-compose.geometry.yml` mounts `./data/road_graph.npz` read-only at
  `/app/data/road_graph.npz` and sets `ROAD_GRAPH_PATH`. Start with
  `docker compose -f docker-compose.yml -f docker-compose.geometry.yml up -d`.
- `README.md` and `docs/quick-start.md` now document `git lfs pull` (plus
  `scripts/check_lfs.py`) and the extra cost: ~153 MB on disk and ~530 MB
  resident memory in the transit container, per the measured R0 baseline.
- `GET /api/v1/health` gained `road_graph`, `rail_graph` (`loaded` / `missing`)
  and `geometry_mode` (`live` / `degraded`). Verified live values:

  | Mode | `road_graph` | `rail_graph` | `geometry_mode` |
  |---|---|---|---|
  | default compose | `missing` | `loaded` | `degraded` |
  | with geometry override | `loaded` | `loaded` | `live` |

- Startup now logs an explicit consolidated WARNING naming the missing graph
  and the override command, in addition to the per-graph warning. Tested in the
  running container; no WARNING is logged in live mode.
- The image itself is unchanged apart from the service code; the default stack
  remains degraded, so nothing starts requiring LFS.

### 3. Geometry-aware `e2e/route-qa.mjs` — real runs

The script reads `/api/v1/health` first (not a fixture) and records the mode in
`results.json` / `summary.md`. R08 and the La Marsa chip assert
`geometry-complete` only when `geometry_mode == "live"`; otherwise they assert
the gap notice and that drawn segments correspond exactly to legs that really
carry geometry (a gap leg is never drawn).

| Run | Mode | Command | Result | Evidence |
|---|---|---|---|---|
| 2026-12-01T08:53:42Z | degraded (default compose) | `node e2e/route-qa.mjs http://127.0.0.1:8080 --out artifacts/qa/degraded` | **14/14 passed** | `artifacts/qa/degraded/{results.json,summary.md}` |
| 2026-12-01T08:55:48Z | live (geometry override) | `node e2e/route-qa.mjs http://127.0.0.1:8080 --out artifacts/qa/live` | **14/14 passed** | `artifacts/qa/live/{results.json,summary.md}` |

Both runs used Node v22.17.0, the local gateway `http://127.0.0.1:8080`, and
baseline commit `13bd2c8` (the Q1b edits were uncommitted at run time).
Selected case details:

| Case | Degraded | Live |
|---|---|---|
| G01 Tunis Marine → Marsa Plage | `TGM · 1 h 01`; no notice; 17 drawn segments | unchanged: `TGM · 1 h 01`; no notice; 17 drawn segments |
| R08 Tunis Ville → Sfax | `Louage · 2 h 55`; notice; 3 gaps; 0 route / 0 walk segments | `Louage · 3 h 25`; **geometry complete**; 3 route + 2 walk segments, no notice |
| La Marsa chip (`popular-trip` #0) | `TGM · 1 h 18`; notice; 2 walk gaps (416 m at Tunis Marine, 846 m at destination); 18 cached route + 1 cached walk segment, none for the gaps | `TGM · 1 h 24`; **geometry complete**, 0 gaps; 20 route + 3 walk segments, no notice |

The live R08 duration change (2 h 55 → 3 h 25) comes from real road routing
distances, not from a fixture. Artefacts are gitignored screenshots under the
two `artifacts/qa/` subdirectories.

### 4. La Marsa chip with live geometry — no residual defect

The two degraded walk gaps are resolved by the foot graph, with polylines from
the main-road overlay returned by the API (live response, `max_itineraries=6`):

| Walk leg | Degraded | Live |
|---|---|---|
| `36.7997,10.1882` → `36.8002,10.19283` (Tunis Marine) | gap, 416 m straight, `no_cached_geometry` | 9 points, 649 m routed, endpoints exactly at the two coordinates |
| `36.8830424,10.333452` → `36.8822,10.3240` (destination) | gap, 846 m straight, `no_cached_geometry` | 8 points, 1080 m routed, endpoints exactly at the two coordinates |

The third walk leg (111 m between two stops) already had cached geometry in
both modes. The selected live itinerary reports `geometry_complete: true` and
`gaps: []`. **There is no walk-leg gap left to diagnose and no data defect to
report**; snapping cutoff and foot-graph connectivity were sufficient for these
two endpoints. No data file was changed.

### 5. Parity corpus tag and Q1c re-record

Q1b only tagged the old manifest; the owner then approved Q1c, so the canonical
corpus was re-recorded from current main (`b7e864c`) in two tagged sets:

| Set | Road graph | Recorded at | Self-replay |
|---|---|---|---|
| `tests/parity/degraded/` | missing | 2026-12-01T16:04:17Z | 93 identical, 0 accepted, 0 regressions |
| `tests/parity/live/` | loaded | 2026-12-01T16:08:30Z | 91 identical, 2 accepted, 0 regressions |

Both manifests record `commit_sha`, `DATA_PROFILE=legacy`, `geometry` and
`recorded_at`. The old `tests/parity/` R0 corpus is retained as the historical
baseline. In `live` mode `scripts/compare_parity.py` compares polyline endpoints
exactly (within 1e-6) and path length within **1%**, never point-by-point, and
classifies every difference (`intermediate_points_differ`, `geometry-derived`,
`endpoint_mismatch`, `path_length_drift`, others). The two accepted live diffs
were resampled intermediate vertices with matching endpoints and length plus a
0.1 s derived-timing rounding drift. Full corrected completeness figures and the
note that the earlier "27 of 54" figure was a degraded-mode artifact are in
[decision 0004](../decisions/0004-rust-migration.md#q1c--two-geometry-tagged-corpora-2026-12-01).

### CI and process

`.github/workflows/e2e.yml` is deliberately unchanged: it starts the base
compose stack, so CI stays in `degraded` mode and asserts the honest gap notice.
Its checkout already uses `lfs: true`, so switching CI to live geometry is a
one-line override change if the owner asks for it. No commit, push or merge was
made; merge remains conditional on green CI. No data file was edited, and no
temporary scripts were created — all reproduction used committed scripts,
`docker compose`, and direct API/browser calls.

**STOP: awaiting owner decision before Q2.**

## Q2 — degraded-mode La Marsa chip walk gaps

**Owner decision:** fix the walk gaps in the default/degraded stack at code
level; do not edit data.

### Root cause

Access/egress walks in `application/routing/itinerary.py` called only
`paths.road(..., "foot")`. Without the road graph that returns `None`, and
unlike station-to-station walks they never consult a cache or a foot bridge.
`walk_geometry.json` is keyed by station pairs and has no entry for an arbitrary
chip coordinate to a stop; `taxi_geometry.json` has only eight coordinate pairs,
neither of which is one of these walks. The two legs were therefore drawn as
straight lines and reported as gaps: 416 m (`36.7997,10.1882` → Tunis Marine)
and 846 m (Marsa Plage → `36.8822,10.3240`).

### Fix (code only)

- `adapters/graphs/overlay_foot.py` (new) indexes the shipped
  `data/map_roads.geojson` as a lightweight undirected **foot** graph using the
  existing snapping/A* and `road_route` code. It excludes motorway/trunk ways,
  snaps within 250 m, and returns `None` when no connected main road exists — no
  geometry is invented.
- `GraphPathGeometry.road()` uses this overlay only for `mode == "foot"` and
  only when the full road graph is absent. Car/taxi and ride legs are unchanged;
  `geometry_mode` stays `degraded`.
- `/api/v1/health` gained `foot_overlay` (`loaded`/`missing`) so the client and
  `e2e/route-qa.mjs` can see the capability. Full `geometry-complete` is still
  asserted only with the road graph; in degraded+overlay mode the chip must have
  **zero walk gaps** and draw real walk segments, while a remaining ride gap is
  reported by the honest notice.

### Verified results

- Main-road overlay graph from the shipped file, **measured by me** with an
  ad-hoc run of the repo's `overlay_foot._build` at `56eeb19`: 36,635
  LineStrings → **618,884 nodes and 1,285,238 directed edges** after the current
  exclusions (motorway, motorway_link, trunk, trunk_link) and the 158
  zero-length segment pairs. An unfiltered build gives 681,109 nodes and
  1,429,604 directed edges. The earlier 631,606 / 1,310,772 figure also measured
  by me (same command, filter temporarily set to motorway+trunk only): it comes
  from a prototype that did not exclude the `_link` classes and counted the
  158 zero-length pairs, i.e. 316 extra directed edges (2 × 158). The routed
  distances below are **copied from this report's earlier run**, not re-measured:
  both former gaps were served on the main-road overlay — 7 points / 555.8 m
  (snap 46.9 m + 81.3 m) and 14 points / 1327.6 m (snap 15.8 m + 56.3 m).
- Transit suite: **310 passed** (3 new overlay tests, including one using the
  real chip endpoints and the real overlay file).
- Browser QA: **14/14 degraded** (`artifacts/qa/q2-degraded/`) and **14/14 live**
  (`artifacts/qa/q2-live/`).
  - Degraded chip: `Bus · 1 h 20`, 3 real walk segments, **0 walk gaps**; one
    remaining *ride* gap on `bus_711_20` (1,441 m) is reported by the notice.
    The walk fix changed option ranking; the Metro option is now geometry
    complete, but slower, so the bus option is first. That ride gap needs the
    full road graph and is not a walk defect.
  - Live chip: `TGM · 1 h 24`, 20 route + 3 walk segments, 0 gaps (unchanged).
  - R08: still an honest gap notice in degraded mode; complete in live mode.
- No file under `data/` was edited; no dependency was added.

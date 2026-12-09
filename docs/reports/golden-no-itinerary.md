# Golden pairs with no itinerary — evidence report (Task 2)

Status: **investigation only**. No code, data, corpus or routing-semantics change is
part of this task. Every recommendation below needs owner approval before any
follow-up PR.

## 1. Scope, labels and provenance

- Working branch: `task2-golden-no-itinerary`, cut from `origin/main` at
  `c38c2664ea28c670db639b7604dbb63f80d2d31b`.
- Evidence marked **[measured]** comes from commands I ran in this checkout
  (Python 3.12 via `uv`, gzip + json stdlib, and the transit router built with
  `Config.from_env()`). Nothing was copied from another machine or dataset.
- Evidence marked **[doc]** is a claim copied from a document; where it
  disagrees with a measurement, the measurement is reported first and the
  discrepancy is explained.
- The golden corpora were recorded at commit `b7e864cdd16d8a6d3f0cc17ca2337638823c0d6e`
  ([manifest, degraded](../../tests/parity/degraded/manifest.json),
  [manifest, live](../../tests/parity/live/manifest.json)); the degraded recording
  had `road_graph: missing`, the live one `road_graph: loaded`. The current local
  service also reports `road_graph: missing`, so a live-geometry replay was not
  possible here; the recorded corpora and the code path were used instead.

## 2. Which pairs actually have no itinerary

**[measured]** I decoded every row of
[`tests/parity/degraded/corpus_golden.jsonl.gz`](../../tests/parity/degraded/corpus_golden.jsonl.gz)
and [`tests/parity/live/corpus_golden.jsonl.gz`](../../tests/parity/live/corpus_golden.jsonl.gz)
(54 rows each) and read `body.itineraries` directly. A body whose top-level key
is `_fingerprint` has no `itineraries` key; its real itinerary count is recorded
under `body.shape.counts.itineraries`.

| Mode | Pairs with zero itineraries | Fingerprinted bodies (itinerary count in `shape`) |
|---|---|---|
| degraded | L08, B02, B04, E03 — **4** | R03 (2), R16 (2) — **2** |
| live | L08, B01, B02, B03, B04, E03 — **6** | R03 (2), R08 (3), R16 (2) — **3** |

The zero-itinerary bodies share one shape:

```json
{"itineraries": [], "available_modes": [8 modes], "message": "Aucun itineraire trouve entre ces deux points.", "query": {…}}
```

i.e. keys `available_modes`, `itineraries`, `message`, `query` and the French
message built by `_no_route_message()` in
[`planner.py`](../../services/transit/src/bledi_transit/application/routing/planner.py)
(no `include`/`exclude` filters on these requests). The `expect` value of all
six pairs in [`tests/golden_routes.json`](../../tests/golden_routes.json) is
`resolve_or_no_route`, so a no-route response is an allowed golden outcome, not
a failing one.

**Reconciliation with [decision 0004](../decisions/0004-rust-migration.md).**
**[doc]** The table at decision 0004 lines 99–102 records "Golden requests (54):
… / no itinerary" as **6 degraded / 9 live**. **[measured]** The counts above are
4 zero-itinerary bodies + 2 fingerprinted bodies = 6 (degraded) and 6 + 3 = 9
(live). My inference is that the 0004 column counted *bodies without an
itinerary payload* (fingerprints included), not *planner responses with an empty
itinerary list*. The fingerprinted R03/R08/R16 bodies are therefore **not**
no-itinerary results: their recorded shapes contain 2, 3 and 2 itineraries.
Recommendation: keep the 0004 figures but add this clarification there in a
separate docs PR; do not re-record the corpora.

## 3. Per-pair evidence and recommendation

Distances are great-circle metres from the golden pair coordinate to the nearest
station that a line actually serves, measured on the current seed
`data/seed_all_tunisia_routes.tagged.json`. "Cities" are `nearest_city()` labels;
`Other` means unassigned and never triggers the inter-governorate taxi gate.

| Pair | Golden trip | Cities | Evidence for the no-route | Class | Recommendation for owner approval |
|---|---|---|---|---|---|
| L08 | Gafsa (louage) → Sfax (louage) | Kébili → Sfax | Origin is **2,039 m** from served station `gafsa`, i.e. **39 m beyond** `MAX_START_WALK_METERS = 2,000`; with `max_walk_m = 2100` the same router finds a 15-step, 272.5 min trip whose first ride is `train_24_sncft` (station-to-station `gafsa → sfax`: 13 steps, 229.6 min). Destination has a served stop at 0 m. | Access-cap near miss + inter-governorate gate | **Keep the golden no-route.** Log as a coordinate/cap near miss, not a service gap. Ask owner to choose between correcting the source coordinate and changing the cap (neither is done here). |
| B01 | Medenine Centre → Djerba - Houmt Souk Station | Médenine → `Other` | No served station near the origin (nearest is Tataouine, **45,869 m**); destination has a louage stop at 0 m. Degraded corpus returns 1 direct-taxi itinerary; live corpus returns 0. | Coverage gap + mode-dependent taxi fallback | **Keep both outcomes valid** under `resolve_or_no_route`. Record the degraded/live difference; no corpus edit. |
| B02 | Gabes (gare transport terrestre) → Medenine Centre | Gabès → Médenine | Origin served at 667 m (`louage_gabès_central_station`); destination's nearest served station is **45,869 m** away (Tataouine). Both cities assigned, so the inter-governorate taxi gate applies. | Destination coverage gap + inter-governorate gate | **Keep no-route.** Flag Medenine Centre as a data-coverage gap for a future acquisition task, not a routing fix. |
| B03 | Sidi Bouzid (gare transport terrestre) → Kairouan (gare transport terrestre) | `Other` → Kairouan | Origin's nearest served station is **49,606 m** away (`maknassy`); destination served at 1,003 m. Degraded corpus returns 1 direct-taxi itinerary; live corpus returns 0. | Origin coverage gap + mode-dependent fallback | **Keep both outcomes valid.** Flag Sidi Bouzid pickup coverage; no code change. |
| B04 | Siliana (garage) → Tunis Ville (train) | Siliana → Tunis | Origin's nearest served station is **20,337 m** away (`el_akhouat`); destination served at 0 m. Both cities assigned → taxi gate. | Origin coverage gap + inter-governorate gate | **Keep no-route.** Flag Siliana garage coverage; do not broaden the 2 km access cap globally for one pair. |
| E03 | Kasserine (train) → Tunis Ville (train) | Kassab → Tunis | Origin's nearest served station is **59,396 m** away (`kalaa_khasba`); destination served at 0 m. Both cities assigned → taxi gate. | Origin coverage gap + inter-governorate gate | **Keep no-route.** Note the `Kasserine` label vs `Kassab` city mapping for a future data task; no routing change. |

Common mechanism **[measured]**: when no station-graph candidate exists, the
planner only falls back to a straight-line walk within `MAX_DIRECT_WALK_M =
1,000` m ([`tunables.py`](../../services/transit/src/bledi_transit/domain/tunables.py):140,
[`planner.py`](../../services/transit/src/bledi_transit/application/routing/planner.py):168–171).
A direct taxi is offered only when `taxi_permitted`, which the inter-governorate
gate sets to `False` whenever both endpoints map to different assigned cities
([`router.py`](../../services/transit/src/bledi_transit/application/routing/router.py):313–332).
When both fallbacks are blocked, the response is the empty-itinerary body above
([`planner.py`](../../services/transit/src/bledi_transit/application/routing/planner.py):173–179).
This is the intended rule, not a regression; the actionable items are data
coverage and the L08 cap near miss.

## 4. Tunis → Moncef Bey: long walk vs short metro

**[measured]** I planned three queries with the current router and the seed in
this checkout:

| Query | Best option | Walk detail |
|---|---|---|
| Tunis Ville (36.794769, 10.180381) → Tunis - Moncef Bey louage (36.7905, 10.1915) | `Marche · 22 min`, 1,660 m | one straight walk leg |
| Place Barcelone Sud (36.7961, 10.18055) → same louage | `Marche · 15 min`, 1,157 m | one straight walk leg |
| Tunis Ville → Moncef Bey bus stop (36.785, 10.165) | `Train · 12 min` on `rail_47_e` to Saïda Manoubia + 568 m walk; second option `Marche · 37 min` | 1,062 m + 1,716 m chained walk edges |

The ~37–40 min walk comes from **chained walk edges between stations**: the
1 km `MAX_DIRECT_WALK_M` cap applies only to the direct straight-line candidate,
while a chained pure walk is admitted whenever it is under
`MAX_PURE_WALK_MIN = 120` min
([`planner.py`](../../services/transit/src/bledi_transit/application/routing/planner.py):139–148).
No metro line in the seed calls at either Moncef Bey point: the only TGM stop
within 2 km of the louage point is `tunis_marine_nord` at 1,134 m, and the TGM
runs north to Marsa Plage, not towards Moncef Bey. An `include: ["metro"]` or
`exclude: ["walk"]` request still returned the walk fallback in my run — a
separate filter quirk worth logging, **not** changed in this task.

**Recommendation for owner approval:** place any walk cap or penalty in the
*candidate admission* step of
[`planner.py`](../../services/transit/src/bledi_transit/application/routing/planner.py):138–149
— e.g. drop or penalise a pure-walk candidate above roughly 15–20 min when at
least one ride candidate exists — rather than in the graph edge cost or by
lowering `MAX_PURE_WALK_MIN` globally. That keeps Dijkstra's routing semantics
and genuinely remote pairs untouched. No code change is made here.

## 5. "TGM" label on a route to Moncef Bey

**[measured]** In the seed there is exactly one line whose id contains `tgm`:
`metro_56_tgm`, `Ligne TGM: TUNIS MARINE NORD - MARSA PLAGE`, 18 stops, mode
`metro`. Its catalog entry in `C13_lines` also carries `number: "TGM"`, which is
correct. No station id/name contains `tgm`.

I searched every non-fingerprinted itinerary in every corpus under
`tests/parity/` for `Moncef` together with `TGM`: the only three hits were the
`C13_lines` catalog bodies (which list the TGM line and Moncef-bey louage lines
independently). **No itinerary to Moncef Bey uses `metro_56_tgm`, and no
itinerary body anywhere in the corpora carries a `TGM` label** — the API labels
those legs `Metro`; the frontend turns them into `TGM` via the substring rule
`lineId.toLowerCase().includes("tgm")` in
[`routing.ts`](../../apps/web-react/src/routing.ts):86–90.

**Conclusion:** the reported mislabelling is **not reproducible** from the
repo's corpora or seed. If the owner saw `TGM` on a Moncef Bey route, please
supply the exact origin/destination and screenshot; the only fragile point I can
identify is the frontend substring rule, which would mislabel any future line id
containing `tgm`. No code change.

## 6. Bizerte → Tunis train and the "wait ~20 min"

**[measured]** The seed contains `train_4_sncft`, `Ligne SNCFT: Tunis Ville -
Bizerte`, mode `train`, 11 stops (`tunis_ville` … `bizerte`), with 9 published
departures: 05:25, 07:09, 09:19, 12:15, 14:05, 15:45, 16:51, 18:35, 19:39.
Using the repo's own `expected_wait()` (half the lower median headway) gives a
raw **52 min**; the per-mode cap `BOARDING_WAIT_CAP_BY_MODE["train"] = 1200 s`
([`tunables.py`](../../services/transit/src/bledi_transit/domain/tunables.py):36)
reduces it to exactly **20 min** at
[`router.py`](../../services/transit/src/bledi_transit/application/routing/router.py):94.
Recorded golden itineraries R01 and L06 (both modes) show `wait_min: 20.0` on
`train_4_sncft`.

So the train service does exist in the seed, but the "~20 min" is a **model cap
on a sparse timetable**, not a published 20-minute frequency. Recommendation:
document it as an estimate in any owner-facing note; no data or code change.
No external timetable was consulted (source-licence work belongs to D2).

## 7. Mannouba vs Manouba variants

**[measured]** The seed has 36 station records whose names match
`man+ouba|manoubia`, covering 35 distinct names. The variants are **not one
place**:

| Station id | Name / mode | Distance from `mannouba` |
|---|---|---|
| `mannouba`, `mannouba_222` | "Mannouba" / train (same coordinates, **0 m** apart — duplicate ids) | 0 m |
| `manouba` | "MANOUBA" / metro | 1,565 m |
| `section_manouba` | "Section Manouba" / bus | 2,533 m |
| `rabattement_khaireddine_mannouba` | "Rabattement Khaireddine Mannouba" / bus | 3,975 m |
| `sa_da_manoubia` | "Saïda Manoubia" / rail | 6,584 m |

Line directions use both spellings (e.g. "Terminus L 4A Cité El Amal Mannouba",
"Rabattement Khaireddine Mannouba") and the bus stops `Municipalite Mannouba`,
`Poste Police Manouba`, `ONAS Manouba`, etc. Golden pair **G13** is labelled
"Bardo → Manouba" and points at the **metro** station's coordinates
(36.80211, 10.10269), not the train station.

Recommendation: treat the metro `manouba`, train `mannouba` and `sa_da_manoubia`
as distinct places; keep the duplicate train ids as a data-quality note for a
future no-remap cleanup (D1 decided against id remapping). No data change here.

## 8. Verification commands (canonical output)

All commands were run from the repository root unless noted; no temporary
files were written inside the repo.

1. Golden corpus decode — `uv run services/transit/.venv/Scripts/python.exe -c
   "…gzip.open('tests/parity/<mode>/corpus_golden.jsonl.gz','rt')…"` → 54 rows per
   mode; zero-itinerary ids and fingerprint counts as in §2.
2. Pair lookup — `Get-Content tests/golden_routes.json -Raw | ConvertFrom-Json`
   filtered by id → labels, `expect: resolve_or_no_route`, coordinates as in §3.
3. Router replay — from `services/transit`,
   `uv run --extra dev python -c "…build_router(Config.from_env(), SeedFileNetwork(...))…"`
   → `L08` "No route found", `B01`/`B03` taxi in the degraded build, `B02`/`B04`/
   `E03` "No route found"; station-to-station `gafsa → sfax` = 13 steps, 229.6 min.
4. Access-cap probe — same router, `_nearest_stations(34.411168, 8.79411, r)`:
   `r = 2000` → 5 nearby, **0 served**; `r = 2100` → 6 nearby, served `gafsa`;
   `router.route(..., max_walk_m=2100)` → transit, 15 steps, 272.5 min.
5. Wait computation — `expected_wait(['05:25', …], 'train')` = `3120 s`;
   `boarding_wait_cap_for_mode('train')` = `1200 s` → applied 20 min.
6. Mannouba scan — stdlib json over the tagged seed → 36 stations / 35 names,
   pairwise distances as in §7.

## 9. What could not be verified

- A full **live** replay: the local compose stack currently reports
  `road_graph: missing`, while the live corpus was recorded with the graph
  loaded. The degraded/live differences for B01/B03 are taken from the recorded
  corpora; the exact code path that suppresses the live direct-taxi fallback was
  not reproduced end to end.
- The claimed 40-min walk / 5-min metro UI screenshot and the claimed TGM label
  on a Moncef Bey route: no matching case exists in the repo corpora, so the
  observations could not be reproduced. Exact queries/screenshots are requested.
- Any external timetable, licence or primary source — intentionally out of
  scope for Task 2 (D2 handles sources).

## 10. Decision requested

1. Approve keeping all six no-itinerary pairs as valid `resolve_or_no_route`
   goldens, with no corpus or data edit.
2. Approve logging L08 as a 39 m access-cap near miss and the five other pairs
   as data-coverage gaps, with no routing-semantics change in this PR.
3. Approve the §4 recommendation to add a pure-walk cap/penalty at planner
   candidate admission (separate, future PR, design-first).
4. Approve the §2 clarification of the 6/9 "no itinerary" figures in decision
   0004 (separate docs PR).
5. Provide the exact query/screenshot for the TGM-on-Moncef-Bey observation if
   the owner still wants it investigated.

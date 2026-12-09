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
No metro line calls at the two points I originally tested (the louage stand and
the bus stop). The seed also has a **separate metro station** `moncef_bey`
(36.80528, 10.09065) on `metro_53_4`, which I had not tested; the only TGM stop
within 2 km of the louage point is `tunis_marine_nord` at 1,134 m, and the TGM
runs north to Marsa Plage. See Addendum §A for the correct replay. An
`include: ["metro"]` or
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
independently). **No itinerary to the two originally tested Moncef Bey points
uses `metro_56_tgm`**, and no itinerary body anywhere in the corpora carries a
`TGM` label — the API labels those legs `Metro`; the metro station `moncef_bey`
is on `metro_53_4`, not the TGM (see Addendum §B). The frontend's pre-W1 step
text nevertheless rendered every metro leg as `TGM`. The current frontend turns
TGM into a label via the substring rule
`lineId.toLowerCase().includes("tgm")` in
[`routing.ts`](../../apps/web-react/src/routing.ts):86–90.

**Conclusion:** the reported mislabelling is **not reproducible** from the
repo's corpora or seed, and in particular **not for `metro_53_4`** (its id
contains no `tgm`, so the substring rule would not mislabel it — see Addendum
§B). The handoff's "pre-W1 step text rendered every metro leg as TGM" is not
supported for `metro_53_4` by the code: pre-W1 the step text was inline in
`App.tsx:195` (not exported), so it could not be diffed precisely, and the
pre-W1 `modeInfo` had the same `lineId.includes("tgm")` rule. If the owner saw
`TGM` on a Moncef Bey route, please supply the exact origin/destination and
screenshot; the only fragile point is the frontend substring rule, which would
mislabel any future line id containing `tgm`. No code change.

---

## Addendum (2026-12-09) — Task 2b

Status: **investigation only**; no code, data, corpus or routing-semantics
change. Build used for every replay: **live** = `road_graph.npz` loaded (152 MB,
not an LFS pointer) via `Config.from_env()` + `build_router`; **degraded** =
same build with the road-graph path pointing to a missing file
(`road_loaded: False`). All numbers are **[measured]** unless marked **[doc]**.
Scratch scripts were run outside the repo and not committed.

### A. Moncef Bey metro replay (Tunis Ville / Place Barcelone Sud → `moncef_bey`, 36.80528, 10.09065)

Live replays (`planner.plan`, `max_itineraries=8`, LIVE build):

| Origin → moncef_bey metro | Options | Detail |
|---|---|---|
| Tunis Ville (36.794769, 10.180381) | 1 option: bus 21.5 min, 0.500 DT | walk 329 m/4.4 min to Station Barcelone + bus `bus_800_19e` (Ligne 19E: Station Barcelone → Terminus Cité Chaker) 9,842 m/17.1 min + 4 min wait. No metro route; no walk option (>1 km direct cap). |
| Place Barcelone Sud (36.7961, 10.18055) | 2 options: bus 18.6 min, 0.500 DT **and** direct walk 107.6 min, 0.000 DT | bus: walk 111 m/1.5 min + same 19E leg + 4 min wait. walk: 8,069 m straight-line, 107.6 min. The walk is cheapest by fare (0.000 DT); the bus is 0.500 DT. |

Nearest served metro/train station to each origin: **0 m** — Tunis Ville [train],
Place Barcelone Sud/Nord [metro], Station Barcelone [bus] are all AT the origin.
So a ~0–5 min walk reaches the metro trivially for these origins.

**Why the metro is not used — data gap (the key finding):** the seed station
`moncef_bey` declares `lines_served` = Ligne 4 (`metro_53_4`) in both directions
(official Transtu, `route_type: 1`). BUT the `metro_53_4` line's `stations`
list (21 stops, first `place_barcelone_nord`) does **not** include `moncef_bey`
([measured] seed scan). The only lines whose stop lists include `moncef_bey` are
bus `bus_800_19e` and bus/louage lines (`bus_704_11`, `bus_750_74`,
`bus_772_104`, and four `louage_00X_tunis_moncef_*`). Hence the router serves
moncef_bey by **bus 19E**, and a metro-only route returns nothing (Q1: 0
itineraries; Q2: only the 107.6-min walk). This is a station-vs-line stop-list
inconsistency, not a routing rule.

**Does the "~40 min walk to Station Barcelone as cheapest vs ~5 min to the
metro" reproduce?**
- For the **metro** destination: **no** — the cheapest is a **107.6-min** direct
  walk (0.000 DT), not ~40 min.
- For the **bus-stop** destination (36.785, 10.165, the §4 case): **yes** —
  chained walk 1,062 m/14.2 min + 1,716 m/22.9 min = **37.0 min (Q1) / 38.2 min
  (Q2), 0.000 DT**, vs train `rail_47_e` 12.5/14.5 min, 4.2 DT. (Reproduces
  report §4 live.)
- Mechanism (both): "cheapest" is fare-based, so a **0-fare walk always beats
  any fare-charged transit**, and a chained/straight walk of 37–108 min can be
  the cheapest option even when a 0–5 min walk (origins are stations) or a
  12–21 min transit reaches the destination. The missing walk cap/penalty at
  planner candidate admission (report §4) is what allows it. The owner's exact
  origin/screenshot would settle which origin they meant — the two specified
  origins are themselves stations at 0 m.

### B. "Prenez le TGM direction MONCEF BEY" wording

- Current (`main`): `toRouteOption` (`routing.ts:205–296`) sets each ride step's
  `line` to `T.fr[modeInfo(leg.mode, leg.line).labelKey]` and the card's
  `primaryMode` to `modeInfo(firstRide.mode, firstRide.line).key`. `modeInfo`
  (`routing.ts:86–90`) uses the substring rule
  `lineId.toLowerCase().includes("tgm")` → TGM. `stepText` (`labels.ts:104–108`)
  shows TGM only when the step line label is literally "tgm"/"TGM".
  `cardLabel` uses `primaryMode` (never the id). The only TGM line is
  `metro_56_tgm`; `metro_53_4` has no "tgm" in its id, so a `metro_53_4` leg
  correctly renders **"Métro"**, pinned by `labels.test.ts:92–93`
  (`stepText(metro,"TGM")` vs `stepText(metro,"Métro")`).
- Pre-W1 (`c38c266~1`): `routing.ts modeInfo` had the same `lineId.includes("tgm")`
  substring rule (line 87–88); the step text was inline in `App.tsx:195`
  (`const stepText = (s: Step) => …`), not exported as `labels.stepText`, so the
  exact pre-W1 step-text function could not be diffed (W1 extracted it).
  `labels.ts` pre-W1 `modeWord` used `raw === "tgm"` (line 39).
- "MONCEF BEY" as the direction: comes from the **alighting station**
  (`leg.to_name`), confirmed in the item-A replay (bus leg `to_name =
  "MONCEF BEY"`, `to_id = moncef_bey`) — not the line terminus (19E is named
  "…Terminus Cité Chaker"). A metro step would read "Prenez le Métro direction
  MONCEF BEY" (target = alighting station), TGM only if the line were TGM.
- Conclusion: **not reproducible for `metro_53_4`** (id lacks "tgm"; renders
  "Métro"). Residual fragility: the `modeInfo` substring rule would mislabel
  any future non-TGM line id containing "tgm". Layer: frontend label rule, fed
  by the API leg line id + to_name. No fix (docs only).

### C. Identical origin/destination

- Golden corpus identical o/d: **0.0 min / 1 leg** (live and degraded) [doc,
  report §2]. Code path: `router.route` direct-walk candidate
  (`router.py:200–217`) — for `direct_m <= MAX_DIRECT_WALK_M` (1000 m) a
  **1-leg** walk of `direct_m/WALK_SPEED` (0 min for identical coords), cost 0,
  which beats any transit/taxi.
- `edge_caps` `E_same_point` (`a→a`, `a = 36.8003, 10.1800`,
  `scripts/parity_requests.py:69`) via `planner.plan` — **reproduced**: live
  **7.0 min / 2 legs** (walk+walk), degraded **4.4 min / 2 legs** (walk+walk).
  Matches the task's 4.4/2 (degraded) and 7.0/2 (live).
- Why the two differ: `planner.plan` **skips the single-leg direct walk**
  (`planner.py:139–142`, `mode=="walk" and len(steps)<=1`), and the 2-leg walk
  comes from the planner station-snapping a→a to two nearby stations
  (walk-to + walk-from); the live road graph lengthens those walk segments
  (7.0 vs 4.4 straight-line). So the identical-o/d result depends on
  layer/input: `router.route`/direct → 0/1; `planner.plan` for the a→a fixture →
  2-leg (4.4/7.0).
- Recommended ONE consistent rule (2–3 options, not implemented): (1) explicit
  identical-o/d short-circuit in the API/planner returning a single zero-length
  walk or a clear "same place" message; (2) always return the direct 0-min
  1-leg walk for identical coords (do not station-snap to 2 legs); (3) empty
  result with a "same place" message.
- Clients: **mobile** has a client-side <30 m guard (M2b, `routing_notifier`);
  the **web** was not verified to have an o/d guard (it consumes the API
  response, so the backend inconsistency surfaces). Recommend a backend rule,
  not a client patch. No code change.

### D. Name quality (tagged seed, 7,452 stations) — [measured]

- ALL-CAPS names: **1,996** (e.g. `PLACE BARCELONE SUD`, `BAB ALIOUA`,
  `PLACE DE LA REPUBLIQUE`). Display-only title-casing (`labels.displayName`)
  cannot restore accents.
- Leading/trailing whitespace: **21** names (e.g. `"Moncef Bey "` /
  `moncef_bey_7363`, `"Sabra & Chatila "`, `"Cite El Intilaka "`).
- Mannouba/Manouba **station** variants: **14** (`MANOUBA` metro, `Saïda
  Manoubia` rail, `Section Manouba`, `Erriadh Manouba`, `ONAS Manouba`,
  `Poste Police Manouba`, `Gouvernorat Manouba`, `Marché Manouba`, `Cité Snit
  Manouba`, `Mosquée Manouba`, `P.T.T Manouba`, `Télécom Manouba`, `Zone
  Industrielle Manouba`, `CAMPUS UNIVERSITAIRE MANOUBA`). (Report §7's "36" was
  broader — it counted line-direction strings / a wider scope; station-only is
  14.)
- Duplicate coordinates (>1 station, ~5 dp): **28 groups** — incl.
  `mannouba`/`mannouba_222` (both "Mannouba", train, 0 m) and many `sntri_XXXX`
  duplicates (e.g. `jeans_jaures`/`sntri_7226`, `steg_jeans_jaures`/
  `sntri_7227 "Steg Jeans Jaures "`, …).
- Missing accents (heuristic: ASCII-only name matching an accent-prone stem):
  **1,501** — a loose upper bound with **low precision** (flags
  correctly-unaccented names like "Sousse"/"Bizerte"/"Sidi …"). True cases
  include `PLACE DE LA REPUBLIQUE` → "République"; the seed mixes accented
  names (`Mosquée`, `Résidence`, `État Unis`, `Ministére`) with ASCII-only ones.
- Recommend where to normalise: **data pipeline** (trim whitespace, merge/
  supersede `sntri_*` duplicates, decide `mannouba_222`); **matcher**
  (Mannouba/Manouba variants, same-coord dupes); **API/display** (ALL-CAPS
  title-case via `displayName`; accents cannot be restored client-side — real
  fix is source data). No data change here.

### E. B01/B03 live vs degraded — direct-taxi suppression — [measured]

Confirmed end-to-end (live router = road graph loaded; degraded = road graph
missing):

| Pair | `router.route` (all modes) live / degraded | `planner.plan` live / degraded |
|---|---|---|
| B01 Medenine Centre → Djerba Houmt Souk | taxi **128.1** min / taxi **90.7** min (35.98 DT) | **0 itineraries** / **1 taxi** (90.7 min) |
| B03 Sidi Bouzid GTA → Kairouan GTA | taxi **145.5** min / taxi **118.3** min (46.72 DT) | **0 itineraries** / **1 taxi** (118.3 min) |

Mechanism (code reading + measured): the suppression is in the **planner layer,
not the router**. `router.route` returns a taxi in BOTH builds (live is slower
only because the road graph routes the taxi along real roads: 128.1/145.5 vs
straight-line 90.7/118.3). But `planner.plan:146–148` **drops any itinerary
with no ride steps (pure walk OR pure taxi) whose duration exceeds
`MAX_PURE_WALK_MIN` (120 min)**. The live road-graph taxi (128.1 / 145.5 min)
exceeds 120 → filtered → 0 itineraries; the degraded straight-line taxi
(90.7 / 118.3 min) is under 120 → kept → 1 taxi. So the live "suppression" is
an incidental side effect: the road-graph taxi duration crosses the 120-min
pure-walk cutoff that is also applied to pure taxis. (`road_graph.npz` is a
real 152 MB file, not an LFS pointer, so this was runnable; no LFS pull.)
Suggested fix (not implemented): apply the >120-min filter to pure walks only,
not pure taxis.

### F. W1b — never started

No W1b branch or commits exist in any ref. The only related commits are an
unrelated `[design-login] Fix aria-label on language buttons` (9a9c57d /
4c87b73). W1b (displayName particles, displayName on step sub-lines and
"direction X", AR `aria-label` "العربية") was never started. Not started here.

### Verification commands (canonical)

1. Live/degraded replays: build a `Config.from_env()` router (live) and one with
   `road_graph` set to a missing path (degraded), then `planner.plan(router, …)`
   for the item-A / B01 / B03 / a→a queries; print `road_loaded` and each
   itinerary's legs/modes. ([measured] this addendum)
2. Seed scans: stdlib json over `data/seed_all_tunisia_routes.tagged.json`
   (7,452 stations) for items A (line stop lists) and D (name counts).
   ([measured])
3. Pre-W1 diff: `git show c38c266~1:apps/web-react/src/{App.tsx,labels.ts,routing.ts}`.
   ([measured])
4. `python3 -c` over `tests/golden_routes.json` for B01/B03/L08/E03/B02/B04
   coords; `scripts/parity_requests.py:69` for `E_same_point`.

### What could not be verified

- The exact pre-W1 inline step-text function (it was in `App.tsx`, not exported;
  could not diff it precisely).
- The owner's exact origin/screenshot for the "~40 min vs ~5 min from one origin"
  claim (the two specified origins are themselves stations at 0 m).
- A web-side identical-o/d guard (not verified; the web consumes the API).
- External timetables/licences (out of scope; D2).

### Decisions requested from the owner

1. Confirm the `moncef_bey`/`metro_53_4` stop-list gap as a data task (fix the
   line's station list or the station's `lines_served`) — separate PR.
2. Approve one consistent identical-o/d rule (option 1/2/3 above) for a future
   PR; note mobile already guards <30 m client-side.
3. Approve the name-quality normalisation plan (D) for a data/matcher task;
   note §7's 36 vs the 14 station-only count.
4. Note the `planner.py:147` pure-taxi / >120-min interaction (E) as a candidate
   bug fix for a future PR (apply the filter to pure walks only).
5. Confirm whether W1b should be scheduled (it was never started).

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

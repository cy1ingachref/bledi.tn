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

**Why no metro option appears from Tunis Ville / Place Barcelone Sud — corrected
diagnosis (the "data gap" was false):** `moncef_bey` **is** on `metro_53_4`
(index 15 of 21: ... slimene_kehia, moncef_bey, aboubaker_errazi ...); the
station-vs-line stop-list inconsistency does **not** exist — all four seed
files (`.json`, `.tagged.json`, `.CLEANED.json`, `.CLEANED.corrected.json`)
have 21 stops with `moncef_bey` at index 15. The graph is intact: per-stop
metro_53_4 degree 1–2 with no missing coords, no duplicate ids, 30 departures.
Metro routing **does** work from mid-line stops — `habib_thameur` (idx 1) →
moncef_bey 53.6 min and `place_de_la_republique` (idx 2) → moncef_bey 52.4 min,
live and degraded ([measured]).

Tunis Ville / Place Barcelone Sud get no metro because those origins are **not
on metro_53_4 at all**: `place_barcelone_sud` is served by `metro_50_1`/
`metro_55_6` (0 metro_53_4 edges) and `tunis_ville` is a rail station (0 metro
edges). Their nearest metro_53_4 stop is the `place_barcelone_nord` **terminus**
(idx 0, degree 1). The terminus edge `place_barcelone_nord ↔ habib_thameur` on
`metro_53_4` (and the parallel `metro_52_3`/`metro_54_5`) carries `wait_s = 420`
(7 min — the boarding-wait cap; `expected_wait` is 1800 s but capped) vs
`time_s = 166` (2.8 min ride), so the terminus metro hop costs ~586 s vs a
~434 s walk — **walking wins the short hop**. `router.route(...,
allowed_modes={"metro"})` therefore returns a walk (687 m/9.2 min for
PBN→HT; ~8–9 km / 107–119 min for PBN→MON) or 0 itineraries (Tunis Ville
LIVE) instead of the metro ([measured], LIVE and DEGRADED). An independent
Dijkstra over `metro_53_4` confirms a valid ~29-min (1760 s) PBN→MON path
exists, so for PBN as origin the router returning the 118-min walk is a
fallback/selection outcome I could **not** fully reconcile to the router's
internal Dijkstra cost (see "what could not be verified"); ruled out: data gap,
duplicate ids, missing coords/gaps, headways, mode filtering, access caps.

**Does the "~40 min walk to Station Barcelone as cheapest vs ~5 min to the
metro" reproduce?**
- For the **metro** destination: **no** — the cheapest is a **107.6-min** direct
  walk (0.000 DT), not ~40 min. (With the corrected diagnosis: the metro route
  from these origins is unavailable/terminus-wait-dominated, so the 0-fare walk
  is what the fare-based "cheapest" ranking returns.)
- For the **bus-stop** destination (36.785, 10.165, the §4 case): **yes** —
  chained walk 1,062 m/14.2 min + 1,716 m/22.9 min = **37.0 min (Q1) / 38.2 min
  (Q2), 0.000 DT**, vs train `rail_47_e` 12.5/14.5 min, 4.2 DT. (Reproduces
  report §4 live.)
- Mechanism (fare-based cheapest, still true): "cheapest" is fare-based, so a
  **0-fare walk always beats any fare-charged transit**, and a chained/straight
  walk of 37–108 min can be the cheapest option even when a 0–5 min walk
  (origins are stations) or a 12–21 min transit reaches the destination. The
  missing walk cap/penalty at planner candidate admission (report §4) is what
  allows that long-walk-as-cheapest. **This recommendation still stands** for
  the fare-based-cheapest long walk (e.g. the bus-stop 37-min case); it is a
  separate issue from the metro terminus-wait/no-metro problem above. The
  owner's exact origin/screenshot would settle which origin they meant — the
  two specified origins are themselves stations at 0 m.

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
- Pre-W1 (`c38c266~1`): the step text was inline in `App.tsx:195–203`. Its
  `case "metro"` was `return fmt(t.take, { l: t.modeTgm, x: name(s.target) })`
  (line 198), with `t = T[lang]` (line 82) and `i18n.ts` `modeTgm: "TGM"`
  (lines 49/140/231) — the mode label was the TGM string **unconditionally**
  for every metro step, with no line-id check. So pre-W1 **did** render "TGM"
  for a `metro_53_4` leg (whose id has no "tgm") — the handoff's observation
  was correct. (Separately, pre-W1 `routing.ts:88` had the `lineId.includes("tgm")`
  substring rule in `modeInfo`, and pre-W1 `labels.ts:39` `modeWord` used
  `raw === "tgm"`; but the *visible step text* used the unconditional
  `t.modeTgm`.) W1's `labels.ts` `stepText` (current, line 104–108) now shows
  TGM only when the step line label is literally "tgm"/"TGM", so `metro_53_4`
  correctly renders **"Métro"** (pinned by `labels.test.ts:92–93`) — the bug
  was fixed by W1.
- "MONCEF BEY" as the direction: comes from the **alighting station**
  (`leg.to_name`), confirmed in the item-A replay (bus leg `to_name =
  "MONCEF BEY"`, `to_id = moncef_bey`) — not the line terminus (19E is named
  "…Terminus Cité Chaker"). A metro step reads "Prenez le Métro direction
  MONCEF BEY" (target = alighting station); pre-W1 it read "Prenez le TGM
  direction MONCEF BEY" for any metro (the unconditional `t.modeTgm`), and
  post-W1 "Prenez le Métro ..." unless the line is TGM.
- Conclusion: pre-W1 the TGM mislabelling **was real for `metro_53_4`** (the
  step text hardcoded `t.modeTgm`); W1 fixed it, and on current `main` a
  `metro_53_4` leg renders "Métro", not TGM. Residual fragility (current):
  the `modeInfo` substring rule (`routing.ts:88`) would mislabel any future
  non-TGM line id containing "tgm". Layer: frontend label rule, fed by the API
  leg line id + to_name. No fix in this docs-only task (W1 already fixed the
  step text).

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

Re-checked 2026-12-09 with one-liners over `data/seed_all_tunisia_routes.tagged.json`
(7,452 stations); the numbers below are the re-checked values.

- ALL-CAPS names: **2,071** (`name == name.upper()` and contains a letter; e.g.
  `PLACE BARCELONE SUD`, `BAB ALIOUA`, `PLACE DE LA REPUBLIQUE`). The earlier
  1,996 used a narrower filter and is not reproduced under this definition.
  Display-only title-casing (`labels.displayName`) cannot restore accents.
- Leading/trailing whitespace: **21** names (e.g. `"Moncef Bey "` /
  `moncef_bey_7363`, `"Sabra & Chatila "`, `"Cite El Intilaka "`) — confirmed.
- Mannouba/Manouba **station-name** variants — two regexes, both over station
  NAMES:
  - single-n `/manouba|manoubia/i` → **14 records / 14 names** (the earlier
    addendum D figure): `MANOUBA` metro, `Saïda Manoubia` rail, `Section Manouba`,
    `Erriadh Manouba`, `ONAS Manouba`, `Poste Police Manouba`, `Gouvernorat
    Manouba`, `Marché Manouba`, `Cité Snit Manouba`, `Mosquée Manouba`,
    `P.T.T Manouba`, `Télécom Manouba`, `Zone Industrielle Manouba`,
    `CAMPUS UNIVERSITAIRE MANOUBA`.
  - both-spellings `/man(n)?ouba|manoubia/i` → **36 records / 35 names** (the
    §7 figure). The extra 22 records / 21 names are the **double-n "Mannouba"**
    stations (`mannouba`, `mannouba_222`, `caserne_mannouba`, `municipalite_mannouba`,
    `rabattement_khaireddine_mannouba`, `steg_mannouba`, `terminus_l_4a_..._mannouba`,
    several `transtu_..._mannouba*_retour_*`, etc.); a few of those are transtu
    line-direction/terminus stubs rather than places. So §7's 36/35 is the
    both-spellings station-name count and is correct for "Manouba/Mannouba
    variants"; addendum D's 14 was the single-n subset. The earlier note that
    "36 counted line-direction strings" was **wrong** — 36 is a station-NAME
    count (both spellings), not line-direction strings (line-level manouba
    matches = 10 lines; named∪served = 125; those are different measures).
- Duplicate coordinates (>1 station, ~5 dp): **28 groups** — confirmed —
  incl. `mannouba`/`mannouba_222` (both "Mannouba", train, 0 m) and many
  `sntri_XXXX` duplicates (e.g. `jeans_jaures`/`sntri_7226`,
  `steg_jeans_jaures`/`sntri_7227 "Steg Jeans Jaures "`, …).
- Missing accents (heuristic: ASCII-only name matching an accent-prone stem):
  **1,501** — a loose upper bound with **low precision** (flags
  correctly-unaccented names like "Sousse"/"Bizerte"/"Sidi …"). True cases
  include `PLACE DE LA REPUBLIQUE` → "République"; the seed mixes accented
  names (`Mosquée`, `Résidence`, `État Unis`, `Ministére`) with ASCII-only ones.
- Recommend where to normalise: **data pipeline** (trim whitespace, merge/
  supersede `sntri_*` duplicates, decide `mannouba_222`, and pick single-n vs
  both-spellings for the Mannouba variant set); **matcher** (Mannouba/Manouba
  variants incl. double-n, same-coord dupes); **API/display** (ALL-CAPS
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

- The pre-W1 inline step-text function: now quoted (`App.tsx:195–203`,
  `case "metro"` → unconditional `t.modeTgm`, line 198; `t = T[lang]` line 82;
  `i18n.ts modeTgm: "TGM"`), and it **did** show TGM for `metro_53_4`; the
  earlier "could not diff" note is withdrawn.
- The PBN→MON sub-case: an independent Dijkstra confirms a ~29-min (1760 s)
  `metro_53_4` path exists, but `router.route` metro-only/metro+walk returns
  the 118-min walk; I could not fully reconcile that to the router's internal
  Dijkstra cost (the full-graph mirror's reconstruction was unreliable). Ruled
  out: data gap, duplicate ids, missing coords/gaps, headways, mode filtering,
  access caps.
- The owner's exact origin/screenshot for the "~40 min vs ~5 min from one origin"
  claim (the two specified origins are themselves stations at 0 m).
- A web-side identical-o/d guard (not verified; the web consumes the API).
- External timetables/licences (out of scope; D2).

### Decisions requested from the owner

1. There is **no** `moncef_bey`/`metro_53_4` stop-list gap (moncef_bey is idx
   15; the graph is intact). The no-metro-from-Barcelone-Sud/Tunis-Ville issue
   is the `place_barcelone_nord` terminus boarding-wait (420 s vs 166 s) plus
   those origins not being on `metro_53_4`. Decide whether to address the
   terminus wait cap / short-hop walk fallback (separate PR, design-first), or
   accept the walk fallback.
2. Approve one consistent identical-o/d rule (option 1/2/3 above) for a future
   PR; note mobile already guards <30 m client-side.
3. Approve the name-quality normalisation plan (D); note the Mannouba scope:
   36/35 = both-spellings `/man(n)?ouba|manoubia/i` station names (correct for
   "Manouba/Mannouba variants", incl. double-n and a few transtu direction
   stubs), 14 = single-n `/manouba|manoubia/i` subset — pick which scope the
   pipeline/matcher uses (the "36 counted line-direction strings" note was
   wrong and is removed).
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

**[measured]** The seed has **36 station records / 35 distinct names** whose
names match the both-spellings regex `/man(n)?ouba|manoubia/i` (Manouba,
Mannouba, Manoubia). The narrower single-n `/manouba|manoubia/i` gives 14/14
(the double-n "Mannouba" stations account for the other 22 records / 21 names).
This is a station-NAME count, not line-direction strings (line-level manouba
matches are 10 lines; named∪served is 125 — different measures). The variants
are **not one place**:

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

---

## Addendum (2026-12-09) — Task 2d

Why `router.route` returns a walk for `place_barcelone_nord` → `moncef_bey`
metro-only. **Docs-only PR; no code or data changes.** Branch `task2d-reconcile-moncef`
from `origin/main` (`bc7001b`). Every replay used the repo's own `Router`/`planner`
with `road_graph.npz` loaded (LIVE) or missing (DEGRADED); ad-hoc scripts lived
outside the repo and were not committed. Labels: **[measured by me — ad-hoc]** =
output from a replay run here; **[doc]** = read from repo source/seed. The
independent-Dijkstra 1760 s and the 2c findings are [measured by me — ad-hoc]
from 2c.

### 1. Criterion

Replayed PBN → moncef_bey, metro-only (`include=["metro"]`, PBN 36.79652,10.17982 →
MON 36.80528,10.09065), with criterion explicitly `fastest`, `cheapest`, and the
default (planner default = `fastest`). **[measured by me — ad-hoc]**

| criterion (metro-only) | mode(s) | duration | rides | walk m | fare |
|---|---|---|---|---|---|
| fastest (planner) | walk | 118.8 min | 0 | 8911 | 0.00 DT |
| cheapest (planner) | walk | 118.8 min | 0 | 8911 | 0.00 DT |
| default = fastest (planner) | walk | 118.8 min | 0 | 8911 | 0.00 DT |
| `router.route` metro-only (Dijkstra = fastest) | walk | 118.8 min | 0 | 8911 | — |

All three criteria collapse to the SAME single degenerate walk, because the metro
is never selected (§2–§5). For contrast, all modes allowed: `fastest` → bus
`bus_800_19e` 18.7 min / 1 ride / 121 m walk; `cheapest` → the 0-fare 118.8 min
walk (0 rides) — reaffirming 2c's fare-based "cheapest lets a 0-fare walk beat
transit". `plan include=["metro"]` gives the identical single walk for all three.

### 2. Candidate set — where the metro is lost

Replicated the planner's strategy loop (`planner.py:109-166`) for PBN→MON
metro-only, fastest, printing each strategy's raw result and kept/dropped reason.
**[measured by me — ad-hoc]**

| strategy | allowed | raw result | decision |
|---|---|---|---|
| fastest | {metro} | walk 118.8 min, 0 rides | kept (118.8 < 120) |
| fewest_transfers | {metro} | walk 118.8 min, 0 rides | kept |
| rail_preferred | {metro} | walk 118.8 min, 0 rides | kept |
| metro_preferred | {metro} | walk 118.8 min, 0 rides | kept |

4 kept → 1 distinct after dedupe. **No metro itinerary is ever produced by
`router.route` metro-only** — it returns the collapsed walk, so the planner never
sees a metro candidate. The metro_53_4 path (1760.4 s, §3) exists in the graph,
but the router's Dijkstra returns a degenerate 0-leg path (1471.3 s) instead, so
the loss point is the **router's Dijkstra (id collision)**, not planner admission,
the `planner.py:139-148` filters, the boarding-wait cap, or the fare criterion.

The `MAX_PURE_WALK_MIN=120` filter (`planner.py:147-148`, `tunables.py:144`) is
**not** the cause: the kept candidate is 118.8 < 120. I verified the filter itself
works — genuine pure chained walks >120 min are dropped. **[measured by me —
ad-hoc]** `cite_ennacr` (14034 m) metro-only = 238.5 min / 0 rides → planner n=0;
`bir_ed_drouj` 212.0 min → n=0; `huilerie_loukil` 223.6 min → n=0.

The 118.8 min just under 120 is a **coincidence** of the direct-walk distance:
8911 m ÷ (4.5/3.6 m/s) ≈ 7129 s ≈ 118.8 min; ~9000 m+ would exceed 120 and be
dropped. It is not the cause of the wrong answer. (The degenerate 0-leg path's
Dijkstra cost was 1471.3 s / 24.5 min — walk PBN_C→louage `moncef_bey` 1839 m —
while `route()` displays the expanded degenerate path as the 8911 m/118.8 min
direct walk; the two differ because the 0-leg path expands to a direct
coord-to-coord walk, see §5 "could not verify".)

### 3. Reconcile with the independent Dijkstra — router's own edge costs

Using the router's own edge objects (`router.edge_between` / `router.adj`), the
`metro_53_4` line path PBN (idx 0) → moncef_bey (idx 15) is 15 consecutive edges.
**[measured by me — ad-hoc]**

- `sum(time_s)` along the 15 edges = 1340.4 s
- boarding wait charged once (`router.py:298-302`, `cur_line None → metro_53_4`):
  `line_wait[metro_53_4] = 420` s (the 420 cap, `tunables.py:34-47`)
- access/egress walks = 0 (PBN and moncef_bey coords == station coords, 0 m)
- **router internal cost for the metro_53_4 path = 1340.4 + 420 = 1760.4 s = 29.3 min**
- independent Dijkstra (2c) = 1760 s; **diff = 0.4 s**

So the metro_53_4 path cost **reconciles exactly** with the independent Dijkstra —
there is **no edge or term** accounting for a gap in the metro path cost. The
metro path is correctly ~29.3 min. The router still returns a walk, but not
because the metro path is expensive — because the Dijkstra selects a different
(degenerate) path of lower cost (the id collision, §5). The 420 s terminus wait
is real but is not what makes PBN→MON fail; it only explains the short PBN→HT hop
(420 s wait + 166 s ride = 586 s beats the 434 s walk).

### 4. Mid-line control

Repeated step 1 for habib_thameur → moncef_bey and place_de_la_republique →
moncef_bey, metro-only. **[measured by me — ad-hoc]**

| origin → moncef_bey (metro-only) | result | rides |
|---|---|---|
| habib_thameur → moncef_bey | 53.6 min | 14 |
| place_de_la_republique → moncef_bey | 52.4 min | 13 |
| place_barcelone_nord → moncef_bey | 118.8 min walk | 0 |

What differs from PBN: the louage stand with id `moncef_bey` (36.785,10.165) is
**1839 m** from PBN_C — inside the 2000 m start cap (`MAX_START_WALK_METERS`,
`tunables.py:113`) — so it becomes a start candidate whose id collides with the
metro `moncef_bey` end. From HT it is **2183 m** and from PDR **2773 m** — outside
the start cap, so not a start candidate, no collision, and the metro is returned.
(PBN is also the metro_53_4 terminus, idx 0.) The collision, not the terminus
position, is what breaks PBN specifically.

### 5. Verdict — (a) router bug

**Root cause:** a station-id collision between the louage station list and the
station table. `router.louage_stations` contains an entry with id `"moncef_bey"`
(a louage stand at 36.785,10.165, near Place Barcelone/PBN, mode louaj) — the
**same id** as the metro station `router.stations["moncef_bey"]` (Manouba,
36.80528,10.09065). Two different places, one id.

Mechanism (file:line):
- `Router._nearest_stations` (`router.py:452-483`) iterates `self.stations.values()`
  **and** `self.louage_stations` (lines 462-481) into one candidate list, keyed by
  the bare id — no namespacing of louage ids.
- `Router.route` Dijkstra keys states by `(station_id, line_arrived_on)`
  (`router.py:225,244,304`) and tests the end by bare id `if cur in end_ids`
  (`router.py:249`; end_ids from `_nearest_stations` line 192).
- So the louage `moncef_bey` start near PBN (1839 m, cost 1839/1.25 = 1471.3 s) is
  treated as the metro `moncef_bey` end near MON: the Dijkstra collapses them into
  a **degenerate 0-leg path** (`best_state=('moncef_bey',None)`, 0 legs, 1471.3 s)
  which is cheaper than the real metro (1760.4 s) and the real bus, so `route()`
  returns it — expanded to the 8911 m/118.8 min direct walk.

This is a router bug in **candidate admission / ranking** (un-namespaced louage ids
+ bare-id state/end keys), not a graph-build, wait-handling, or metro_53_4 edge-cost
bug (§3 reconciles the metro path exactly). The data trigger is a louage stand
carrying the station id `moncef_bey` at a different location (data-quality note),
but the router fails to tolerate the collision.

**Proposed failing test (describe, do not add):**
1. A route test: `router.route(PBN, MON, allowed_modes={"metro"})` must return a
   transit itinerary with `rides > 0` (the metro_53_4 path, ~29 min) or
   transit+walk, and must **not** return a 0-ride walk.
2. A unit test: for the PBN→MON pair, the start/end candidates resolved by
   `_nearest_stations` must not conflate a louage stand with the metro station
   merely by sharing an id — assert they are distinct nodes (e.g. by object
   identity or coordinates), so the Dijkstra cannot collapse a start and an end
   that share a bare id.

Not a fix design — just the assertions. **Not (b):** a 0-ride degenerate walk is
not a legitimate cheapest/fastest result when a 29.3 min metro and an 18.7 min bus
exist. **Not (c):** the mechanism is confirmed end-to-end (id collision → degenerate
0-leg path → beats metro).

### 6. Pre-W1 "TGM" path (check on Task 2c)

Re-ran `git show c38c266~1:apps/web-react/src/App.tsx` around line 198:
`case "metro": return fmt(t.take, { l: t.modeTgm, x: name(s.target) });` (with
`t = T[lang]` and `i18n.ts` `modeTgm: "TGM"`). In my own words: pre-W1 the
itinerary card hard-coded the TGM label for **every** metro step, with no line-id
check, so a `metro_53_4` leg rendered "Prenez le TGM direction …"; W1's `labels.ts`
`stepText` (line-label check) fixed it to "Métro". This confirms the Task 2c claim
— the pre-W1 TGM text path was real for `metro_53_4`. [doc]

### Corrections note (Task 2c)

- 2c's "not fully reconciled to the router's internal Dijkstra cost" is now
  resolved: the metro_53_4 path cost reconciles exactly (1760.4 vs 1760 s, §3).
  The reason the router returns a walk is a separate, previously unidentified bug —
  the `moncef_bey` id collision (§5) — not the terminus wait. 2c's decision 1
  should therefore target the **id collision**, not only the terminus wait cap.
- 2c's statement that the 420 s terminus wait explains short hops (PBN→HT) but
  "cannot explain 29 min vs 119 min" is confirmed correct: the wait is not the
  cause of the PBN→MON failure; the id collision is.
- 2c's displayed "8–9 km / 107–119 min walk" for PBN→MON is the expansion of the
  degenerate 0-leg path; the Dijkstra's actual (fake) cost was 1471.3 s / 24.5 min
  (walk to the louage stand). Both are wrong; the correct metro is 1760.4 s / 29.3 min.

### Walk cap/penalty recommendation — updated to match the verdict

The walk cap/penalty recommendation from 2c/§4/§10 is **not** the fix for this bug
and is unchanged as a separate safeguard: the `MAX_PURE_WALK_MIN=120` filter
(`planner.py:147-148`) is present and works (it drops the >120 min pure walks in
§2). The PBN→MON error is the `moncef_bey` id collision (§5), not a walk-cap issue.
The separate fare-based-cheapest long-walk concern (0-fare walk beating transit,
e.g. all-modes cheapest = 118.8 min walk vs 18.7 min bus) still stands and is
unrelated to this id collision. No fix design proposed here (docs-only).

### What could not be verified

- Why `expand_path` renders the degenerate 0-leg path as the 8911 m/118.8 min
  direct walk (vs the Dijkstra's 1471.3 s) — I did not trace `expand_path`'s
  pure-walk fallback; the choice (walk over metro) is fully explained by the id
  collision regardless of the display distance.
- No live compose-stack replay (road_graph reported missing in the live stack);
  all results are the repo `Router` with `road_graph.npz` loaded (LIVE). DEGRADED
  was not separately re-run for every step — the metro_53_4 path and the id
  collision are independent of the road graph; the collapsed walk is the road-walk
  fallback.
- The data-side fix (renaming the louage stand's id) is out of scope (no data
  changes in this PR); I did not verify whether the louage stand should share the
  "Moncef Bey" name at all.

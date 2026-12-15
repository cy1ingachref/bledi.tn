# Open stations assessment — evidence only

**Status: research report; the runtime seed was subsequently cleaned on 2026-12-12.** This assessment itself did not modify data. See the cleanup note below.

## Cleanup note — 2026-12-12

The runtime seed was rebuilt after this assessment: 187 bus lines from the
CC BY 4.0 Transtu 2019 line-stop CSV, 117 BizerteConnect lines and 2 non-CSV
bus lines removed, 42 tunismapper stations removed (23 exact duplicates, 2
termini used only by the dropped 43B line, 17 unreferenced/no-coordinates),
and 13 new CSV stops added. The tagged seed is now **7,423 stations / 260
lines**; the corrected seed is **7,420 / 260**. Zero tunismapper or
BizerteConnect records remain; 76 unknown-source bus/louage stations remain
(used by live lines). The coverage percentages in this report that use 7,452
stations or 379 lines are historical and predate the cleanup.

## Step 0a — pinned Geofabrik input (fresh download)

| Item | Value |
|---|---|
| Download URL | `https://download.geofabrik.de/africa/tunisia-latest.osm.pbf` (MD5 from the adjacent `.md5`) |
| Download time | 89.19 s (PBF); 0.22 s (MD5 file) |
| MD5 verification | published `090d1cfa1fc930cd2b19187172c89a43` = local MD5 — **verified** |
| Size | 85,074,079 bytes |
| SHA-256 | `0803dc662bf8a98f9ff3c5615246f98c2f5eb6e2ef24f837feb94c92bf5a2d32` |
| PBF header `osmosis_replication_timestamp` | **2026-12-04T21:21:30Z** |
| Location | outside the repository |

This fresh PBF replaces the Arena AI package PBF as the pinned input for this assessment. The old package PBF has local MD5 `a115ec190f02644e1e0bf8e893881121`; Geofabrik publishes **no** `.md5` for dated files `261002` or `261003` (both return 404), so no dated-file match can be claimed. For reference, the published MD5 for `261001` is `952e7e32b3ea0c6c74114b1311c7a618` and does not match the old package file either.

## Step 0b — fresh PBF vs the Nov 28 Overpass exports

Counts measured by me with an isolated `pyosmium` environment (no repository dependency added) and the repo's `scripts/diff_bbox_route_relations.py` / `scripts/geo_config.py`.

| Measure | Fresh Geofabrik PBF | Overpass area (2026-11-28) | Overpass bbox (2026-11-28) |
|---|---:|---:|---:|
| Stop nodes | 4,135 | 4,149 | not extracted |
| Route relations | 52 | 35 | 67 |
| bus | 22 | 14 | 30 |
| train | 13 | 5 | 20 |
| light_rail | 14 | 14 | 14 |
| ferry | 3 | 2 | 3 |
| `route_master` | 12 | not counted | not counted |
| Way-only route relations (0 node members) | 17 | — | — |

- Fresh vs area stop nodes: **4,129 in both**, 6 fresh-only, 20 area-only.
- Fresh vs area relations: **35 in both**, **17 missing from the area export** (8 bus, 8 train, 1 ferry). All 17 are way-only relations; this is the same query-shape loss documented in [geofabrik-vs-overpass-source.md](geofabrik-vs-overpass-source.md).
- Fresh vs bbox relations: **52 in both**, 0 fresh missing; **15 bbox-only** relations.
- No Overpass area relation is absent from the fresh PBF.

## Step 0c — lead file OSM overlap (counts only)

The lead file declares 9,031 stations, all with `tn-#####` ids, and 3,585 stations with OSM source ids. Its distinct OSM node references number **4,145**.

| Compared stop-node set | Lead refs found | Lead refs not found |
|---|---:|---:|
| Fresh Geofabrik PBF | 4,065 | 80 |
| Old Arena AI package PBF | 4,060 | 85 |
| Overpass area export (Nov 28) | 4,065 | 80 |

All 4,065 matching refs are in the **intersection** of the fresh PBF and the Nov 28 Overpass area export (fresh-only 0, area-only 0). The old package PBF misses 5 of those 4,065. The lead's OSM part therefore overlaps both the Overpass area export and the fresh PBF in the **same 4,065 nodes**, and its declared date (2 Dec 2026) predates the fresh PBF header (4 Dec 2026) — the fresh download cannot itself be its source. Its "Geofabrik as of 2 Dec 2026" label is **unverified and probably wrong**; node-id overlap alone cannot distinguish a Geofabrik daily extract from the Overpass area export.

The remaining **80** of the 4,145 refs match none of the three stop-node sets. All 80 are present in the fresh PBF as OSM nodes but lie **outside the stop-tag set used in this comparison** (0 are ways or relations, 0 are absent from the extract, 0 untagged). Their tag keys are predominantly `amenity` (72), `train` (8) and `share_taxi` (5). No change over time is shown by this comparison: the cause could be a wider stop definition in the lead or a tag-set difference, not necessarily a later deletion or retag.

## Assessment 1 — sources, declared licences and merge questions

Counts are per-source tags and overlap, so they sum to more than 9,031.

| Source | Stations | Declared licence in the lead | Status after D2 retrieval (2026-12-12) |
|---|---:|---|---|
| `osm` | 3,585 | ODbL 1.0 | Candidate — attribution/share-alike obligations to verify |
| `ministry_2022` | 6,971 | “Attribution (portal terms)” | **Verified for review** — national licence (Decree 2021-3), compatible with CC BY 4.0; attribution required. See `docs/reports/d2-data-licence.md`. |
| `transtu_bus_2019` | 1,521 | “Attribution (portal terms)” | **Verified for review** — portal default CC BY 4.0 (“Sauf indication contraire … Creative Commons Attribution 4.0”); attribution required. D2. |
| `transtu_metro_2022` | 58 | “Attribution (portal terms)” | **Verified for review** — portal default CC BY 4.0; attribution required. D2. |
| `transtu_lines_2019` | 1,451 | “Attribution (portal terms)” | **Verified for review** — portal default CC BY 4.0; attribution required. D2. |
| `transtu_lines_2022` | 911 | “Attribution (portal terms)” | **Verified for review** — portal default CC BY 4.0; attribution required. D2. |
| `srtm_2018` | 150 | “Attribution (portal terms)” | **Verified for review** — same portal default CC BY 4.0; page-specific SRT footer not separately captured; attribution required. D2. |
| `geonames` | 183 | CC BY 4.0 | Candidate if attribution requirements are met and compatibility is verified |
| `wikidata` | 159 | CC0 | Candidate if attribution expectations are documented |
| `djerba_2017` | **223** | **CC BY-SA 4.0** | **Excluded (owner decision)** |

This is **not** a legal conclusion. What must be verified before any merge: the exact ministry-portal terms and whether they permit redistribution/combining; each Transtu/SRT dataset's portal terms and archive date; whether CC BY 4.0 and CC0 records are attributed in the shipped product; whether ODbL share-alike would attach to the combined database; and the owner's decision on the excluded 223 CC BY-SA 4.0 records. **D2 retrieval (2026-12-12)** has now supplied the national licence PDF (Decree 2021-3, CC-BY compatible) and the TRANSTU portal CC BY 4.0 footer; see `docs/reports/d2-data-licence.md`. The owner's merge approval is still required.

The steps to obtain and archive the ministry portal terms were completed on 2026-12-12 (D2 report, `docs/reports/d2-data-licence.md`): the dataset page was archived, the linked national licence PDF was retrieved and hashed, and the text was reviewed against the intended ODbL database. No licence text was found in the lead file itself.

## Assessment 2 — photo fields

`source_data` contains **3,425 HTTP(S) URL strings**. These must be stripped before any use of the lead data in the repository, tests, seeds or products. No photo URL is reproduced in this report.

## Assessment 3 — matcher results (repo tooling, no file written into the repo)

`scripts/open_coverage_report.py` was run with the external lead file read in place (results written only to a temporary directory outside the repo). The lead file uses `latitude`/`longitude`, while the matcher expects `lat`/`lon`; an unmodified run therefore reported 0% matches. Re-running the repo's own `match_stations` function with an **in-memory** field mapping (no file copy or edit, 150 m threshold) gave:

| Seed | Overall matched | Greater Tunis pilot matched |
|---|---:|---:|
| Current open seed (`data/seed_open_source.json`) — baseline re-run | 23.9% (1,782 / 7,452) | 49.1% (911 / 1,857) |
| External lead file, in-memory `lat`/`lon` mapping | **80.6%** (6,007 / 7,452) | **75.5%** (1,402 / 1,857) |

The earlier 1,783 / 912 counts in this report were a transcription error; the repo script and `docs/reports/open-data-coverage.json` both give **1,782 / 7,452** and **911 / 1,857** (rates 0.2391 / 0.4906), confirmed by re-running the script in this pass.

Split by criterion (legacy stations, lead file):

| Criterion | Legacy stations | Note |
|---|---:|---|
| Any open station within 150 m, names/modes ignored | 7,173 | coordinate proximity only |
| Matcher criterion: name (any of four fields) + same/equivalent mode + within 150 m | 6,007 | the reported match |
| Of those 6,007, normalized name agreement present | 6,007 | name match is a **prerequisite** in `match_stations` |

The earlier "100/100 name agreement in a sample of matched pairs" statement was **true by construction** — `match_stations` only produces a pair after a normalized-name key matches — so it was **not a false-match audit** and is withdrawn as evidence. It is replaced by the audits below. All counts are mechanical; **no manual record judgment was applied**.

Audit (a) — seed-42 sample of 100 matched pairs:

| Measure | Count (of 100) |
|---|---:|
| Distance 0–10 m / 10–50 m / 50–150 m | 94 / 6 / 0 |
| Candidate open stations within 150 m for the pair: 1 / 2–3 / 4+ | 98 / 2 / 0 |
| Match key digits-only / single-token / multi-token | 0 / 48 / 52 |

Audit (b) — 1,166 legacy stations have an open station within 150 m but no matcher hit; seed-42 sample of 100:

| Mechanical failure category | Count (of 100) |
|---|---:|
| Legacy name normalises to empty | 7 |
| No shared normalized name with any nearby open station | 82 |
| Shared name but mode incompatible | 11 |
| Other | 0 |

`normalise()` strips all non-`[a-z0-9 ]` characters, so **Arabic names never match as text**; some Arabic-only names collapse to empty, and others collapse to digits. In the lead's normalized index there are **107 digits-only keys**, 3,662 single-token keys and 5,341 multi-token keys. No matcher code was changed in this PR.

The lead's wider name coverage (9,031 stations vs 4,103 in the current open seed) explains the large difference; this is a measurement of that file, not a proposed cutover. **Caveat:** the legacy seed may share upstream sources (notably OSM and ministry data) with the lead file, so this overlap is **not independent validation** of either dataset.

## Assessment 4 — Transtu line-direction data in the lead (corrected)

Each station carries **one** `transtu_lines_2019` or `transtu_lines_2022` entry, not one entry per line served. The earlier "1,451 line-direction pairs" figure was the number of stations carrying a 2019 entry; it is withdrawn.

| Measure | 2019 | 2022 |
|---|---:|---:|
| Stations with an entry | 1,451 | 911 |
| Distinct line-direction strings | **216** | **121** |
| Stations per line — median / mean / max | 5 / 6.72 / 38 | 5 / 7.53 / 38 |
| Maximum `seq` per line — median / max | 19 / 49 | 19 / 48 |
| Coverage = stations present / max seq — median | 0.2857 | 0.3529 |
| Lines with coverage ≥ 90% | 15 / 216 | 12 / 121 |
| `seq` value types | all int | all str (numeric strings) |

The 2022 `seq` values are strings while the 2019 values are integers, so the two vintages need explicit type normalisation before comparison. Only 15 of 216 (2019) and 12 of 121 (2022) line-directions have at least 90% of their sequence positions present; the median coverage is about 29% / 35%. Because each station holds only one Transtu line entry, **multi-line stops were collapsed in the lead** and it cannot rebuild complete ordered line sequences. The primary Transtu line files are needed for that. Both lead vintages are 2019/2022. Winter 2026-27 poster timetables (first/last service and headway) are still needed on top before any timetable claim; the lead does not supply them. Open seed lines: 19; legacy seed lines: 260 after the 2026-12-12 cleanup (this report's earlier 379 predates it).

## Assessment 5 — id remap plan for golden routes and parity corpora

- Pair ids (`G01…G20`, `R01…R16`, `L01…L08`, `B01…B07`, `E01…E03`) must stay unchanged: `scripts/compare_parity.py` matches replay entries by `id`, and renaming them would produce "missing in replay" regressions.
- Golden request params are coordinate-only, so a station-id scheme change does not alter request URLs. One catalogue request in `scripts/parity_requests.py` hard-codes a legacy station id; that line would need an explicit owner-approved update if legacy ids change (no code changed here).
- The lead uses `tn-#####` ids; the repository currently contains **no `tn-` station ids**. Golden responses carry legacy snake_case slug ids in leg/step `from_id`/`to_id` (476 distinct ids in degraded, 445 in live).
- `compare_parity.py` compares id strings exactly (no id allowlist; only geometry and derived timing get tolerance). Any silent id rewrite would therefore be a regression.
- Recommended plan, pending approval: keep the canonical corpora untouched for now; publish an explicit `tn-#####` ↔ legacy-slug mapping as a separate reviewed artifact; if a remap is approved, re-record **both** degraded and live `DATA_PROFILE=legacy` corpora from one pinned commit with both sides using the same scheme, retain the current corpora as the historical baseline, and require a 93/93 self-replay before any parity claim. Do not change `DATA_PROFILE` defaults as part of this step.

## Owner decisions recorded

The five decisions below were **confirmed by the owner on 2026-12-05**.

- **Exclude** `djerba_2017` (223 records, CC BY-SA 4.0).
- **Candidates for the merged set:** `osm`, `geonames`, `wikidata` (subject to the attribution/compatibility verification listed above).
- **`ministry_2022`, all Transtu datasets and `srtm_2018` had licence text pending**; D2 retrieved the national licence PDF and the TRANSTU portal CC BY 4.0 footer on 2026-12-12 (`docs/reports/d2-data-licence.md`). The merge itself still requires the owner's approval.
- **Always strip** the 3,425 photo URL fields before any use.
- **No corpus re-record and no id-scheme change** as part of this work.

## Could not verify

- No legal conclusion is made; the remaining licence questions are listed above. The licence text itself is now retrieved (D2 report); the remaining items are the SRTM page-specific footer, a live-portal re-check, and the owner's merge approval.
- The lead file was read from the only available copy; the path supplied in the task did not exist. No copy was placed in the repo.
- Old package PBF checksums for `261002`/`261003` could not be checked because Geofabrik does not publish those `.md5` files.
- The "Geofabrik as of 2 Dec 2026" label for the lead's OSM part is unverified and probably wrong; the source extract cannot be identified from ids alone.

# Provenance audit — data sources and licensing status

## Dataset under audit

- `data/seed_all_tunisia_routes.json` — original source seed, 232 lines,
  1,711 stations.
- `data/seed_all_tunisia_routes.tagged.json` — the runtime seed. It contains
  later imports as well, so its counts are 7,423 stations and 260 lines after
  the 2026-12-12 cleanup. Generated/immutated by `scripts/import_downloads_transport.py`,
  `scripts/import_louage_network.py`, `scripts/rebuild_seed_from_transtu.py`
  and `scripts/tag_provenance.py`.
- `data/seed_all_tunisia_routes.CLEANED.corrected.json` — the routing build:
  7,420 stations and 260 lines after `scripts/build_corrected_seed.py` drops
  the `sabra_amp_chatila` duplicate and stacks three SNTRI pairs.

## High-level finding

The legacy seed was dominated by **Tunismapper** (227 of 232 original lines and
1,315 of 1,711 original stations) and included 117 non-routable
**BizerteConnect** lines. Their redistribution terms were unverified, so the
repository could not claim a data license.

The 2026-12-12 cleanup removed that blocker:

- rebuilt 187 bus lines from the official Transtu 2019 line-stop CSV
  (`data.transport.tn`, CC BY 4.0), including the 5D line that came from a
  tunismapper URL;
- removed the 117 BizerteConnect lines and the two tunismapper bus lines not
  present in the CSV (43B and Bus Aéroport);
- reclassified the 39 SNCFT/TGM train/metro/rail lines and the 4 Tebourba PDF
  lines as `official-public`;
- re-tagged 1,269 tunismapper stations to `transtu_lines_2019` (CC BY 4.0),
  re-tagged 3 PDF termini and 54 SNCFT/ONCF stations, re-tagged Ain Drahem to
  the curated workbook, removed 42 tunismapper stations (23 exact duplicates,
  2 termini used only by the dropped 43B line, 17
  unreferenced/no-coordinates), and added 13 new CSV stops.

**Zero tunismapper or BizerteConnect records remain in the tagged or corrected
seeds.** The residual is 76 bus/unknown-mode stops with `source: "unknown"`;
they are used by live lines and were kept so routes do not break. Louage
itself is user-compiled and common knowledge.

## Per-file / per-mode breakdown — tagged seed after cleanup

### Lines (260 total)

| source | count | license_status |
|---|---|---|
| `transtu_lines_2019` | 187 | `cc-by-4.0` |
| `official-public` | 43 | `official-public` (39 SNCFT/TGM + 4 Tebourba PDF) |
| `tunisia_louage_network.csv` | 30 | `user-compiled` (louage, common knowledge) |

By mode: bus 191, train 29, metro 7, rail 3, louage 30.

### Stations (7,423 total)

| source | count | license_status |
|---|---:|---|
| `downloads:TNRP national bus-stop registry` | 2,970 | `unknown-third-party` |
| `official-open-data` | 2,484 | `official-public` |
| `transtu_lines_2019` | 1,282 | `cc-by-4.0` |
| `downloads:BLEDI curated workbook` | 148 | `own-field-data` |
| `official-public` | 323 | `official-public` (266 inferred + 3 PDF + 54 SNCFT/ONCF) |
| `downloads-transport-export` | 92 | `own-field-data` |
| `google-places-workbook` | 26 | `unknown-third-party` |
| `tunisia_louage_network.csv` | 13 | `user-compiled` |
| `downloads:SNTRI stops` | 5 | `unknown-third-party` |
| `downloads:GTFS ...` (3 sources) | 4 | `unknown-third-party` |
| `downloads:SNCFT Banlieue Sahel stations` | 1 | `unknown-third-party` |
| `unknown` | 76 | `unknown-third-party` |

The large TNRP/official-open-data/curated counts are unchanged by this
cleanup; the change is confined to the former tunismapper/Bizerte block.

## What the source labels mean

- **`transtu_lines_2019`** — the official Transtu 2019 line-stop itinerary
  published by `data.transport.tn`, CC BY 4.0. Attribution: “Société des
  Transports de Tunis, data.transport.tn, CC BY 4.0.”
- **`official-public`** — official/public source. For lines, 39 SNCFT/TGM lines
  and 4 Tebourba PDF lines. For stations, 266 inferred from mode, 3 PDF
  termini, and 54 SNCFT/ONCF stations inferred from `mode: train`. This is a
  strong heuristic, not a line-by-line citation; gather the specific source
  before a legal release.
- **`unknown`** — no source field and no mode that maps to a known source. The
  76 remaining stations are bus/unknown-mode stops used by live lines. Their
  upstream source was never recorded; they are flagged, not silently licensed.
- **`user-compiled`** — the 30 louage lines and 13 louage stations. Louage is
  common knowledge; metadata-only is sufficient for routing.
- **`own-field-data`** — the 148-station BLEDI curated workbook and 92
  downloads-transport-export records collected by the team.
- **`tunismapper` / `bizerteconnect-api`** — no longer present in the runtime
  seeds. They exist only in the historical audit below.

## BizerteConnect — removed

The 117 `bc_bus_*` lines came from an undocumented JSON API behind
`BizerteConnect` (`scripts/scrape_bizerteconnect.py`, since removed). The API
publishes no stops endpoint: `bus-stops/`, `bus-stations/`, `stops/`,
`stations/` and `bus-trips/` return 404, and `/trips/` and
`/season-schedules/` require admin auth. Each line carried named endpoints and
schedules but an empty `stations` array and no coordinates, so it was never a
graph edge.

The raw scrape (`data/bizerteconnect_network.json`), the geocoded caches, the
endpoint file, the 234 derived per-line tables, and the Bizerte-specific
import/geocode scripts were removed from the repository in this cleanup. The
lines are gone from the seed; no `routable: false` marker is needed any more.

## What is NOT in this dataset

- **Djerba 2017 bus stations** — CC BY-SA 4.0; excluded by owner decision
  2026-12-05.
- **The 117 BizerteConnect lines** — removed; no stops/coordinates existed.
- **OSM-derived records in the tagged seed** — the tagged seed is the operational
  Tunis network; the OSM/ODbL open profile is `data/seed_open_source.json`
  (4,103 stations, 19 lines), kept separate.

## Pilot acceptance vs. a legal release

The owner accepted the 76 unknown-source stops and the inferred
`official-public` citations **for the Greater Tunis pilot** on 2026-12-19
(ADR 0007). The flags stay in the data; the acceptance is not a legal opinion
and does not clear the dataset for general redistribution. Deleting the 76
stops would break live routes, so they remain in the runtime seed.

Before a general/public release the remaining work is:

1. **The 76 `unknown` bus/unknown-mode stations.** Record their upstream source
   or replace them; ADR 0007 lists the accepted ids.
2. **SNCFT/ONCF and Tebourba PDF citations.** The `official-public` labels are
   inferred from mode/publication type. Gather the specific source per line or
   timetable before claiming official-public in a release.
3. **Louage** — the 30 louage lines and 13 louage stations are user-compiled
   and common knowledge; accepted, no action. The 76 unknown stops above are
   bus/unknown-mode, not louage.
4. **OSM.** If OSM geometries or stop locations are used in the open profile,
   note ODbL attribution and share-alike handling.
5. **Own field data.** The curated workbook and downloads-transport-export
   records are already `own-field-data`; keep their collection notes with them.

## Current code stance

- `LICENSE.TODO` now records that the tunismapper/Bizerte blockers are removed
  from the runtime seed and that the rebuilt bus network is CC BY 4.0; the
  76 unknown stations and the inferred official citations are accepted for the
  pilot in ADR 0007 but remain flagged for any general release.
- `README.md` links to this document and does not claim MIT or any other
  license for the dataset.
- There is no tunismapper itinerary proxy and no BizerteConnect importer in the
  runtime path, because those sources are no longer used.

## Regenerating the tagged file

```bash
# 1. Rebuild the bus network from the official 2019 itinerary (default CSV is
#    the downloaded operator export; override with --csv /path/to/file.csv)
python scripts/rebuild_seed_from_transtu.py --write

# 2. Re-apply provenance tags (adds source/license_status to any new records)
python scripts/tag_provenance.py

# 3. Apply the user's station corrections and write the routing seed
python scripts/build_corrected_seed.py
```

`scripts/verify_seed.py` pins the SHA-256 of both seeds and the 7,420/260
counts, so an accidental edit fails CI.
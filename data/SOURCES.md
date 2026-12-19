# Data sources

The raw Tunisia transport resources are **not** stored in this repo — they are
large (3.2 GB) and mostly upstream copies. They live in one consolidated folder,
by default `~/Downloads/TunisiaTransport/` (override with the
`BLEDI_TUNISIA_TRANSPORT` environment variable):

    ~/Downloads/TunisiaTransport/

with a README explaining every subfolder. Layout:

| Folder | Contents |
|---|---|
| `01-bus-network/` | Operator exports (156 files: TRANSTU, SNTRI, SORETRAS, SRTGN, SRTM, SRT Bizerte, SRTJ, SNCFT), GTFS feeds, TNRP national stop registry, `tunisia_louage_network.csv` |
| `02-rail-metro-tgm/` | OSM rail network + metro/train map exports |
| `03-roads/` | HOT OSM roads GeoPackage/Shapefile, road segments N1–N7, highway exports |
| `04-osm-source/` | `tunisia-latest.osm.pbf` — the source for the road and rail graphs |
| `05-raw-exports/` | Reserved (currently empty) |
| `06-docs-tools/` | Earlier project snapshots, `Project Tmap.txt`, web-app requirements, OSRM build artifacts |

## Canonical seed chain

The committed seed used at runtime is built in this order:

1. `seed_all_tunisia_routes.json` — untouched original import
   (`scripts/convert_all_routes.py`).
2. `seed_all_tunisia_routes.tagged.json` — provenance-tagged seed
   (`scripts/tag_provenance.py`); read by `services/transit` and pinned by
   `scripts/verify_seed.py`.
3. `seed_all_tunisia_routes.tagged.json` (rebuilt) — the bus network is
   rebuilt from the official 2019 Transtu line-stop CSV
   (`scripts/rebuild_seed_from_transtu.py --write`); BizerteConnect and the
   two non-CSV bus lines are removed, SNCFT/TGM/PDF lines are reclassified.
4. `seed_all_tunisia_routes.CLEANED.corrected.json` — corrected seed
   (`scripts/build_corrected_seed.py`, `scripts/correct_corrections.py`,
   `scripts/corrected_pipeline.py`); read by `services/routing` and pinned by
   `scripts/verify_seed.py`.

`transport_map_corrected.json` (`scripts/build_transport_catalog.py`) is the
mode-banded catalog consumed by the frontend and the Rust router. Obsolete
intermediate snapshots live in `archive/data-pipeline-history/`.

## What this repo keeps

`data/` holds only the **derived, committed** datasets the app loads at runtime:

| File | Built by | Contents |
|---|---|---|
| `seed_all_tunisia_routes.tagged.json` | `scripts/import_downloads_transport.py`, `scripts/import_louage_network.py`, `scripts/rebuild_seed_from_transtu.py`, `scripts/tag_provenance.py` | 7,423 stations, 260 lines |
| `route_geometry.json`, `taxi_geometry.json` | `services/transit/tools/build_*_geometry.py` | Per-line geometry caches |
| `rail_graph.npz` (641 KB) | `services/transit/tools/build_rail_graph.py` | Rail graph; **committed** because the test suite asserts long rail legs carry real geometry |
| `transport_map_corrected.json` | `scripts/build_transport_catalog.py` | Mode-banded network + station mapping consumed by the frontend `transport_catalog.json` |
| `transport_encyclopedia.json` | `scripts/build_encyclopedia.py` | Driver-facing guide + other-modes encyclopedia (louage, taxi, tram/metro, TGM, rail, ferry, airport) from the downloaded source guides |
| `louage_corridors.example.json` | `scripts/import_louage_network.py` (ref) | Louage corridor definitions, not a seed file |

**Not committed** (regenerable, large, or upstream third-party content):

| File | Why not committed | Rebuilt by |
|---|---|---|
| `road_graph.npz` (153 MB) | Size; derived from the OSM extract | `services/transit/tools/build_road_graph.py` |
| `scripts/tunismapper_all_routes_stops.json` (21 MB) | Upstream third-party scrape, size | `scripts/scrape_all_routes.py` |
| `scripts/tunismapper_station_details.json` (1.7 MB) | Upstream third-party scrape | `scripts/scrape_station_details.py` |
| `apps/mobile/tool/osm_nodes_cache.json` (1.2 MB) | Derived cache | re-run the tool that wrote it |

`road_graph.npz` is ignored via `.gitignore`; `rail_graph.npz` is committed.
Build the road graph before running the backend:

```bash
# Needs a local OSM extract (default: ~/Downloads/roads/roads.gpkg,
# override with BLEDI_ROADS_GPKG)
python services/transit/tools/build_road_graph.py
```

Without the road graph the backend still starts, but road legs are drawn as
straight lines between two stops instead of following the real road. Rail legs
are unaffected, because `rail_graph.npz` ships with the repo — the test suite
asserts that a long rail leg is never a bare straight line, and that assertion
cannot hold if the graph is missing.

## Regenerating

All paths below default to `~/Downloads/...` and can be overridden with the
environment variable named in parentheses.

```bash
# Stations + lines from the operator exports and the louage CSV
# (BLEDI_OPERATOR_EXPORTS, BLEDI_LOUAGE_CSV)
python scripts/import_downloads_transport.py --write
python scripts/import_louage_network.py --write

# Rebuild the Transtu bus network from the official 2019 line-stop CSV
# (BLEDI_OPERATOR_EXPORTS or pass --csv /path/to/itineraries.csv)
python scripts/rebuild_seed_from_transtu.py --write

# Provenance tags on every record
python scripts/tag_provenance.py

# Routing graphs from the OSM extract (BLEDI_ROADS_GPKG, BLEDI_RAILS_GEOJSON)
python services/transit/tools/build_road_graph.py
python services/transit/tools/build_rail_graph.py
```

Both importers are idempotent — re-running them reports
`TOTAL new stations: 0` rather than duplicating rows.

## Known data gaps

- **BizerteConnect was dropped in the 2026-12-12 cleanup.** Its API publishes
  no stops endpoint (`bus-stops/`, `bus-stations/`, `stops/`, `stations/`,
  `bus-trips/` return 404; `/trips/` and `/season-schedules/` return 401), so
  its 117 lines had named endpoints/schedules but no intermediate stops or
  coordinates and were never routable. They are removed from the seed; the raw
  scrape and derived tables are no longer tracked.
- **1,082 SNCFT level crossings** (`resau ferre/**/SNCFT-PN-*`) look like
  stations but are not, and are excluded on purpose.
- **3 of 8 GTFS zips are corrupt** (`BadZipFile`) — the SNTRI, SORETRAK,
  TRANSTU and SRTJ feeds are the usable ones.

## Provenance acceptance (2026-12-19)

The owner accepted the 76 `unknown-third-party` stops and the 320 inferred
`official-public` citations for the Greater Tunis pilot (ADR 0007). The flags
stay in the seed; this is not a claim that an unknown source is licensed and
does not clear the dataset for general redistribution. Attribution strings for
the cleared portions are listed above; ODbL attribution/share-alike still
applies to OSM-derived data. Djerba (223 CC BY-SA 4.0 records) stays excluded
and the historical Tunismapper seed stays unused.

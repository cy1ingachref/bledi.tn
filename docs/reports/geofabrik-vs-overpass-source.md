# Geofabrik PBF vs Overpass area/bbox — read-only source comparison

**Decision status: evidence only.** No pipeline, query, seed or data file was changed. The owner will decide Overpass vs Geofabrik from these numbers.

## Pinned input (measured by me)

| Item | Value |
|---|---|
| PBF | `C:\Users\cy1in\Downloads\tunisia-transport-data\04-osm-source\tunisia-latest.osm.pbf` |
| Size | 96,208,915 bytes |
| SHA-256 | `f80b238b8443ac039c5aee07ac2e5f574d99a92bb9f99aadc3288a253acdf290` |
| File mtime | 2026-10-02 13:00:24 +01:00 |
| Attribution in attached derived file | "OpenStreetMap contributors — Geofabrik Tunisia extract", as of 2 Dec 2026 |

The PBF was parsed with `pyosmium` in an isolated `uv` environment (approved for this task); no repository dependency was added. The read-only comparison used the repo's `scripts/diff_bbox_route_relations.py` and `scripts/geo_config.py`. The attached `tunisia-transport-stations-2026-12-04.json` was read only; it reports `dataset_built: 2026-12-03T21:12:22Z`, 9,031 stations, 3,585 with OSM source ids, and 4,145 distinct OSM node refs.

## Counts

| Source | Snapshot | Stop nodes | Route relations | bus | train | light_rail | ferry | route_master |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Geofabrik PBF (pinned) | 2026-10-02 | **4,132** | **53** | 23 | 13 | 14 | 3 | 12 |
| Overpass **area** query (`data/osm_overpass/tunisia_pt.json`) | 2026-11-28T00:00:48Z | 4,149 (4,134 stop nodes in manifest) | **35** | 14 | 5 | 14 | 2 | not counted |
| Overpass **bbox** query (`67.geojson`) | 2026-11-28T00:52:42Z | not extracted | **67** | 30 | 20 | 14 | 3 | not counted |

Measured by me from the pinned PBF: stop-node tag categories overlap (public_transport 3,902; highway=bus_stop 3,321; amenity 157; railway 544). No route relations of type `trolleybus`, `subway` or `share_taxi` exist in the pinned extract.

Stop-node overlap (PBF vs area export): **4,120 in both**, 12 only in Geofabrik, 29 only in the area export. The snapshots are 57 days apart, so this is not a clean same-day comparison; it is a size/shape check, not a precision measurement.

## Which relations the Overpass area query misses

The area export has 35 route relations; the pinned Geofabrik PBF has 53. **18 relations are in the PBF but absent from the area export**: 9 bus, 8 train, 1 ferry. All 18 are present in the corrected bbox export (`67.geojson`); none of the 35 area-export relations is absent from the PBF.

| Relation id | Type | Ref / name | Members |
|---|---|---|---|
| 1714965 | bus | 19 — Ligne 19 | 7 ways, 0 nodes |
| 2244366 | bus | — | 2 ways, 0 nodes |
| 2994206 | bus | — | 1 way, 0 nodes |
| 5288756 | ferry | Salerno – Palermo – تونس | 2 ways, 0 nodes |
| 5308946 | train | الخطوط الكبيرة بنزرت-تونس | 34 ways, 0 nodes |
| 5926679 | bus | 19 ت — 19 ت | 67 ways, 0 nodes |
| 7510849 | bus | — | 16 ways, 0 nodes |
| 7510852 | bus | — | 13 ways, 0 nodes |
| 7510853 | bus | — | 5 ways, 0 nodes |
| 7510854 | bus | — | 1 way, 0 nodes |
| 7510855 | bus | — | 1 way, 0 nodes |
| 8676959 | train | تونس - سوسة - صفاقس - توزر | 361 ways, 0 nodes |
| 8676960 | train | تونس - المهدية | 194 ways, 0 nodes |
| 8676961 | train | سوسة باب الجديد - المهدية | 36 ways, 0 nodes |
| 8676962 | train | الكاف - السرس - تونس | 98 ways, 0 nodes |
| 16694211 | train | D | 8 ways, 0 nodes |
| 16694212 | train | D | 8 ways, 0 nodes |
| 17889536 | train | Ligne du Cap Bon | 21 ways, 0 nodes |

**Why the area query loses them:** every one of the 18 has **zero node members** — they are way-only route relations. The area query (`scripts/overpass_query.ql`) collects stops with `node(r.rels)`, so these relations contribute no stops and are not returned by that query. I checked their way members with the repo's Tunisia polygon: **all 18 have at least one way member with a node inside Tunisia**. The loss is caused by the query's node-member shape, not by the relations being outside Tunisia. The bbox query (`out center tags`, no node-membership requirement) returns all 18; it also returns 14 relations not in the pinned PBF (largely a snapshot-date difference: the bbox export is 57 days newer).

## Attribution

Both sources are **© OpenStreetMap contributors, ODbL 1.0**. ODbL attribution is required either way — switching from Overpass to Geofabrik does not remove the obligation. Geofabrik is the distributor of the extract, not the data author; the attached derived file credits both "OpenStreetMap contributors — Geofabrik Tunisia extract" and the other national sources. See [docs/ATTRIBUTION.md](../ATTRIBUTION.md) and [data/SOURCES.md](../../data/SOURCES.md).

## Reproduce (read-only)

```bash
# Overpass area vs bbox (repo tooling)
uv run services/transit/.venv/Scripts/python.exe scripts/diff_bbox_route_relations.py \
  --bbox C:/Users/cy1in/Downloads/67.geojson \
  --export data/osm_overpass/tunisia_pt.json \
  --out-json <temp>/geofabrik-compare.json --out-md <temp>/geofabrik-compare.md

# PBF counts: pyosmium in an isolated uv environment, no repo dependency added
# SHA-256 of the pinned PBF recorded above.
```

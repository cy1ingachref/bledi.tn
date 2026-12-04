# Geofabrik PBF vs Overpass area/bbox — read-only source comparison

**Decision status: evidence only.** No pipeline, query, seed or data file was changed. The owner will decide Overpass vs Geofabrik from these numbers.

## Pinned input (measured by me)

| Item | Value |
|---|---|
| PBF | `<path-to>/tunisia-latest.osm.pbf` |
| Size | 96,208,915 bytes |
| SHA-256 | `f80b238b8443ac039c5aee07ac2e5f574d99a92bb9f99aadc3288a253acdf290` |
| MD5 (local) | `a115ec190f02644e1e0bf8e893881121` |
| Header snapshot (`osmosis_replication_timestamp`) | **2026-10-01T00:44:51Z** (from the PBF header, not file mtime) |
| Geofabrik published MD5 for the dated `tunisia-261001.osm.pbf` | `952e7e32b3ea0c6c74114b1311c7a618` — **does not match** local MD5 |
| Attribution in attached derived file | "OpenStreetMap contributors — Geofabrik Tunisia extract", as of 2 Dec 2026 |

The Geofabrik directory lists a published MD5 for the dated file matching the header date (`tunisia-261001.osm.pbf.md5`). It does **not** match the local file's MD5, and no published MD5 among the dated files checked (`260901`, `261001`, `261101`, `261127`–`261130`, `261201`–`261203`) matches either. I therefore **cannot claim this local PBF is an authentic Geofabrik-published artifact**; it is treated as an unverified local copy and the counts below are evidence only.

The PBF was parsed with `pyosmium` in an isolated `uv` environment (approved for this task); no repository dependency was added. The read-only comparison used the repo's `scripts/diff_bbox_route_relations.py` and `scripts/geo_config.py`. The attached `tunisia-transport-stations-2026-12-04.json` was read only; it reports `dataset_built: 2026-12-03T21:12:22Z`, 9,031 stations, 3,585 with OSM source ids, and 4,145 distinct OSM node refs.

## Counts

| Source | Snapshot | Stop nodes | Route relations | bus | train | light_rail | ferry | route_master |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Geofabrik PBF (pinned, header timestamp) | 2026-10-01T00:44:51Z | **4,132** | **53** | 23 | 13 | 14 | 3 | 12 |
| Overpass **area** query (`data/osm_overpass/tunisia_pt.json`) | 2026-11-28T00:00:48Z | 4,149 (4,134 stop nodes in manifest) | **35** | 14 | 5 | 14 | 2 | not counted |
| Overpass **bbox** query (`67.geojson`) | 2026-11-28T00:52:42Z | not extracted | **67** | 30 | 20 | 14 | 3 | not counted |

Measured by me from the pinned PBF: stop-node tag categories overlap (public_transport 3,902; highway=bus_stop 3,321; amenity 157; railway 544). No route relations of type `trolleybus`, `subway` or `share_taxi` exist in the pinned extract.

Stop-node overlap (PBF vs area export): **4,120 in both**, 12 only in Geofabrik, 29 only in the area export. The PBF header date (2026-10-01) and the Overpass base timestamp (2026-11-28) are about two months apart, so this is a size/shape check, not a same-day precision measurement.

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

**Why the area query loses them:** every one of the 18 has **zero node members** — they are way-only route relations. The area query (`scripts/overpass_query.ql`) collects stops with `node(r.rels)`, so these relations contribute no stops and are not returned by that query. I checked their way members with the repo's Tunisia polygon: **all 18 have at least one way member with a node inside Tunisia**. The loss is caused by the query's node-member shape, not by the relations being outside Tunisia. The bbox query (`out center tags`, no node-membership requirement) returns all 18; it also returns 14 relations not in the pinned PBF. Applying the same Tunisia-polygon test to those 14 gives **0 of 14 inside Tunisia**: none has any member in the older PBF, and every bbox `center` lies at longitude 7.4–7.9 on the Algerian side of the polygon (ids 6780746, 6783500, 8688078, 16003005, 16003176, 16006851, 16006855, 18468277, 18468278, 18468572, 18468573, 18472594, 18559186, 18559187). They are cross-border bbox over-inclusions, not evidence of a newer Tunisian network.

**Open decision — converter strategy for way-only relations.** All 18 relations the area query misses are way-only, so simply correcting the query to include them would give itineraries with **lines but no boarding/alighting stops**. A converter must decide how to derive stops for way-only routes (snap route ways onto nearby stop nodes, reuse platform nodes from `route_master`/sibling relations, or report the line without stops). This report does not choose; the owner must decide before changing the pipeline.

## Attribution

Both sources are **© OpenStreetMap contributors, ODbL 1.0**. ODbL attribution is required either way — switching from Overpass to Geofabrik does not remove the obligation. Geofabrik is the distributor of the extract, not the data author; the attached derived file credits both "OpenStreetMap contributors — Geofabrik Tunisia extract" and the other national sources. See [docs/ATTRIBUTION.md](../ATTRIBUTION.md) and [data/SOURCES.md](../../data/SOURCES.md).

## Reproduce (read-only)

```bash
# Overpass area vs bbox (repo tooling)
uv run services/transit/.venv/Scripts/python.exe scripts/diff_bbox_route_relations.py \
  --bbox <path-to>/67.geojson \
  --export data/osm_overpass/tunisia_pt.json \
  --out-json <temp>/geofabrik-compare.json --out-md <temp>/geofabrik-compare.md

# PBF counts: pyosmium in an isolated uv environment, no repo dependency added
# SHA-256 of the pinned PBF recorded above.
```

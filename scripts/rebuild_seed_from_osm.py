#!/usr/bin/env python3
"""Rebuild the transit seed from OPEN sources only (owner decision 1).

Reads Overpass/Overpass-Turbo exports of OSM public-transport data and writes a
*derived* seed at data/seed_open_source.json. Does not touch the legacy seed,
switch the runtime profile, or commit the raw export.

Owner decisions encoded here:
- route=light_rail and the TGM are mode "metro" (matching the legacy seed);
  genuine tram=tram stays tram.
- Relations without a route_master are grouped by (mode, ref or normalised
  name, normalised operator) into one line with direction variants derived
  from from/to (not list order). Exact duplicates are merged.
- Relations with no name/ref/operator are counted in report["low_quality"] and
  are NOT emitted as lines.
- Operators are normalised (Transtu / TRANSTU / شركة النقل بتونس / نقل تونس
  -> Transtu; RFR; SNCFT), and tags["ref"] is kept as the line number.
"""
from __future__ import annotations

import json
import re
import sys
import unicodedata
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
DEFAULT_EXPORT = REPO / "data" / "osm_overpass" / "tunisia_pt.json"
OUT = REPO / "data" / "seed_open_source.json"
LOUAGE = REPO / "data" / "osm_overpass" / "taxi_louage_stations.json"
MANIFEST = REPO / "data" / "osm_overpass" / "manifest.json"

# Padded Tunisia bounding box, shared with scripts/verify_seed.py.
BOX = (30.23, 37.56, 7.50, 11.65)  # (min_lat, max_lat, min_lon, max_lon)

MODE_MAP = {
    "bus": "bus", "trolleybus": "bus", "train": "train", "rail": "rail",
    "tram": "tram", "light_rail": "metro",  # OWNER DECISION: TGM/light rail = metro
    "subway": "metro", "metro": "metro", "ferry": "ferry",
}
# Standard OSM stop-node flags, in priority order (rail beats bus at interchanges).
MODE_FLAGS = (
    ("railway", ("station", "halt", "tram_stop", "stop"), "train"),
    ("railway", ("tram_stop",), "tram"),
    ("bus", ("yes",), "bus"),
    ("highway", ("bus_stop",), "bus"),
    ("amenity", ("bus_station",), "bus"),
    ("subway", ("yes",), "metro"),
    ("train", ("yes",), "train"),
    ("tram", ("yes",), "tram"),
    ("light_rail", ("yes",), "metro"),
    ("ferry", ("yes",), "ferry"),
    ("amenity", ("ferry_terminal",), "ferry"),
)
# Normalise the Arabic/French/uppercase operator spellings seen in OSM tags.
OPERATOR_ALIASES = {
    "transtu": "Transtu", "شركة النقل بتونس": "Transtu", "نقل تونس": "Transtu",
    "societe nationale des transports urbains": "Transtu",
    "rfr": "RFR", "sncft": "SNCFT",
    "societe nationale des chemins de fer tunisiens": "SNCFT",
}
GENERIC_WORDS = {"ligne", "line", "bus", "de", "du", "le", "la", "el", "بن", "خط"}


def normalise(text: str | None) -> str:
    """Accent/case/punctuation-insensitive key with generic words removed."""
    value = unicodedata.normalize("NFKD", str(text or ""))
    value = "".join(c for c in value if not unicodedata.combining(c)).lower()
    value = re.sub(r"[^a-z0-9\s\u0600-\u06ff]", " ", value)
    words = [w for w in value.split() if w and w not in GENERIC_WORDS and len(w) > 1]
    return " ".join(sorted(words))


def normalise_operator(value: str | None) -> str:
    raw = str(value or "").strip()
    if not raw:
        return ""
    key = raw.lower()
    if key in OPERATOR_ALIASES:
        return OPERATOR_ALIASES[key]
    return raw


def in_bounds(lat, lon) -> bool:
    if not isinstance(lat, (int, float)) or not isinstance(lon, (int, float)):
        return False
    return BOX[0] <= lat <= BOX[1] and BOX[2] <= lon <= BOX[3]


def load_json(path: Path):
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def elements(payload):
    """Normalise Overpass JSON or Overpass Turbo GeoJSON to Overpass elements."""
    if isinstance(payload, dict) and "elements" in payload:
        return payload["elements"]
    if isinstance(payload, list):
        return payload
    if isinstance(payload, dict) and isinstance(payload.get("features"), list):
        nodes: dict[int, dict] = {}
        relations: dict[int, dict] = {}
        for feature in payload["features"]:
            props = feature.get("properties") or {}
            oid = str(props.get("@id", ""))
            if not oid.startswith("node/"):
                continue
            try:
                nid = int(oid.split("/", 1)[1])
            except (ValueError, IndexError):
                continue
            tags = {
                k: v for k, v in props.items()
                if not k.startswith("@") and not isinstance(v, (dict, list))
            }
            geom = feature.get("geometry") or {}
            coords = geom.get("coordinates") or []
            if len(coords) < 2:
                continue
            lon, lat = float(coords[0]), float(coords[1])
            nodes[nid] = {"type": "node", "id": nid, "lat": lat, "lon": lon, "tags": tags}
            for rel in props.get("@relations") or []:
                reltags = rel.get("reltags") or {}
                if reltags.get("type") != "route":
                    continue
                rid = int(rel["rel"])
                r = relations.setdefault(rid, {
                    "type": "relation", "id": rid, "tags": dict(reltags), "members": [],
                })
                r["members"].append({"type": "node", "ref": nid, "role": rel.get("role", "")})
        return list(nodes.values()) + list(relations.values())
    raise ValueError("unrecognised Overpass export shape")


def _mode_from_tags(tags: dict) -> str | None:
    for key, allowed, mode in MODE_FLAGS:
        if tags.get(key) in allowed:
            if key == "railway" and tags.get(key) == "tram_stop":
                return "tram"
            return mode
    if tags.get("public_transport") in ("station", "platform", "stop_position"):
        return MODE_MAP.get(tags.get("mode") or "")
    return None


def _mode_from_route(tags: dict) -> str | None:
    return MODE_MAP.get(tags.get("route") or "")


def osm_stations(els, *, route_modes: dict[str, str] | None = None,
                 report: dict | None = None):
    """Build stations, merging stop_area duplicates; station modes follow routes."""
    raw: dict[str, dict] = {}
    for el in els:
        if el.get("type") != "node":
            continue
        tags = el.get("tags") or {}
        lat, lon = el.get("lat"), el.get("lon")
        if not in_bounds(lat, lon):
            if report is not None:
                report["out_of_bounds_nodes"] = report.get("out_of_bounds_nodes", 0) + 1
            continue
        mode = _mode_from_tags(tags)
        if not mode:
            continue
        name = tags.get("name") or tags.get("name:fr") or ""
        raw[str(el["id"])] = {
            "id": f"osm:{el['id']}",
            "name": name or f"osm-node-{el['id']}",
            "name_ar": tags.get("name:ar", ""),
            "name_fr": tags.get("name:fr", ""),
            "name_en": tags.get("name:en", ""),
            "lat": lat, "lon": lon, "mode": mode,
            "operator": normalise_operator(tags.get("operator", "")),
            "source": "osm", "license_status": "odbl",
            "osm_id": el["id"],
            "unnamed": not bool(name),
        }

    # Merge stop_position/platform pairs via stop_area relations.
    alias: dict[str, str] = {}
    for el in els:
        tags = el.get("tags") or {}
        if el.get("type") != "relation" or "stop_area" not in str(tags.get("type", "")):
            continue
        members = [str(m.get("ref")) for m in el.get("members", []) if str(m.get("ref")) in raw]
        if not members:
            continue
        canonical = min(members)
        for mid in members:
            alias[mid] = canonical

    stations: dict[str, dict] = {}
    unnamed = 0
    for nid, rec in raw.items():
        if rec.get("unnamed"):
            unnamed += 1
        canonical = alias.get(nid)
        if canonical and nid != canonical:
            stations[f"osm:{canonical}"].setdefault("osm_ids", [int(canonical)])
            if int(nid) not in stations[f"osm:{canonical}"]["osm_ids"]:
                stations[f"osm:{canonical}"]["osm_ids"].append(int(nid))
            if report is not None:
                report["merged_duplicate_nodes"] = report.get("merged_duplicate_nodes", 0) + 1
            continue
        rec.setdefault("osm_ids", [int(nid)])
        stations[rec["id"]] = rec

    # Station modes follow the routes that reference them: a stop on a metro
    # (including light_rail/TGM) route becomes "metro".
    if route_modes:
        for s in stations.values():
            served = set()
            for oid in s.get("osm_ids", []):
                served.update(route_modes.get(str(oid), ()))
            if served:
                # Prefer metro/train over bus at interchanges.
                s["mode"] = next((m for m in ("metro", "train", "tram", "ferry", "bus")
                                  if m in served), s["mode"])
    if report is not None:
        report["unnamed_stops"] = unnamed
    return stations


def _direction(tags: dict) -> str:
    """Forward/backward from from/to tags (not from relation list order)."""
    start = str(tags.get("from") or "").strip()
    end = str(tags.get("to") or "").strip()
    if start and end:
        return f"{start}→{end}"
    name = str(tags.get("name:fr") or tags.get("name") or "")
    if "=>" in name:
        return name.split("=>", 1)[1].strip()
    if "-->" in name:
        return name.split("-->", 1)[1].strip()
    return "forward"


def osm_lines(els, stations, *, report: dict | None = None,
              route_modes_out: dict | None = None):
    """Build lines, grouping master and master-less relations into directions."""
    if stations is None:
        stations = {
            f"osm:{el['id']}": {"id": f"osm:{el['id']}", "osm_id": el["id"], "osm_ids": [el["id"]]}
            for el in els if el.get("type") == "node"
        }
    node_to_id = {str(s["osm_id"]): s["id"] for s in stations.values() if "osm_id" in s}
    for s in stations.values():
        for oid in s.get("osm_ids", []):
            node_to_id[str(oid)] = s["id"]

    route_els = [e for e in els if e.get("type") == "relation" and "route" in (e.get("tags") or {})]
    # mode per stop node, for station-mode propagation
    route_modes: dict[str, set[str]] = defaultdict(set)
    for el in route_els:
        mode = _mode_from_route(el.get("tags") or {})
        if mode:
            for m in el.get("members", []):
                if m.get("type") == "node":
                    route_modes[str(m.get("ref"))].add(mode)

    master_members: dict[str, list[int]] = {}
    for el in els:
        if el.get("type") != "relation" or (el.get("tags") or {}).get("type") != "route_master":
            continue
        refs = [int(m["ref"]) for m in el.get("members", [])
                if m.get("type") == "relation" and str(m.get("ref", "")).isdigit()]
        if refs:
            master_members[str(el["id"])] = refs
    variant_master = {rid: mid for mid, refs in master_members.items() for rid in refs}

    groups: dict[str, dict] = {}
    for el in route_els:
        tags = el.get("tags") or {}
        mode = _mode_from_route(tags)
        if not mode:
            if report is not None:
                key = f"dropped_unsupported_mode:{tags.get('route', '')}"
                report[key] = report.get(key, 0) + 1
            continue
        ref = str(tags.get("ref") or "").strip()
        name = str(tags.get("name") or tags.get("name:fr") or "").strip()
        operator = normalise_operator(tags.get("operator"))
        if not name and not ref and not operator:
            if report is not None:
                lst = report.setdefault("low_quality", [])
                lst.append({"id": el["id"], "reason": "no name/ref/operator", "mode": mode})
            continue
        stops = []
        for m in el.get("members", []):
            if m.get("type") == "node" and str(m.get("ref")) in node_to_id:
                sid = node_to_id[str(m["ref"])]
                if sid not in stops:
                    stops.append(sid)
        if len(stops) < 2:
            if report is not None:
                report["dropped_short_lines"] = report.get("dropped_short_lines", 0) + 1
            continue
        variant = {
            "osm_id": el["id"], "name": name or ref or f"route-{el['id']}",
            "mode": mode, "operator": operator, "ref": ref,
            "stops": stops, "direction": _direction(tags),
            "from": tags.get("from", ""), "to": tags.get("to", ""),
            "license_status": "odbl",
        }
        mid = variant_master.get(el["id"])
        if mid is not None:
            key = f"master:{mid}"
        else:
            # Group master-less variants by (mode, ref or normalised name, operator).
            ident = ref or normalise(name)
            key = f"group:{mode}|{ident}|{normalise(operator)}"
        g = groups.setdefault(key, {
            "mode": mode, "ref": ref, "name": name, "operator": operator,
            "variants": [], "master": mid,
        })
        # exact duplicate: same ref/from/to and same stop sequence
        signature = (ref, str(tags.get("from") or ""), str(tags.get("to") or ""), tuple(stops))
        if any(v.get("_signature") == signature for v in g["variants"]):
            if report is not None:
                report["merged_duplicate_relations"] = report.get("merged_duplicate_relations", 0) + 1
            continue
        variant["_signature"] = signature
        g["variants"].append(variant)

    lines: list[dict] = []
    for key, g in groups.items():
        variants = g["variants"]
        # Direction variants: keep unique by from/to; label forward/backward
        # relative to the first distinct direction.
        ordered = []
        seen_dir = set()
        for v in variants:
            d = (v.get("from", ""), v.get("to", ""))
            if d in seen_dir:
                continue
            seen_dir.add(d)
            ordered.append(v)
        for i, v in enumerate(ordered):
            v["direction"] = "forward" if i == 0 else "backward"
        clean = [{k: val for k, val in v.items() if k != "_signature"} for v in ordered]
        all_stops: list[str] = []
        for v in clean:
            for sid in v["stops"]:
                if sid not in all_stops:
                    all_stops.append(sid)
        master_tags = {}
        if g["master"] is not None:
            master = next((e for e in els if str(e.get("id")) == g["master"]), {})
            master_tags = master.get("tags") or {}
        for v in clean:
            v.pop("ref", None)
        lines.append({
            "id": f"osm:line:{normalise(g['ref'] or g['name']) or key}",
            "name": master_tags.get("name") or g["name"] or clean[0]["name"],
            "number": g["ref"] or str(master_tags.get("ref") or ""),
            "mode": _mode_from_route(master_tags) or g["mode"],
            "operator": normalise_operator(master_tags.get("operator")) or g["operator"],
            "stops": all_stops,
            "directions": clean,
            "source": "osm", "license_status": "odbl",
            "osm_ids": [v["osm_id"] for v in clean],
        })
    if route_modes_out is not None:
        route_modes_out.update(route_modes)
    return lines


def link_lines_served(stations, lines) -> None:
    """Every station lists every line serving it."""
    index: dict[str, set[str]] = defaultdict(set)
    for line in lines:
        for sid in line["stops"]:
            index[sid].add(line["id"])
    for sid, ids in index.items():
        if sid in stations:
            stations[sid]["lines_served"] = sorted(ids)


def louage_stations():
    data = load_json(LOUAGE)
    out = []
    for item in data.get("features", data if isinstance(data, list) else []):
        props = item.get("properties") or {}
        geom = item.get("geometry") or {}
        coords = geom.get("coordinates") or []
        if len(coords) < 2:
            continue
        out.append({
            "id": str(props.get("id") or props.get("@id") or f"louage:{len(out)}"),
            "name": props.get("name") or props.get("name:fr") or "Louage hub",
            "name_ar": props.get("name:ar", ""), "name_fr": props.get("name:fr", ""),
            "name_en": props.get("name:en", ""),
            "lat": float(coords[1]), "lon": float(coords[0]),
            "mode": "louage", "operator": "", "source": "osm",
            "license_status": "odbl", "lines_served": [],
        })
    return out


def main() -> int:
    export = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_EXPORT
    if not export.exists():
        print(f"ERROR: OSM export not found: {export}", file=sys.stderr)
        return 2
    report: dict = {
        "unnamed_stops": 0, "dropped_short_lines": 0,
        "out_of_bounds_nodes": 0, "merged_duplicate_nodes": 0,
        "low_quality": [], "merged_duplicate_relations": 0,
    }
    payload = load_json(export)
    els = elements(payload)
    stations = osm_stations(els, report=report)
    route_modes: dict[str, set[str]] = {}
    lines = osm_lines(els, stations, report=report, route_modes_out=route_modes)
    # Station modes follow the routes that reference them.
    for s in stations.values():
        served: set[str] = set()
        for oid in s.get("osm_ids", []):
            served.update(route_modes.get(str(oid), ()))
        if served:
            s["mode"] = next((m for m in ("metro", "train", "tram", "ferry", "bus")
                              if m in served), s["mode"])
    for s in louage_stations():
        stations.setdefault(s["id"], s)
    link_lines_served(stations, lines)

    manifest = load_json(MANIFEST) if MANIFEST.exists() else {}
    out = {
        "metadata": {
            "source": "OpenStreetMap (ODbL) public-transport exports + OSM taxi/louage hubs",
            "license": "ODbL — attribution required",
            "generated_by": "scripts/rebuild_seed_from_osm.py",
            "input_export": str(export.relative_to(REPO)) if export.is_relative_to(REPO) else str(export),
            "osm3s_timestamp_osm_base": manifest.get("osm3s_timestamp_osm_base"),
            "total_lines": len(lines), "total_stations": len(stations),
            "drop_counts": report,
            "louage_source": {"file": str(LOUAGE.relative_to(REPO)),
                              "note": "OSM-derived taxi/louage hubs; see manifest for export timestamp"},
        },
        "stations": list(stations.values()), "lines": lines,
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("w", encoding="utf-8") as fh:
        json.dump(out, fh, ensure_ascii=False, indent=2)
    print(f"wrote {OUT.relative_to(REPO)}: {len(stations)} stations, {len(lines)} lines")
    print(f"drop counts: {report}")
    print("source data: OpenStreetMap (ODbL). Attribute OSM in the UI and docs.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

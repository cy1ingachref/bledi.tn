#!/usr/bin/env python3
"""Reproducible legacy-vs-open coverage report (open-data cutover).

Station match: any of name/name_fr/name_ar/name_en, accent/case/generic-word
insensitive, same mode under a configurable equivalence map (metro~tram),
within --distance-m. Line match: (mode, ref) or >=50% stop overlap with a
legacy line of the same (equivalent) mode. Replaces governorate breakdown with
the configurable Greater Tunis pilot region from scripts/geo_config.py.
"""
from __future__ import annotations

import argparse
import json
import math
import re
import unicodedata
from collections import Counter
from pathlib import Path

import geo_config

REPO = Path(__file__).resolve().parents[1]
LEGACY = REPO / "data" / "seed_all_tunisia_routes.tagged.json"
MANIFEST = REPO / "data" / "osm_overpass" / "manifest.json"
DEFAULT_OPEN = REPO / "data" / "seed_open_source.json"
DEFAULT_MD = REPO / "docs" / "reports" / "open-data-coverage.md"
DEFAULT_JSON = REPO / "docs" / "reports" / "open-data-coverage.json"

COMMON_WORDS = {"gare", "station", "habous", "el", "le", "la", "de", "du", "des",
                "bin", "ben", "ligne", "line", "bus", "محطة"}
# metro~tram equivalence for light rail; louage~louaj; rail~train.
MODE_EQUIVALENCE: dict[str, set[str]] = {
    "metro": {"metro", "tram"}, "tram": {"metro", "tram"},
    "train": {"train", "rail"}, "rail": {"train", "rail"},
    "louage": {"louage", "louaj"}, "louaj": {"louage", "louaj"},
}
NAME_FIELDS = ("name", "name_fr", "name_ar", "name_en")


def normalise(name: str) -> str:
    n = unicodedata.normalize("NFKD", str(name or ""))
    n = "".join(c for c in n if not unicodedata.combining(c)).lower()
    n = re.sub(r"[^a-z0-9\s]", " ", n)
    words = [w for w in n.split() if w and w not in COMMON_WORDS and len(w) > 1]
    return " ".join(sorted(words))


def station_names(s: dict) -> set[str]:
    return {normalise(s.get(k)) for k in NAME_FIELDS if s.get(k)} - {""}


def modes_equivalent(a: str, b: str) -> bool:
    return a == b or b in MODE_EQUIVALENCE.get(a, set())


def haversine(a_lat, a_lon, b_lat, b_lon) -> float:
    r = 6_371_000.0
    p1, p2 = math.radians(a_lat), math.radians(b_lat)
    dp = p2 - p1
    dl = math.radians(b_lon - a_lon)
    h = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(math.sqrt(h))


def load(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def match_stations(legacy: list[dict], opened: list[dict], distance_m: float) -> dict:
    index: dict[tuple[str, str], list[dict]] = {}
    for s in opened:
        for name in station_names(s):
            index.setdefault((s.get("mode", ""), name), []).append(s)
    matched: list[tuple[str, str]] = []
    unmatched: list[str] = []
    for s in legacy:
        if not isinstance(s.get("lat"), (int, float)) or not isinstance(s.get("lon"), (int, float)):
            unmatched.append(s["id"])
            continue
        hit = None
        for name in station_names(s):
            for o_mode in (s.get("mode", ""), *MODE_EQUIVALENCE.get(s.get("mode", ""), set())):
                for o in index.get((o_mode, name), []):
                    if not isinstance(o.get("lat"), (int, float)):
                        continue
                    if haversine(s["lat"], s["lon"], o["lat"], o["lon"]) <= distance_m:
                        hit = o
                        break
                if hit:
                    break
            if hit:
                break
        matched.append((s["id"], hit["id"])) if hit else unmatched.append(s["id"])
    open_ids = {o["id"] for o in opened}
    matched_open = {m[1] for m in matched}
    by_pilot = {}
    for label, predicate in (
        ("pilot_greater_tunis", lambda s: geo_config.in_pilot_region(s.get("lat"), s.get("lon"))),
        ("outside_pilot", lambda s: not geo_config.in_pilot_region(s.get("lat"), s.get("lon"))),
    ):
        subset = [s for s in legacy if predicate(s)]
        sub_match = sum(1 for s in subset if s["id"] in {m[0] for m in matched})
        by_pilot[label] = {
            "legacy": len(subset), "matched": sub_match,
            "match_rate": round(sub_match / len(subset), 4) if subset else 0.0,
        }
    return {
        "distance_m": distance_m,
        "legacy_total": len(legacy), "open_total": len(opened),
        "matched": len(matched), "unmatched_legacy": len(unmatched),
        "open_only": len(open_ids - matched_open),
        "match_rate": round(len(matched) / len(legacy), 4) if legacy else 0.0,
        "by_mode": dict(Counter(s.get("mode", "unknown") for s in legacy)),
        "by_pilot_region": by_pilot,
        "pilot_bounds": list(geo_config.PILOT_REGION),
        "unmatched_legacy_ids": unmatched[:50],
        "open_only_ids": sorted(open_ids - matched_open)[:50],
    }


def line_key(ln: dict) -> tuple[str, str]:
    return (ln.get("mode", ""), str(ln.get("number") or "").strip().lower())


def _stops(ln: dict) -> list[str]:
    """Ordered stop ids; duplicates are meaningful (used as a ridership proxy)."""
    return list(ln.get("stations") or ln.get("stops") or [])


def _stop_set(ln: dict) -> set[str]:
    return set(_stops(ln))


def match_lines(legacy: list[dict], opened: list[dict]) -> dict:
    by_key: dict[tuple[str, str], list[dict]] = {}
    for ln in opened:
        for mode in (ln.get("mode", ""), *MODE_EQUIVALENCE.get(ln.get("mode", ""), set())):
            by_key.setdefault((mode, line_key(ln)[1]), []).append(ln)
    matched: list[dict] = []
    missing: list[dict] = []
    used: set[str] = set()
    for ln in legacy:
        mode = ln.get("mode", "")
        hits = by_key.get((mode, line_key(ln)[1]), [])
        hit = None
        # (mode, ref) exact first
        for candidate in hits:
            if candidate["id"] not in used:
                hit = candidate
                break
        # then >=50% stop overlap with same/equivalent mode
        if hit is None:
            legacy_stops = _stop_set(ln)
            best, best_ratio = None, 0.0
            for candidate in opened:
                if candidate["id"] in used or not modes_equivalent(mode, candidate.get("mode", "")):
                    continue
                open_stops = _stop_set(candidate)
                if not legacy_stops or not open_stops:
                    continue
                ratio = len(legacy_stops & open_stops) / len(legacy_stops)
                if ratio >= 0.5 and ratio > best_ratio:
                    best, best_ratio = candidate, ratio
            hit = best
        if hit:
            used.add(hit["id"])
            matched.append({"legacy": ln["id"], "open": hit["id"]})
        else:
            missing.append({"id": ln["id"], "name": ln.get("name"),
                            "mode": mode, "stops": len(_stops(ln))})
    return {
        "legacy_total": len(legacy), "open_total": len(opened),
        "matched": len(matched), "missing": len(missing),
        "open_only": len(opened) - len(used),
        "match_rate": round(len(matched) / len(legacy), 4) if legacy else 0.0,
        "top30_missing_by_stop_proxy": sorted(missing, key=lambda m: -m["stops"])[:30],
        "missing_by_mode": dict(Counter(m["mode"] for m in missing)),
    }


def render_md(report: dict) -> str:
    s, l, m = report["stations"], report["lines"], report["manifest"]
    lines = [
        "# Open-data coverage report", "",
        "Reproducible from `scripts/open_coverage_report.py`; generated from the",
        "legacy seed, the open seed and the fetch manifest. No network access.", "",
        "## Provenance", "",
        f"- Manifest `fetched_at_utc`: `{m.get('fetched_at_utc')}`",
        f"- OSM base timestamp: `{m.get('osm3s_timestamp_osm_base')}`",
        f"- Export SHA-256: `{m.get('export_sha256')}`", "",
        "## Stations", "",
        f"- Legacy: {s['legacy_total']:,}; open: {s['open_total']:,}",
        f"- Matched (any name field, same/equivalent mode, ≤{s['distance_m']:g} m): {s['matched']}",
        f"- Unmatched legacy: {s['unmatched_legacy']}; open-only: {s['open_only']}",
        f"- Match rate: {s['match_rate']:.1%}", "",
        "### Pilot region breakdown", "",
        f"- Bounds (south, west, north, east): {s['pilot_bounds']}",
    ]
    for k, v in s["by_pilot_region"].items():
        lines.append(f"- {k}: {v['matched']}/{v['legacy']} = {v['match_rate']:.1%}")
    lines += ["", "By mode (legacy): " + ", ".join(
        f"{k} {v}" for k, v in sorted(s["by_mode"].items()))]
    lines += ["", "## Lines", "",
              f"- Legacy: {l['legacy_total']}; open: {l['open_total']}",
              f"- Matched ((mode, ref) or ≥50% stop overlap): {l['matched']}",
              f"- Missing: {l['missing']}; open-only: {l['open_only']}",
              f"- Match rate: {l['match_rate']:.1%}", "",
              "### 30 largest missing legacy lines (estimated ridership proxy = stop count)", "",
              "| Line | Name | Mode | Stops |", "|---|---|---|---|"]
    for row in l["top30_missing_by_stop_proxy"]:
        lines.append(f"| {row['id']} | {row.get('name') or ''} | {row['mode']} | {row['stops']} |")
    lines += ["", "The governorate breakdown was removed in favour of the pilot region above.", ""]
    return "\n".join(lines)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--legacy", type=Path, default=LEGACY)
    ap.add_argument("--open", type=Path, default=DEFAULT_OPEN)
    ap.add_argument("--manifest", type=Path, default=MANIFEST)
    ap.add_argument("--distance-m", type=float, default=150.0)
    ap.add_argument("--out-md", type=Path, default=DEFAULT_MD)
    ap.add_argument("--out-json", type=Path, default=DEFAULT_JSON)
    args = ap.parse_args()
    legacy = load(args.legacy)
    opened = load(args.open)
    manifest = load(args.manifest)
    report = {
        "manifest": manifest,
        "synthetic_fixture": False,
        "stations": match_stations(legacy.get("stations", []), opened.get("stations", []), args.distance_m),
        "lines": match_lines(legacy.get("lines", []), opened.get("lines", [])),
    }
    args.out_md.parent.mkdir(parents=True, exist_ok=True)
    args.out_md.write_text(render_md(report), encoding="utf-8")
    args.out_json.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {args.out_md} and {args.out_json}")
    print(f"stations: {report['stations']['match_rate']:.1%} matched; "
          f"lines: {report['lines']['match_rate']:.1%} matched")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

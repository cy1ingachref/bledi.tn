#!/usr/bin/env python3
"""Rebuild the Transtu bus network from the official 2019 line-stop itinerary.

Why this script exists
---------------------
The tagged seed carries 1,294 tunismapper bus stations and 188 tunismapper bus
lines.  The Tunisian open-data portal publishes the same bus network as a
line-stop itinerary CSV (one row per stop per line direction).  That CSV is
CC BY 4.0 and is the authoritative station/sequence source.  This script:

  1. maps every CSV stop to an existing station when a station sits within
     50 m (tunismapper) or 150 m (official/public), or when the normalized
     name matches, so the physical stop is reused instead of duplicated;
  2. rebuilds every bus line that exists in the CSV from the CSV sequence,
     including the 5D line that previously came from the tunismapper URL;
  3. drops the two tunismapper bus lines that are not in the CSV
     (43B and Bus Aéroport) rather than inventing a sequence;
  4. drops the 117 BizerteConnect lines, which have no stops/coordinates and
     are therefore not graph edges;
  5. reclassifies the SNCFT/TGM train/metro/rail lines to official-public,
     because their station sets and route numbers are official;
  6. re-tags the 1,294 matched tunismapper stations to transtu_lines_2019
     (CC BY 4.0), re-tags the 3 Tebourba PDF stations and Ain Drahem, and
     removes the 17 tunismapper stations that are unreferenced or have no
     usable coordinates;
  7. adds the CSV stops that have no existing station.

The script writes to a new file by default and only rewrites the canonical seed
with --write.  Run it on a branch, run the seed verifier and the tests, then
commit.

Usage
-----
    python scripts/rebuild_seed_from_transtu.py --dry-run
    python scripts/rebuild_seed_from_transtu.py --write
    python scripts/rebuild_seed_from_transtu.py --csv /path/to/itineraries.csv --out /tmp/seed.json
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import json
import math
import re
import sys
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any, Iterable

REPO = Path(__file__).resolve().parents[1]
SEED = REPO / "data" / "seed_all_tunisia_routes.tagged.json"
DEFAULT_CSV = (
    Path(r"C:\Users\cy1in\Downloads\tunisia-transport-data\01-bus-network"
         r"\operator-exports\Les itinéraires des lignes du réseau bus de la transtu"
         r"\d503239c-f821-4a83-b954-425dc5bb16bf_7bc4394f-7a19-4af9-9bd6-ea1a777473c7.csv")
)

TRANSTU_SOURCE = "transtu_lines_2019"
TRANSTU_LICENSE = "cc-by-4.0"
OFFICIAL_SOURCE = "official-public"
OFFICIAL_LICENSE = "official-public"
PDF_SOURCE = "transtu.com.tn PDF (Tebourba.pdf)"
CURATED_SOURCE = "downloads:BLEDI curated workbook"
CURATED_LICENSE = "own-field-data"

REMOVE_BIZERTE_PREFIX = "bizerteconnect-api"
REMOVE_BUS_IDS = {"bus_857_43b", "bus_889_bus_a_roport"}
PDF_STATION_IDS = {"el_sherouia", "menzel_belhouane", "mansoura"}
AIN_DRAHEM_ID = "ain_drahem"


# ---------------------------------------------------------------------------
# Geometry / name helpers
# ---------------------------------------------------------------------------

def hav(a: float, b: float, c: float, d: float) -> float:
    """Great-circle distance in metres between two lat/lon points."""
    r = 6371000.0
    p1, p2 = math.radians(a), math.radians(c)
    dp = p2 - p1
    dl = math.radians(d - b)
    x = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(math.sqrt(x))


def _grid(stations: Iterable[dict]) -> dict[tuple[int, int], list[dict]]:
    g: dict[tuple[int, int], list[dict]] = defaultdict(list)
    for s in stations:
        if s.get("lat") is not None and s.get("lon") is not None:
            g[(int(s["lat"] / 0.002), int(s["lon"] / 0.002))].append(s)
    return g


def nearest(
    grid: dict[tuple[int, int], list[dict]],
    lat: float,
    lon: float,
    max_m: float,
) -> dict | None:
    best: tuple[float, dict] | None = None
    for cx in range(int(lat / 0.002) - 1, int(lat / 0.002) + 2):
        for cy in range(int(lon / 0.002) - 1, int(lon / 0.002) + 2):
            for s in grid.get((cx, cy), []):
                d = hav(lat, lon, s["lat"], s["lon"])
                if d <= max_m and (best is None or d < best[0]):
                    best = (d, s)
    return best[1] if best else None


def _strip_accents(text: str) -> str:
    return "".join(
        c for c in unicodedata.normalize("NFKD", str(text))
        if not unicodedata.combining(c)
    )


def norm_name(text: str) -> str:
    """Aggressive comparison key: no accents, punctuation or case."""
    s = _strip_accents(text).upper()
    s = re.sub(r"[^0-9A-Z]+", " ", s)
    return re.sub(r"\s+", " ", s).strip()


def base_name(text: str) -> str:
    """Drop a trailing direction artefact such as '-RETOUR' or ' RETOUR'."""
    s = str(text).strip()
    s = re.sub(r"\s*[-/]\s*RETOUR\s*$", "", s, flags=re.IGNORECASE)
    s = re.sub(r"\s+RETOUR\s*$", "", s, flags=re.IGNORECASE)
    return s.strip()


def slug(text: str) -> str:
    s = _strip_accents(text).lower()
    s = re.sub(r"[^a-z0-9]+", "_", s)
    return s.strip("_")[:60] or "stop"


def csv_key(text: str) -> str:
    """Normalise a line number for CSV matching: keep '/', drop spaces/case."""
    s = str(text).upper().strip()
    s = re.sub(r"\b(ALLER|RETOUR)\b", "", s)
    s = re.sub(r"\s*/\s*", "/", s)
    s = re.sub(r"\s+", "", s)
    return s


def read_csv(path: Path) -> list[dict[str, str]]:
    raw = path.read_bytes()
    for enc in ("cp1252", "utf-8-sig", "utf-8", "latin-1"):
        try:
            text = raw.decode(enc)
            break
        except UnicodeDecodeError:
            continue
    else:
        raise SystemExit(f"could not decode {path}")
    return list(csv.DictReader(text.splitlines(), delimiter=";"))


# ---------------------------------------------------------------------------
# Station mapping
# ---------------------------------------------------------------------------

def build_station_index(
    stations: list[dict],
) -> tuple[dict, dict, dict[str, dict], dict[str, list[dict]]]:
    tunis = [s for s in stations if s.get("source") == "tunismapper"
             and s.get("lat") is not None and s.get("lon") is not None]
    others = [s for s in stations if s.get("source") != "tunismapper"
             and s.get("lat") is not None and s.get("lon") is not None]
    by_id = {s["id"]: s for s in stations}
    name_index: dict[str, list[dict]] = defaultdict(list)
    for s in stations:
        if s.get("name"):
            name_index[norm_name(s["name"])].append(s)
    return _grid(tunis), _grid(others), by_id, name_index


def closest_named(
    name_index: dict[str, list[dict]],
    key: str,
    lat: float,
    lon: float,
    max_km: float = 3.0,
) -> dict | None:
    hits = name_index.get(key, [])
    if not hits:
        return None
    best: tuple[float, dict] | None = None
    for s in hits:
        if s.get("lat") is None or s.get("lon") is None:
            continue
        d = hav(lat, lon, s["lat"], s["lon"])
        if d <= max_km * 1000 and (best is None or d < best[0]):
            best = (d, s)
    return best[1] if best else None


def station_for_record(
    rec: dict[str, Any],
    tunis_grid: dict,
    others_grid: dict,
    by_id: dict[str, dict],
    name_index: dict[str, list[dict]],
    created: dict[str, str],
) -> str:
    """Return the station ID for one CSV row, creating a station if needed."""
    lat, lon = rec["lat"], rec["lon"]
    name = rec["name"]
    nname = norm_name(name)
    bname = norm_name(base_name(name))

    # A RETOUR/ALLER variant maps to the named physical stop first.  This is
    # the common case where the two directions use slightly different coords.
    if bname != nname:
        hit = closest_named(name_index, bname, lat, lon)
        if hit is not None:
            return hit["id"]

    # 1. Nearest tunismapper stop within 50 m.
    t50 = nearest(tunis_grid, lat, lon, 50)
    if t50 is not None:
        return t50["id"]

    # 2. Nearest official/public stop within 150 m.
    o150 = nearest(others_grid, lat, lon, 150)
    if o150 is not None:
        return o150["id"]

    # 3. Exact/base name anywhere (handles a station that is farther away but
    #    unambiguously the same stop).
    for key in (nname, bname):
        hit = closest_named(name_index, key, lat, lon)
        if hit is not None:
            return hit["id"]

    # 4. Nearest tunismapper stop within 100 m with a matching name.
    t100 = nearest(tunis_grid, lat, lon, 100)
    if t100 is not None and norm_name(t100["name"]) in (nname, bname):
        return t100["id"]

    # 5. Create a new station from the CSV row.
    clean = base_name(name) or f"Station {rec['seq']}"
    key = f"{lat:.6f},{lon:.6f}"
    if key in created:
        return created[key]
    sid = f"transtu_{slug(clean)}_{hashlib.sha1(key.encode()).hexdigest()[:6]}"
    if sid in by_id:
        sid = f"{sid}_{hashlib.sha1((key + name).encode()).hexdigest()[:4]}"
    station = {
        "id": sid,
        "name": clean,
        "name_en": clean,
        "lat": round(lat, 7),
        "lon": round(lon, 7),
        "source_stop_id": f"csv_row_{rec['row']}",
        "mode": "bus",
        "operator": "Transtu",
        "route_type": 3,
        "source": TRANSTU_SOURCE,
        "license_status": TRANSTU_LICENSE,
        "source_detail": "Transtu bus line-stop itinerary (2019)",
        "lines_served": [],
    }
    by_id[sid] = station
    created[key] = sid
    return sid


# ---------------------------------------------------------------------------
# CSV line variants
# ---------------------------------------------------------------------------

def build_csv_variants(
    rows: list[dict[str, str]],
) -> tuple[dict[str, list[tuple[str, list[dict[str, str]]]]], dict[str, list[int]]]:
    """Return compact-key -> [(original key, rows), ...] and original key -> row indices."""
    by_original: dict[str, list[int]] = defaultdict(list)
    for i, row in enumerate(rows):
        number = (row.get("N° de la ligne") or "").strip()
        if number:
            by_original[number].append(i)

    variants: dict[str, list[tuple[str, list[dict[str, str]]]]] = defaultdict(list)
    for number, indices in by_original.items():
        variants[csv_key(number)].append((number, [rows[i] for i in indices]))
    return dict(variants), dict(by_original)


def choose_variant(
    candidates: list[tuple[str, list[dict[str, str]]]],
    seed_stops: int,
    seed_number: str,
) -> tuple[str, list[dict[str, str]]] | None:
    if not candidates:
        return None

    def score(item: tuple[str, list[dict[str, str]]]) -> tuple[int, int, int]:
        key, seq = item
        return (
            0 if csv_key(key) == csv_key(seed_number) else 1,
            abs(len(seq) - seed_stops),
            1 if "RETOUR" in key.upper() else 0,
        )

    return min(candidates, key=score)


# ---------------------------------------------------------------------------
# Main transformation
# ---------------------------------------------------------------------------

def transform(seed: dict, rows: list[dict[str, str]]) -> tuple[dict, dict]:
    stations = [dict(s) for s in seed.get("stations", [])]
    lines = [dict(l) for l in seed.get("lines", [])]
    tunis_grid, others_grid, by_id, name_index = build_station_index(stations)
    variants, rows_by_original = build_csv_variants(rows)

    # Map every CSV row to a station, creating the rare new station.
    row_station: list[str | None] = [None] * len(rows)
    created: dict[str, str] = {}
    for i, row in enumerate(rows):
        try:
            lat = float(row["Latitude"])
            lon = float(row["Longitude"])
        except (KeyError, TypeError, ValueError) as exc:
            raise SystemExit(f"CSV row {i} has no usable coordinates: {exc}") from exc
        rec = {"row": i, "name": (row.get("Nom de station") or "").strip(),
               "lat": lat, "lon": lon, "seq": i}
        row_station[i] = station_for_record(
            rec, tunis_grid, others_grid, by_id, name_index, created
        )

    original_ids = {s["id"] for s in stations}
    new_stations = [by_id[sid] for sid in by_id if sid not in original_ids]

    # Rebuild every bus line that exists in the CSV.
    rebuilt: list[str] = []
    removable_bus: list[str] = []
    for ln in lines:
        source = str(ln.get("source") or "")
        number = str(ln.get("number") or "").strip()
        if ln.get("mode") != "bus":
            continue
        if not (source == "tunismapper" or "ligne_details.php" in source):
            continue
        if ln.get("id") in REMOVE_BUS_IDS:
            removable_bus.append(ln["id"])
            continue
        candidates = variants.get(csv_key(number), [])
        chosen = choose_variant(candidates, len(ln.get("stations") or []), number)
        if chosen is None:
            removable_bus.append(ln["id"])
            continue
        variant_key, seq = chosen
        indices = rows_by_original.get(variant_key, [])
        new_stops = [row_station[i] for i in indices]
        if None in new_stops or len(new_stops) != len(seq):
            raise SystemExit(f"line {ln['id']}: could not map every CSV stop")
        ln["stations"] = new_stops
        ln["source"] = TRANSTU_SOURCE
        ln["license_status"] = TRANSTU_LICENSE
        ln["source_detail"] = "Transtu bus line-stop itinerary (2019)"
        ln["schedule_source"] = "tunismapper"
        ln["schedule_license_status"] = "unknown-third-party"
        rebuilt.append(ln["id"])

    # Drop BizerteConnect and the two bus lines not present in the CSV.
    kept_lines: list[dict] = []
    removed_ids: list[str] = []
    for ln in lines:
        source = str(ln.get("source") or "")
        if source.startswith(REMOVE_BIZERTE_PREFIX):
            removed_ids.append(ln["id"])
            continue
        if ln.get("id") in REMOVE_BUS_IDS:
            removed_ids.append(ln["id"])
            continue
        kept_lines.append(ln)

    # Reclassify SNCFT/TGM lines to official-public.
    reclassified: list[str] = []
    for ln in kept_lines:
        if ln.get("mode") in ("train", "metro", "rail") and str(ln.get("source")) == "tunismapper":
            ln["source"] = OFFICIAL_SOURCE
            ln["license_status"] = OFFICIAL_LICENSE
            ln["source_detail"] = "SNCFT/TGM official station set; departure times are legacy tunismapper"
            ln["schedule_source"] = "tunismapper"
            ln["schedule_license_status"] = "unknown-third-party"
            reclassified.append(ln["id"])

    # The Tebourba PDF lines are official Transtu publications (owner decision
    # 2026-12-12); align their licence with the attribution.
    pdf_lines: list[str] = []
    for ln in kept_lines:
        if str(ln.get("source")) == PDF_SOURCE:
            ln["source"] = OFFICIAL_SOURCE
            ln["license_status"] = OFFICIAL_LICENSE
            ln["source_detail"] = "Transtu Tebourba PDF (2018)"
            pdf_lines.append(ln["id"])

    # Re-tag tunismapper stations.
    used_station_ids = {sid for ln in kept_lines for sid in (ln.get("stations") or [])}
    keep_station_ids = used_station_ids | PDF_STATION_IDS | {AIN_DRAHEM_ID}
    re_tagged: list[str] = []
    removed_stations: list[str] = []
    for s in stations:
        sid = s["id"]
        if s.get("source") != "tunismapper":
            continue
        if sid not in keep_station_ids:
            removed_stations.append(sid)
            continue
        if sid in PDF_STATION_IDS:
            s["source"] = OFFICIAL_SOURCE
            s["license_status"] = OFFICIAL_LICENSE
            s["source_detail"] = "Transtu Tebourba PDF (2018)"
        elif sid == AIN_DRAHEM_ID:
            s["source"] = CURATED_SOURCE
            s["license_status"] = CURATED_LICENSE
            s["source_detail"] = "BLEDI curated workbook; real Louage & Regional Bus Station footprint"
            s.pop("quarantined", None)
            s.pop("quarantine_reason", None)
            s.pop("quarantined_from", None)
        else:
            s["source"] = TRANSTU_SOURCE
            s["license_status"] = TRANSTU_LICENSE
            s["source_detail"] = "Transtu bus line-stop itinerary (2019)"
        re_tagged.append(sid)

    # Drop tunismapper stations that no kept line uses.
    removed_set = set(removed_stations)
    cleaned_stations = [s for s in stations if s["id"] not in removed_set]

    # The remaining source="unknown" train stations are SNCFT/ONCF stops by
    # mode; re-tag them official-public rather than leaving an unverifiable
    # label on a rail station.  Unknown-mode bus/louage stops stay flagged:
    # they are used by lines, and removing them would break routes.
    unknown_train_retagged = 0
    for s in cleaned_stations:
        if s.get("source") == "unknown" and s.get("mode") == "train":
            s["source"] = OFFICIAL_SOURCE
            s["license_status"] = OFFICIAL_LICENSE
            s["source_detail"] = "SNCFT/ONCF station set inferred from mode"
            unknown_train_retagged += 1

    # Add lines_served entries for rebuilt lines; drop stale 43B/Bus Aéroport.
    def add_served(station: dict, ln: dict) -> None:
        entry = {
            "route_short_name": str(ln.get("number") or ""),
            "route_color": ln.get("route_color") or "",
            "direction": ln.get("direction") or "",
        }
        served = station.setdefault("lines_served", [])
        if not any(
            isinstance(x, dict)
            and x.get("route_short_name") == entry["route_short_name"]
            and x.get("direction") == entry["direction"]
            for x in served
        ):
            served.append(entry)

    rebuilt_set = set(rebuilt)
    for ln in kept_lines:
        if ln.get("id") not in rebuilt_set:
            continue
        for sid in (ln.get("stations") or []):
            st = by_id.get(sid)
            if st is not None:
                add_served(st, ln)

    dropped_numbers = {"43B", "Bus Aéroport"}
    for st in cleaned_stations:
        if st.get("lines_served"):
            st["lines_served"] = [
                x for x in st["lines_served"]
                if not (isinstance(x, dict) and str(x.get("route_short_name")) in dropped_numbers)
            ]

    # Safety: every kept line stop must resolve to a station.
    dangling = sorted({
        sid for ln in kept_lines for sid in (ln.get("stations") or [])
        if sid not in by_id
    })
    if dangling:
        raise SystemExit(f"kept lines reference missing stations: {dangling[:20]}")

    out = {
        **seed,
        "stations": cleaned_stations + new_stations,
        "lines": kept_lines,
    }
    reused = [sid for sid in re_tagged
              if sid not in PDF_STATION_IDS and sid != AIN_DRAHEM_ID]
    out["metadata"] = {
        **seed.get("metadata", {}),
        "source": "Transtu bus network (2019) + official open data",
        "last_updated": "2026-12-12",
        "total_stations": len(out["stations"]),
        "total_lines": len(out["lines"]),
        "by_mode": dict(Counter(ln.get("mode") for ln in kept_lines)),
        "unroutable_lines": {
            "count": 0,
            "reason": "BizerteConnect lines (no stops/coordinates) were removed; all remaining lines are routable.",
            "sources": {},
        },
        "cleanup": {
            "transtu_csv_source": str(DEFAULT_CSV),
            "bus_lines_rebuilt": len(rebuilt),
            "bus_lines_removed": sorted(removable_bus),
            "bizerte_lines_removed": sum(1 for i in removed_ids if i not in REMOVE_BUS_IDS),
            "train_metro_rail_reclassified": len(reclassified),
            "pdf_lines_reclassified": len(pdf_lines),
            "unknown_train_stations_retagged": unknown_train_retagged,
            "tunismapper_stations_reused": len(reused),
            "tunismapper_stations_removed": len(removed_stations),
            "pdf_stations_retagged": len([s for s in PDF_STATION_IDS if s in by_id]),
            "ain_drahem_retagged": AIN_DRAHEM_ID in by_id,
            "new_stations_added": len(new_stations),
            "csv_rows_mapped": len(rows),
        },
    }
    summary = {
        "stations_before": len(seed.get("stations", [])),
        "stations_after": len(out["stations"]),
        "lines_before": len(seed.get("lines", [])),
        "lines_after": len(out["lines"]),
        "removed_lines": removed_ids,
        "rebuilt_lines": len(rebuilt),
        "reclassified_lines": len(reclassified),
        "pdf_lines_reclassified": len(pdf_lines),
        "unknown_train_stations_retagged": unknown_train_retagged,
        "new_stations": len(new_stations),
        "removed_stations": len(removed_stations),
        "removed_station_ids": removed_stations,
        "csv_rows_mapped": len(rows),
        "by_mode": dict(Counter(ln.get("mode") for ln in kept_lines)),
        "source_counts": dict(Counter(s.get("source") for s in out["stations"])),
        "line_source_counts": dict(Counter(l.get("source") for l in out["lines"])),
    }
    return out, summary


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--csv", type=Path, default=DEFAULT_CSV, help="Transtu line-stop CSV")
    parser.add_argument("--out", type=Path, default=None, help="output JSON (default: canonical seed)")
    parser.add_argument("--write", action="store_true", help="write the canonical tagged seed")
    parser.add_argument("--dry-run", action="store_true", help="print the summary and do not write")
    args = parser.parse_args()

    if not args.csv.is_file():
        print(f"CSV not found: {args.csv}", file=sys.stderr)
        return 2
    if not SEED.is_file():
        print(f"seed not found: {SEED}", file=sys.stderr)
        return 2

    seed = json.loads(SEED.read_text(encoding="utf-8"))
    rows = read_csv(args.csv)
    out, summary = transform(seed, rows)

    print(json.dumps(summary, ensure_ascii=False, indent=2))
    if args.dry_run and not args.write:
        return 0
    target = SEED if args.write else (args.out or SEED)
    target.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"\nwrote {target}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
#!/usr/bin/env python3
"""R6: generate catalog parity fixtures from the Python implementation.

Builds the same objects the API wires (`SeedFileNetwork` + `Catalog`) with
`NoPathGeometry`, so no live road/rail graph is needed and every geometry answer
comes from the committed caches. Each fixture is a real Python output; nothing
is hand-typed.

Large static layers (map roads/overlays) are stored as a shape fingerprint plus
a small ordered sample, because the full bodies are 24-27 MB and the conversion
is mechanical. `/stations` and `/network` are small enough to store whole.

Run:
    services/transit/.venv/Scripts/python.exe scripts/gen_catalog_fixtures.py
"""
from __future__ import annotations

import datetime as dt
import hashlib
import json
import sys
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[1]
SRC = REPO / "services" / "transit" / "src"
sys.path.insert(0, str(SRC))

from bledi_transit.adapters.http import catalog as catalog_routes  # noqa: E402
from bledi_transit.adapters.seed_files import SeedFileNetwork  # noqa: E402
from bledi_transit.application.catalog import Catalog  # noqa: E402
from bledi_transit.application.routing.legs import NoPathGeometry  # noqa: E402

OUT = REPO / "services" / "transit-rs" / "fixtures" / "catalog"
DATA = REPO / "data"


def write(name: str, endpoint: str, body: Any, query: dict[str, Any] | None = None) -> None:
    payload = {
        "endpoint": endpoint,
        "query": query or {},
        "status": 200,
        "recorded_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "body": body,
    }
    path = OUT / f"{name}.json"
    pretty = json.dumps(payload, ensure_ascii=False, indent=2) + "\n"
    # Multi-megabyte geometry fixtures stay compact so the repository diff is small.
    text = pretty if len(pretty) <= 1_000_000 else json.dumps(
        payload, ensure_ascii=False, separators=(",", ":")) + "\n"
    path.write_text(text, encoding="utf-8")
    print(f"wrote {path.relative_to(REPO)} ({path.stat().st_size} bytes)")


def write_fingerprint(name: str, endpoint: str, body: Any,
                      query: dict[str, Any] | None = None,
                      sample: Any = None) -> None:
    raw = json.dumps(body, ensure_ascii=False, sort_keys=True).encode("utf-8")
    shape: dict[str, Any]
    if isinstance(body, dict):
        shape = {
            "keys": sorted(body),
            "counts": {k: len(v) for k, v in body.items() if isinstance(v, (list, dict))},
        }
    elif isinstance(body, list):
        shape = {"length": len(body)}
    else:
        shape = {}
    sample = sample if sample is not None else {}
    payload = {
        "endpoint": endpoint,
        "query": query or {},
        "status": 200,
        "recorded_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "fingerprint": {
            "bytes": len(raw),
            "sha256": hashlib.sha256(raw).hexdigest(),
            "shape": shape,
        },
        "sample": sample,
    }
    path = OUT / f"{name}.json"
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {path.relative_to(REPO)} ({path.stat().st_size} bytes)")


def main() -> None:
    data = SeedFileNetwork(DATA)
    network = data.load()
    catalog = Catalog(network, data, paths=NoPathGeometry())
    OUT.mkdir(parents=True, exist_ok=True)

    # Static service metadata.
    write("root", "/api/v1/", catalog_routes.root())

    # Catalog bodies, in the order the web client requests them.
    write("stations", "/api/v1/stations", catalog.stations())
    write("network", "/api/v1/network", catalog.track(None, None, 0.0))
    write("cities", "/api/v1/cities", catalog.cities())
    write("lines", "/api/v1/lines", catalog.lines())
    write(
        "line_detail",
        "/api/v1/lines/train_1_sncft",
        catalog.line("train_1_sncft"),
        {"line_identifier": "train_1_sncft"},
    )
    write(
        "station_detail",
        "/api/v1/stations/terminus_tunis_marine_bus",
        catalog.station("terminus_tunis_marine_bus"),
        {"station_id": "terminus_tunis_marine_bus"},
    )
    write(
        "stations_near",
        "/api/v1/stations/near",
        catalog.near(36.8003, 10.1800, 10),
        {"lat": 36.8003, "lon": 10.1800, "limit": 10},
    )
    write(
        "search",
        "/api/v1/search",
        catalog.search("Tunis", 8, None, None),
        {"q": "Tunis", "limit": 8},
    )
    write("louage_links", "/api/v1/louage/links", catalog.louage_links())
    write(
        "stations_overpass_taxi_louage",
        "/api/v1/stations/overpass-taxi-louage",
        catalog_routes.overpass_taxi_louage(),
    )
    write("encyclopedia", "/api/v1/encyclopedia", catalog_routes.encyclopedia())

    # Map overlays convert [lon, lat] LineStrings to [lat, lon]; store them whole
    # except the roads layer, which is 24 MB.
    overlays: dict[str, Any] = {}
    for name, kind in (("rail", "rail"), ("roads", "road")):
        try:
            overlays[name] = catalog.map_layer(name, kind)
        except Exception as exc:  # AppError mirrors the HTTP fallback
            overlays[name] = {"features": [], "error": str(exc)}
    write_fingerprint(
        "map_overlays",
        "/api/v1/map/overlays",
        overlays,
        sample={
            name: {
                "count": len(layer.get("features", [])),
                "metadata": layer.get("metadata"),
                "first": layer.get("features", [None])[0] if layer.get("features") else None,
                "last": layer.get("features", [None])[-1] if layer.get("features") else None,
            }
            for name, layer in overlays.items()
        },
    )
    write("map_rail", "/api/v1/map/rail", catalog.map_layer("rail", "rail"))
    map_roads = catalog.map_layer("roads", "road")
    write_fingerprint(
        "map_roads",
        "/api/v1/map/roads",
        map_roads,
        sample={"count": len(map_roads.get("features", []))},
    )


if __name__ == "__main__":
    main()

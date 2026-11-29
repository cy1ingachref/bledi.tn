"""Shared request list for the R0 parity corpus, benchmark and comparator.

Every request is a (group, id, method, path, params) tuple. No response data is
defined here: requests are built from the recorded golden-route file, the five
queries in docs/rust_routing_port_plan.md section 2.2, and explicit edge cases.
"""
from __future__ import annotations

import json
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[1]
GOLDEN = REPO / "tests" / "golden_routes.json"
PREFIX = "/api/v1"

Request = tuple[str, str, str, str, dict[str, Any]]


def _plan(req_id: str, group: str, a: dict, b: dict, **extra: Any) -> Request:
    params: dict[str, Any] = {
        "start_lat": a["lat"], "start_lon": a["lon"],
        "end_lat": b["lat"], "end_lon": b["lon"],
    }
    params.update(extra)
    return (group, req_id, "GET", f"{PREFIX}/route/plan", params)


def golden_requests() -> list[Request]:
    """One /route/plan replay per golden pair (the 54 pairs)."""
    data = json.loads(GOLDEN.read_text(encoding="utf-8"))
    return [_plan(p["id"], "golden", p["from"], p["to"]) for p in data["pairs"]]


def measured_requests() -> list[Request]:
    """The five distinct measured queries from port plan section 2.2."""
    tunis = {"lat": 36.8003, "lon": 10.1800}
    ariana = {"lat": 36.8622, "lon": 10.1936}
    sousse = {"lat": 35.8256, "lon": 10.6400}
    gabes = {"lat": 33.8815, "lon": 10.0982}
    fresh_a = {"lat": 36.7600, "lon": 10.1300}
    fresh_b = {"lat": 33.8400, "lon": 10.0600}
    return [
        _plan("M01_short_tunis_ariana", "measured", tunis, ariana),
        _plan("M02_medium_tunis_sousse", "measured", tunis, sousse),
        _plan("M03_cross_tunis_gabes", "measured", tunis, gabes),
        _plan("M04_cross_train_rail", "measured", tunis, gabes,
              modes_include="train,rail"),
        _plan("M05_medium_bus_no_route", "measured", tunis, sousse,
              modes_include="bus"),
    ]


def edge_requests() -> list[Request]:
    """Walk-only, taxi-only, no-route, caps, every objective and modes_include."""
    a = {"lat": 36.8003, "lon": 10.1800}
    b = {"lat": 36.8622, "lon": 10.1936}
    far = {"lat": 33.8815, "lon": 10.0982}
    out: list[Request] = []
    for mode in ("walk", "taxi", "bus", "metro", "train", "rural", "tram", "louaj"):
        out.append(_plan(f"E_mode_{mode}", "edge_modes", a, b, modes_include=mode))
    for obj in ("fastest", "cheapest", "fewest_transfers"):
        out.append(_plan(f"E_obj_{obj}", "edge_objectives", a, far, objective=obj))
    for n in (0, 1, 3):
        out.append(_plan(f"E_max_transfers_{n}", "edge_caps", a, far, max_transfers=n))
    for m in (100, 500, 2000):
        out.append(_plan(f"E_max_walk_{m}", "edge_caps", a, b, max_walk_m=m))
    out.append(_plan("E_no_route", "edge_caps", a, far, modes_include="walk"))
    out.append(_plan("E_same_point", "edge_caps", a, a))
    return out


def catalog_requests() -> list[Request]:
    """Every catalog endpoint with typical parameters (no fabricated data)."""
    # A real station id from the pinned legacy seed (no invented identifier).
    station = "terminus_tunis_marine_bus"
    def g(req_id: str, path: str, **params: Any) -> Request:
        return (f"catalog:{path}", req_id, "GET", f"{PREFIX}{path}", params)

    return [
        g("C01_health", "/health"),
        g("C02_root", "/"),
        g("C03_stations", "/stations"),
        g("C04_station_detail", f"/stations/{station}"),
        g("C05_stations_near", "/stations/near",
          lat=36.8003, lon=10.1800, limit=10),
        g("C06_overpass_taxi_louage", "/stations/overpass-taxi-louage"),
        g("C07_network", "/network"),
        g("C08_map_rail", "/map/rail"),
        g("C09_map_roads", "/map/roads"),
        g("C10_map_overlays", "/map/overlays"),
        g("C11_louage_links", "/louage/links"),
        g("C12_cities", "/cities"),
        g("C13_lines", "/lines"),
        g("C14_search", "/search", q="Tunis", limit=8),
        g("C15_encyclopedia", "/encyclopedia"),
    ]


def all_requests() -> list[Request]:
    return golden_requests() + measured_requests() + edge_requests() + catalog_requests()

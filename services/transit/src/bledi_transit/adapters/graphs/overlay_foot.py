"""Pedestrian paths from the shipped main-road overlay when the road graph is absent.

The 153 MB OSM road graph is opt-in. The transit image already contains the
smaller ``map_roads.geojson`` overlay, which carries main-road centre lines:
motorway, trunk, primary, secondary and tertiary ways and their links, with no
residential streets or footways. This adapter indexes those lines as a
lightweight undirected foot graph so an access/egress walk (whose endpoints are
not stations) can follow the main-road overlay instead of falling back to a
straight line. It never invents geometry: a pair with no nearby connected road
returns None and is reported as a gap.

Only ``foot`` is served here. Car/taxi legs and ride legs still require the full
road graph, so degraded mode remains degraded.
"""
from __future__ import annotations

import json
import logging
import threading
from pathlib import Path
from typing import Any

import numpy as np

from bledi_transit.adapters.graphs.road_graph import RoadRoute, road_route
from bledi_transit.adapters.graphs.search import Graph
from bledi_transit.domain.geo import haversine_m

# Motorways and trunk roads are not pedestrian ways.
NON_FOOT_HIGHWAYS = frozenset({"motorway", "motorway_link", "trunk", "trunk_link"})
WALK_SPEED_MPS = 1.4

_CACHE: dict[str, Graph | None] = {}
_LOCK = threading.Lock()
log = logging.getLogger("bledi.routing")


def _build(path: Path) -> Graph | None:
    if not path.is_file():
        return None
    data = json.loads(path.read_text(encoding="utf-8"))
    nodes: dict[tuple[float, float], int] = {}
    lats: list[float] = []
    lons: list[float] = []

    def node(lat: float, lon: float) -> int:
        key = (round(lat, 5), round(lon, 5))
        idx = nodes.get(key)
        if idx is None:
            idx = len(lats)
            nodes[key] = idx
            lats.append(lat)
            lons.append(lon)
        return idx

    eu: list[int] = []
    ev: list[int] = []
    elen: list[float] = []
    ename: list[int] = []
    for feature in data.get("features", []):
        if feature.get("properties", {}).get("highway") in NON_FOOT_HIGHWAYS:
            continue
        coords = feature.get("geometry", {}).get("coordinates") or []
        for start, end in zip(coords, coords[1:]):
            lon_a, lat_a = start[:2]
            lon_b, lat_b = end[:2]
            a, b = node(lat_a, lon_a), node(lat_b, lon_b)
            if a == b:
                continue
            metres = haversine_m(lat_a, lon_a, lat_b, lon_b)
            eu.extend((a, b))
            ev.extend((b, a))
            elen.extend((metres, metres))
            ename.extend((0, 0))

    if not eu:
        return None
    graph = Graph(
        lat=np.asarray(lats, dtype=np.float64),
        lon=np.asarray(lons, dtype=np.float64),
        eu=np.asarray(eu, dtype=np.int32),
        ev=np.asarray(ev, dtype=np.int32),
        elen=np.asarray(elen, dtype=np.float64),
        ename=np.asarray(ename, dtype=np.int32),
        names=[("", "", "")],
    )
    order = np.argsort(graph.eu, kind="stable")
    graph.add_profile(
        "foot", order,
        np.ones(graph.n_edges, dtype=bool),
        np.full(graph.n_edges, WALK_SPEED_MPS, dtype=np.float32),
    )
    return graph


def _graph(path: Path) -> Graph | None:
    key = str(path.resolve())
    with _LOCK:
        if key not in _CACHE:
            try:
                _CACHE[key] = _build(path)
            except Exception as exc:
                # Cache the failure too: a broken overlay is attempted once,
                # not rebuilt on every walking request.
                log.warning("could not build overlay foot graph from %s: %s", path, exc)
                _CACHE[key] = None
        return _CACHE[key]


def preload_overlay_foot(path: Path | None) -> bool:
    """Build the main-road overlay graph now, before the first walking request.

    Returns True only when the graph was built (or was already cached). A
    missing or unreadable overlay returns False so /health can stay honest and
    the service can continue in degraded mode.
    """
    if path is None or not path.is_file():
        return False
    return _graph(path) is not None


def overlay_foot_route(
    path: Path,
    a_lat: float, a_lon: float, b_lat: float, b_lon: float,
    *, max_snap_m: float = 250.0,
) -> RoadRoute | None:
    """Main-road overlay path between two points, or None when none is connected."""
    graph = _graph(path)
    if graph is None:
        return None
    return road_route(graph, a_lat, a_lon, b_lat, b_lon, "foot", max_snap_m=max_snap_m)

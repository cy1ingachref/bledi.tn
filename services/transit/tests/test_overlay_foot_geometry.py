"""Degraded-mode pedestrian geometry comes from the shipped street overlay."""
from __future__ import annotations

import json
from pathlib import Path

from bledi_transit.adapters.graphs.path_geometry import GraphPathGeometry
from bledi_transit.domain.geo import haversine_m

REPO = Path(__file__).resolve().parents[3]
CHIP_START = (36.7997, 10.1882)
CHIP_TUNIS_MARINE = (36.8002, 10.19283)
CHIP_MARSA_PLAGE = (36.8830424, 10.333452)
CHIP_END = (36.8822, 10.3240)


def _small_overlay(path: Path, points: list[list[float]]) -> None:
    path.write_text(json.dumps({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "properties": {"highway": "residential"},
            "geometry": {"type": "LineString", "coordinates": points},
        }],
    }), encoding="utf-8")


def test_degraded_foot_uses_overlay_but_car_does_not(tmp_path):
    _small_overlay(
        tmp_path / "map_roads.geojson",
        [[10.1880, 36.7995], [10.1900, 36.8001], [10.1930, 36.8004]],
    )
    paths = GraphPathGeometry.load(
        tmp_path / "road_graph.npz", tmp_path / "rail_graph.npz",
    )
    assert not paths.road_loaded
    assert paths.foot_overlay_loaded
    a, b = CHIP_START, CHIP_TUNIS_MARINE
    result = paths.road(*a, *b, "foot")
    assert result is not None
    geometry, distance_m = result
    assert len(geometry) >= 2
    assert distance_m >= 0.95 * haversine_m(*a, *b)
    assert paths.road(*a, *b, "car") is None


def test_degraded_without_overlay_has_no_foot_path(tmp_path):
    paths = GraphPathGeometry.load(
        tmp_path / "road_graph.npz", tmp_path / "rail_graph.npz",
    )
    assert not paths.foot_overlay_loaded
    assert paths.road(*CHIP_START, *CHIP_TUNIS_MARINE, "foot") is None


def test_la_marsa_chip_walk_gaps_have_real_overlay_paths():
    """The two degraded-mode gaps from Q1/Q1b are served by real streets."""
    paths = GraphPathGeometry.load(
        REPO / "data" / "absent_road_graph.npz",
        REPO / "data" / "absent_rail_graph.npz",
    )
    assert not paths.road_loaded  # health stays degraded
    assert paths.foot_overlay_loaded
    for a, b in (
        (CHIP_START, CHIP_TUNIS_MARINE),
        (CHIP_MARSA_PLAGE, CHIP_END),
    ):
        result = paths.road(*a, *b, "foot")
        assert result is not None
        geometry, distance_m = result
        assert len(geometry) >= 2
        assert geometry[0] == [a[0], a[1]]
        assert geometry[-1] == [b[0], b[1]]
        assert distance_m > haversine_m(*a, *b)  # follows streets, not a chord

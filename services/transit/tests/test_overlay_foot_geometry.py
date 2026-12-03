"""Degraded-mode pedestrian geometry comes from the shipped main-road overlay."""
from __future__ import annotations

import json
import logging
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from bledi_transit.adapters.graphs import overlay_foot
from bledi_transit.adapters.graphs.overlay_foot import preload_overlay_foot
from bledi_transit.adapters.graphs.path_geometry import GraphPathGeometry
from bledi_transit.domain.geo import haversine_m
from bledi_transit.main import Config, build_services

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
    """The two degraded-mode gaps from Q1/Q1b are served by the main-road overlay."""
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
        assert distance_m > haversine_m(*a, *b)  # follows roads, not a chord


MAIN_ROAD_CLASSES = frozenset({
    "motorway", "motorway_link",
    "trunk", "trunk_link",
    "primary", "primary_link",
    "secondary", "secondary_link",
    "tertiary", "tertiary_link",
})


def test_shipped_overlay_only_contains_main_road_classes():
    """The 'main-road overlay' claim is checked against the real shipped file."""
    data = json.loads((REPO / "data" / "map_roads.geojson").read_text(encoding="utf-8"))
    classes = {
        feature.get("properties", {}).get("highway")
        for feature in data["features"]
    }
    assert classes == MAIN_ROAD_CLASSES
    assert not (classes & {"residential", "footway", "service", "path"})


def test_preload_builds_overlay_before_the_first_walk(tmp_path):
    overlay = tmp_path / "map_roads.geojson"
    _small_overlay(
        overlay,
        [[10.1880, 36.7995], [10.1900, 36.8001], [10.1930, 36.8004]],
    )
    paths = GraphPathGeometry.load(
        tmp_path / "road_graph.npz", tmp_path / "rail_graph.npz",
    )
    assert preload_overlay_foot(paths.overlay_path)
    # A lazy build here would be a regression: the graph is already warm.
    with patch(
        "bledi_transit.adapters.graphs.overlay_foot._build",
        side_effect=AssertionError("overlay built lazily after startup"),
    ):
        assert paths.road(*CHIP_START, *CHIP_TUNIS_MARINE, "foot") is not None


def test_preload_is_idempotent_and_reports_unusable_overlay(tmp_path):
    overlay = tmp_path / "map_roads.geojson"
    _small_overlay(overlay, [[10.1880, 36.7995], [10.1900, 36.8001]])
    assert not preload_overlay_foot(None)
    assert not preload_overlay_foot(tmp_path / "absent.geojson")
    broken = tmp_path / "broken.geojson"
    broken.write_text("{not json", encoding="utf-8")
    assert not preload_overlay_foot(broken)
    assert preload_overlay_foot(overlay)
    with patch(
        "bledi_transit.adapters.graphs.overlay_foot._build",
        side_effect=AssertionError("overlay rebuilt on a second preload"),
    ):
        assert preload_overlay_foot(overlay)


def test_broken_overlay_is_attempted_once(tmp_path, caplog):
    """A malformed overlay is cached as a failure and logged only once."""
    broken = tmp_path / "broken.geojson"
    broken.write_text("{not json", encoding="utf-8")
    with caplog.at_level(logging.WARNING, logger="bledi.routing"):
        with patch.object(overlay_foot, "_build", wraps=overlay_foot._build) as build:
            for _ in range(2):
                assert overlay_foot.overlay_foot_route(
                    broken, *CHIP_START, *CHIP_TUNIS_MARINE,
                ) is None
            build.assert_called_once()
    warnings = [r for r in caplog.records if "could not build overlay foot graph" in r.message]
    assert len(warnings) == 1


def test_startup_preloads_only_in_degraded_mode():
    """The lifespan path warms the overlay only when the road graph is absent."""
    config = Config.from_env()
    degraded = replace(config, road_graph=REPO / "data" / "absent_road_graph.npz")
    services = build_services(degraded)
    assert not services.geometry.road_loaded
    assert services.geometry.foot_overlay_loaded
    assert services.geometry.foot_overlay_built

    with patch("bledi_transit.main.preload_overlay_foot") as preload:
        live = build_services(config)
    preload.assert_not_called()
    assert live.geometry.road_loaded
    assert not live.geometry.foot_overlay_built

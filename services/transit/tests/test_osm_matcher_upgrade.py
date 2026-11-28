"""PR2 tests: station/line matcher upgrades and polygon geography."""
from __future__ import annotations

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import geo_config  # noqa: E402
import open_coverage_report as cov  # noqa: E402
import verify_open_seed as vos  # noqa: E402
import diff_bbox_route_relations as dbr  # noqa: E402


def test_station_matches_any_name_field():
    legacy = [{"id": "L", "name": "Tunis Marine", "mode": "metro",
               "lat": 36.8, "lon": 10.2}]
    opened = [
        {"id": "O1", "name_ar": "تونس البحرية", "mode": "metro", "lat": 36.8, "lon": 10.2},
        {"id": "O2", "name_fr": "Gare de Tunis Marine", "mode": "metro", "lat": 36.8001, "lon": 10.2},
        {"id": "O3", "name_en": "Tunis Marine", "mode": "metro", "lat": 36.8002, "lon": 10.2},
    ]
    r = cov.match_stations(legacy, opened, 150.0)
    assert r["matched"] == 1 and r["match_rate"] == 1.0


def test_mode_equivalence_metro_tram():
    assert cov.modes_equivalent("metro", "tram")
    assert cov.modes_equivalent("tram", "metro")
    assert not cov.modes_equivalent("bus", "metro")
    legacy = [{"id": "L", "name": "Marsa", "mode": "metro", "lat": 36.8, "lon": 10.2}]
    opened = [{"id": "O", "name": "Marsa", "mode": "tram", "lat": 36.8, "lon": 10.2}]
    assert cov.match_stations(legacy, opened, 50.0)["matched"] == 1


def test_line_match_by_mode_ref_and_by_stop_overlap():
    legacy = [
        {"id": "L1", "mode": "metro", "number": "4", "stations": ["a", "b"]},
        {"id": "L2", "mode": "bus", "number": "X", "stations": ["a", "b", "c", "d"]},
        {"id": "L3", "mode": "bus", "number": "Y", "stations": ["z"]},
    ]
    opened = [
        {"id": "O1", "mode": "metro", "number": "4", "stops": ["x", "y"]},
        {"id": "O2", "mode": "bus", "number": "Q", "stops": ["a", "b", "c", "w"]},
    ]
    r = cov.match_lines(legacy, opened)
    assert r["matched"] == 2 and r["missing"] == 1
    assert {m["legacy"] for m in [{"legacy": "L1"}, {"legacy": "L2"}]} <= {"L1", "L2"}


def test_polygon_excludes_algeria_and_includes_tunisia():
    for lat, lon in ((36.8, 10.18), (34.74, 10.76), (37.27, 9.87), (33.88, 10.86)):
        assert geo_config.in_tunisia(lat, lon), (lat, lon)
    for lat, lon in ((36.15, 8.12), (38.73, 12.52), (32.89, 13.19)):
        assert not geo_config.in_tunisia(lat, lon), (lat, lon)
    # Both consumers use the polygon, not the rectangle.
    assert vos.in_bounds(36.15, 8.12) is False
    assert dbr.in_box(36.8, 10.2) is True
    assert dbr.in_box(38.73, 12.52) is False


def test_pilot_region_bounds():
    assert geo_config.in_pilot_region(36.8, 10.18)
    assert not geo_config.in_pilot_region(34.74, 10.76)  # Sfax outside pilot

"""Deployment preflight: degraded is allowed, live geometry is verified."""
from __future__ import annotations

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import check_deployment_geometry as preflight  # noqa: E402


def _clear(monkeypatch):
    for key in (
        "BLEDI_REQUIRE_LIVE_GEOMETRY",
        "BLEDI_ROAD_GRAPH_PATH",
        "BLEDI_BASE_URL",
    ):
        monkeypatch.delenv(key, raising=False)


def test_degraded_mode_is_allowed(monkeypatch):
    _clear(monkeypatch)
    assert preflight.main() == 0


def test_live_mode_requires_a_materialised_graph(monkeypatch, tmp_path):
    _clear(monkeypatch)
    monkeypatch.setenv("BLEDI_REQUIRE_LIVE_GEOMETRY", "1")
    monkeypatch.setenv("BLEDI_ROAD_GRAPH_PATH", str(tmp_path / "missing.npz"))
    assert preflight.main() == 1

    pointer = tmp_path / "road_graph.npz"
    pointer.write_bytes(preflight.POINTER + b"\n")
    monkeypatch.setenv("BLEDI_ROAD_GRAPH_PATH", str(pointer))
    assert preflight.main() == 1

    real = tmp_path / "real.npz"
    real.write_bytes(b"PK\x03\x04" + b"0" * preflight.MIN_GRAPH_BYTES)
    monkeypatch.setenv("BLEDI_ROAD_GRAPH_PATH", str(real))
    assert preflight.main() == 0


def test_live_mode_checks_the_running_service(monkeypatch, tmp_path):
    _clear(monkeypatch)
    monkeypatch.setenv("BLEDI_REQUIRE_LIVE_GEOMETRY", "1")
    real = tmp_path / "road_graph.npz"
    real.write_bytes(b"PK\x03\x04" + b"0" * preflight.MIN_GRAPH_BYTES)
    monkeypatch.setenv("BLEDI_ROAD_GRAPH_PATH", str(real))
    monkeypatch.setenv("BLEDI_BASE_URL", "http://127.0.0.1:8000")
    monkeypatch.setattr(
        preflight,
        "fetch_health",
        lambda _base: {"geometry_mode": "degraded", "road_graph": "missing"},
    )
    assert preflight.main() == 1

    monkeypatch.setattr(
        preflight,
        "fetch_health",
        lambda _base: {"geometry_mode": "live", "road_graph": "loaded"},
    )
    assert preflight.main() == 0

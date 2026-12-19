#!/usr/bin/env python3
"""Preflight for deployments that require live road geometry.

Degraded installations are allowed by default: they use cached geometry and
advertise `geometry_mode: "degraded"`. A deployment that requires live geometry
must set `BLEDI_REQUIRE_LIVE_GEOMETRY=1`; this script then fails unless the road
graph is a materialised Git LFS object and (when BLEDI_BASE_URL is set) the
running service actually reports `geometry_mode: "live"`.
"""
from __future__ import annotations

import json
import os
import sys
import urllib.request
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
POINTER = b"version https://git-lfs"
MIN_GRAPH_BYTES = 1024 * 1024


def is_pointer(path: Path) -> bool:
    try:
        with path.open("rb") as fh:
            return fh.read(len(POINTER)) == POINTER
    except OSError:
        return False


def fetch_health(base_url: str) -> dict:
    url = base_url.rstrip("/") + "/api/v1/health"
    with urllib.request.urlopen(url, timeout=10) as response:
        return json.load(response)


def required() -> bool:
    return os.environ.get("BLEDI_REQUIRE_LIVE_GEOMETRY", "").strip().lower() in {
        "1", "true", "yes", "on"
    }


def main() -> int:
    if not required():
        print("OK: live geometry not required; degraded mode is allowed")
        return 0

    graph = Path(
        os.environ.get("BLEDI_ROAD_GRAPH_PATH") or REPO / "data" / "road_graph.npz"
    )
    errors: list[str] = []
    if not graph.is_file():
        errors.append(f"road graph missing: {graph}")
    elif is_pointer(graph):
        errors.append(f"road graph is a Git LFS pointer: {graph} (run git lfs pull)")
    elif graph.stat().st_size < MIN_GRAPH_BYTES:
        errors.append(f"road graph is implausibly small ({graph.stat().st_size} bytes): {graph}")

    base_url = os.environ.get("BLEDI_BASE_URL", "").strip()
    if base_url:
        try:
            health = fetch_health(base_url)
        except Exception as exc:  # noqa: BLE001 - preflight reports any failure
            errors.append(f"cannot read {base_url.rstrip('/')}/api/v1/health: {exc}")
        else:
            if health.get("geometry_mode") != "live" or health.get("road_graph") != "loaded":
                errors.append(
                    "service is not live: "
                    f"geometry_mode={health.get('geometry_mode')}, "
                    f"road_graph={health.get('road_graph')}"
                )
    else:
        print("BLEDI_BASE_URL not set; skipped live health check")

    if errors:
        print("Live road geometry is required but unavailable:")
        for error in errors:
            print(f"  {error}")
        return 1
    print(f"OK: live road geometry available ({graph})")
    return 0


if __name__ == "__main__":
    sys.exit(main())

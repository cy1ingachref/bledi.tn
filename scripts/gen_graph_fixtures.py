#!/usr/bin/env python3
"""R3a: generate graph-structure parity fixtures from the Python Router.

Records node count, raw edge count, walk-edge count, louage/taxi transfer
count, and a deterministic per-station adjacency checksum (sorted edge tuples
hashed with SHA-256) so the Rust CSR can be compared exactly.
"""
from __future__ import annotations

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "services" / "transit" / "src"))

from bledi_transit.adapters.seed_files import SeedFileNetwork  # noqa: E402
from bledi_transit.application.routing.legs import NoPathGeometry  # noqa: E402
from bledi_transit.application.routing.router import Router  # noqa: E402

OUT = REPO / "services" / "transit-rs" / "fixtures" / "router"


def checksum(adj: dict[str, list]) -> str:
    lines = []
    for sid in sorted(adj):
        for e in sorted(adj[sid], key=lambda e: (e.to_id, e.line, e.mode)):
            lines.append(f"{sid}|{e.to_id}|{e.line}|{e.mode}|"
                         f"{e.distance_m:.6f}|{e.time_s:.6f}")
    return hashlib.sha256("\n".join(lines).encode("utf-8")).hexdigest()


def main() -> None:
    data = SeedFileNetwork(REPO / "data")
    network = data.load()
    router = Router(
        network.station_by_id, network.lines, segments=network.segments,
        walk_segments=data.walk_segments(), taxi_segments=data.taxi_segments(),
        paths=NoPathGeometry(), louage_stations=network.louage_stations,
    )
    by_mode = Counter()
    for edges in router.adj.values():
        for e in edges:
            by_mode[e.mode] += 1
    sample = {}
    for sid in ("tunis_marine_nord", "le_bac", "sousse_bab_jdid", "bab_saadoun"):
        if sid in router.adj:
            sample[sid] = sorted(
                (e.to_id, e.line, e.mode, round(e.distance_m, 3), round(e.time_s, 3))
                for e in router.adj[sid])[:20]
    result = {
        "station_count": len(router.stations),
        "line_count": len(router.lines),
        "node_count": len(router.adj),
        "edge_count": sum(len(v) for v in router.adj.values()),
        "edge_count_by_mode": dict(sorted(by_mode.items())),
        "adjacency_sha256": checksum(router.adj),
        "sample_adjacency": sample,
    }
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "graph_structure.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in result.items() if k != "sample_adjacency"}, indent=2))


if __name__ == "__main__":
    main()

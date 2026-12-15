#!/usr/bin/env python3
"""R3: generate station-level router parity fixtures.

Builds the same Router the API uses (SeedFileNetwork + seed JSON + geometry
caches, but NoPathGeometry so no live A* is needed), resolves each golden pair
with the API's own `_nearest_stations` snapping, and runs every planner
strategy. Writes small JSON files under services/transit-rs/fixtures/router/.

Only real Python outputs are recorded; nothing is hand-typed.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SRC = REPO / "services" / "transit" / "src"
sys.path.insert(0, str(SRC))

from bledi_transit.application.routing.legs import NoPathGeometry  # noqa: E402
from bledi_transit.adapters.seed_files import SeedFileNetwork  # noqa: E402
from bledi_transit.application.routing.router import Router  # noqa: E402
from bledi_transit.application.routing.planner import (  # noqa: E402
    TRANSFER_PENALTY_SEC, FEWEST_TRANSFERS_PENALTY_SEC, plan,
)

OUT = REPO / "services" / "transit-rs" / "fixtures" / "router"
GOLDEN = REPO / "tests" / "golden_routes.json"


def compact(raw: dict | None) -> dict:
    """Reduce one Router.route result to structural facts the Rust port must match."""
    if not raw:
        return {"mode": "none", "duration_min": 0.0, "fare_dinars": None,
                "stations": [], "lines": [], "legs": []}
    legs = []
    stations: list[str] = []
    lines: list[str] = []
    for step in raw.get("steps") or []:
        if step.get("type") == "ride":
            legs.append({
                "mode": step.get("mode"),
                "line": step.get("line"),
                "from": step.get("from_id"),
                "to": step.get("to_id"),
                "distance_m": step.get("distance_m"),
                "time_s": step.get("time_seconds"),
                "wait_s": step.get("wait_min", 0) * 60.0 if step.get("wait_min") else 0.0,
            })
            if step.get("from_id") and step["from_id"] not in stations:
                stations.append(step["from_id"])
            if step.get("to_id") and step["to_id"] not in stations:
                stations.append(step["to_id"])
            if step.get("line") and step["line"] not in lines:
                lines.append(step["line"])
        elif step.get("type") == "walk" and step.get("to_name"):
            pass  # walk steps carry names but no station ids; rides define the path
    return {
        "mode": raw.get("mode"),
        "duration_min": raw.get("duration_min"),
        "fare_dinars": raw.get("fare_dinars"),
        "stations": stations,
        "lines": lines,
        "legs": legs,
    }


def main() -> None:
    pairs = json.loads(GOLDEN.read_text(encoding="utf-8"))["pairs"]
    data = SeedFileNetwork(REPO / "data")
    network = data.load()
    router = Router(
        network.station_by_id, network.lines,
        segments=network.segments,
        walk_segments=data.walk_segments(),
        taxi_segments=data.taxi_segments(),
        paths=NoPathGeometry(),
        louage_stations=network.louage_stations,
    )
    strategies = [
        ("fastest", TRANSFER_PENALTY_SEC, None),
        ("fewest_transfers", FEWEST_TRANSFERS_PENALTY_SEC, None),
        ("bus_preferred", TRANSFER_PENALTY_SEC, {"bus", "rfr"}),
        ("rail_preferred", TRANSFER_PENALTY_SEC, {"train", "rail", "metro"}),
        ("metro_preferred", TRANSFER_PENALTY_SEC, {"metro"}),
        ("train_only", TRANSFER_PENALTY_SEC, {"train", "rail"}),
        ("louage_only", TRANSFER_PENALTY_SEC, {"louage", "louaj"}),
        ("taxi_only", TRANSFER_PENALTY_SEC, {"taxi"}),
        ("walk_only", TRANSFER_PENALTY_SEC, {"walk"}),
    ]
    OUT.mkdir(parents=True, exist_ok=True)
    total = 0
    for strategy, penalty, allowed in strategies:
        cases = []
        for p in pairs:
            a, b = p["from"], p["to"]
            starts = [s["id"] for s in router._nearest_stations(
                a["lat"], a["lon"], 3000.0)]
            ends = [s["id"] for s in router._nearest_stations(
                b["lat"], b["lon"], 3000.0)]
            raw = router.route(
                a["lat"], a["lon"], b["lat"], b["lon"],
                allowed_modes=frozenset(allowed) if allowed else None,
                transfer_penalty_sec=penalty,
            )
            cases.append({
                "id": p["id"],
                "start_candidates": starts[:12],
                "end_candidates": ends[:12],
                "result": compact(raw),
            })
        path = OUT / f"strategy_{strategy}.json"
        path.write_text(json.dumps({"strategy": strategy, "cases": cases},
                                   ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
        total += len(cases)
        print(f"{strategy}: {len(cases)} cases")
    print("TOTAL", total)

    # Planner-level fixtures: the nine strategies merged, ranked and presented,
    # i.e. what /api/v1/route/plan returns. Router fixtures above cannot check
    # the planner because a strategy can yield several candidates.
    planner_cases = []
    for p in pairs:
        a, b = p["from"], p["to"]
        out = plan(
            router, a["lat"], a["lon"], b["lat"], b["lon"],
            objective="fastest", max_itineraries=3,
        )
        itineraries = []
        for it in out["itineraries"]:
            base = compact({
                "mode": it.get("mode"),
                "duration_min": it.get("duration_min"),
                "fare_dinars": it.get("fare_estimate_dinars"),
                "steps": it.get("steps"),
            })
            base.update({
                "id": it.get("id"),
                "duration_s": it.get("duration_s"),
                "transfers": it.get("transfers"),
                "estimated": it.get("estimated"),
                "searched_for": it.get("searched_for"),
                "modes_used": it.get("modes_used"),
            })
            itineraries.append(base)
        planner_cases.append({"id": p["id"], "itineraries": itineraries})
    planner_out = OUT.parent / "planner"
    planner_out.mkdir(parents=True, exist_ok=True)
    (planner_out / "plan_fastest.json").write_text(
        json.dumps({"objective": "fastest", "cases": planner_cases},
                   ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print("PLANNER", len(planner_cases))


if __name__ == "__main__":
    main()

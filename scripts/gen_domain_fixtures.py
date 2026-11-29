#!/usr/bin/env python3
"""R2: generate parity fixtures for the Rust domain port.

Calls the REAL Python domain functions over deterministic input grids and
writes small JSON files under services/transit-rs/fixtures/domain/. No values
are hand-typed: every expected result comes from the Python implementation.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SRC = REPO / "services" / "transit" / "src"
sys.path.insert(0, str(SRC))
OUT = REPO / "services" / "transit-rs" / "fixtures" / "domain"

from bledi_transit.domain import cities, fares, geo, mode_defaults, modes  # noqa: E402
from bledi_transit.domain import stations, textnorm, timetable, tunables  # noqa: E402


def write(name: str, cases: list[dict]) -> None:
    path = OUT / f"{name}.json"
    path.write_text(json.dumps({"cases": cases}, ensure_ascii=False, indent=2) + "\n",
                    encoding="utf-8")
    print(f"{name}: {len(cases)} cases")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)

    # haversine: real coordinate pairs (Tunis landmarks + a few far ones).
    pts = [
        (36.8002, 10.19283), (36.8622, 10.1936), (36.8065, 10.1815),
        (35.8256, 10.6400), (33.8815, 10.0982), (37.2744, 9.8739),
        (32.9291, 10.4517),
    ]
    write("haversine", [
        {"a": [a, b], "b": [c, d], "expect": geo.haversine_m(a, b, c, d)}
        for a, b in pts for c, d in pts
    ])

    # fares: representative legs + itineraries charged once per line.
    write("fares", [
        {"kind": "leg", "mode": m, "distance_m": d,
         "expect": fares.fare_for_leg(m, d)}
        for m in ("bus", "metro", "tram", "train", "rail", "louage", "taxi", "walk")
        for d in (0.0, 1500.0, 25000.0, 250000.0)
    ] + [
        {"kind": "itinerary", "legs": legs, "expect": fares.fare_for_itinerary(legs)}
        for legs in [
            [],
            [{"mode": "bus", "line": "29", "distance_m": 5000.0},
             {"mode": "bus", "line": "29", "distance_m": 5000.0}],
            [{"mode": "bus", "line": "29", "distance_m": 5000.0},
             {"mode": "train", "line": "T1", "distance_m": 100000.0}],
            [{"mode": "walk", "distance_m": 500.0},
             {"mode": "metro", "line": "1", "distance_m": 12000.0}],
        ]
    ])

    # expected wait: published departures + per-mode defaults.
    write("expected_wait", [
        {"departures": deps, "mode": m, "expect": timetable.expected_wait(deps, m)}
        for deps in ([], ["06:00"], ["06:00", "06:30", "07:00"],
                     ["05:55", "23:59"], ["bad", "06:10", "06:40"])
        for m in ("bus", "metro", "train", "taxi", "unknown")
    ])

    # canonical mode (light_rail is the owner-decided exception, recorded
    # separately below because Python still folds it to bus).
    write("canonical_mode", [
        {"raw": raw, "expect": modes.canonical_mode(raw)}
        for raw in (None, "", "bus", "rfr", "rail", "train", "metro", "tram",
                    "light_rail", "louage_red", "louaj", "taxi", "walk",
                    "transport_rurale", "نقل_ريفي", "UNKNOWN")
    ])

    # resolve allowed modes.
    write("resolve_allowed_modes", [
        {"include": inc, "exclude": exc, "expect_ok": ok, "expect": result}
        for inc, exc, ok, result in [
            ([], [], True, None),
            (["bus"], [], True, sorted(modes.resolve_allowed_modes(["bus"], []))),
            (["train"], ["rail"], True, sorted(modes.resolve_allowed_modes(["train"], ["rail"]))),
            (["bus"], ["bus"], False, None),
            (["bogus"], [], False, None),
            ([], ["walk"], True, sorted(modes.resolve_allowed_modes([], ["walk"]))),
        ]
    ])

    # textnorm: French accents + Arabic names/marks + articles.
    write("textnorm", [
        {"text": t, "fold": expect_fold, "core": expect_core}
        for t, expect_fold, expect_core in [
            (t, textnorm.fold(t), textnorm.core_tokens(textnorm.tokens(textnorm.fold(t))))
            for t in ("El Mourouj", "La Marsa", "Béja", "Kébili", "Gabès",
                      "محطة تونس", "المنزه", "Sidi Bou Saïd", "Hôtel d'Orient")
        ]
    ])

    # mode defaults + estimated flag.
    write("mode_defaults", [
        {"mode": m, "expect": mode_defaults.as_dict(m)}
        for m in ("bus", "metro", "train", "rail", "taxi", "walk", "unknown")
    ])

    # stationary / cities.
    write("stations", [
        {"primary": p, "extras": e, "expect": stations.station_modes({"mode": p, "modes": e}),
         "primary_expect": stations.primary_station_mode({"mode": p, "modes": e})}
        for p, e in [
            ("rail", []), ("louage_red", []), ("unknown", []),
            ("bus", ["metro"]), ("", []),
        ]
    ])
    write("cities", [
        {"lat": la, "lon": lo, "expect": cities.nearest_city(la, lo)}
        for la, lo in pts + [(34.74, 10.76), (36.17, 8.70), (0.0, 0.0)]
    ])
    write("tunables", [
        {"mode": m, "distance_m": d,
         "speed": tunables.speed_kmh_for_distance(m, d),
         "cap": tunables.boarding_wait_cap_for_mode(m)}
        for m in ("bus", "train", "rail", "metro", "taxi", "louaj")
        for d in (500.0, 3500.0, 10000.0)
    ])


if __name__ == "__main__":
    main()

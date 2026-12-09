"""Louage/station id collision regression tests (Task 2e).

Bug: router.louage_stations contains entries whose bare id equals a station id
(e.g. "moncef_bey": louage hub 36.785,10.165 vs metro station 36.80528,10.09065).
_router._nearest_stations returned louage candidates with their bare id, so a
louage start collided with a station of the same id and the Dijkstra collapsed
start==end into a degenerate 0-ride walk.

Fix (step 3): louage candidates get a distinct "louage_" node id in
_nearest_stations, matching the ids add_louage_taxi_transfers (graph.py:201)
already gives them in the station dict. Station ids are unchanged; no data ids
are renamed.

Run: python -m pytest tests/test_louage_id_collision.py -q
"""
from __future__ import annotations

import pytest

from bledi_transit.application.routing.router import Router
from bledi_transit.application.routing.graph import (
    louage_node_collisions,
    louage_seed_id_collisions,
)

PBN = (36.79652, 10.17982)   # place_barcelone_nord (metro_53_4 idx 0)
MON = (36.80528, 10.09065)   # moncef_bey metro station (idx 15)


def _build_minimal() -> Router:
    """Minimal router reproducing the collision: a louage hub whose bare id
    'moncef_bey' equals the metro station 'moncef_bey' (the real destination)."""
    stations = {
        "pbn": {"id": "pbn", "name": "Place Barcelone Nord",
                "lat": PBN[0], "lon": PBN[1], "mode": "metro"},
        "moncef_bey": {"id": "moncef_bey", "name": "Moncef Bey",
                       "lat": MON[0], "lon": MON[1], "mode": "metro"},
    }
    lines = [{"id": "metro_1", "mode": "metro",
              "stations": ["pbn", "moncef_bey"],
              "departures": ["08:00", "08:10", "08:20"]}]
    # Louage hub with the SAME bare id as the metro station, near the start.
    louage_stations = [
        {"id": "moncef_bey", "name_fr": "Moncef Bey",
         "location": {"lat": PBN[0] + 0.0027, "lon": PBN[1] + 0.0018},
         "type": "louage_hub"},
    ]
    return Router(stations, lines, louage_stations=louage_stations)


class TestLouageStationIdCollision:
    def test_louage_candidate_is_not_the_station_node(self):
        """(b) unit: a louage stop and a station with the same bare id are never
        the same node by start/end candidates."""
        r = _build_minimal()
        starts = r._nearest_stations(PBN[0], PBN[1], 2000)
        louage_cands = [c for c in starts if c.get("_louage")]
        assert louage_cands, "expected a louage start candidate near pbn"
        louage_ids = {c["id"] for c in louage_cands}
        # The louage candidate must not reuse the bare station id.
        assert "moncef_bey" not in louage_ids, (
            f"louage candidate reuses station id 'moncef_bey': {louage_ids}"
        )
        # And it must be distinct from the metro station node.
        station_ids = {c["id"] for c in r._nearest_stations(MON[0], MON[1], 200)}
        assert "moncef_bey" in station_ids, "metro station should be the end candidate"
        assert louage_ids.isdisjoint(station_ids), (
            f"louage and station candidates share ids: {louage_ids} & {station_ids}"
        )

    def test_metro_only_pbn_moncef_bey_has_rides_minimal(self):
        """(b) route-level on the minimal fixture: metro-only returns a ride,
        never the degenerate 0-ride walk."""
        r = _build_minimal()
        res = r.route(PBN[0], PBN[1], MON[0], MON[1],
                      allowed_modes=frozenset({"metro"}))
        steps = res.get("steps", [])
        rides = [s for s in steps if s.get("type") == "ride"]
        assert rides, (
            f"expected a metro ride, got walk-only dur={res.get('duration_min')}min "
            f"steps={steps}"
        )
        assert not (len(rides) == 0 and all(s.get("type") == "walk" for s in steps))

    def test_metro_only_pbn_moncef_bey_has_rides_real_data(self, router):
        """(a) regression on the real seed: metro-only PBN -> moncef_bey returns
        rides > 0 and never a 0-ride walk (the 2d bug)."""
        res = router.route(PBN[0], PBN[1], MON[0], MON[1],
                          allowed_modes=frozenset({"metro"}))
        steps = res.get("steps", [])
        rides = [s for s in steps if s.get("type") == "ride"]
        assert rides, (
            f"expected a metro ride, got walk-only dur={res.get('duration_min')}min "
            f"steps={steps}"
        )
        # never a 0-ride walk
        assert not (len(rides) == 0 and all(s.get("type") == "walk" for s in steps))

class TestLouageNodeCollisionGuard:
    """(4) startup/loader guard: a louage node id must never equal a station id.

    The effective (namespaced) check is what routing uses and must be empty;
    the synthetic case proves the guard catches a collision (would fail CI
    if reintroduced). The raw seed duplicates are the known data-quality
    issue (data ids intentionally not renamed per Task 2e step 3).
    """
    def test_louage_node_collisions_detects_synthetic(self):
        stations = {
            "moncef_bey": {"id": "moncef_bey", "source": "metro"},
            # A real station that happens to share the namespaced louage node id:
            "louage_moncef_bey": {"id": "louage_moncef_bey", "source": "metro"},
        }
        louage_stations = [{"id": "moncef_bey", "location": {"lat": 1, "lon": 1}}]
        assert louage_node_collisions(louage_stations, stations) == ["louage_moncef_bey"]

    def test_real_router_has_no_louage_node_collision(self, router):
        # After the fix, louage NODE ids are namespaced (louage_*) and never
        # equal a real station id, so the routing guard is clean (green).
        assert louage_node_collisions(router.louage_stations, router.stations) == []

    def test_raw_louage_seed_duplicates_documented(self, router):
        # Known data-quality from the Task 2e scan: 4 raw louage seed ids equal
        # station ids. Not a routing failure (namespaced), not renamed (step 3),
        # surfaced by the loader WARNING and locked here for visibility.
        raw = set(louage_seed_id_collisions(router.louage_stations, router.stations))
        assert raw == {"bab_alioua", "bab_saadoun", "moncef_bey", "tunis_marine"}

    def test_real_router_louage_candidates_prefixed_and_distinct(self, router):
        # (3) API/web contract: louage candidates that feed response ids carry
        # the prefixed 'louage_' node id and never a bare colliding station id.
        # The web fixtures (R05/R08) already use 'louage_...' ids, so no
        # presentation stripping is needed; the fix aligns candidates to it.
        probe_coords = [PBN, MON, (36.785, 10.165), (36.8003, 10.1904)]  # incl. louage hubs
        station_ids = set(router.stations)
        for lat, lon in probe_coords:
            for c in router._nearest_stations(lat, lon, 3000):
                if not c.get("_louage"):
                    continue
                assert c["id"].startswith("louage_"), f"unprefixed louage id: {c['id']}"
                # a louage node id must not equal a non-louage station id
                st = router.stations.get(c["id"])
                assert st is None or st.get("source") == "louage", (
                    f"louage node id collides with a station: {c['id']}"
                )


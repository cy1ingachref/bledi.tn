"""Louage destination resolution regression tests (Task 2f).

Context: #186 namespaced louage candidate ids as 'louage_<id>'. In router.py
the end branch does `ec = self.stations.get(cur)` for a candidate `cur`. Before
#186 the end candidates carried BARE louage ids that collided with station ids
(e.g. 'moncef_bey' the louage hub 36.785,10.165 vs the metro station
36.80528,10.09065), so a louage end could resolve to the wrong node.

After #186 the end branch resolves a louage_* destination because
add_louage_taxi_transfers (graph.py) merges every louage stand into
self.stations under its namespaced 'louage_<id>' node id -- so self.stations.get
returns the node (not None) and the route is not skipped.

These tests lock the current behaviour: a louage_* end resolves (self.stations.get
is not None) and the route reaches the louage destination, not the colliding
station and not a skipped/taxi-only result. Verified live and degraded, before
and after #186 (see PR report).

Run: python -m pytest tests/test_louage_destination_resolution.py -q
"""
from __future__ import annotations

from bledi_transit.domain.geo import haversine_m

PBN = (36.79652, 10.17982)             # place_barcelone_nord (origin)
HUB = (36.785, 10.165)                 # moncef_bey louage hub (destination)
MON = (36.80528, 10.09065)             # moncef_bey metro station (colliding bare id)
# >2000 m from every station: the direct end-candidate cap is empty, so the
# served fallback (100 km, non-walk, [:1]) must supply the drop-off -- and it
# is a louage_* stand (louage_sousse_bab_bhar_local).
SOUSE_TRIGGER = (35.82900, 10.68350)


def _ends_near(step, lat, lon, tol=100.0):
    """True if a step's final 'to' coordinate is within tol of (lat, lon)."""
    to = (step or {}).get("to") or {}
    if to.get("lat") is None or to.get("lon") is None:
        return False
    return haversine_m(to["lat"], to["lon"], lat, lon) <= tol


class TestLouageDestinationResolution:
    def test_louage_hub_destination_end_resolves_and_reaches_hub(self, router):
        """Direct destination at the louage hub: the prefixed louage_* end
        resolves (self.stations.get not None) and the route reaches the hub --
        not the colliding metro station and not skipped."""
        ec = router._nearest_stations(*HUB, 2000)
        louage_ends = [c for c in ec if c.get("_louage")]
        assert louage_ends, "expected a louage_* end candidate at the moncef_bey hub"
        # the end branch does self.stations.get(cur); for a louage_* end it must
        # NOT be None (that would drop the end and skip/serialize the trip).
        for c in louage_ends:
            assert router.stations.get(c["id"]) is not None, (
                f"end branch would return None for louage_* end {c['id']} -> would skip"
            )
        # the merged prefixed node itself is resolvable
        assert router.stations.get("louage_moncef_bey") is not None

        res = router.route(*PBN, *HUB)
        assert res.get("steps"), f"no itinerary (skipped?): {res}"
        last = res["steps"][-1]
        last_to = last.get("to") or {}
        dist_hub = haversine_m(last_to.get("lat", 0.0), last_to.get("lon", 0.0), *HUB)
        dist_mon = haversine_m(last_to.get("lat", 0.0), last_to.get("lon", 0.0), *MON)
        # reaches the louage hub (0 m), not the colliding metro station (6.9 km away)
        assert _ends_near(last, *HUB, tol=100.0), (
            f"route did not reach the louage hub; ended at {last.get('to')} "
            f"({dist_hub:.0f} m from hub)"
        )
        assert not _ends_near(last, *MON, tol=100.0), (
            "route ended at the colliding metro station moncef_bey instead of the louage hub "
            f"({dist_mon:.0f} m from metro)"
        )

    def test_louage_served_fallback_end_resolves_and_is_not_skipped(self, router):
        """Destination with no station within 2000 m whose closest served
        drop-off is a louage_* stand: the served fallback must pick it, the end
        branch must resolve it (not None), and the route must not be skipped."""
        served = [
            s for s in router._nearest_stations(*SOUSE_TRIGGER, 100000)
            if any(e.mode != "walk" for e in router.adj.get(s["id"], ()))
        ]
        assert served, "expected a served drop-off for the Sousse trigger"
        end = served[0]
        # the served fallback may yield the merged prefixed node from
        # self.stations.values() (_louage is None there) as well as the
        # loop-generated candidate (_louage True); either way it must be a
        # namespaced 'louage_*' node that resolves in self.stations.
        assert end["id"].startswith("louage_"), (
            f"expected a louage_* served drop-off, got {end['id']}"
        )
        # the end branch must resolve it (self.stations.get not None) -> not skipped
        assert router.stations.get(end["id"]) is not None, (
            f"end branch returns None for louage_* end {end['id']} -> would skip"
        )

        res = router.route(*PBN, *SOUSE_TRIGGER)
        assert res.get("mode") == "transit", (
            f"expected transit, got {res.get('mode')} err={res.get('error')}"
        )
        assert res.get("steps"), f"no itinerary (skipped?): {res}"
        to_ids = {s.get("to_id") for s in res["steps"]}
        assert end["id"] in to_ids, (
            f"route did not reach the louage_* end {end['id']}; to_ids={to_ids}"
        )
        # and the destination itself is reached (last leg lands on the trigger)
        last = res["steps"][-1]
        last_to = last.get("to") or {}
        dest_dist = haversine_m(last_to.get("lat", 0.0), last_to.get("lon", 0.0), *SOUSE_TRIGGER)
        assert _ends_near(last, *SOUSE_TRIGGER, tol=2000.0), (
            "route did not reach the destination; ended at "
            f"{last.get('to')} ({dest_dist:.0f} m away)"
        )
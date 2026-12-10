"""Multi-modal transit search over the stop graph (Dijkstra).

Physical cost model only: ride time (per-mode average speed) + expected wait
(paid once per boarding = half the headway when departures exist, else a
per-mode default) + transfer penalty + walk time.

dist/prev are keyed by (station_id, line_arrived_on) so a cheap arrival on a
dead-end line can never permanently shadow a slightly-pricier arrival on the
line that continues penalty-free. Wait is charged once at boarding
(cur_line != ln_id), not at every stop. The line actually used for each segment
is the one stored during relaxation, not a post-hoc heuristic (which
misattributes shared corridor edges).
"""

from __future__ import annotations

import heapq
import logging
from collections import defaultdict
from typing import Any

from bledi_transit.application.ports import PathGeometry
from bledi_transit.application.routing.graph import (
    Edge,
    Segments,
    add_louage_taxi_transfers,
    add_walk_edges,
    line_edge,
    louage_node_id,
)
from bledi_transit.application.routing.itinerary import expand_path
from bledi_transit.application.routing.legs import NoPathGeometry, road_geometry_for
from bledi_transit.application.routing.planner import plan
from bledi_transit.domain.fares import FARE_DINARS
from bledi_transit.domain.cities import nearest_city
from bledi_transit.domain.geo import haversine_m, polyline_length
from bledi_transit.domain.modes import BUS_MODES, MODE_LABELS_FR, canonical_mode
from bledi_transit.domain.timetable import expected_wait
from bledi_transit.domain.tunables import (
    boarding_wait_cap_for_mode,
    DROP_OFF_CANDIDATES,
    DROPOFF_SEARCH_METERS,
    MAX_END_WALK_METERS,
    MAX_START_WALK_METERS,
    MAX_WALK_EDGE_METERS,
    MAX_DIRECT_TAXI_M,
    MAX_DIRECT_WALK_M,
    TAXI_MIN_DISTANCE_M,
    TAXI_SPEED_MS,
    TRANSFER_PENALTY_SEC,
    WALK_SPEED_MS,
)

log = logging.getLogger("bledi.routing")


class Router:
    """The stop graph and the search over it.

    The geometry caches and live paths only decide what each edge and leg is
    drawn with and how long it really is; without them every leg is costed on
    the straight line.
    """

    def __init__(
            self,
            stations: dict[str, dict[str, Any]],
            lines: list[dict[str, Any]],
            *,
            segments: Segments | None = None,
            walk_segments: Segments | None = None,
            taxi_segments: dict[str, Any] | None = None,
            paths: PathGeometry | None = None,
            max_walk_edge_m: float = MAX_WALK_EDGE_METERS,
            louage_stations: list[dict[str, Any]] | None = None,
        ) -> None:
        self.stations = stations
        self.lines = lines
        self.taxi_geometry = taxi_segments or {}
        self.paths: PathGeometry = paths or NoPathGeometry()
        self.mode_of_line: dict[str, str] = {}
        # mode_of_line keeps the raw seed value because allowed_modes holds raw
        # seed modes. The canonical form is what labels, fares and the API report.
        self.user_mode_of_line: dict[str, str] = {}
        self.line_wait: dict[str, float] = {}  # line_id -> boarding wait (s)
        for ln in lines:
            ln_id = ln.get("id", "") or ""
            mode = ln.get("mode", "bus") or "bus"
            self.mode_of_line[ln_id] = mode
            self.user_mode_of_line[ln_id] = canonical_mode(mode)
            explicit_wait = ln.get("wait_s")
            self.line_wait[ln_id] = (
                float(explicit_wait)
                if explicit_wait is not None
                else min(expected_wait(ln.get("departures"), mode), boarding_wait_cap_for_mode(mode))
            )
        # From the lines' stop arrays, not the station's lines_served fragments,
        # which are direction-oriented and often lack route_short_name.
        self.lines_by_station: dict[str, list[str]] = defaultdict(list)
        for ln in lines:
            ln_id = ln.get("id", "") or ""
            if not ln_id:
                continue
            for sid in ln.get("stations") or ln.get("stops") or []:
                if isinstance(sid, str):
                    self.lines_by_station[sid].append(ln_id)
        self.adj: dict[str, list[Edge]] = defaultdict(list)
        self.louage_stations = louage_stations or []
        self._city_cache: dict[str, str | None] = {}
        segments = segments or {}
        for ln in lines:
            stops = ln.get("stations") or ln.get("stops") or []
            if len(stops) < 2:
                continue
            ln_id = ln.get("id", "") or ""
            if not ln_id:
                continue
            mode = self.mode_of_line.get(ln_id, "bus") or "bus"
            wait_s = self.line_wait.get(ln_id, 0.0)
            for i in range(len(stops) - 1):
                a, b = stops[i], stops[i + 1]
                sa = self.stations.get(a)
                sb = self.stations.get(b)
                if not sa or not sb:
                    continue
                if not sa.get("lat") or not sa.get("lon") or not sb.get("lat") or not sb.get("lon"):
                    continue
                self.adj[a].append(line_edge(segments, a, b, sa, sb, ln_id, mode, wait_s))
                self.adj[b].append(line_edge(segments, b, a, sb, sa, ln_id, mode, wait_s))
        add_walk_edges(self.adj, self.stations, walk_segments or {}, max_walk_edge_m)
        # Connect louage and taxi stations as transfer hubs.
        add_louage_taxi_transfers(self.adj, self.stations, louage_stations)

    route_plan = plan

    def route(
        self,
        start_lat: float,
        start_lon: float,
        end_lat: float,
        end_lon: float,
        allowed_modes: frozenset[str] | None = None,
        transfer_penalty_sec: float | None = None,
        max_walk_m: float | None = None,
        banned_walks: frozenset[tuple[str, str]] | None = None,
    ) -> dict[str, Any]:
        """Find the best itinerary for one mode set and transfer penalty.

        Returns the transit itinerary when one exists, with a direct taxi as an
        alternative; otherwise a direct taxi when permitted; otherwise the
        direct walk.

        Uses a single multi-source Dijkstra from all start candidates (with the
        walk-to-station cost as the initial label) so one pass covers every
        (start, end) pair instead of N*M separate Dijkstras.
        """
        banned = set(banned_walks) if banned_walks else set()
        transfer_penalty = (
            TRANSFER_PENALTY_SEC
            if transfer_penalty_sec is None
            else float(transfer_penalty_sec)
        )
        start_cap = MAX_START_WALK_METERS if max_walk_m is None else float(max_walk_m)
        end_cap = MAX_END_WALK_METERS if max_walk_m is None else float(max_walk_m)
        # An access walk longer than this is not a walk: the origin is not
        # served by the restricted network, so that network cannot answer.
        # The old *500 expansion walked 22 km to a bus stop and reported
        # the walk as part of the bus itinerary.
        bus_start_cap = 3000.0
        if allowed_modes is not None and (allowed_modes & BUS_MODES):
            start_cap = max(start_cap, bus_start_cap)
        start_candidates = self._nearest_stations(start_lat, start_lon, start_cap)
        end_candidates = self._nearest_stations(end_lat, end_lon, end_cap)
        if allowed_modes is not None and (allowed_modes & BUS_MODES):
            def has_bus_edge(st_id):
                return any(e.mode in BUS_MODES for e in self.adj.get(st_id, []))
            if not any(has_bus_edge(sc['id']) for sc in start_candidates):
                # No bus stop within walking distance: do not fabricate a
                # bus itinerary by walking across the country.
                start_candidates = []

        # No stop to walk to: a town with no station of its own still gets a
        # ride then a final gap, instead of one taxi line across the country.
        # Only served stops help; see DROP_OFF_CANDIDATES for the count.
        if not end_candidates and end_cap >= MAX_END_WALK_METERS:
            served = [
                s
                for s in self._nearest_stations(end_lat, end_lon, DROPOFF_SEARCH_METERS)
                if any(e.mode != "walk" for e in self.adj.get(s["id"], ()))
            ]
            if served:
                end_candidates = served[:DROP_OFF_CANDIDATES]
        end_ids = {ec["id"] for ec in end_candidates}

        best: dict[str, Any] | None = None
        best_cost = float("inf")

        direct_m = haversine_m(start_lat, start_lon, end_lat, end_lon)
        direct_walk_s = direct_m / WALK_SPEED_MS
        # A bus/rail-only request must not answer with a pure walk. Walk edges
        # are still allowed for access/egress and transfers, but the transit-only
        # search only accepts a path that contains at least one ride. If the
        # network has no ride at all, fall back to the walk-edge search so a
        # genuinely walk-only request still answers.
        transit_only = allowed_modes is not None and "walk" not in allowed_modes

        def _search(
            allow_walk_edges: bool,
            include_direct_walk: bool,
            require_ride: bool = False,
        ):
            best_local: dict[str, Any] | None = None
            best_cost_local = float("inf")
            if (
                include_direct_walk
                and (allowed_modes is None or "walk" in allowed_modes)
                and direct_m <= MAX_DIRECT_WALK_M
            ):
                best_local = {
                    "mode": "walk",
                    "duration_min": round(direct_walk_s / 60, 1),
                    "walk_m": round(direct_m),
                    "fare_dinars": None,
                    "steps": [
                        {
                            "type": "walk",
                            "from": {"lat": start_lat, "lon": start_lon},
                            "to": {"lat": end_lat, "lon": end_lon},
                            "distance_m": round(direct_m),
                            "duration_min": round(direct_walk_s / 60, 1),
                            "label": f"Marcher {round(direct_m)} m (~{round(direct_walk_s / 60)} min)",
                        }
                    ],
                }
                best_cost_local = direct_walk_s

            # Walking-only request: the user asked for directions on foot, so no
            # transit search and no vehicle fallback should run.
            if allowed_modes is not None and not (allowed_modes - {"walk"}):
                return best_local, best_cost_local

            if start_candidates and end_candidates:
                dist: dict[tuple[str, str | None], float] = {}
                prev: dict[tuple[str, str | None], tuple[str, str | None] | None] = {}
                pq: list[tuple[float, str, str]] = []
                for sc in start_candidates:
                    sid = sc["id"]
                    walk_s = sc["_dist_m"] / WALK_SPEED_MS
                    state: tuple[str, str | None] = (sid, None)
                    dist[state] = walk_s
                    prev[state] = None
                    heapq.heappush(pq, (walk_s, sid, ""))
                visited: set[tuple[str, str | None]] = set()
                while pq:
                    cost, cur, _tie = heapq.heappop(pq)
                    # The heap stores "" for "no line": costs tie constantly in
                    # the walk network, and comparing None with a str raises TypeError.
                    cur_line = _tie or None
                    if cost >= best_cost_local:
                        break
                    state = (cur, cur_line)
                    if state in visited:
                        continue
                    visited.add(state)

                    if cur in end_ids:
                        ec = self.stations.get(cur)
                        if ec and ec.get("lat") and ec.get("lon"):
                            end_walk_m = haversine_m(ec["lat"], ec["lon"], end_lat, end_lon)
                            # A gap past MAX_END_WALK_METERS is a taxi hop. Distance
                            # alone decides, here and in expand_path, so the cost and
                            # the drawn leg agree.
                            if end_walk_m > MAX_END_WALK_METERS:
                                end_walk_s = end_walk_m / TAXI_SPEED_MS
                            else:
                                end_walk_s = end_walk_m / WALK_SPEED_MS
                            total_s = cost + end_walk_s
                            if total_s < best_cost_local:
                                path_stations, path_lines = self._reconstruct(prev, state)
                                total_min, steps = expand_path(
                                    self,
                                    path_stations,
                                    path_lines,
                                    start_lat, start_lon,
                                    end_lat, end_lon,
                                    self.stations.get(path_stations[0]) if path_stations else None,
                                    ec,
                                    allowed_modes,
                                )
                                # A transit-only search must not accept a path
                                # that is only an access/egress walk (the end
                                # radius can include the start station); that
                                # would report a walk for a bus-only request.
                                # Walk edges are still allowed for transfers.
                                if not require_ride or any(s.get("type") == "ride" for s in steps):
                                    best_local = {
                                        "mode": "transit",
                                        "duration_min": total_min,
                                        "steps": steps,
                                        "fare_dinars": None,
                                    }
                                    best_cost_local = total_s

                    if not self.stations.get(cur):
                        continue
                    for edge in self.adj.get(cur, ()):
                        # Walk edges are permitted for access/egress and
                        # transfers; a path with no ride is rejected above.
                        if (
                            allowed_modes is not None
                            and edge.mode != "walk"
                            and edge.mode not in allowed_modes
                        ):
                            continue
                        if banned and (cur, edge.to_id) in banned:
                            continue
                        is_walk = edge.mode == "walk"
                        arrived_line = None if is_walk else edge.line
                        segment_cost = edge.time_s
                        if not is_walk:
                            if cur_line != edge.line:
                                segment_cost += edge.wait_s
                            if cur_line is not None and cur_line != edge.line:
                                segment_cost += transfer_penalty
                        new_cost = cost + segment_cost
                        new_state: tuple[str, str | None] = (edge.to_id, arrived_line)
                        if new_cost < dist.get(new_state, float("inf")):
                            dist[new_state] = new_cost
                            prev[new_state] = state
                            heapq.heappush(pq, (new_cost, edge.to_id, arrived_line or ""))
            return best_local, best_cost_local

        if transit_only:
            best, best_cost = _search(True, False, require_ride=True)
            if best is None:
                # No bus/rail path at all: fall back to the walk-edge search.
                best, best_cost = _search(True, True)
        else:
            best, best_cost = _search(True, True)

        # A direct taxi is only an alternative when transit exists, or one taxi
        # line would replace every transit route it beats on time. It also needs
        # taxi or louaj in the mode selection.
        # Inter-governorate taxi gate: a taxi may NOT cross from one
        # governorate to another (e.g. Tunis->Bizerte, Sousse->Sfax).
        # Only scheduled/louage/rail carry the main ride across governorates;
        # taxi is city-local only. "Other" (unassigned) never counts as a
        # governorate change — it is not a real seat.
        from bledi_transit.domain.cities import UNASSIGNED_CITY

        def _crosses_governorate(a_lat: float, a_lon: float, b_lat: float, b_lon: float) -> bool:
            ca, cb = nearest_city(a_lat, a_lon), nearest_city(b_lat, b_lon)
            return ca != cb and ca != UNASSIGNED_CITY and cb != UNASSIGNED_CITY

        have_transit = best is not None and best.get("mode") == "transit"
        direct_km = direct_m / 1000.0
        # Only TAXI can go point to point. Louage runs on its own designated corridors and
        # boards at their stands, so it exists only as a ride on a louage line (see
        # data/louage_corridors.json). It used to be offered "direct" between any two points,
        # which sent riders to a Tebourba-Mateur louage that does not exist.
        taxi_permitted = allowed_modes is None or "taxi" in allowed_modes
        if _crosses_governorate(start_lat, start_lon, end_lat, end_lon):
            taxi_permitted = False
        road_mode = "taxi"
        def road_fare_for(km: float) -> float:
            base, per_km = FARE_DINARS[road_mode]
            return base + per_km * km
        if have_transit:
            taxi_s = direct_m / TAXI_SPEED_MS
            if taxi_permitted and TAXI_MIN_DISTANCE_M <= direct_km * 1000 <= MAX_DIRECT_TAXI_M:
                taxi_fare = road_fare_for(direct_km)
                road_label = MODE_LABELS_FR.get(road_mode, road_mode.capitalize())
                best["alternatives"] = best.get("alternatives", []) + [{
                    "mode": road_mode,
                    "duration_min": round(taxi_s / 60, 1),
                    "distance_km": round(direct_km, 1),
                    "fare_dinars": round(taxi_fare, 2),
                    "label": f"{road_label} direct - {round(direct_km, 1)} km (~{round(taxi_s / 60)} min, {round(taxi_fare, 2)} DT)",
                }]
        elif taxi_permitted and TAXI_MIN_DISTANCE_M <= direct_km * 1000 <= MAX_DIRECT_TAXI_M:
            # Cost the trip on the same real road distance the leg is drawn
            # with: live road graph first, precomputed taxi cache second.
            # Pricing the straight line and drawing the road would make the
            # option look faster than the polyline the user sees.
            live_taxi = self.paths.road(start_lat, start_lon, end_lat, end_lon, "car")
            if live_taxi is not None and live_taxi[1] >= 0.95 * direct_m:
                taxi_road_m = live_taxi[1]
            else:
                taxi_geom_pre = road_geometry_for(
                    self.taxi_geometry, start_lat, start_lon, end_lat, end_lon
                )
                taxi_road_m = (
                    polyline_length(taxi_geom_pre)
                    if taxi_geom_pre and polyline_length(taxi_geom_pre) >= 0.95 * direct_m
                    else direct_m
                )
            taxi_s = taxi_road_m / TAXI_SPEED_MS
            taxi_fare = road_fare_for(direct_km)
            if taxi_s < best_cost:
                taxi_geom: list[list[float]] = []
                if live_taxi is not None and live_taxi[1] >= 0.95 * direct_m:
                    taxi_geom, road_m = live_taxi[0], live_taxi[1]
                else:
                    cached = road_geometry_for(
                        self.taxi_geometry, start_lat, start_lon, end_lat, end_lon
                    )
                    road_m = polyline_length(cached) if cached else direct_m
                    if cached and road_m >= 0.95 * direct_m:
                        taxi_geom = cached
                    else:
                        road_m = direct_m
                road_s = road_m / TAXI_SPEED_MS
                road_fare = road_fare_for(road_m / 1000.0)
                taxi_step = {
                    "type": road_mode,
                    "mode": road_mode,
                    "from": {"lat": start_lat, "lon": start_lon},
                    "to": {"lat": end_lat, "lon": end_lon},
                    "from_id": None,
                    "to_id": None,
                    "distance_km": round(road_m / 1000, 2),
                    "distance_m": round(road_m),
                    "straight_m": round(direct_m),
                    "duration_min": round(road_s / 60, 1),
                    "time_seconds": round(road_s, 1),
                    "geometry": taxi_geom,
                    "fare_dinars": round(road_fare, 2),
                    "label": (
                        f"{MODE_LABELS_FR.get(road_mode, road_mode.capitalize())} — "
                        f"{round(road_m / 1000, 1)} km (~{round(road_s / 60)} min, {round(road_fare, 2)} DT)"
                    ),
                }
                best = {
                    "mode": road_mode,
                    "duration_min": round(taxi_s / 60, 1),
                    "steps": [taxi_step],
                    "fare_dinars": round(taxi_fare, 2),
                }

        if not best:
            return {"error": "No route found", "duration_min": 0, "steps": [], "fare_dinars": None}
        best["duration_min"] = round(best["duration_min"], 1)
        return best

    def edge_between(self, a_id: str, b_id: str, line: str | None) -> Edge | None:
        """The graph edge actually traversed from a_id to b_id on `line`.

        Several lines can share a corridor between the same two stops, so the
        line is part of the match. Falls back to any a->b edge when the line is
        unknown, which keeps step building working for a path whose line
        context was lost.
        """
        for e in self.adj.get(a_id, ()):
            if e.to_id != b_id:
                continue
            if line is None or e.line == line or e.mode == "walk":
                return e
        return None

    @staticmethod
    def _reconstruct(
        prev: dict[tuple[str, str | None], tuple[str, str | None] | None],
        state: tuple[str, str | None],
    ) -> tuple[list[str], list[str | None]]:
        """Walk `prev` back to the source and return (stations, lines).

        Guarded against a cycle: a `prev` chain that loops would otherwise walk
        forever, appending stations until the process runs out of memory.
        """
        stations: list[str] = []
        lines: list[str | None] = []
        node: tuple[str, str | None] | None = state
        seen: set[tuple[str, str | None]] = set()
        while node is not None and node not in seen:
            seen.add(node)
            stations.append(node[0])
            lines.append(node[1])
            node = prev.get(node)
        stations.reverse()
        lines.reverse()
        return stations, lines

    def _nearest_stations(
        self, lat: float, lon: float, max_m: float
    ) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        for s in self.stations.values():
            if not s.get("lat") or not s.get("lon"):
                continue
            d = haversine_m(lat, lon, s["lat"], s["lon"])
            if d <= max_m:
                out.append({**s, "_dist_m": d})
        if self.louage_stations:
            for s in self.louage_stations:
                loc = s.get("location") or {}
                slat = loc.get("lat")
                slon = loc.get("lon")
                if not slat or not slon:
                    continue
                d = haversine_m(lat, lon, slat, slon)
                if d <= max_m:
                    out.append(
                        {
                            "id": louage_node_id(s.get("id") or ""),
                            "name": s.get("name_fr") or s.get("name_en") or s.get("id"),
                            "lat": slat,
                            "lon": slon,
                            "mode": "louaj",
                            "_dist_m": d,
                            "_louage": True,
                        }
                    )
        out.sort(key=lambda x: x["_dist_m"])
        return out

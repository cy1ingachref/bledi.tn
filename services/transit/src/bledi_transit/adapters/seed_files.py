"""The network, geometry caches and map layers, read from the data directory."""
from __future__ import annotations

import json
import logging
import os
from functools import lru_cache
from pathlib import Path
from typing import Any

from bledi_transit.application.errors import AppError
from bledi_transit.adapters.louage_corridors import CORRIDORS_FILE, merge_corridors
from bledi_transit.application.network import Network, Segments

log = logging.getLogger("bledi.data")

SEED_FILE = "seed_all_tunisia_routes.tagged.json"
LOUAGE_SEED_FILE = "seed_routes_destination_tunis.json"
ROUTE_GEOMETRY_FILE = "route_geometry.json"
WALK_GEOMETRY_FILE = "walk_geometry.json"
TAXI_GEOMETRY_FILE = "taxi_geometry.json"
MAP_LAYER_FILES = {"rail": "map_rail.geojson", "roads": "map_roads.geojson"}
LOUAGE_LINKS_FILE = "louage_links.json"


@lru_cache(maxsize=None)
def _read_json(path: Path) -> Any:
    with path.open(encoding="utf-8") as f:
        return json.load(f)


class SeedFileNetwork:
    def __init__(self, data_dir: Path) -> None:
        self.data_dir = data_dir

    def load(self) -> Network:
        seed_path = self.data_dir / SEED_FILE
        seed = _read_json(seed_path)
        louage = self._optional(LOUAGE_SEED_FILE) or {}
        stations, lines = self._sanitize(seed.get("stations", []), seed.get("lines", []))
        corridors = self._optional(CORRIDORS_FILE)
        if corridors:
            stations, lines, report = merge_corridors(
                corridors, stations, lines,
                include_unverified=os.environ.get("BLEDI_LOUAGE_UNVERIFIED") == "1",
            )
            log.info("louage corridors: %d loaded, %d skipped", len(report.loaded), len(report.skipped))
            for cid, why in report.skipped:
                log.warning("louage corridor %s skipped: %s", cid, why)
        network = Network(
            stations=stations,
            lines=lines,
            seed_name=seed_path.name,
            louage_stations=louage.get("stations", []),
            louage_routes=louage.get("routes", []),
            segments=self.route_segments() if (self.data_dir / ROUTE_GEOMETRY_FILE).exists() else None,
        )
        log.info(
            "loaded seed: %d stations, %d lines, %d louage stops from %s",
            len(network.stations), len(network.lines), len(network.louage_stations), seed_path.name,
        )
        return network

    @staticmethod
    def _stop_id(stop: Any) -> str:
        return stop if isinstance(stop, str) else str(stop.get("id") or "")

    @classmethod
    def _sanitize(cls, stations: list[Any], lines: list[Any]) -> tuple[list[Any], list[Any]]:
        """Drop unreferenced null-coordinate stations and de-duplicate line stops.

        The curated seed keeps audit rows (quarantined/incorrect points with
        null coordinates) and occasionally repeats a stop id inside one line.
        Neither can be routed, and a repeated stop creates a zero-length hop,
        so both are removed at load time while the source file stays intact.
        """
        referenced = {
            cls._stop_id(sid)
            for ln in lines
            for sid in (ln.get("stations") or ln.get("stops") or [])
            if cls._stop_id(sid)
        }
        kept: list[Any] = []
        dropped_null = 0
        for st in stations:
            lat, lon = st.get("lat"), st.get("lon")
            has_coords = bool(lat and lon)
            if not has_coords and cls._stop_id(st) not in referenced:
                dropped_null += 1
                continue
            kept.append(st)
        clean_lines: list[Any] = []
        deduped_stops = 0
        deduped_lines = 0
        for ln in lines:
            raw_stops = ln.get("stations") or ln.get("stops") or []
            seen: set[str] = set()
            stops: list[Any] = []
            for stop in raw_stops:
                sid = cls._stop_id(stop)
                if sid and sid in seen:
                    deduped_stops += 1
                    continue
                if sid:
                    seen.add(sid)
                stops.append(stop)
            if len(stops) != len(raw_stops):
                deduped_lines += 1
                ln = {**ln, "stations": stops, "stops": stops}
            clean_lines.append(ln)
        if dropped_null or deduped_stops:
            log.warning(
                "seed sanitized: dropped %d unreferenced null-coordinate station(s), "
                "deduplicated %d stop(s) on %d line(s)",
                dropped_null, deduped_stops, deduped_lines,
            )
        return kept, clean_lines

    def route_segments(self) -> Segments:
        segs = self._segments(ROUTE_GEOMETRY_FILE)
        if not segs:
            log.warning(
                "no route geometry in %s; transit legs fall back to straight lines. "
                "Build it with: python services/transit/tools/build_route_geometry.py",
                self.data_dir,
            )
        return segs

    def walk_segments(self) -> Segments:
        return self._segments(WALK_GEOMETRY_FILE)

    def taxi_segments(self) -> Segments:
        return self._segments(TAXI_GEOMETRY_FILE)

    def map_layer(self, name: str) -> dict[str, Any]:
        data = self._optional(MAP_LAYER_FILES[name])
        if data is None:
            raise AppError(
                "unavailable",
                f"{MAP_LAYER_FILES[name]} is missing; run `python tool/build_map_overlays.py` "
                "to build it from Downloads/tunisia-transport-data",
            )
        return data

    def louage_links(self) -> dict[str, Any]:
        data = self._optional(LOUAGE_LINKS_FILE)
        if data is None:
            raise AppError(
                "unavailable",
                f"{LOUAGE_LINKS_FILE} is missing; run `python tool/build_station_index.py`",
            )
        return data

    def _segments(self, name: str) -> Segments:
        data = self._optional(name)
        return data.get("segments", {}) if data else {}

    def _optional(self, name: str) -> Any | None:
        path = self.data_dir / name
        return _read_json(path) if path.exists() else None

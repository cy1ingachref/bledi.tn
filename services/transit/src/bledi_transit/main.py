"""Composition root: configuration, wiring and the FastAPI app.

Run: uvicorn --factory bledi_transit.main:create_app --host 127.0.0.1 --port 8000
"""
from __future__ import annotations

import logging
import os
import time
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware

from bledi_transit.adapters.graphs.overlay_foot import preload_overlay_foot
from bledi_transit.adapters.graphs.path_geometry import GraphPathGeometry
from bledi_transit.adapters.http import catalog as catalog_routes
from bledi_transit.adapters.http import routing as routing_routes
from bledi_transit.adapters.http.deps import GeometryStatus, Services
from bledi_transit.adapters.http.errors import install_error_handlers
from bledi_transit.adapters.http.rate_limit import install_rate_limit
from bledi_transit.adapters.nominatim import NominatimGeocoder, contact_from_env
from bledi_transit.adapters.seed_files import SeedFileNetwork
from bledi_transit.application.catalog import Catalog
from bledi_transit.application.network import Network
from bledi_transit.application.routing.router import Router
from bledi_transit.application.routing.graph import louage_node_collisions, louage_seed_id_collisions

REPO_DATA_DIR = Path(__file__).resolve().parents[4] / "data"
log = logging.getLogger("bledi.routing")

# 8080 is the Flutter web dev server, 5173 the Vite dev server.
DEFAULT_ORIGINS = (
    "http://127.0.0.1:8000",
    "http://localhost:8000",
    "http://localhost:5173",
    "http://127.0.0.1:8080",
    "http://localhost:8080",
)


@dataclass(frozen=True)
class Config:
    data_dir: Path
    road_graph: Path
    rail_graph: Path
    allowed_origins: tuple[str, ...]
    geocode_contact: str

    @classmethod
    def from_env(cls) -> Config:
        data_dir = Path(os.environ.get("BLEDI_DATA_DIR") or REPO_DATA_DIR)
        if not data_dir.is_dir():
            raise RuntimeError(f"BLEDI_DATA_DIR {data_dir} is not a directory")
        raw = os.environ.get("ALLOWED_ORIGINS", ",".join(DEFAULT_ORIGINS))
        allowed = tuple(o.strip() for o in raw.split(",") if o.strip())
        if not allowed:
            raise RuntimeError("ALLOWED_ORIGINS must not be empty")
        geocode_contact = contact_from_env()
        return cls(
            data_dir=data_dir,
            road_graph=Path(os.environ.get("ROAD_GRAPH_PATH") or data_dir / "road_graph.npz"),
            rail_graph=Path(os.environ.get("RAIL_GRAPH_PATH") or data_dir / "rail_graph.npz"),
            allowed_origins=allowed,
            geocode_contact=geocode_contact,
        )


def build_router(
    config: Config,
    data: SeedFileNetwork,
    network: Network,
    *,
    paths: GraphPathGeometry | None = None,
    **options: Any,
) -> Router:
    router = Router(
        network.station_by_id,
        network.lines,
        segments=network.segments,
        walk_segments=data.walk_segments(),
        taxi_segments=data.taxi_segments(),
        paths=paths or GraphPathGeometry.load(config.road_graph, config.rail_graph),
        louage_stations=network.louage_stations,
        **options,
    )
    # Task 2e loader guard: a louage node must never equal a station id.
    _eff = louage_node_collisions(router.louage_stations, router.stations)
    if _eff:
        log.error("louage node id collides with a station id (routing collision): %s", _eff)
    _raw = louage_seed_id_collisions(router.louage_stations, router.stations)
    if _raw:
        log.warning(
            "louage seed ids duplicate station ids (data not renamed; routing "
            "uses namespaced louage_* node ids): %s",
            _raw,
        )
    return router


def _preload_foot_overlay(paths: GraphPathGeometry) -> bool:
    """Warm the main-road foot graph at startup; never block on a broken overlay."""
    if paths.road_loaded:
        # Live mode uses the full road graph for walks; the overlay is unused,
        # so do not pay its ~2.6 s build. /health reports "not_needed".
        log.info("road graph loaded; main-road overlay foot graph not needed")
        return False
    overlay_path = paths.overlay_path
    if overlay_path is None:
        return False
    started = time.perf_counter()
    built = preload_overlay_foot(overlay_path)
    if built:
        log.info("overlay foot graph preloaded from %s in %.2fs",
                 overlay_path.name, time.perf_counter() - started)
    return built


def _warn_missing_graphs(config: Config, geometry: GeometryStatus) -> None:
    missing = []
    if not geometry.road_loaded:
        missing.append(f"road graph {config.road_graph}")
    if not geometry.rail_loaded:
        missing.append(f"rail graph {config.rail_graph}")
    if missing:
        logging.getLogger("bledi.routing").warning(
            "geometry degraded: missing %s; legs fall back to cached geometry. "
            "For live geometry, pull the LFS object (git lfs pull) and start with "
            "docker compose -f docker-compose.yml -f docker-compose.geometry.yml up -d transit",
            " and ".join(missing),
        )


def build_services(config: Config) -> Services:
    data = SeedFileNetwork(config.data_dir)
    network = data.load()
    paths = GraphPathGeometry.load(config.road_graph, config.rail_graph)
    foot_overlay_built = _preload_foot_overlay(paths)
    router = build_router(config, data, network, paths=paths)
    geometry = GeometryStatus(
        road_loaded=paths.road_loaded,
        rail_loaded=paths.rail_loaded,
        foot_overlay_loaded=paths.foot_overlay_loaded,
        foot_overlay_built=foot_overlay_built,
    )
    _warn_missing_graphs(config, geometry)
    return Services(
        catalog=Catalog(network, data, paths=router.paths),
        router=router,
        geocoder=NominatimGeocoder(contact=config.geocode_contact),
        geometry=geometry,
    )


def create_app(config: Config | None = None) -> FastAPI:
    config = config or Config.from_env()
    logging.basicConfig(level=logging.INFO)

    @asynccontextmanager
    async def lifespan(app: FastAPI) -> AsyncIterator[None]:
        app.state.services = build_services(config)
        yield

    app = FastAPI(
        title="bledi.tn",
        description="Tunisia public transport routing API",
        version="0.2.0",
        lifespan=lifespan,
    )
    # Per-IP backstop; the gateway (nginx limit_req) is the first line of defence.
    install_rate_limit(app)

    # Never wildcard origins together with credentials.
    app.add_middleware(
        CORSMiddleware,
        allow_origins=list(config.allowed_origins),
        allow_methods=["GET"],
        allow_headers=["*"],
        allow_credentials=False,
    )
    install_error_handlers(app)
    app.include_router(catalog_routes.router)
    app.include_router(routing_routes.router)
    return app


if __name__ == "__main__":
    import uvicorn

    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(name)s: %(message)s")
    uvicorn.run(create_app(), host="127.0.0.1", port=8000)

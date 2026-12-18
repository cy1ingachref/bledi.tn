//! One end-to-end route, ported from Python `Router.route`.
//!
//! The core search lives in [`crate::router`]. This module adds the parts of
//! `route()` the search alone does not model:
//!
//! * start/end snap caps, the 3 km bus start cap and its "no bus stop nearby"
//!   gate;
//! * the 100 km drop-off stop fallback for towns with no served stop;
//! * the end-walk objective (a gap past `MAX_END_WALK_METERS` is priced at
//!   taxi speed);
//! * transit-only requests, which must contain a ride and fall back to the
//!   walk search when no ride exists;
//! * the direct walk and direct taxi fallbacks, including the
//!   inter-governorate taxi gate.
//!
//! Unlike the Python function this returns a small typed plan: only the ride
//! legs and the structural facts the parity fixtures record, not geometry.
//! Fare is filled in only for the direct-taxi fallback; transit fares are
//! charged later by the planner, as in Python.

use std::collections::{HashMap, HashSet};

use bledi_transit_domain::cities::{nearest_city, UNASSIGNED_CITY};
use bledi_transit_domain::fares::{fare_params, round_dec};
use bledi_transit_domain::geo::{haversine_m, polyline_length};
use bledi_transit_domain::modes::canonical_mode;
use bledi_transit_domain::tunables::{
    speed_kmh_for_distance, BUS_FAMILY_MODES, DROPOFF_SEARCH_METERS, DROP_OFF_CANDIDATES,
    GEOMETRY_REQUIRED_M, MAX_DIRECT_TAXI_M, MAX_DIRECT_WALK_M, MAX_END_WALK_METERS,
    MAX_START_WALK_METERS, TAXI_MIN_DISTANCE_M, TAXI_SPEED_KMH, TAXI_SPEED_MS,
    TRANSFER_PENALTY_SEC, WALK_SPEED_KMH, WALK_SPEED_MS,
};
use bledi_transit_graph::overlay_foot::OverlayFootGraph;
use bledi_transit_graph::rail_graph::RailGraph;
use bledi_transit_graph::road_graph::RoadGraph;
use bledi_transit_graph::{Edge, Graph};

use crate::router::{Search, SearchResult};
use crate::taxi_geometry::TaxiGeometry;

/// Python's `BUS_START_CAP`: a bus-only request may walk further to a stop,
/// but only if that stop actually has a bus edge.
const BUS_START_CAP_M: f64 = 3000.0;
/// Python `TAXI_MODES`: louage is a road-for-hire mode too.
const TAXI_MODES: [&str; 2] = ["taxi", "louaj"];

fn round1(x: f64) -> f64 {
    bledi_transit_domain::fares::round_dec(x, 1)
}

fn round2(x: f64) -> f64 {
    bledi_transit_domain::fares::round_dec(x, 2)
}

fn valid_coords(lat: f64, lon: f64) -> bool {
    lat != 0.0 && lon != 0.0
}

/// Live geometry from the full road graph, or the foot overlay in the
/// degraded profile (road graph absent). Python's `PathGeometry.road` serves
/// the overlay only for foot when there is no road graph.
fn live_road_geometry(
    road: Option<&RoadGraph>,
    overlay: Option<&OverlayFootGraph>,
    from: (f64, f64),
    to: (f64, f64),
    mode: &str,
) -> Option<(Vec<[f64; 2]>, f64)> {
    if let Some(road) = road {
        return road
            .route(from, to, mode)
            .map(|route| (route.geometry, route.distance_m));
    }
    if mode == "foot" {
        return overlay
            .and_then(|graph| graph.route(from, to))
            .map(|route| (route.geometry, route.distance_m));
    }
    None
}

/// Python `resolve_walk_geometry`: live graph first, precomputed cache second,
/// foot bridges through nearby connected nodes third, straight line last. A
/// path shorter than 95% of the straight distance is rejected so a graph miss
/// never fabricates a shorter-than-possible walk.
fn resolve_walk_geometry(
    road: Option<&RoadGraph>,
    overlay: Option<&OverlayFootGraph>,
    from: (f64, f64),
    to: (f64, f64),
    straight_m: f64,
    fallback: &[[f64; 2]],
) -> (Vec<[f64; 2]>, f64) {
    if let Some((geometry, distance_m)) = live_road_geometry(road, overlay, from, to, "foot") {
        if distance_m >= 0.95 * straight_m {
            return (geometry, distance_m);
        }
    }
    if fallback.len() >= 2 {
        let cached_m = polyline_length(fallback);
        if cached_m >= 0.95 * straight_m {
            return (fallback.to_vec(), cached_m);
        }
    }
    if straight_m <= 2000.0 {
        if let Some(road) = road {
            let mut best: Option<(Vec<[f64; 2]>, f64)> = None;
            for geometry in road.foot_bridges(from, to) {
                let total_m = polyline_length(&geometry);
                if total_m >= 0.5 * straight_m && best.as_ref().is_none_or(|(_, m)| total_m < *m) {
                    best = Some((geometry, total_m));
                }
            }
            if let Some((geometry, best_m)) = best {
                if best_m >= 0.95 * straight_m {
                    return (geometry, best_m);
                }
            }
        }
    }
    (vec![[from.0, from.1], [to.0, to.1]], straight_m)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteMode {
    Transit,
    Taxi,
    Walk,
}

impl RouteMode {
    pub fn as_str(self) -> &'static str {
        match self {
            RouteMode::Transit => "transit",
            RouteMode::Taxi => "taxi",
            RouteMode::Walk => "walk",
        }
    }
}

/// One ride step, reduced to the facts the parity fixtures record.
#[derive(Debug, Clone, PartialEq)]
pub struct RideLeg {
    pub mode: String,
    pub line: String,
    pub from: String,
    pub to: String,
    pub distance_m: f64,
    pub time_s: f64,
    pub wait_s: f64,
}

/// One itinerary step: walk, transfer, ride or taxi hop.
///
/// Mirrors the Python step dictionaries closely enough for the planner to
/// rebuild signatures, walk totals, modes and fares. Geometry and display
/// labels are filled in by the presentation/geometry layer, not here.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteStep {
    pub kind: &'static str,
    pub mode: Option<String>,
    pub line: Option<String>,
    pub from_id: Option<String>,
    pub to_id: Option<String>,
    pub from_name: Option<String>,
    pub to_name: Option<String>,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub distance_m: f64,
    pub straight_m: Option<f64>,
    pub duration_min: f64,
    pub time_s: f64,
    pub wait_min: f64,
    /// Rider-facing instruction, exactly as Python builds it per step.
    pub label: String,
    /// Drawable polyline in `[lat, lon]` travel order; empty = none.
    pub geometry: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutePlan {
    pub mode: RouteMode,
    pub duration_min: f64,
    pub stations: Vec<String>,
    pub lines: Vec<String>,
    pub legs: Vec<RideLeg>,
    pub steps: Vec<RouteStep>,
    pub fare_dinars: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct RouteRequest<'a> {
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub allowed_modes: Option<&'a HashSet<String>>,
    pub transfer_penalty_s: Option<f64>,
    pub max_walk_m: Option<f64>,
}

pub struct Router<'a> {
    pub search: Search<'a>,
    line_index: HashMap<String, usize>,
    /// Main-road pedestrian overlay used only when the full road graph is absent.
    foot_overlay: Option<&'a OverlayFootGraph>,
    /// Rail network for real track geometry on ride legs.
    rail: Option<&'a RailGraph>,
    /// Full OSM road graph for foot, car and taxi legs.
    road: Option<&'a RoadGraph>,
    /// Precomputed direct-taxi polylines used when the road graph is absent.
    taxi: Option<&'a TaxiGeometry>,
}

struct Expanded {
    total_min: f64,
    stations: Vec<String>,
    lines: Vec<String>,
    legs: Vec<RideLeg>,
    steps: Vec<RouteStep>,
}

impl<'a> Router<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        Self::with_paths(graph, None, None, None, None)
    }

    /// Router with live geometry providers attached. `None` keeps the
    /// parity-fixture behaviour.
    pub fn with_paths(
        graph: &'a Graph,
        foot_overlay: Option<&'a OverlayFootGraph>,
        rail: Option<&'a RailGraph>,
        road: Option<&'a RoadGraph>,
        taxi: Option<&'a TaxiGeometry>,
    ) -> Self {
        let line_index = graph
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.id.clone(), i))
            .collect();
        Self {
            search: Search::new(graph),
            line_index,
            foot_overlay,
            rail,
            road,
            taxi,
        }
    }

    fn graph(&self) -> &'a Graph {
        self.search.graph
    }

    /// Snap candidates and run the same single-search fallback ladder as
    /// Python's `Router.route`. `None` is Python's "No route found" result.
    pub fn route(&self, req: &RouteRequest<'_>) -> Option<RoutePlan> {
        let graph = self.graph();
        let allowed = req.allowed_modes;
        let penalty = req.transfer_penalty_s.unwrap_or(TRANSFER_PENALTY_SEC);

        let start_cap = req.max_walk_m.unwrap_or(MAX_START_WALK_METERS);
        let end_cap = req.max_walk_m.unwrap_or(MAX_END_WALK_METERS);
        let bus_allowed =
            allowed.is_some_and(|a| a.iter().any(|m| BUS_FAMILY_MODES.contains(&m.as_str())));
        let start_cap = if bus_allowed {
            start_cap.max(BUS_START_CAP_M)
        } else {
            start_cap
        };

        let mut starts = self
            .search
            .nearest_stations(req.start.0, req.start.1, start_cap);
        let mut ends = self.search.nearest_stations(req.end.0, req.end.1, end_cap);

        if bus_allowed
            && !starts.iter().any(|(i, _)| {
                graph
                    .adjacency(*i)
                    .iter()
                    .any(|e| BUS_FAMILY_MODES.contains(&e.mode.as_str()))
            })
        {
            // No bus stop within walking distance: do not fabricate a bus
            // itinerary by walking across the country.
            starts.clear();
        }

        if ends.is_empty() && end_cap >= MAX_END_WALK_METERS {
            // No stop to walk to: ride to the nearest served stop, then price
            // the final gap at taxi speed (expand_path decides how it is drawn).
            let served = self
                .search
                .nearest_stations(req.end.0, req.end.1, DROPOFF_SEARCH_METERS)
                .into_iter()
                .filter(|(i, _)| graph.adjacency(*i).iter().any(|e| e.mode != "walk"))
                .take(DROP_OFF_CANDIDATES)
                .collect::<Vec<_>>();
            ends = served;
        }

        let direct_m = haversine_m(req.start.0, req.start.1, req.end.0, req.end.1);
        let direct_walk_s = direct_m / WALK_SPEED_MS;
        let transit_only = allowed.is_some_and(|a| !a.contains("walk"));

        let search_once = |include_direct_walk: bool, require_ride: bool| {
            self.search_once(
                &starts,
                &ends,
                allowed,
                penalty,
                include_direct_walk,
                require_ride,
                req.start,
                req.end,
                direct_m,
                direct_walk_s,
            )
        };

        let mut best = if transit_only {
            search_once(false, true).or_else(|| search_once(true, false))
        } else {
            search_once(true, false)
        };

        let have_transit = best
            .as_ref()
            .is_some_and(|h| h.0.mode == RouteMode::Transit);
        let mut taxi_permitted = allowed.is_none_or(|a| a.contains("taxi"));
        if crosses_governorate(req.start, req.end) {
            taxi_permitted = false;
        }

        if !have_transit
            && taxi_permitted
            && (TAXI_MIN_DISTANCE_M..=MAX_DIRECT_TAXI_M).contains(&direct_m)
        {
            let live_taxi = self
                .road
                .and_then(|road| road.route(req.start, req.end, "car"))
                .filter(|route| route.distance_m >= 0.95 * direct_m);
            // Python costs and draws the same real road distance: live graph
            // first, precomputed taxi cache second, straight line last.
            let (taxi_m, taxi_geometry) = match &live_taxi {
                Some(route) => (route.distance_m, route.geometry.clone()),
                None => {
                    let cached = self
                        .taxi
                        .map(|taxi| {
                            taxi.road_geometry_for(req.start.0, req.start.1, req.end.0, req.end.1)
                        })
                        .unwrap_or_default();
                    if cached.is_empty() {
                        (direct_m, Vec::new())
                    } else {
                        let cached_m = polyline_length(&cached);
                        if cached_m >= 0.95 * direct_m {
                            (cached_m, cached)
                        } else {
                            (direct_m, Vec::new())
                        }
                    }
                }
            };
            let taxi_s = taxi_m / TAXI_SPEED_MS;
            let bound = best.as_ref().map(|h| h.1).unwrap_or(f64::INFINITY);
            if taxi_s < bound {
                let (base, per_km) = fare_params("taxi");
                // Python prices the itinerary fare on the straight distance but
                // the step label on the real road distance it is drawn with.
                let step_fare = base + per_km * taxi_m / 1000.0;
                let top_fare = base + per_km * direct_m / 1000.0;
                let duration_min = round1(taxi_s / 60.0);
                best = Some((
                    RoutePlan {
                        mode: RouteMode::Taxi,
                        duration_min,
                        stations: Vec::new(),
                        lines: Vec::new(),
                        legs: Vec::new(),
                        steps: vec![RouteStep {
                            kind: "taxi",
                            mode: Some("taxi".into()),
                            line: None,
                            from_id: None,
                            to_id: None,
                            from_name: None,
                            to_name: None,
                            from: req.start,
                            to: req.end,
                            distance_m: round_dec(taxi_m, 0),
                            straight_m: Some(round_dec(direct_m, 0)),
                            duration_min,
                            time_s: round1(taxi_s),
                            wait_min: 0.0,
                            label: format!(
                                "Taxi — {:.1} km (~{} min, {:.2} DT)",
                                round_dec(taxi_m / 1000.0, 1),
                                round_dec(taxi_s / 60.0, 0) as i64,
                                round_dec(step_fare, 2)
                            ),
                            geometry: taxi_geometry,
                        }],
                        fare_dinars: Some(round2(top_fare)),
                    },
                    taxi_s,
                ));
            }
        }

        best.map(|(plan, _)| plan)
    }

    /// Python's inner `_search`: optional direct walk as the incumbent, then a
    /// single multi-source search completed by the end walk.
    #[allow(clippy::too_many_arguments)]
    fn search_once(
        &self,
        starts: &[(usize, f64)],
        ends: &[(usize, f64)],
        allowed: Option<&HashSet<String>>,
        penalty: f64,
        include_direct_walk: bool,
        require_ride: bool,
        start: (f64, f64),
        end: (f64, f64),
        direct_m: f64,
        direct_walk_s: f64,
    ) -> Option<(RoutePlan, f64)> {
        let mut best: Option<(RoutePlan, f64)> = None;

        if include_direct_walk
            && allowed.is_none_or(|a| a.contains("walk"))
            && direct_m <= MAX_DIRECT_WALK_M
        {
            let duration_min = round1(direct_walk_s / 60.0);
            best = Some((
                RoutePlan {
                    mode: RouteMode::Walk,
                    duration_min,
                    stations: Vec::new(),
                    lines: Vec::new(),
                    legs: Vec::new(),
                    steps: vec![RouteStep {
                        kind: "walk",
                        mode: None,
                        line: None,
                        from_id: None,
                        to_id: None,
                        from_name: None,
                        to_name: None,
                        from: start,
                        to: end,
                        distance_m: round_dec(direct_m, 0),
                        straight_m: None,
                        duration_min,
                        time_s: round1(direct_walk_s),
                        wait_min: 0.0,
                        label: format!(
                            "Marcher {} m (~{} min)",
                            round_dec(direct_m, 0) as i64,
                            round_dec(direct_walk_s / 60.0, 0) as i64
                        ),
                        geometry: Vec::new(),
                    }],
                    fare_dinars: None,
                },
                direct_walk_s,
            ));
        }

        // Walking-only request: no transit search and no vehicle fallback.
        if allowed.is_some_and(|a| a.iter().all(|m| m == "walk")) {
            return best;
        }

        if starts.is_empty() || ends.is_empty() {
            return best;
        }

        let start_pairs: Vec<(usize, f64)> = starts
            .iter()
            .map(|(i, d)| (*i, d / WALK_SPEED_MS))
            .collect();
        let end_ids: Vec<usize> = ends.iter().map(|(i, _)| *i).collect();
        let bound = best.as_ref().map(|h| h.1).unwrap_or(f64::INFINITY);
        let result = match self.search.dijkstra_to_point(
            &start_pairs,
            &end_ids,
            allowed,
            penalty,
            bound,
            end.0,
            end.1,
            require_ride,
        ) {
            Some(result) => result,
            // No search hit: keep the direct-walk incumbent, exactly as
            // Python's `_search` returns `best_local`.
            None => return best,
        };

        let expanded = self.expand(&result, start, end, allowed);
        if require_ride && expanded.legs.is_empty() {
            return best;
        }
        let plan = RoutePlan {
            mode: RouteMode::Transit,
            duration_min: round1(expanded.total_min),
            stations: expanded.stations,
            lines: expanded.lines,
            legs: expanded.legs,
            steps: expanded.steps,
            fare_dinars: None,
        };
        Some((plan, result.cost_s))
    }

    /// Python `expand_path`: turns the searched path into timed steps. Access
    /// and egress walks are folded into `total_min` exactly as Python does.
    fn expand(
        &self,
        path: &SearchResult,
        start: (f64, f64),
        end: (f64, f64),
        allowed: Option<&HashSet<String>>,
    ) -> Expanded {
        let graph = self.graph();
        let path_lines: Vec<Option<&str>> = path
            .lines
            .iter()
            .map(|slot| slot.map(|i| self.search.line_ids[i].as_str()))
            .collect();

        let first = &graph.stations[path.stations[0]];
        let mut prev = if valid_coords(first.lat, first.lon) {
            (first.lat, first.lon)
        } else {
            start
        };
        let mut prev_name: Option<String> = if valid_coords(first.lat, first.lon) {
            first.name.clone()
        } else {
            Some("Départ".to_string())
        };
        let mut total_min = 0.0;
        let mut steps: Vec<RouteStep> = Vec::new();

        if valid_coords(first.lat, first.lon) {
            let straight_m = haversine_m(start.0, start.1, first.lat, first.lon);
            if straight_m > 1.0 {
                // Python access walk: live foot graph or straight line, no
                // cached fallback or bridges.
                let (geometry, walk_m) = match live_road_geometry(
                    self.road,
                    self.foot_overlay,
                    start,
                    (first.lat, first.lon),
                    "foot",
                ) {
                    Some((geometry, distance_m)) if distance_m >= 0.95 * straight_m => {
                        (geometry, distance_m)
                    }
                    _ => (vec![[start.0, start.1], [first.lat, first.lon]], straight_m),
                };
                let walk_min = walk_m / 1000.0 / WALK_SPEED_KMH * 60.0;
                steps.push(RouteStep {
                    kind: "walk",
                    mode: None,
                    line: None,
                    from_id: None,
                    to_id: None,
                    from_name: None,
                    to_name: first.name.clone(),
                    from: start,
                    to: (first.lat, first.lon),
                    distance_m: round_dec(walk_m, 0),
                    straight_m: Some(round_dec(straight_m, 0)),
                    duration_min: round1(walk_min),
                    time_s: round1(walk_min * 60.0),
                    wait_min: 0.0,
                    label: format!(
                        "Marcher {} m (~{} min) jusqu'à {}",
                        round_dec(walk_m, 0) as i64,
                        round_dec(walk_min, 0) as i64,
                        first.name.as_deref().unwrap_or("")
                    ),
                    geometry,
                });
                total_min += walk_min;
            }
        }

        let mut stations: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        let mut legs: Vec<RideLeg> = Vec::new();

        for i in 0..path.stations.len().saturating_sub(1) {
            let a_idx = path.stations[i];
            let b_idx = path.stations[i + 1];
            let a = &graph.stations[a_idx];
            let b = &graph.stations[b_idx];
            if !valid_coords(a.lat, a.lon) || !valid_coords(b.lat, b.lon) {
                continue;
            }

            let line = path_lines[i + 1];
            let straight_m = haversine_m(a.lat, a.lon, b.lat, b.lon);
            let edge = edge_between(graph, a_idx, b_idx, line);
            let seg_m = edge.map(|e| e.distance_m).unwrap_or(straight_m);

            let Some(line) = line else {
                // Walk edge. Python only advances its cursor when the walk is
                // longer than a metre; a zero-length edge is invisible.
                if seg_m > 1.0 {
                    let fallback = edge.map(|e| e.geometry.as_slice()).unwrap_or(&[]);
                    let (geometry, walk_m) = resolve_walk_geometry(
                        self.road,
                        self.foot_overlay,
                        (a.lat, a.lon),
                        (b.lat, b.lon),
                        straight_m,
                        fallback,
                    );
                    let walk_min = walk_m / 1000.0 / WALK_SPEED_KMH * 60.0;
                    steps.push(RouteStep {
                        kind: "walk",
                        mode: Some("walk".into()),
                        line: None,
                        from_id: Some(a.id.clone()),
                        to_id: Some(b.id.clone()),
                        from_name: a.name.clone(),
                        to_name: b.name.clone(),
                        from: (a.lat, a.lon),
                        to: (b.lat, b.lon),
                        distance_m: round_dec(walk_m, 0),
                        straight_m: None,
                        duration_min: round1(walk_min),
                        time_s: round1(walk_min * 60.0),
                        wait_min: 0.0,
                        label: format!(
                            "Marcher {} m jusqu'à {}",
                            round_dec(walk_m, 0) as i64,
                            b.name.as_deref().unwrap_or("")
                        ),
                        geometry,
                    });
                    total_min += walk_min;
                    prev = (b.lat, b.lon);
                    prev_name = b.name.clone();
                }
                continue;
            };

            let line_idx = self.line_index.get(line).copied();
            let raw_mode = line_idx
                .map(|li| graph.lines[li].raw_mode.clone())
                .unwrap_or_else(|| "bus".into());
            let ride_mode = canonical_mode(&raw_mode).to_string();
            let mut edge = edge_between(graph, a_idx, b_idx, Some(line));
            let mut seg_m = edge.map(|e| e.distance_m).unwrap_or(straight_m);
            let mut seg_geom = edge.map(|e| e.geometry.clone()).unwrap_or_default();
            // Real track first for rail modes: the cache misses most rail
            // station pairs. A track shorter than 95% of the straight line is
            // not the real path, so the cache stays the fallback.
            if matches!(ride_mode.as_str(), "train" | "metro" | "tram") {
                if let Some(track) = self
                    .rail
                    .and_then(|rail| rail.track((a.lat, a.lon), (b.lat, b.lon)))
                {
                    if track.distance_m >= 0.95 * straight_m {
                        seg_geom = track.geometry;
                        seg_m = track.distance_m;
                        edge = None; // force re-timing from the real track distance
                    }
                }
            }
            // Road modes prefer the live road graph over an older cache when
            // the pair is long enough to draw on the map.
            if matches!(ride_mode.as_str(), "bus" | "louaj" | "taxi" | "rural")
                && straight_m >= GEOMETRY_REQUIRED_M
            {
                if let Some(route) = self
                    .road
                    .and_then(|road| road.route((a.lat, a.lon), (b.lat, b.lon), "car"))
                {
                    if route.distance_m >= 0.95 * straight_m {
                        seg_geom = route.geometry;
                        seg_m = route.distance_m;
                        edge = None; // re-time from the live road distance
                    }
                }
            }
            let ride_m = seg_m;
            let ride_min = edge.map_or_else(
                || ride_m / 1000.0 / speed_kmh_for_distance(&raw_mode, ride_m) * 60.0,
                |e| e.time_s / 60.0,
            );

            let prev_line = path_lines[i];
            let boarding = prev_line.is_none() || prev_line != Some(line);
            let mut wait_min = 0.0;
            let mut transfer_min = 0.0;
            if boarding {
                wait_min = line_idx.map(|li| graph.lines[li].wait_s).unwrap_or(0.0) / 60.0;
                if prev_line.is_some() {
                    transfer_min = TRANSFER_PENALTY_SEC / 60.0;
                }
            }
            if transfer_min > 0.0 {
                steps.push(RouteStep {
                    kind: "transfer",
                    mode: Some("transfer".into()),
                    line: None,
                    from_id: None,
                    to_id: None,
                    from_name: None,
                    to_name: a.name.clone(),
                    from: prev,
                    to: (a.lat, a.lon),
                    distance_m: 0.0,
                    straight_m: None,
                    duration_min: round1(transfer_min),
                    time_s: round1(transfer_min * 60.0),
                    wait_min: 0.0,
                    label: format!(
                        "Correspondance : marcher jusqu'a {}",
                        a.name.as_deref().unwrap_or("")
                    ),
                    geometry: Vec::new(),
                });
                total_min += transfer_min;
            }

            let display_ride_min = ride_min + wait_min;
            total_min += display_ride_min;

            if !stations.contains(&a.id) {
                stations.push(a.id.clone());
            }
            if !stations.contains(&b.id) {
                stations.push(b.id.clone());
            }
            if !lines.contains(&line.to_string()) {
                lines.push(line.to_string());
            }
            let wait_label = if wait_min > 0.0 {
                format!(" (~{} min d'attente)", round_dec(wait_min, 0) as i64)
            } else {
                String::new()
            };
            let ride_label = format!(
                "{} — {} → {}{}",
                ride_mode,
                a.name.as_deref().unwrap_or(""),
                b.name.as_deref().unwrap_or(""),
                wait_label
            );
            steps.push(RouteStep {
                kind: "ride",
                mode: Some(ride_mode.clone()),
                line: Some(line.to_string()),
                from_id: Some(a.id.clone()),
                to_id: Some(b.id.clone()),
                from_name: a.name.clone(),
                to_name: b.name.clone(),
                from: (a.lat, a.lon),
                to: (b.lat, b.lon),
                distance_m: round_dec(ride_m, 0),
                straight_m: Some(round_dec(straight_m, 0)),
                duration_min: round1(display_ride_min),
                time_s: round1(display_ride_min * 60.0),
                wait_min: round1(wait_min),
                label: ride_label,
                geometry: seg_geom,
            });
            legs.push(RideLeg {
                mode: ride_mode,
                line: line.to_string(),
                from: a.id.clone(),
                to: b.id.clone(),
                distance_m: round_dec(ride_m, 0),
                time_s: round1(display_ride_min * 60.0),
                wait_s: if wait_min > 0.0 {
                    round1(wait_min) * 60.0
                } else {
                    0.0
                },
            });
            prev = (b.lat, b.lon);
            prev_name = b.name.clone();
        }

        // End walk. Distance decides walk vs taxi hop, and a gap taxi must not
        // cross a governorate boundary either (same gate as the direct taxi).
        let straight_m = haversine_m(prev.0, prev.1, end.0, end.1);
        // Python asks the live graph for the same mode the cost branch uses:
        // foot for a short end walk, car past the end-walk cap (a taxi hop).
        let leg_mode = if straight_m <= MAX_END_WALK_METERS {
            "foot"
        } else {
            "car"
        };
        let (geometry, walk_m) =
            match live_road_geometry(self.road, self.foot_overlay, prev, end, leg_mode) {
                Some((geometry, distance_m)) if distance_m >= 0.95 * straight_m => {
                    (geometry, distance_m)
                }
                _ => (vec![[prev.0, prev.1], [end.0, end.1]], straight_m),
            };
        let hop_permitted =
            allowed.is_none_or(|a| a.iter().any(|m| TAXI_MODES.contains(&m.as_str())));
        let gap_city_ok = !crosses_governorate(prev, end);
        if walk_m > MAX_END_WALK_METERS && hop_permitted && gap_city_ok {
            let hop_min = walk_m / 1000.0 / TAXI_SPEED_KMH * 60.0;
            steps.push(RouteStep {
                kind: "taxi",
                mode: Some("taxi".into()),
                line: None,
                from_id: None,
                to_id: None,
                from_name: prev_name.clone(),
                to_name: None,
                from: prev,
                to: end,
                distance_m: round_dec(walk_m, 0),
                straight_m: Some(round_dec(straight_m, 0)),
                duration_min: round1(hop_min),
                time_s: round1(hop_min * 60.0),
                wait_min: 0.0,
                label: format!(
                    "Taxi local ~{:.1} km jusqu'a destination (aucun arret de transport a proximite)",
                    round_dec(walk_m / 1000.0, 1)
                ),
                geometry,
            });
            total_min += hop_min;
        } else if walk_m > 1.0 {
            let walk_min = walk_m / 1000.0 / WALK_SPEED_KMH * 60.0;
            steps.push(RouteStep {
                kind: "walk",
                mode: None,
                line: None,
                from_id: None,
                to_id: None,
                from_name: None,
                to_name: None,
                from: prev,
                to: end,
                distance_m: round_dec(walk_m, 0),
                straight_m: Some(round_dec(straight_m, 0)),
                duration_min: round1(walk_min),
                time_s: round1(walk_min * 60.0),
                wait_min: 0.0,
                label: format!(
                    "Marcher {} m (~{} min) jusqu'a destination",
                    round_dec(walk_m, 0) as i64,
                    round_dec(walk_min, 0) as i64
                ),
                geometry,
            });
            total_min += walk_min;
        }

        Expanded {
            total_min,
            stations,
            lines,
            legs,
            steps,
        }
    }
}

/// Python `edge_between`: the graph edge actually traversed from `a` to `b` on
/// `line`. Walks match any line so a path whose line context was lost still
/// builds steps; ride lines must match.
fn edge_between<'g>(graph: &'g Graph, a: usize, b: usize, line: Option<&str>) -> Option<&'g Edge> {
    graph.adjacency(a).iter().find(|e| {
        e.to == b
            && match line {
                None => true,
                Some(line) => e.line == line || e.mode == "walk",
            }
    })
}

fn crosses_governorate(a: (f64, f64), b: (f64, f64)) -> bool {
    let ca = nearest_city(a.0, a.1);
    let cb = nearest_city(b.0, b.1);
    ca != cb && ca != UNASSIGNED_CITY && cb != UNASSIGNED_CITY
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn governorate_gate_ignores_unassigned() {
        // A point far from every seat never counts as a governorate change.
        assert!(!crosses_governorate((36.8065, 10.1815), (31.0, 9.0)));
        assert!(!crosses_governorate((31.0, 9.0), (32.0, 10.0)));
        // Tunis to Sousse is a real crossing.
        assert!(crosses_governorate((36.8065, 10.1815), (35.8256, 10.6360)));
    }

    #[test]
    fn rounding_matches_python_style_tenths() {
        assert_eq!(round1(34.94), 34.9);
        assert_eq!(round1(48.45), 48.5);
        assert_eq!(round2(35.984), 35.98);
    }

    fn overlay_case(id: &str) -> serde_json::Value {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let fixture = std::fs::read_to_string(root.join("../fixtures/overlay_foot.json")).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&fixture).unwrap();
        doc["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["id"] == id)
            .unwrap()
            .clone()
    }

    #[test]
    fn walk_geometry_uses_the_overlay_when_it_is_not_a_shortcut() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let overlay =
            OverlayFootGraph::load(&root.join("../../../data/map_roads.geojson")).unwrap();
        let case = overlay_case("F02");
        let a = case["a"].as_array().unwrap();
        let b = case["b"].as_array().unwrap();
        let a = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
        let b = (b[0].as_f64().unwrap(), b[1].as_f64().unwrap());
        let straight = haversine_m(a.0, a.1, b.0, b.1);
        let (geometry, distance) = resolve_walk_geometry(None, Some(&overlay), a, b, straight, &[]);
        let expected: Vec<[f64; 2]> = case["route"]["geometry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
            .collect();
        assert_eq!(geometry, expected);
        assert_eq!(distance, case["route"]["distance_m"].as_f64().unwrap());
    }

    #[test]
    fn walk_geometry_falls_back_to_a_straight_line_without_an_overlay_route() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let overlay =
            OverlayFootGraph::load(&root.join("../../../data/map_roads.geojson")).unwrap();
        let case = overlay_case("F01");
        let a = case["a"].as_array().unwrap();
        let b = case["b"].as_array().unwrap();
        let a = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
        let b = (b[0].as_f64().unwrap(), b[1].as_f64().unwrap());
        let straight = haversine_m(a.0, a.1, b.0, b.1);
        let (geometry, distance) = resolve_walk_geometry(None, Some(&overlay), a, b, straight, &[]);
        assert_eq!(geometry, vec![[a.0, a.1], [b.0, b.1]]);
        assert_eq!(distance, straight);
    }
}

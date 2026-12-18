//! Real-road paths on the 153 MB OSM road graph.
//!
//! Port of Python `adapters/graphs/road_graph.py`. Endpoints snap to the nearest
//! usable road node and are joined by A* on travel time. Only the `car` and
//! `foot` profiles are loaded: the bike column is unused by the geometry layer.
//! Indices are `u32` and speeds are stored as tenths of m/s in `u8`, avoiding
//! the much larger `usize`/`f32` arrays used by the small overlay and rail
//! graphs.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use bledi_transit_domain::geo::{haversine_m, polyline_length};

use crate::npz::read_npz_selected;
use crate::track_search::{simplify, Grid, M_PER_DEG, UNREACHABLE_COST_FACTOR};

const MODES: [&str; 2] = ["car", "foot"];
const MODE_COL: [usize; 2] = [0, 1];
const MAX_SNAP_M: f64 = 250.0;
const SNAP_CANDIDATES: usize = 6;
const FALLBACK_ASTAR_TRIES: usize = 4;
const MAX_EXPAND_NODES: usize = 12_000_000;
const SIMPLIFY_TOL_M: f64 = 8.0;
const ROUTE_CACHE_CAPACITY: usize = 512;
const NO_EDGE: u32 = u32::MAX;

type RouteKey = (u64, u64, u64, u64, u8, i64);
type RouteCache = HashMap<RouteKey, Option<RoadRoute>>;

/// One route over the road graph, matching Python's `RoadRoute` fields that
/// the geometry layer consumes.
#[derive(Debug, Clone, PartialEq)]
pub struct RoadRoute {
    pub geometry: Vec<[f64; 2]>,
    pub distance_m: f64,
    pub duration_s: f64,
    pub snapped_from: [f64; 2],
    pub snapped_to: [f64; 2],
    pub snap_from_m: f64,
    pub snap_to_m: f64,
}

#[derive(Debug)]
struct Profile {
    off: Vec<u32>,
    edges: Vec<u32>,
    /// Raw `espec` values in tenths of m/s; zero means the edge is unusable.
    speed_tenths: Vec<u16>,
    /// Undirected component label per node, used only to skip impossible pairs.
    comp: Vec<i32>,
    grid: Grid,
    max_speed: f64,
    min_speed: f64,
}

/// The road network and its two routed profiles.
#[derive(Debug)]
pub struct RoadGraph {
    lat: Vec<f64>,
    lon: Vec<f64>,
    eu: Vec<u32>,
    ev: Vec<u32>,
    len: Vec<f64>,
    profiles: Vec<Profile>,
    cache: Mutex<RouteCache>,
}

fn speed(tenths: u16) -> f64 {
    // Python casts uint16 / 10 (float64) to float32, then reads it back as float.
    ((tenths as f64 / 10.0) as f32) as f64
}

impl RoadGraph {
    /// Load and index the road graph. Returns `None` when the file is missing
    /// or unreadable; callers then fall back to cached geometry.
    pub fn load(path: &Path) -> Option<Self> {
        let wanted: HashSet<&str> = [
            "lat",
            "lon",
            "eu",
            "ev",
            "elen",
            "espec",
            "comp_car",
            "comp_foot",
        ]
        .into();
        let npz = match read_npz_selected(path, &wanted) {
            Ok(npz) => npz,
            Err(err) => {
                tracing::error!(%err, "road graph load failed");
                return None;
            }
        };
        let lat = npz.get("lat")?.as_f64()?.to_vec();
        let lon = npz.get("lon")?.as_f64()?.to_vec();
        let eu: Vec<u32> = npz
            .get("eu")?
            .as_i32()?
            .iter()
            .map(|&v| v.max(0) as u32)
            .collect();
        let ev: Vec<u32> = npz
            .get("ev")?
            .as_i32()?
            .iter()
            .map(|&v| v.max(0) as u32)
            .collect();
        let len = npz.get("elen")?.as_f64()?.to_vec();
        let espec = npz.get("espec")?.as_u16()?;
        if eu.len() != ev.len() || eu.len() != len.len() || espec.len() != eu.len() * 3 {
            return None;
        }

        // Python uses one stable argsort(eu) shared by all profiles.
        let mut order: Vec<u32> = (0..eu.len() as u32).collect();
        order.sort_by_key(|&eid| eu[eid as usize]);

        let mut profiles = Vec::with_capacity(MODES.len());
        for (mode_index, &column) in MODE_COL.iter().enumerate() {
            let (triples, _) = espec.as_chunks::<3>();
            let speed_tenths: Vec<u16> = triples.iter().map(|pair| pair[column]).collect();
            let comp_key = format!("comp_{}", MODES[mode_index]);
            let comp = npz.get(comp_key.as_str())?.as_i32()?.to_vec();
            let mut edges = order.clone();
            edges.retain(|&eid| speed_tenths[eid as usize] > 0);
            let mut degree = vec![0u32; lat.len()];
            for &eid in &edges {
                degree[eu[eid as usize] as usize] += 1;
            }
            let mut off = vec![0u32; lat.len() + 1];
            for i in 0..lat.len() {
                off[i + 1] = off[i] + degree[i];
            }
            let grid = Grid::build(&lat, &lon, (0..lat.len()).filter(|&n| degree[n] > 0));
            let mut max_speed = 1.0f64;
            let mut min_speed = f64::INFINITY;
            for &eid in &edges {
                let s = speed(speed_tenths[eid as usize]);
                if s > max_speed {
                    max_speed = s;
                }
                if s < min_speed {
                    min_speed = s;
                }
            }
            tracing::info!(
                mode = MODES[mode_index],
                edges = edges.len(),
                "indexed road profile"
            );
            profiles.push(Profile {
                off,
                edges,
                speed_tenths,
                comp,
                grid,
                max_speed: max_speed.max(0.1),
                min_speed: if min_speed.is_finite() {
                    min_speed.max(0.1)
                } else {
                    0.1
                },
            });
        }

        Some(Self {
            lat,
            lon,
            eu,
            ev,
            len,
            profiles,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// A real road path between two points for `car` or `foot`, or `None` when
    /// no node is within the snap radius or the nodes are not connected.
    pub fn route(&self, a: (f64, f64), b: (f64, f64), mode: &str) -> Option<RoadRoute> {
        self.route_within(a, b, mode, MAX_SNAP_M)
    }

    /// Like [`Self::route`] with an explicit snap radius, matching Python's
    /// `max_snap_m` argument (used by foot bridges with a 1 m radius).
    pub fn route_within(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        mode: &str,
        max_snap_m: f64,
    ) -> Option<RoadRoute> {
        // Python folds an unknown mode to "car".
        let mode_index = MODES.iter().position(|m| *m == mode).unwrap_or(0);
        let key = (
            a.0.to_bits(),
            a.1.to_bits(),
            b.0.to_bits(),
            b.1.to_bits(),
            mode_index as u8,
            max_snap_m as i64,
        );
        if let Some(hit) = self.cache.lock().unwrap().get(&key).cloned() {
            return hit;
        }
        let result = self.route_uncached(a, b, mode_index, max_snap_m);
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= ROUTE_CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(key, result.clone());
        result
    }

    /// Python `PathGeometry.foot_bridges`: paths that stitch two points in
    /// disconnected foot components through nearby connected nodes.
    pub fn foot_bridges(&self, a: (f64, f64), b: (f64, f64)) -> Vec<Vec<[f64; 2]>> {
        let profile = &self.profiles[1];
        let a_candidates = profile
            .grid
            .snap(a.0, a.1, MAX_SNAP_M, 3, &self.lat, &self.lon);
        let b_candidates = profile
            .grid
            .snap(b.0, b.1, MAX_SNAP_M, 3, &self.lat, &self.lon);
        let mut out = Vec::new();
        for (a_node, _) in a_candidates {
            for &(b_node, _) in &b_candidates {
                if a_node == b_node {
                    continue;
                }
                let a_pt = [self.lat[a_node], self.lon[a_node]];
                let b_pt = [self.lat[b_node], self.lon[b_node]];
                let Some(route) =
                    self.route_within((a_pt[0], a_pt[1]), (b_pt[0], b_pt[1]), "foot", 1.0)
                else {
                    continue;
                };
                if route.geometry.len() < 2 {
                    continue;
                }
                let mut full = vec![[a.0, a.1], a_pt];
                full.extend(route.geometry.iter().copied());
                full.push(b_pt);
                full.push([b.0, b.1]);
                let mut deduped = vec![full[0]];
                for pt in full.into_iter().skip(1) {
                    if pt != *deduped.last().unwrap() {
                        deduped.push(pt);
                    }
                }
                out.push(deduped);
            }
        }
        out
    }

    fn route_uncached(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        mode_index: usize,
        max_snap_m: f64,
    ) -> Option<RoadRoute> {
        let profile = &self.profiles[mode_index];
        let (src, snap_from_m) = profile
            .grid
            .snap(a.0, a.1, max_snap_m, 1, &self.lat, &self.lon)
            .into_iter()
            .next()?;
        let (dst, snap_to_m) = profile
            .grid
            .snap(b.0, b.1, max_snap_m, 1, &self.lat, &self.lon)
            .into_iter()
            .next()?;

        if src == dst {
            let straight = haversine_m(a.0, a.1, b.0, b.1);
            return Some(RoadRoute {
                geometry: vec![[a.0, a.1], [b.0, b.1]],
                distance_m: straight,
                duration_s: straight / profile.max_speed,
                snapped_from: [self.lat[src], self.lon[src]],
                snapped_to: [self.lat[dst], self.lon[dst]],
                snap_from_m,
                snap_to_m,
            });
        }

        // Different undirected component labels prove there is no path, so
        // Python skips the search and goes straight to the fallback ladder.
        let found = if profile.comp[src] != profile.comp[dst] {
            None
        } else {
            self.astar(profile, src, dst)
        };
        let (edge_path, seconds) = match found {
            Some(found) => found,
            None => {
                let mut ca =
                    profile
                        .grid
                        .snap(a.0, a.1, max_snap_m, SNAP_CANDIDATES, &self.lat, &self.lon);
                let mut cb =
                    profile
                        .grid
                        .snap(b.0, b.1, max_snap_m, SNAP_CANDIDATES, &self.lat, &self.lon);
                let target = profile.comp[dst];
                cb.sort_by_key(|(node, _)| profile.comp[*node] != target);
                if let Some((first, _)) = cb.first() {
                    let keep = profile.comp[*first];
                    ca.sort_by_key(|(node, _)| profile.comp[*node] != keep);
                }
                let mut tried = 0;
                let mut found = None;
                'outer: for (node_a, dist_a) in ca {
                    for (node_b, dist_b) in &cb {
                        if node_a == *node_b || (node_a == src && *node_b == dst) {
                            continue;
                        }
                        tried += 1;
                        if tried > FALLBACK_ASTAR_TRIES {
                            break 'outer;
                        }
                        if let Some(path) = self.astar(profile, node_a, *node_b) {
                            found = Some((path.0, path.1, node_a, *node_b, dist_a, *dist_b));
                            break 'outer;
                        }
                    }
                }
                let (edges, secs, node_a, node_b, dist_a, dist_b) = found?;
                return Some(self.finish_route(a, b, edges, secs, node_a, node_b, dist_a, dist_b));
            }
        };
        Some(self.finish_route(a, b, edge_path, seconds, src, dst, snap_from_m, snap_to_m))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_route(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        edge_path: Vec<usize>,
        seconds: f64,
        src: usize,
        dst: usize,
        snap_from_m: f64,
        snap_to_m: f64,
    ) -> RoadRoute {
        let mut points = vec![[a.0, a.1]];
        for eid in edge_path {
            let next = self.ev[eid] as usize;
            points.push([self.lat[next], self.lon[next]]);
        }
        points.push([b.0, b.1]);
        RoadRoute {
            geometry: simplify(&points, SIMPLIFY_TOL_M),
            distance_m: polyline_length(&points),
            duration_s: seconds,
            snapped_from: [self.lat[src], self.lon[src]],
            snapped_to: [self.lat[dst], self.lon[dst]],
            snap_from_m,
            snap_to_m,
        }
    }

    fn astar(&self, profile: &Profile, src: usize, dst: usize) -> Option<(Vec<usize>, f64)> {
        let dst_lat = self.lat[dst];
        let dst_lon = self.lon[dst];
        let lon_scale = M_PER_DEG * dst_lat.to_radians().cos().max(1e-6);
        let to_dst = |node: usize| -> f64 {
            let dx = (self.lat[node] - dst_lat) * M_PER_DEG;
            let dy = (self.lon[node] - dst_lon) * lon_scale;
            dx.hypot(dy)
        };
        let cost_cap = to_dst(src) / profile.min_speed * UNREACHABLE_COST_FACTOR;

        let n = self.lat.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut came_edge = vec![NO_EDGE; n];
        let mut closed = vec![false; n];
        let mut heap = BinaryHeap::new();
        dist[src] = 0.0;
        heap.push(Reverse(Item { f: 0.0, node: src }));
        let mut expanded = 0;

        while let Some(Reverse(item)) = heap.pop() {
            let node = item.node;
            if closed[node] {
                continue;
            }
            closed[node] = true;
            if node == dst {
                let mut edges = Vec::new();
                let mut cur = dst;
                while came_edge[cur] != NO_EDGE {
                    let eid = came_edge[cur] as usize;
                    edges.push(eid);
                    cur = self.eu[eid] as usize;
                }
                edges.reverse();
                return Some((edges, dist[dst]));
            }
            expanded += 1;
            if expanded > MAX_EXPAND_NODES || item.f > cost_cap {
                return None;
            }
            let current = dist[node];
            for pos in profile.off[node] as usize..profile.off[node + 1] as usize {
                let eid = profile.edges[pos] as usize;
                let next = self.ev[eid] as usize;
                if closed[next] {
                    continue;
                }
                let speed = speed(profile.speed_tenths[eid]);
                if speed <= 0.0 {
                    continue;
                }
                let cost = current + self.len[eid] / speed;
                if cost < dist[next] {
                    dist[next] = cost;
                    came_edge[next] = eid as u32;
                    heap.push(Reverse(Item {
                        f: cost + to_dst(next) / profile.max_speed,
                        node: next,
                    }));
                }
            }
        }
        None
    }
}

/// A* queue item: Python's `(f, node)` tuples break ties on the node id.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Item {
    f: f64,
    node: usize,
}

impl Eq for Item {}

impl Ord for Item {
    fn cmp(&self, other: &Self) -> Ordering {
        self.f
            .total_cmp(&other.f)
            .then_with(|| self.node.cmp(&other.node))
    }
}

impl PartialOrd for Item {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6
    }

    #[test]
    fn road_route_matches_python_fixture() {
        use std::io::Read;

        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let graph_path = manifest.join("../../../data/road_graph.npz");
        let mut head = [0u8; 64];
        let mut file = std::fs::File::open(&graph_path).expect("road graph file");
        let read = file.read(&mut head).expect("read road graph header");
        if head[..read].starts_with(b"version https://git-lfs.github.com/spec/v1") {
            eprintln!("skipping road fixture: road_graph.npz is an LFS pointer");
            return;
        }
        let graph = RoadGraph::load(&graph_path).expect("road graph");
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(manifest.join("../fixtures/road_route.json")).unwrap(),
        )
        .unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let point = |key: &str| {
                let p = case[key].as_array().unwrap();
                (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())
            };
            let mode = case["mode"].as_str().unwrap();
            let actual = graph.route(point("a"), point("b"), mode);
            let expected = &case["route"];
            if expected.is_null() {
                assert!(actual.is_none(), "{} should have no road route", case["id"]);
                continue;
            }
            let actual = actual.unwrap_or_else(|| panic!("{} has no road route", case["id"]));
            let geom: Vec<[f64; 2]> = expected["geometry"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
                .collect();
            assert_eq!(
                actual.geometry.len(),
                geom.len(),
                "{} point count",
                case["id"]
            );
            for (got, want) in actual.geometry.iter().zip(&geom) {
                assert!(
                    close(got[0], want[0]) && close(got[1], want[1]),
                    "{} point {got:?} != {want:?}",
                    case["id"]
                );
            }
            assert!(
                close(actual.distance_m, expected["distance_m"].as_f64().unwrap()),
                "{} distance: {} != {}",
                case["id"],
                actual.distance_m,
                expected["distance_m"]
            );
            assert!(
                close(actual.duration_s, expected["duration_s"].as_f64().unwrap()),
                "{} duration: {} != {}",
                case["id"],
                actual.duration_s,
                expected["duration_s"]
            );
        }
    }
}

//! Pedestrian paths from `map_roads.geojson` when the full road graph is absent.
//!
//! Port of Python `adapters/graphs/overlay_foot.py` plus the `road_route`,
//! `snap_candidates`, `astar` and Douglas-Peucker helpers it uses. Only `foot`
//! is served here: car/taxi and ride legs still need the full road graph.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap, HashMap};
use std::path::Path;
use std::sync::Mutex;

use bledi_transit_domain::fares::round_dec;
use bledi_transit_domain::geo::{haversine_m, polyline_length};
use serde_json::Value;

const NON_FOOT_HIGHWAYS: [&str; 4] = ["motorway", "motorway_link", "trunk", "trunk_link"];
const M_PER_DEG: f64 = 111_320.0;
const GRID_CELL_DEG: f64 = 0.02;
/// Python stores this speed in a float32 array; reading it back as float64
/// yields this slightly different value, which affects A* duration bits.
const WALK_SPEED_MPS: f64 = 1.4f32 as f64;
const MAX_SNAP_M: f64 = 250.0;
const SNAP_CANDIDATES: usize = 6;
const FALLBACK_ASTAR_TRIES: usize = 4;
const UNREACHABLE_COST_FACTOR: f64 = 25.0;
const SIMPLIFY_TOL_M: f64 = 8.0;
const ROUTE_CACHE_CAPACITY: usize = 4096;

type RouteKey = (u64, u64, u64, u64);
type RouteCache = HashMap<RouteKey, Option<OverlayRoute>>;

/// One route over the main-road overlay, matching Python's `RoadRoute` fields
/// that the geometry layer consumes.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayRoute {
    pub geometry: Vec<[f64; 2]>,
    pub distance_m: f64,
    pub duration_s: f64,
    pub snapped_from: [f64; 2],
    pub snapped_to: [f64; 2],
    pub snap_from_m: f64,
    pub snap_to_m: f64,
}

#[derive(Debug, Clone)]
struct Grid {
    cell: f64,
    lat0: f64,
    lon0: f64,
    n_lat: usize,
    n_lon: usize,
    /// `off[c]..off[c+1]` indexes `nodes` for flattened cell `c`.
    off: Vec<usize>,
    nodes: Vec<usize>,
}

/// Undirected main-road centre lines indexed as a walk-only CSR graph.
#[derive(Debug)]
pub struct OverlayFootGraph {
    lat: Vec<f64>,
    lon: Vec<f64>,
    eu: Vec<usize>,
    ev: Vec<usize>,
    len: Vec<f64>,
    csr_off: Vec<usize>,
    csr_edge: Vec<usize>,
    grid: Grid,
    /// Bounded memo of deterministic routes; no-route answers are cached too.
    cache: Mutex<RouteCache>,
}

fn quantize(value: f64) -> i64 {
    (round_dec(value, 5) * 100_000.0).round() as i64
}

impl OverlayFootGraph {
    /// Build the overlay graph from a GeoJSON FeatureCollection. Returns
    /// `None` when the file is missing, malformed or has no usable edges.
    pub fn load(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let data: Value = serde_json::from_str(&text).ok()?;
        let features = data.get("features")?.as_array()?;

        let mut nodes: HashMap<(i64, i64), usize> = HashMap::new();
        let mut lat: Vec<f64> = Vec::new();
        let mut lon: Vec<f64> = Vec::new();
        let mut eu: Vec<usize> = Vec::new();
        let mut ev: Vec<usize> = Vec::new();
        let mut lengths: Vec<f64> = Vec::new();

        let mut node = |lat_v: f64, lon_v: f64| -> usize {
            let key = (quantize(lat_v), quantize(lon_v));
            if let Some(&idx) = nodes.get(&key) {
                return idx;
            }
            let idx = lat.len();
            nodes.insert(key, idx);
            lat.push(lat_v);
            lon.push(lon_v);
            idx
        };

        for feature in features {
            let highway = feature
                .get("properties")
                .and_then(|p| p.get("highway"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if NON_FOOT_HIGHWAYS.contains(&highway) {
                continue;
            }
            let coords = feature
                .get("geometry")
                .and_then(|g| g.get("coordinates"))
                .and_then(Value::as_array);
            let Some(coords) = coords else { continue };
            for pair in coords.windows(2) {
                let (Some(a), Some(b)) = (pair[0].as_array(), pair[1].as_array()) else {
                    continue;
                };
                let (Some(lon_a), Some(lat_a)) = (
                    a.first().and_then(Value::as_f64),
                    a.get(1).and_then(Value::as_f64),
                ) else {
                    continue;
                };
                let (Some(lon_b), Some(lat_b)) = (
                    b.first().and_then(Value::as_f64),
                    b.get(1).and_then(Value::as_f64),
                ) else {
                    continue;
                };
                let a_idx = node(lat_a, lon_a);
                let b_idx = node(lat_b, lon_b);
                if a_idx == b_idx {
                    continue;
                }
                let metres = haversine_m(lat_a, lon_a, lat_b, lon_b);
                eu.push(a_idx);
                ev.push(b_idx);
                eu.push(b_idx);
                ev.push(a_idx);
                lengths.push(metres);
                lengths.push(metres);
            }
        }
        if eu.is_empty() {
            return None;
        }

        let lat_min = lat.iter().copied().fold(f64::INFINITY, f64::min);
        let lat_max = lat.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lon_min = lon.iter().copied().fold(f64::INFINITY, f64::min);
        let lon_max = lon.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let n_lat = ((lat_max - lat_min) / GRID_CELL_DEG).floor() as usize + 1;
        let n_lon = ((lon_max - lon_min) / GRID_CELL_DEG).floor() as usize + 1;

        // Stable argsort by source node, exactly like `np.argsort(eu, kind="stable")`.
        let mut order: Vec<usize> = (0..eu.len()).collect();
        order.sort_by_key(|&idx| eu[idx]);
        let mut degree = vec![0usize; lat.len() + 1];
        for &eid in &order {
            degree[eu[eid]] += 1;
        }
        let mut csr_off = vec![0usize; lat.len() + 1];
        for i in 0..lat.len() {
            csr_off[i + 1] = csr_off[i] + degree[i];
        }

        // All nodes have degree > 0 here; the stable cell sort preserves Python's
        // node order within a cell.
        let mut cell_nodes: Vec<(usize, usize)> = (0..lat.len())
            .map(|n| {
                let i = (((lat[n] - lat_min) / GRID_CELL_DEG) as i64).clamp(0, n_lat as i64 - 1);
                let j = (((lon[n] - lon_min) / GRID_CELL_DEG) as i64).clamp(0, n_lon as i64 - 1);
                ((i as usize) * n_lon + (j as usize), n)
            })
            .collect();
        cell_nodes.sort_by_key(|&(flat, _)| flat);
        let mut counts = vec![0usize; n_lat * n_lon];
        for &(flat, _) in &cell_nodes {
            counts[flat] += 1;
        }
        let mut grid_off = vec![0usize; counts.len() + 1];
        for i in 0..counts.len() {
            grid_off[i + 1] = grid_off[i] + counts[i];
        }
        let grid_nodes = cell_nodes.into_iter().map(|(_, n)| n).collect();

        Some(Self {
            lat,
            lon,
            eu,
            ev,
            len: lengths,
            csr_off,
            csr_edge: order,
            grid: Grid {
                cell: GRID_CELL_DEG,
                lat0: lat_min,
                lon0: lon_min,
                n_lat,
                n_lon,
                off: grid_off,
                nodes: grid_nodes,
            },
            cache: Mutex::new(HashMap::new()),
        })
    }

    fn snap_candidates(&self, lat: f64, lon: f64, max_m: f64, want: usize) -> Vec<(usize, f64)> {
        let grid = &self.grid;
        let ci = (((lat - grid.lat0) / grid.cell) as i64).clamp(0, grid.n_lat as i64 - 1) as usize;
        let cj = (((lon - grid.lon0) / grid.cell) as i64).clamp(0, grid.n_lon as i64 - 1) as usize;
        let max_ring = (max_m / M_PER_DEG / grid.cell) as i32 + 1;
        let mut seen: Vec<(usize, f64)> = Vec::new();

        for ring in 0..=max_ring {
            if let Some((_, best)) = seen.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
                if ring as f64 * grid.cell * M_PER_DEG > *best {
                    break;
                }
            }
            let mut candidates = BTreeSet::new();
            for di in -ring..=ring {
                for dj in -ring..=ring {
                    if ring > 0 && di.abs().max(dj.abs()) != ring {
                        continue;
                    }
                    let i = ci as i32 + di;
                    let j = cj as i32 + dj;
                    if i < 0 || j < 0 || i as usize >= grid.n_lat || j as usize >= grid.n_lon {
                        continue;
                    }
                    let flat = (i as usize) * grid.n_lon + (j as usize);
                    candidates.extend(&grid.nodes[grid.off[flat]..grid.off[flat + 1]]);
                }
            }
            for node in candidates {
                let dist = haversine_m(lat, lon, self.lat[node], self.lon[node]);
                if dist > max_m {
                    continue;
                }
                match seen.iter_mut().find(|(n, _)| *n == node) {
                    Some((_, existing)) => {
                        if dist < *existing {
                            *existing = dist;
                        }
                    }
                    None => seen.push((node, dist)),
                }
            }
        }
        seen.sort_by(|a, b| a.1.total_cmp(&b.1));
        seen.truncate(want);
        seen
    }

    fn astar(&self, src: usize, dst: usize, max_expand: usize) -> Option<(Vec<usize>, f64)> {
        let dst_lat = self.lat[dst];
        let dst_lon = self.lon[dst];
        let lon_scale = M_PER_DEG * dst_lat.to_radians().cos().max(1e-6);
        let to_dst = |node: usize| -> f64 {
            let dx = (self.lat[node] - dst_lat) * M_PER_DEG;
            let dy = (self.lon[node] - dst_lon) * lon_scale;
            dx.hypot(dy)
        };

        let max_speed = self
            .csr_edge
            .iter()
            .map(|_| WALK_SPEED_MPS)
            .fold(1.0f64, f64::max)
            .max(0.1);
        let min_speed = self
            .csr_edge
            .iter()
            .map(|_| WALK_SPEED_MPS)
            .fold(f64::INFINITY, f64::min)
            .max(0.1);
        let cost_cap = to_dst(src) / min_speed * UNREACHABLE_COST_FACTOR;

        let n = self.lat.len();
        let mut g_score = vec![f64::INFINITY; n];
        let mut came_edge = vec![-1isize; n];
        let mut closed = vec![false; n];
        let mut heap = BinaryHeap::new();
        g_score[src] = 0.0;
        heap.push(Reverse(QueueItem { f: 0.0, node: src }));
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
                while came_edge[cur] >= 0 {
                    let eid = came_edge[cur] as usize;
                    edges.push(eid);
                    cur = self.eu[eid];
                }
                edges.reverse();
                return Some((edges, g_score[dst]));
            }
            expanded += 1;
            if expanded > max_expand || item.f > cost_cap {
                return None;
            }
            let gcur = g_score[node];
            for pos in self.csr_off[node]..self.csr_off[node + 1] {
                let eid = self.csr_edge[pos];
                let next = self.ev[eid];
                if closed[next] || WALK_SPEED_MPS <= 0.0 {
                    continue;
                }
                let cost = gcur + self.len[eid] / WALK_SPEED_MPS;
                if cost < g_score[next] {
                    g_score[next] = cost;
                    came_edge[next] = eid as isize;
                    heap.push(Reverse(QueueItem {
                        f: cost + to_dst(next) / max_speed,
                        node: next,
                    }));
                }
            }
        }
        None
    }

    /// Real overlay path between two arbitrary points, or `None` when no node
    /// is within the snap radius or the snapped nodes are not connected.
    /// Routes are deterministic for an immutable graph, so repeated walk legs
    /// are memoised; the cache is bounded and never returns fabricated data.
    pub fn route(&self, a: (f64, f64), b: (f64, f64)) -> Option<OverlayRoute> {
        let key = (a.0.to_bits(), a.1.to_bits(), b.0.to_bits(), b.1.to_bits());
        if let Some(hit) = self.cache.lock().unwrap().get(&key).cloned() {
            return hit;
        }
        let result = self.route_uncached(a, b);
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= ROUTE_CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(key, result.clone());
        result
    }

    fn route_uncached(&self, a: (f64, f64), b: (f64, f64)) -> Option<OverlayRoute> {
        let sa = self
            .snap_candidates(a.0, a.1, MAX_SNAP_M, 1)
            .into_iter()
            .next()?;
        let sb = self
            .snap_candidates(b.0, b.1, MAX_SNAP_M, 1)
            .into_iter()
            .next()?;
        let (mut src, mut snap_a) = sa;
        let (mut dst, mut snap_b) = sb;

        let found = if src == dst {
            let straight = haversine_m(a.0, a.1, b.0, b.1);
            return Some(OverlayRoute {
                geometry: vec![[a.0, a.1], [b.0, b.1]],
                distance_m: straight,
                duration_s: straight / WALK_SPEED_MPS.max(0.1),
                snapped_from: [self.lat[src], self.lon[src]],
                snapped_to: [self.lat[dst], self.lon[dst]],
                snap_from_m: snap_a,
                snap_to_m: snap_b,
            });
        } else {
            self.astar(src, dst, 12_000_000)
        };

        let (edge_path, seconds) = match found {
            Some(found) => found,
            None => {
                let ca = self.snap_candidates(a.0, a.1, MAX_SNAP_M, SNAP_CANDIDATES);
                let cb = self.snap_candidates(b.0, b.1, MAX_SNAP_M, SNAP_CANDIDATES);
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
                        if let Some(got) = self.astar(node_a, *node_b, 12_000_000) {
                            found = Some((got.0, got.1, node_a, *node_b, dist_a, *dist_b));
                            break 'outer;
                        }
                    }
                }
                let (edges, secs, node_a, node_b, dist_a, dist_b) = found?;
                src = node_a;
                dst = node_b;
                snap_a = dist_a;
                snap_b = dist_b;
                (edges, secs)
            }
        };

        let mut points = vec![[a.0, a.1]];
        for eid in edge_path {
            let next = self.ev[eid];
            points.push([self.lat[next], self.lon[next]]);
        }
        points.push([b.0, b.1]);
        Some(OverlayRoute {
            geometry: simplify(&points, SIMPLIFY_TOL_M),
            distance_m: polyline_length(&points),
            duration_s: seconds,
            snapped_from: [self.lat[src], self.lon[src]],
            snapped_to: [self.lat[dst], self.lon[dst]],
            snap_from_m: snap_a,
            snap_to_m: snap_b,
        })
    }
}

/// A* queue item: Python's `(f, node)` tuples break ties on the node id.
#[derive(Debug, Clone, Copy, PartialEq)]
struct QueueItem {
    f: f64,
    node: usize,
}

impl Eq for QueueItem {}

impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> Ordering {
        self.f
            .total_cmp(&other.f)
            .then_with(|| self.node.cmp(&other.node))
    }
}

impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Douglas-Peucker with perpendicular distance in metres, ported verbatim from
/// Python `road_graph._simplify`.
fn simplify(points: &[[f64; 2]], tol_m: f64) -> Vec<[f64; 2]> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let (lat0, lon0) = (points[0][0], points[0][1]);
    let scale = M_PER_DEG;
    let cos_lat = lat0.to_radians().cos();
    let xy: Vec<(f64, f64)> = points
        .iter()
        .map(|p| ((p[1] - lon0) * scale * cos_lat, (p[0] - lat0) * scale))
        .collect();
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let (ax, ay) = xy[i];
        let (bx, by) = xy[j];
        let dx = bx - ax;
        let dy = by - ay;
        let seg_len = dx.hypot(dy);
        let mut best_k = None;
        let mut best_d = -1.0;
        for (k, &(kx, ky)) in xy.iter().enumerate().take(j).skip(i + 1) {
            let dist = if seg_len == 0.0 {
                (kx - ax).hypot(ky - ay)
            } else {
                (dy * kx - dx * ky + bx * ay - by * ax).abs() / seg_len
            };
            if dist > best_d {
                best_k = Some(k);
                best_d = dist;
            }
        }
        if best_d > tol_m {
            let k = best_k.expect("a point between i and j");
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(point, kept)| kept.then_some(*point))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6
    }

    fn close_points(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(p, q)| close(p[0], q[0]) && close(p[1], q[1]))
    }

    #[test]
    fn overlay_foot_matches_python_fixture() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let overlay = manifest.join("../../../data/map_roads.geojson");
        let fixture: Value = serde_json::from_str(
            &std::fs::read_to_string(manifest.join("../fixtures/overlay_foot.json")).unwrap(),
        )
        .unwrap();
        let graph = OverlayFootGraph::load(&overlay).expect("overlay graph");
        let cases = fixture["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let a = case["a"].as_array().unwrap();
            let b = case["b"].as_array().unwrap();
            let a = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap());
            let b = (b[0].as_f64().unwrap(), b[1].as_f64().unwrap());
            let actual = graph.route(a, b);
            let expected = &case["route"];
            if expected.is_null() {
                assert!(
                    actual.is_none(),
                    "{} should have no overlay route",
                    case["id"]
                );
                continue;
            }
            let actual = actual.unwrap_or_else(|| panic!("{} has no overlay route", case["id"]));
            let geom: Vec<[f64; 2]> = expected["geometry"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
                .collect();
            assert!(
                close_points(&actual.geometry, &geom),
                "{} geometry: {:.9?} != {:.9?}",
                case["id"],
                actual.geometry,
                geom
            );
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

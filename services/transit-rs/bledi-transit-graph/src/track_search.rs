//! Shared snapping and A* over an OSM-style CSR graph of roads or tracks.
//!
//! Port of Python `adapters/graphs/search.py` plus the Douglas-Peucker
//! simplification in `road_graph.py`, used by both the main-road pedestrian
//! overlay and the rail graph. Node coordinates, directed edges and one
//! profile's usable edges are flat arrays; snapping uses a counting-sort grid.

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

use bledi_transit_domain::geo::haversine_m;

pub const M_PER_DEG: f64 = 111_320.0;
pub const GRID_CELL_DEG: f64 = 0.02;
/// How far past the straight-line travel time a search may go before the pair
/// is declared unreachable (Python `UNREACHABLE_COST_FACTOR`).
pub const UNREACHABLE_COST_FACTOR: f64 = 25.0;

#[derive(Debug, Clone)]
pub struct Grid {
    cell: f64,
    lat0: f64,
    lon0: f64,
    n_lat: usize,
    n_lon: usize,
    /// `off[c]..off[c+1]` indexes `nodes` for flattened cell `c`.
    off: Vec<usize>,
    nodes: Vec<usize>,
}

impl Grid {
    /// Index the nodes that can start a move in one profile. Python uses a
    /// counting sort by cell, preserving node order within each cell.
    pub fn build(lat: &[f64], lon: &[f64], active: impl Iterator<Item = usize>) -> Self {
        let lat_min = lat.iter().copied().fold(f64::INFINITY, f64::min);
        let lat_max = lat.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lon_min = lon.iter().copied().fold(f64::INFINITY, f64::min);
        let lon_max = lon.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let n_lat = ((lat_max - lat_min) / GRID_CELL_DEG).floor() as usize + 1;
        let n_lon = ((lon_max - lon_min) / GRID_CELL_DEG).floor() as usize + 1;
        let mut cell_nodes: Vec<(usize, usize)> = active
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
        let mut off = vec![0usize; counts.len() + 1];
        for i in 0..counts.len() {
            off[i + 1] = off[i] + counts[i];
        }
        let nodes = cell_nodes.into_iter().map(|(_, n)| n).collect();
        Self {
            cell: GRID_CELL_DEG,
            lat0: lat_min,
            lon0: lon_min,
            n_lat,
            n_lon,
            off,
            nodes,
        }
    }

    /// Up to `want` usable nodes within `max_m`, nearest first, with distance.
    pub fn snap(
        &self,
        lat: f64,
        lon: f64,
        max_m: f64,
        want: usize,
        node_lat: &[f64],
        node_lon: &[f64],
    ) -> Vec<(usize, f64)> {
        let ci = (((lat - self.lat0) / self.cell) as i64).clamp(0, self.n_lat as i64 - 1) as usize;
        let cj = (((lon - self.lon0) / self.cell) as i64).clamp(0, self.n_lon as i64 - 1) as usize;
        let max_ring = (max_m / M_PER_DEG / self.cell) as i32 + 1;
        let mut seen: Vec<(usize, f64)> = Vec::new();

        for ring in 0..=max_ring {
            if let Some((_, best)) = seen.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
                if ring as f64 * self.cell * M_PER_DEG > *best {
                    break;
                }
            }
            let mut candidates: Vec<usize> = Vec::new();
            for di in -ring..=ring {
                for dj in -ring..=ring {
                    if ring > 0 && di.abs().max(dj.abs()) != ring {
                        continue;
                    }
                    let i = ci as i32 + di;
                    let j = cj as i32 + dj;
                    if i < 0 || j < 0 || i as usize >= self.n_lat || j as usize >= self.n_lon {
                        continue;
                    }
                    let flat = (i as usize) * self.n_lon + (j as usize);
                    candidates.extend_from_slice(&self.nodes[self.off[flat]..self.off[flat + 1]]);
                }
            }
            for node in candidates {
                let dist = haversine_m(lat, lon, node_lat[node], node_lon[node]);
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
}

/// Directed edges with one routed profile and a snapping grid.
#[derive(Debug)]
pub struct TrackGraph {
    pub lat: Vec<f64>,
    pub lon: Vec<f64>,
    pub eu: Vec<usize>,
    pub ev: Vec<usize>,
    pub len: Vec<f64>,
    /// Speed in m/s per directed edge, stored as float32 like Python's arrays.
    pub speed: Vec<f32>,
    csr_off: Vec<usize>,
    csr_edge: Vec<usize>,
    grid: Grid,
}

impl TrackGraph {
    /// Index one profile over the usable edges. Python indexes with a stable
    /// `argsort(eu)` shared by every profile.
    pub fn new(
        lat: Vec<f64>,
        lon: Vec<f64>,
        eu: Vec<usize>,
        ev: Vec<usize>,
        len: Vec<f64>,
        speed: Vec<f32>,
    ) -> Self {
        assert_eq!(eu.len(), ev.len());
        assert_eq!(eu.len(), len.len());
        assert_eq!(eu.len(), speed.len());
        let mut order: Vec<usize> = (0..eu.len()).collect();
        order.sort_by_key(|&idx| eu[idx]);
        // Python indexes only edges usable by the profile (`espec > 0` for rail,
        // every edge for the foot overlay).
        order.retain(|&eid| speed[eid] > 0.0);
        let mut degree = vec![0usize; lat.len()];
        for &eid in &order {
            degree[eu[eid]] += 1;
        }
        let mut csr_off = vec![0usize; lat.len() + 1];
        for i in 0..lat.len() {
            csr_off[i + 1] = csr_off[i] + degree[i];
        }

        let lat_min = lat.iter().copied().fold(f64::INFINITY, f64::min);
        let lat_max = lat.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lon_min = lon.iter().copied().fold(f64::INFINITY, f64::min);
        let lon_max = lon.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let n_lat = ((lat_max - lat_min) / GRID_CELL_DEG).floor() as usize + 1;
        let n_lon = ((lon_max - lon_min) / GRID_CELL_DEG).floor() as usize + 1;
        let mut cell_nodes: Vec<(usize, usize)> = (0..lat.len())
            .filter(|&n| degree[n] > 0)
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

        Self {
            lat,
            lon,
            eu,
            ev,
            len,
            speed,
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
        }
    }

    /// Up to `want` usable nodes within `max_m`, nearest first, with distance.
    pub fn snap_candidates(
        &self,
        lat: f64,
        lon: f64,
        max_m: f64,
        want: usize,
    ) -> Vec<(usize, f64)> {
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
            let mut candidates: Vec<usize> = Vec::new();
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
                    candidates.extend_from_slice(&grid.nodes[grid.off[flat]..grid.off[flat + 1]]);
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

    /// A* on travel time. Returns `(edge ids along the path, seconds)`.
    pub fn astar(&self, src: usize, dst: usize, max_expand: usize) -> Option<(Vec<usize>, f64)> {
        let dst_lat = self.lat[dst];
        let dst_lon = self.lon[dst];
        let lon_scale = M_PER_DEG * dst_lat.to_radians().cos().max(1e-6);
        let to_dst = |node: usize| -> f64 {
            let dx = (self.lat[node] - dst_lat) * M_PER_DEG;
            let dy = (self.lon[node] - dst_lon) * lon_scale;
            dx.hypot(dy)
        };

        let mut max_speed: f64 = 1.0;
        let mut min_speed: f64 = f64::INFINITY;
        for &eid in &self.csr_edge {
            let s = self.speed[eid] as f64;
            if s > max_speed {
                max_speed = s;
            }
            if s < min_speed {
                min_speed = s;
            }
        }
        let max_speed = max_speed.max(0.1);
        let min_speed = if min_speed.is_finite() {
            min_speed.max(0.1)
        } else {
            0.1
        };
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
                if closed[next] {
                    continue;
                }
                let speed = self.speed[eid] as f64;
                if speed <= 0.0 {
                    continue;
                }
                let cost = gcur + self.len[eid] / speed;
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
pub fn simplify(points: &[[f64; 2]], tol_m: f64) -> Vec<[f64; 2]> {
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

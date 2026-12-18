//! Dijkstra over the transit graph, ported from Python `Router.route`.
//!
//! Dense state ids: `state = station * K + slot`, where slot 0 = "no line"
//! and slots 1..K index the lines serving that station. The heap key is the
//! explicit tie-break `(cost, station_id, line_id)` — Python pushes
//! `(cost, station_id, line_str)`; here station ids are mapped to a
//! lexicographic rank and line ids to dense u32 slots (sorted by id) so the
//! ordering matches Python's string tuple.
//!
//! Early termination: `if cost >= best_cost: break`, exactly as Python.
//! When an end station is settled the access path is completed by the
//! end-walk (taxi-speed past `MAX_END_WALK_METERS`) and the result only
//! replaces the incumbent when that total is strictly cheaper.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use bledi_transit_domain::geo::haversine_m;
use bledi_transit_domain::tunables::{MAX_END_WALK_METERS, TAXI_SPEED_MS, WALK_SPEED_MS};
use bledi_transit_graph::{Graph, WALK_EDGE};

/// Candidate result from the core search: path of station indices and the
/// line used to arrive at each (None = walk/boarding state).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResult {
    pub cost_s: f64,
    pub stations: Vec<usize>,
    pub lines: Vec<Option<usize>>,
    pub end_station: usize,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    cost: f64,
    station: u32,
    slot: u32,
    rank: u32,
}

impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        self.cost.total_cmp(&o.cost) == Ordering::Equal
            && self.station == o.station
            && self.slot == o.slot
    }
}
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        // BinaryHeap is a max-heap; reverse so the smallest (cost, station
        // id, line id) pops first. `rank` preserves Python's station-id
        // string order; `slot` preserves line-id string order.
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.rank.cmp(&self.rank))
            .then_with(|| o.slot.cmp(&self.slot))
    }
}

const NO_PREV: u32 = u32::MAX;

/// Dijkstra scratch arrays reused by every search on one Rayon worker.
/// Only states touched by the current search are written, and reset at the end
/// of the search, so a buffer stays proportional to its dense arrays (12 bytes
/// per state plus a one-bit settled map) without a per-search clear.
struct Buffers {
    dist: Vec<f64>,
    prev: Vec<u32>,
    settled: Vec<u64>,
    touched: Vec<u32>,
    settled_nodes: Vec<u32>,
}

impl Buffers {
    fn new(states: usize) -> Self {
        Self {
            dist: vec![f64::INFINITY; states],
            prev: vec![NO_PREV; states],
            settled: vec![0; states.div_ceil(64)],
            touched: Vec::new(),
            settled_nodes: Vec::new(),
        }
    }

    #[inline]
    fn is_settled(&self, state: usize) -> bool {
        self.settled[state >> 6] & (1u64 << (state & 63)) != 0
    }

    #[inline]
    fn mark_settled(&mut self, state: usize) {
        self.settled[state >> 6] |= 1u64 << (state & 63);
        self.settled_nodes.push(state as u32);
    }

    fn reset(&mut self) {
        for &state in &self.touched {
            let state = state as usize;
            self.dist[state] = f64::INFINITY;
            self.prev[state] = NO_PREV;
        }
        self.touched.clear();
        for &state in &self.settled_nodes {
            let state = state as usize;
            self.settled[state >> 6] &= !(1u64 << (state & 63));
        }
        self.settled_nodes.clear();
    }
}

/// Bounded pool of Dijkstra scratch buffers. Buffers are allocated lazily on
/// demand up to the configured cap, so an idle server pays nothing and a busy
/// one never exceeds a fixed number of dense state arrays.
struct PoolState {
    idle: Vec<Arc<Mutex<Buffers>>>,
    created: usize,
}

struct BufferPool {
    states: usize,
    max: usize,
    state: Mutex<PoolState>,
    available: Condvar,
}

impl BufferPool {
    fn new(states: usize) -> Self {
        let max = std::env::var("BLEDI_ROUTE_BUFFERS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(3)
            .max(1);
        Self {
            states,
            max,
            state: Mutex::new(PoolState {
                idle: Vec::new(),
                created: 0,
            }),
            available: Condvar::new(),
        }
    }

    fn acquire(&self) -> BufferHandle<'_> {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(inner) = state.idle.pop() {
                return BufferHandle { inner, pool: self };
            }
            if state.created < self.max {
                state.created += 1;
                drop(state);
                let inner = Arc::new(Mutex::new(Buffers::new(self.states)));
                return BufferHandle { inner, pool: self };
            }
            state = self.available.wait(state).unwrap();
        }
    }
}

struct BufferHandle<'a> {
    inner: Arc<Mutex<Buffers>>,
    pool: &'a BufferPool,
}

impl Drop for BufferHandle<'_> {
    fn drop(&mut self) {
        self.pool
            .state
            .lock()
            .unwrap()
            .idle
            .push(self.inner.clone());
        self.pool.available.notify_one();
    }
}

static BUFFER_POOL: OnceLock<BufferPool> = OnceLock::new();

pub struct Search<'a> {
    pub graph: &'a Graph,
    /// Line ids sorted lexicographically: slot k maps to this vector's index k-1.
    pub line_ids: Vec<String>,
    /// station -> sorted line slots serving it.
    pub slots: Vec<Vec<u32>>,
    /// station index -> lexicographic rank of its id string.
    station_rank: Vec<u32>,
}

impl<'a> Search<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        let mut line_ids: Vec<String> = graph.lines.iter().map(|l| l.id.clone()).collect();
        line_ids.sort();

        let mut slots = vec![Vec::new(); graph.stations.len()];
        let mut by_id: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for (i, line) in graph.lines.iter().enumerate() {
            by_id.insert(line.id.as_str(), i);
        }
        for (rank, id) in line_ids.iter().enumerate() {
            if let Some(&li) = by_id.get(id.as_str()) {
                for sid in &graph.lines[li].stops {
                    slots[*sid].push((rank + 1) as u32);
                }
            }
        }
        for s in &mut slots {
            s.sort();
        }

        let mut order: Vec<usize> = (0..graph.stations.len()).collect();
        order.sort_by(|&a, &b| graph.stations[a].id.cmp(&graph.stations[b].id));
        let mut station_rank = vec![0u32; graph.stations.len()];
        for (rank, &index) in order.iter().enumerate() {
            station_rank[index] = rank as u32;
        }

        Self {
            graph,
            line_ids,
            slots,
            station_rank,
        }
    }

    fn state(&self, station: usize, line_slot: u32) -> usize {
        let k = self.line_ids.len() + 1;
        station * k + line_slot as usize
    }

    /// Stations within `cap` metres, nearest first. Matches Python's
    /// `_nearest_stations`: insertion order breaks distance ties, and a
    /// station missing either coordinate is skipped.
    pub fn nearest_stations(&self, lat: f64, lon: f64, cap: f64) -> Vec<(usize, f64)> {
        let mut out: Vec<(usize, f64)> = Vec::new();
        for (i, s) in self.graph.stations.iter().enumerate() {
            if s.lat == 0.0 || s.lon == 0.0 {
                continue;
            }
            let d = haversine_m(lat, lon, s.lat, s.lon);
            if d <= cap {
                out.push((i, d));
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    /// One multi-source Dijkstra from all start candidates (each with its
    /// access-walk cost) to any end candidate, with Python's exact relaxation,
    /// end-walk completion and early termination.
    ///
    /// `end_point` is `Some((lat, lon))` for a real destination: the incumbent
    /// is then the station cost plus the end walk. `None` reproduces the plain
    /// station-to-station search used by the planner fixtures.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        starts: &[(usize, f64)],
        ends: &HashSet<usize>,
        allowed_raw_modes: Option<&HashSet<String>>,
        transfer_penalty_s: f64,
        best_cost_bound: f64,
        end_point: Option<(f64, f64)>,
        require_ride: bool,
    ) -> Option<SearchResult> {
        let k = self.line_ids.len() + 1;
        let n_states = self.graph.stations.len() * k;
        let pool = BUFFER_POOL.get_or_init(|| BufferPool::new(n_states));
        let handle = pool.acquire();
        let mut buf = handle.inner.lock().unwrap();

        let result = (|| -> Option<SearchResult> {
            let mut heap = BinaryHeap::new();
            for &(sid, walk_s) in starts {
                let st = self.state(sid, 0);
                if buf.dist[st] == f64::INFINITY {
                    buf.touched.push(st as u32);
                }
                buf.dist[st] = walk_s;
                buf.prev[st] = NO_PREV;
                heap.push(Item {
                    cost: walk_s,
                    station: sid as u32,
                    slot: 0,
                    rank: self.station_rank[sid],
                });
            }

            let mut best_cost = best_cost_bound;
            let mut best_state: Option<usize> = None;
            while let Some(item) = heap.pop() {
                if item.cost >= best_cost {
                    break; // Python's early termination
                }
                let st = self.state(item.station as usize, item.slot);
                if buf.is_settled(st) {
                    continue;
                }
                buf.mark_settled(st);

                if ends.contains(&(item.station as usize)) {
                    let end_walk_s = end_point
                        .map(|(end_lat, end_lon)| {
                            let station = &self.graph.stations[item.station as usize];
                            let end_walk_m =
                                haversine_m(station.lat, station.lon, end_lat, end_lon);
                            if end_walk_m > MAX_END_WALK_METERS {
                                end_walk_m / TAXI_SPEED_MS
                            } else {
                                end_walk_m / WALK_SPEED_MS
                            }
                        })
                        .unwrap_or(0.0);
                    let total_s = item.cost + end_walk_s;
                    if total_s < best_cost {
                        let (_, lines) = self.reconstruct(&buf.prev, st, k);
                        let has_ride = lines.iter().skip(1).any(|line| line.is_some());
                        if !require_ride || has_ride {
                            best_cost = total_s;
                            best_state = Some(st);
                        }
                    }
                }

                for edge in self.graph.adjacency(item.station as usize) {
                    if let Some(allowed) = allowed_raw_modes {
                        if edge.mode != "walk" && !allowed.contains(&edge.mode) {
                            continue;
                        }
                    }
                    let is_walk = edge.line == WALK_EDGE || edge.mode == "walk";
                    let arrived_slot = if is_walk {
                        0u32
                    } else {
                        self.slot_for_line(&edge.line)
                    };
                    let cur_line = if item.slot == 0 {
                        None
                    } else {
                        Some(self.line_ids[item.slot as usize - 1].as_str())
                    };
                    let mut segment = edge.time_s;
                    if !is_walk {
                        if cur_line != Some(edge.line.as_str()) {
                            segment += edge.wait_s;
                        }
                        if cur_line.is_some() && cur_line != Some(edge.line.as_str()) {
                            segment += transfer_penalty_s;
                        }
                    }
                    let new_cost = item.cost + segment;
                    let ns = self.state(edge.to, arrived_slot);
                    let fresh = buf.dist[ns] == f64::INFINITY;
                    if new_cost < buf.dist[ns] || fresh {
                        if fresh {
                            buf.touched.push(ns as u32);
                        }
                        buf.dist[ns] = new_cost;
                        buf.prev[ns] = st as u32;
                        heap.push(Item {
                            cost: new_cost,
                            station: edge.to as u32,
                            slot: arrived_slot,
                            rank: self.station_rank[edge.to],
                        });
                    }
                }
            }
            let final_state = best_state?;
            let (stations, lines) = self.reconstruct(&buf.prev, final_state, k);
            let end_station = *stations.last()?;
            Some(SearchResult {
                cost_s: best_cost,
                stations,
                lines,
                end_station,
            })
        })();
        buf.reset();
        result
    }

    /// Station-to-station search (planner fixtures): no end walk, any path.
    pub fn dijkstra(
        &self,
        starts: &[(usize, f64)],
        ends: &[usize],
        allowed_raw_modes: Option<&HashSet<String>>,
        transfer_penalty_s: f64,
        best_cost_bound: f64,
    ) -> Option<SearchResult> {
        let end_set: HashSet<usize> = ends.iter().copied().collect();
        self.run(
            starts,
            &end_set,
            allowed_raw_modes,
            transfer_penalty_s,
            best_cost_bound,
            None,
            false,
        )
    }

    /// Search to a geographic destination: end candidates are completed with
    /// the walk/taxi-hop to the point, as Python `Router.route` does.
    #[allow(clippy::too_many_arguments)]
    pub fn dijkstra_to_point(
        &self,
        starts: &[(usize, f64)],
        ends: &[usize],
        allowed_raw_modes: Option<&HashSet<String>>,
        transfer_penalty_s: f64,
        best_cost_bound: f64,
        end_lat: f64,
        end_lon: f64,
        require_ride: bool,
    ) -> Option<SearchResult> {
        let end_set: HashSet<usize> = ends.iter().copied().collect();
        self.run(
            starts,
            &end_set,
            allowed_raw_modes,
            transfer_penalty_s,
            best_cost_bound,
            Some((end_lat, end_lon)),
            require_ride,
        )
    }

    fn reconstruct(
        &self,
        prev: &[u32],
        final_state: usize,
        k: usize,
    ) -> (Vec<usize>, Vec<Option<usize>>) {
        // Guard cycles like Python _reconstruct.
        let mut stations = Vec::new();
        let mut lines = Vec::new();
        let mut node = final_state as u32;
        let mut seen = HashSet::new();
        while node != NO_PREV {
            let s = node as usize;
            if !seen.insert(s) {
                break;
            }
            let station = s / k;
            let slot = s % k;
            stations.push(station);
            lines.push(if slot == 0 { None } else { Some(slot - 1) });
            node = prev[s];
        }
        stations.reverse();
        lines.reverse();
        (stations, lines)
    }

    fn slot_for_line(&self, line: &str) -> u32 {
        match self.line_ids.binary_search_by(|x| x.as_str().cmp(line)) {
            Ok(i) => (i + 1) as u32,
            Err(_) => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_tie_break_is_cost_station_rank_slot() {
        let a = Item {
            cost: 1.0,
            station: 5,
            slot: 0,
            rank: 5,
        };
        let b = Item {
            cost: 1.0,
            station: 3,
            slot: 0,
            rank: 3,
        };
        let c = Item {
            cost: 1.0,
            station: 3,
            slot: 2,
            rank: 3,
        };
        // Smaller station rank pops first; equal station, smaller slot first.
        assert!(b > a); // max-heap: "greater" pops first
        assert!(b > c);
    }
}

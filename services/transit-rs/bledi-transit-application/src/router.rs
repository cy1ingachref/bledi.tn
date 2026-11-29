//! Dijkstra over the transit graph, ported from Python `Router.route`'s search.
//!
//! Dense state ids: `state = station * K + slot`, where slot 0 = "no line"
//! and slots 1..K index the lines serving that station. The heap key is the
//! explicit tie-break `(cost, station_id, line_id)` — Python pushes
//! `(cost, station_id, line_str)`; here line ids are translated to dense
//! u32 indices whose order matches Python's string order because we sort the
//! line ids lexicographically before assigning slots.
//!
//! Early termination: `if cost >= best_cost: break`, exactly as Python.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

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
        // BinaryHeap is a max-heap; reverse so the smallest (cost,station,slot)
        // pops first. Python's tuple order is cost, station id string, line id.
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.station.cmp(&self.station))
            .then_with(|| o.slot.cmp(&self.slot))
    }
}

pub struct Search<'a> {
    pub graph: &'a Graph,
    /// Line ids sorted lexicographically: slot k maps to this vector's index k-1.
    pub line_ids: Vec<String>,
    /// station -> sorted line slots serving it.
    pub slots: Vec<Vec<u32>>,
}

impl<'a> Search<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        let mut line_ids: Vec<String> = graph.lines.iter().map(|l| l.id.clone()).collect();
        line_ids.sort();
        let mut slots = vec![Vec::new(); graph.stations.len()];
        for (li, ln) in graph.lines.iter().enumerate() {
            for sid in &ln.stops {
                slots[*sid].push((li + 1) as u32);
            }
        }
        for s in &mut slots {
            s.sort();
        }
        Self {
            graph,
            line_ids,
            slots,
        }
    }

    fn state(&self, station: usize, line_slot: u32) -> usize {
        let k = self.line_ids.len() + 1;
        station * k + line_slot as usize
    }

    /// One multi-source Dijkstra from all start candidates (each with its
    /// access-walk cost) to any end candidate, with Python's exact relaxation
    /// and early termination.
    pub fn dijkstra(
        &self,
        starts: &[(usize, f64)], // (station, access walk seconds)
        ends: &[usize],
        allowed_raw_modes: Option<&std::collections::HashSet<String>>,
        transfer_penalty_s: f64,
        best_cost_bound: f64,
    ) -> Option<SearchResult> {
        let k = self.line_ids.len() + 1;
        let n_states = self.graph.stations.len() * k;
        let mut dist = vec![f64::INFINITY; n_states];
        let mut prev: Vec<Option<usize>> = vec![None; n_states];
        let mut heap = BinaryHeap::new();
        for &(sid, walk_s) in starts {
            let st = self.state(sid, 0);
            dist[st] = walk_s;
            prev[st] = None;
            heap.push(Item {
                cost: walk_s,
                station: sid as u32,
                slot: 0,
            });
        }
        let end_set: std::collections::HashSet<usize> = ends.iter().copied().collect();
        let mut best_cost = best_cost_bound;
        let mut best_state: Option<usize> = None;
        let mut visited = vec![false; n_states];
        while let Some(item) = heap.pop() {
            if item.cost >= best_cost {
                break;
            } // Python's early termination
            let st = self.state(item.station as usize, item.slot);
            if visited[st] {
                continue;
            }
            visited[st] = true;
            if end_set.contains(&(item.station as usize)) && item.cost < best_cost {
                best_cost = item.cost;
                best_state = Some(st);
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
                if new_cost < dist[ns] {
                    dist[ns] = new_cost;
                    prev[ns] = Some(st);
                    heap.push(Item {
                        cost: new_cost,
                        station: edge.to as u32,
                        slot: arrived_slot,
                    });
                }
            }
        }
        let final_state = best_state?;
        // Reconstruct, guarding cycles like Python _reconstruct.
        let mut stations = Vec::new();
        let mut lines = Vec::new();
        let mut node = Some(final_state);
        let mut seen = std::collections::HashSet::new();
        while let Some(s) = node {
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
        let end_station = *stations.last()?;
        Some(SearchResult {
            cost_s: best_cost,
            stations,
            lines,
            end_station,
        })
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
    fn heap_tie_break_is_cost_station_slot() {
        let a = Item {
            cost: 1.0,
            station: 5,
            slot: 0,
        };
        let b = Item {
            cost: 1.0,
            station: 3,
            slot: 0,
        };
        let c = Item {
            cost: 1.0,
            station: 3,
            slot: 2,
        };
        // Smaller station pops first; equal station, smaller slot first.
        assert!(b > a); // max-heap: "greater" pops first
        assert!(b > c);
    }
}

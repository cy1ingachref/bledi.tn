//! Transit graph: seed/data-profile loader, CSR adjacency, walk edges and
//! louage/taxi transfers. Ported from Python `application/routing/graph.py`.
//!
//! The `Loader` trait lets legacy/open seeds and the official-timetable
//! overlay be supplied without changing the graph builder. No fabricated data:
//! every station/line comes from a real JSON seed file.

use serde_json::Map;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use bledi_transit_domain::geo::{haversine_m, polyline_length};
use bledi_transit_domain::modes::canonical_mode;
use bledi_transit_domain::timetable::expected_wait;
use bledi_transit_domain::tunables::boarding_wait_cap_for_mode;
use bledi_transit_domain::tunables::{speed_kmh_for_distance, WALK_SPEED_MS};
use serde::Deserialize;

pub const WALK_EDGE: &str = "__walk__";
pub const LOUAGE_TAXI_EDGE: &str = "__louage_taxi_transfer__";
pub const LOUAGE_TAXI_TRANSFER_RADIUS_M: f64 = 500.0;
pub const LOUAGE_TAXI_SAME_LOCATION_M: f64 = 50.0;
pub const MAX_WALK_EDGE_M: f64 = 900.0;

#[derive(Debug, Clone, Deserialize)]
pub struct StationSeed {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub modes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LineSeed {
    pub id: String,
    #[serde(default = "default_bus")]
    pub mode: String,
    /// Python accepts `stations` or `stops`; the open profile seeds only
    /// `stops`, so it is folded into `stations` at load time.
    #[serde(default)]
    pub stations: Vec<String>,
    #[serde(default)]
    pub stops: Option<Vec<String>>,
    #[serde(default)]
    pub departures: Vec<String>,
    #[serde(default)]
    pub wait_s: Option<f64>,
    #[serde(default, rename = "estimated")]
    pub is_estimated: Option<bool>,
}
fn default_bus() -> String {
    "bus".into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct SeedFile {
    #[serde(default)]
    pub stations: Vec<StationSeed>,
    #[serde(default)]
    pub lines: Vec<LineSeed>,
}

/// Source of graph data. `legacy`/`open` read different seed files; an overlay
/// can replace per-line departures without ever rewriting a pinned seed.
pub trait Loader {
    fn load(&self) -> Result<(SeedFile, Vec<StationSeed>), String>;
}

pub struct JsonLoader {
    pub seed: std::path::PathBuf,
    pub louage_seed: Option<std::path::PathBuf>,
    pub overlay: Option<std::path::PathBuf>,
}

impl Loader for JsonLoader {
    fn load(&self) -> Result<(SeedFile, Vec<StationSeed>), String> {
        let text = std::fs::read_to_string(&self.seed).map_err(|e| e.to_string())?;
        let mut seed: SeedFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let louage = self
            .louage_seed
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("stations").cloned())
            .and_then(|v| v.as_array().cloned())
            .map(|arr| {
                arr.into_iter()
                    .filter_map(|mut s| {
                        let name = s
                            .get("name_fr")
                            .or_else(|| s.get("name_en"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        let loc = s.get("location").cloned();
                        if let Some(obj) = s.as_object_mut() {
                            if let Some(loc) = &loc {
                                if let Some(lat) = loc.get("lat") {
                                    obj.insert("lat".into(), lat.clone());
                                }
                                if let Some(lon) = loc.get("lon") {
                                    obj.insert("lon".into(), lon.clone());
                                }
                            }
                            if obj.get("name").is_none() {
                                if let Some(n) = name {
                                    obj.insert("name".into(), serde_json::Value::String(n));
                                }
                            }
                        }
                        serde_json::from_value::<StationSeed>(s).ok()
                    })
                    .collect()
            })
            .unwrap_or_default();
        for ln in &mut seed.lines {
            if ln.stations.is_empty() {
                if let Some(stops) = ln.stops.take() {
                    ln.stations = stops;
                }
            }
        }
        if let Some(path) = &self.overlay {
            // Overlay: { "lines": { "<id>": { "departures": [...], ... } } }
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let ov: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            if let Some(lines) = ov.get("lines").and_then(|v| v.as_object()) {
                for ln in &mut seed.lines {
                    if let Some(entry) = lines.get(&ln.id) {
                        if let Some(deps) = entry.get("departures").and_then(|v| v.as_array()) {
                            ln.departures = deps
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect();
                        }
                        ln.is_estimated = Some(false);
                    }
                }
            }
        }
        sanitize_seed(&mut seed);
        Ok((seed, louage))
    }
}

/// Python `SeedFileNetwork._sanitize`: drop audit stations with no coordinates
/// that no line references, and de-duplicate repeated stop ids inside a line.
fn sanitize_seed(seed: &mut SeedFile) {
    let referenced: HashSet<&str> = seed
        .lines
        .iter()
        .flat_map(|ln| ln.stations.iter().map(String::as_str))
        .filter(|id| !id.is_empty())
        .collect();
    seed.stations.retain(|s| {
        let has_coords = s.lat.unwrap_or(0.0) != 0.0 && s.lon.unwrap_or(0.0) != 0.0;
        has_coords || referenced.contains(s.id.as_str())
    });
    for ln in &mut seed.lines {
        let mut seen: HashSet<String> = HashSet::new();
        ln.stations
            .retain(|id| id.is_empty() || seen.insert(id.clone()));
    }
}

#[derive(Debug, Clone)]
pub struct Edge {
    pub to: usize,
    pub line: String,
    pub mode: String,
    pub wait_s: f64,
    pub distance_m: f64,
    pub time_s: f64,
    pub straight_m: f64,
    /// Cached track in travel order, empty when the pair has none. Mirrors
    /// Python `Edge.geometry`, which `/route/transit` draws.
    pub geometry: Vec<[f64; 2]>,
}

#[derive(Debug, Clone)]
pub struct Station {
    pub id: String,
    pub name: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub mode: String,
    pub modes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub id: String,
    pub raw_mode: String,
    pub canonical_mode: String,
    pub wait_s: f64,
    pub stops: Vec<usize>,
    pub estimated: bool,
}

/// CSR adjacency: `offsets[i]..offsets[i+1]` indexes `edges`.
pub struct Graph {
    pub stations: Vec<Station>,
    pub lines: Vec<Line>,
    pub id_to_index: HashMap<String, usize>,
    pub offsets: Vec<usize>,
    pub edges: Vec<Edge>,
    /// Cached route tracks keyed `min(a,b)|max(a,b)`, as Python
    /// `Network.segments`. Kept so `/route/transit` can draw cached geometry
    /// without reloading `route_geometry.json`.
    pub route_segments: Map<String, serde_json::Value>,
}

impl Graph {
    pub fn adjacency(&self, station: usize) -> &[Edge] {
        &self.edges[self.offsets[station]..self.offsets[station + 1]]
    }
    /// Cached polyline between two stops in travel order; empty when absent.
    /// Mirrors Python `Network.segment_geometry`.
    pub fn segment_geometry(&self, from_id: Option<&str>, to_id: Option<&str>) -> Vec<[f64; 2]> {
        let (Some(from_id), Some(to_id)) = (from_id, to_id) else {
            return Vec::new();
        };
        let key = if from_id <= to_id {
            format!("{from_id}|{to_id}")
        } else {
            format!("{to_id}|{from_id}")
        };
        let Some(entry) = self.route_segments.get(&key) else {
            return Vec::new();
        };
        let Some(geom) = entry.get("geometry").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let mut pts: Vec<[f64; 2]> = geom
            .iter()
            .filter_map(|p| {
                let arr = p.as_array()?;
                Some([arr.first()?.as_f64()?, arr.get(1)?.as_f64()?])
            })
            .collect();
        if from_id > to_id {
            pts.reverse();
        }
        pts
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn node_count(&self) -> usize {
        self.stations.len()
    }
}

pub mod catalog_data;
pub mod map_layer;
pub mod npz;
pub mod overlay_foot;
pub mod packed;
pub mod rail_graph;
pub mod road_graph;
pub mod track_search;

// Mirrors the Python line_edge signature.
#[allow(clippy::too_many_arguments)]
fn directed_edge(
    a_lat: f64,
    a_lon: f64,
    b_lat: f64,
    b_lon: f64,
    line: &str,
    mode: &str,
    wait_s: f64,
    segments: &Map<String, serde_json::Value>,
    a_id: &str,
    b_id: &str,
) -> Edge {
    let straight = haversine_m(a_lat, a_lon, b_lat, b_lon);
    let key = if a_id <= b_id {
        format!("{a_id}|{b_id}")
    } else {
        format!("{b_id}|{a_id}")
    };
    let mut real = straight;
    let mut geometry: Vec<[f64; 2]> = Vec::new();
    if let Some(entry) = segments.get(&key) {
        if let Some(geom) = entry.get("geometry").and_then(|v| v.as_array()) {
            let pts: Vec<[f64; 2]> = geom
                .iter()
                .filter_map(|p| {
                    let arr = p.as_array()?;
                    Some([arr.first()?.as_f64()?, arr.get(1)?.as_f64()?])
                })
                .collect();
            if pts.len() >= 2 {
                let oriented = if a_id > b_id {
                    let mut r = pts.clone();
                    r.reverse();
                    r
                } else {
                    pts
                };
                let cand = polyline_length(&oriented);
                if cand >= 0.95 * straight {
                    real = cand;
                    geometry = oriented;
                }
            }
        }
    }
    if real <= 0.0 {
        real = straight;
    }
    let speed = speed_kmh_for_distance(mode, real) / 3.6;
    Edge {
        to: 0,
        line: line.to_string(),
        mode: mode.to_string(),
        wait_s,
        distance_m: real,
        time_s: if speed > 0.0 { real / speed } else { 0.0 },
        straight_m: straight,
        geometry,
    }
}

fn load_segments(path: &Path) -> Map<String, serde_json::Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|v| v.get("segments").cloned().unwrap_or(v))
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Load the default legacy seed pair from `data_dir` and build the graph.
/// Convenience for the composition root; tests build via `JsonLoader`
/// directly when they need an overlay.
pub fn load_legacy(data_dir: &Path) -> Result<Graph, String> {
    let loader = JsonLoader {
        seed: data_dir.join("seed_all_tunisia_routes.tagged.json"),
        louage_seed: Some(data_dir.join("seed_routes_destination_tunis.json")),
        overlay: None,
    };
    let (seed, louage) = loader.load()?;
    build_graph(&seed, &louage, data_dir)
}

/// Load a seed profile from `data_dir`. `legacy` is the pinned tagged seed;
/// `open` is the OSM/ODbL rebuild. Any other profile is rejected rather than
/// silently falling back to legacy data.
pub fn load_for_profile(data_dir: &Path, profile: &str) -> Result<Graph, String> {
    match profile {
        "legacy" => load_legacy(data_dir),
        "open" => {
            let loader = JsonLoader {
                seed: data_dir.join("seed_open_source.json"),
                louage_seed: None,
                overlay: None,
            };
            let (seed, louage) = loader.load()?;
            build_graph(&seed, &louage, data_dir)
        }
        other => Err(format!(
            "unsupported DATA_PROFILE {other:?}; expected 'legacy' or 'open'"
        )),
    }
}

pub fn build_graph(
    seed: &SeedFile,
    louage: &[StationSeed],
    data_dir: &Path,
) -> Result<Graph, String> {
    let mut stations: Vec<Station> = Vec::new();
    let mut id_to_index = HashMap::new();
    for s in &seed.stations {
        let lat = s.lat.unwrap_or(0.0);
        let lon = s.lon.unwrap_or(0.0);
        let idx = stations.len();
        id_to_index.insert(s.id.clone(), idx);
        stations.push(Station {
            id: s.id.clone(),
            name: s.name.clone(),
            lat,
            lon,
            mode: s.mode.clone().unwrap_or_default(),
            modes: s.modes.clone(),
        });
    }

    let route_segments = load_segments(&data_dir.join("route_geometry.json"));
    let walk_segments = load_segments(&data_dir.join("walk_geometry.json"));

    let mut lines = Vec::new();
    let mut adjacency: Vec<Vec<Edge>> = vec![Vec::new(); stations.len()];
    let mut lines_by_station: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

    for (li, ln) in seed.lines.iter().enumerate() {
        let raw_mode = ln.mode.clone();
        let canonical = canonical_mode(&raw_mode).to_string();
        let wait = ln.wait_s.unwrap_or_else(|| {
            expected_wait(&ln.departures, &raw_mode).min(boarding_wait_cap_for_mode(&raw_mode))
        });
        let stops: Vec<usize> = ln
            .stations
            .iter()
            .filter_map(|s| id_to_index.get(s).copied())
            .collect();
        for s in &stops {
            lines_by_station.entry(*s).or_default().push(li);
        }
        lines.push(Line {
            id: ln.id.clone(),
            raw_mode,
            canonical_mode: canonical,
            wait_s: wait,
            stops: stops.clone(),
            estimated: ln.is_estimated.unwrap_or(true),
        });
        for pair in stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (sa, sb) = (&stations[a], &stations[b]);
            if sa.lat == 0.0 || sa.lon == 0.0 || sb.lat == 0.0 || sb.lon == 0.0 {
                continue;
            }
            let mut e = directed_edge(
                sa.lat,
                sa.lon,
                sb.lat,
                sb.lon,
                &ln.id,
                &lines[li].raw_mode,
                wait,
                &route_segments,
                &sa.id,
                &sb.id,
            );
            e.to = b;
            adjacency[a].push(e);
            let mut e2 = directed_edge(
                sb.lat,
                sb.lon,
                sa.lat,
                sa.lon,
                &ln.id,
                &lines[li].raw_mode,
                wait,
                &route_segments,
                &sb.id,
                &sa.id,
            );
            e2.to = a;
            adjacency[b].push(e2);
        }
    }

    // Walk edges: same grid span rule and `other <= sid` dedup as Python.
    let cell = MAX_WALK_EDGE_M.max(100.0) / 111_000.0;
    let span = if MAX_WALK_EDGE_M <= cell * 2.0 { 1 } else { 2 };
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (idx, s) in stations.iter().enumerate() {
        if s.lat == 0.0 || s.lon == 0.0 {
            continue;
        }
        grid.entry(((s.lat / cell) as i32, (s.lon / cell) as i32))
            .or_default()
            .push(idx);
    }
    for (sid, s) in stations.iter().enumerate() {
        if s.lat == 0.0 || s.lon == 0.0 {
            continue;
        }
        let cx = (s.lat / cell) as i32;
        let cy = (s.lon / cell) as i32;
        for dx in -span..=span {
            for dy in -span..=span {
                if let Some(others) = grid.get(&(cx + dx, cy + dy)) {
                    for &other in others {
                        // Python's guard compares station id strings, not
                        // insertion indices; matching it keeps adjacency order
                        // (and therefore Dijkstra tie-breaks) identical.
                        if stations[other].id <= stations[sid].id {
                            continue;
                        }
                        let o = &stations[other];
                        let d = haversine_m(s.lat, s.lon, o.lat, o.lon);
                        if d > MAX_WALK_EDGE_M {
                            continue;
                        }
                        let key = if s.id <= o.id {
                            format!("{}|{}", s.id, o.id)
                        } else {
                            format!("{}|{}", o.id, s.id)
                        };
                        let mut wlen = d;
                        if let Some(entry) = walk_segments.get(&key) {
                            if let Some(geom) = entry.get("geometry").and_then(|v| v.as_array()) {
                                let pts: Vec<[f64; 2]> = geom
                                    .iter()
                                    .filter_map(|p| {
                                        let a = p.as_array()?;
                                        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
                                    })
                                    .collect();
                                if pts.len() >= 2 {
                                    let cand = polyline_length(&pts);
                                    if cand >= 0.95 * d {
                                        wlen = cand;
                                    }
                                }
                            }
                        }
                        let time = wlen / WALK_SPEED_MS;
                        for (src, dst) in [(sid, other), (other, sid)] {
                            adjacency[src].push(Edge {
                                to: dst,
                                line: WALK_EDGE.into(),
                                mode: "walk".into(),
                                wait_s: 0.0,
                                distance_m: wlen,
                                time_s: time,
                                straight_m: d,
                                geometry: Vec::new(),
                            });
                        }
                    }
                }
            }
        }
    }

    // Python merges louage stations only in add_louage_taxi_transfers, AFTER
    // add_walk_edges. Merge them here so walk edges see only main-seed stops.
    for s in louage {
        let id = format!("louage_{}", s.id.trim_start_matches("louage_"));
        if id_to_index.contains_key(&id) {
            continue;
        }
        if s.lat.unwrap_or(0.0) == 0.0 || s.lon.unwrap_or(0.0) == 0.0 {
            continue;
        }
        let idx = stations.len();
        id_to_index.insert(id.clone(), idx);
        stations.push(Station {
            id,
            name: None,
            lat: s.lat.unwrap(),
            lon: s.lon.unwrap(),
            mode: "louaj".into(),
            modes: vec![],
        });
        adjacency.push(Vec::new());
    }

    // Louage/taxi transfers, ported from Python add_louage_taxi_transfers:
    // only louage<->taxi pairs (not all road modes), mode "walk", edges skipped
    // when a walk edge already links them, same-location is zero-cost.
    let louage_ids: Vec<usize> = stations
        .iter()
        .enumerate()
        .filter(|(_, s)| canonical_mode(&s.mode) == "louaj" && s.lat != 0.0 && s.lon != 0.0)
        .map(|(i, _)| i)
        .collect();
    let taxi_ids: Vec<usize> = stations
        .iter()
        .enumerate()
        .filter(|(_, s)| canonical_mode(&s.mode) == "taxi" && s.lat != 0.0 && s.lon != 0.0)
        .map(|(i, _)| i)
        .collect();
    let mut walk_pairs: HashSet<(usize, usize)> = HashSet::new();
    for (src, list) in adjacency.iter().enumerate() {
        for e in list {
            if e.mode == "walk" && e.line == WALK_EDGE {
                walk_pairs.insert((src, e.to));
            }
        }
    }
    let norm = |s: &str| {
        s.trim()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut same_done: HashSet<(usize, usize)> = HashSet::new();
    let mut near_done: HashSet<(usize, usize)> = HashSet::new();
    for &a in &louage_ids {
        for &b in &taxi_ids {
            let sa = &stations[a];
            let sb = &stations[b];
            let pair = (a, b);
            let d = haversine_m(sa.lat, sa.lon, sb.lat, sb.lon);
            let same_name = !norm(&sa.id).is_empty() && norm(&sa.id) == norm(&sb.id);
            let close = d <= LOUAGE_TAXI_SAME_LOCATION_M;
            if (same_name || close) && !walk_pairs.contains(&pair) && !same_done.contains(&pair) {
                for (src, dst) in [(a, b), (b, a)] {
                    adjacency[src].push(Edge {
                        to: dst,
                        line: LOUAGE_TAXI_EDGE.into(),
                        mode: "walk".into(),
                        wait_s: 0.0,
                        distance_m: 0.0,
                        time_s: 0.0,
                        straight_m: d,
                        geometry: Vec::new(),
                    });
                }
                same_done.insert(pair);
                continue;
            }
            if d <= LOUAGE_TAXI_TRANSFER_RADIUS_M
                && !same_name
                && !close
                && !walk_pairs.contains(&pair)
                && !near_done.contains(&pair)
            {
                let time = d / WALK_SPEED_MS;
                for (src, dst) in [(a, b), (b, a)] {
                    adjacency[src].push(Edge {
                        to: dst,
                        line: LOUAGE_TAXI_EDGE.into(),
                        mode: "walk".into(),
                        wait_s: 0.0,
                        distance_m: d,
                        time_s: time,
                        straight_m: d,
                        geometry: Vec::new(),
                    });
                }
                near_done.insert(pair);
            }
        }
    }
    // Final Python step: connect each still-isolated louage seed station to
    // its nearest station within the 500 m radius.
    for a_idx in 0..stations.len() {
        if !stations[a_idx].id.starts_with("louage_") {
            continue;
        }
        if !adjacency[a_idx].is_empty() {
            continue;
        }
        let sa = &stations[a_idx];
        let mut best: Option<(usize, f64)> = None;
        for (b, sb) in stations.iter().enumerate() {
            if b == a_idx || sb.lat == 0.0 || sb.lon == 0.0 {
                continue;
            }
            let d = haversine_m(sa.lat, sa.lon, sb.lat, sb.lon);
            if d <= LOUAGE_TAXI_TRANSFER_RADIUS_M && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((b, d));
            }
        }
        if let Some((b, d)) = best {
            let time = d / WALK_SPEED_MS;
            for (src, dst) in [(a_idx, b), (b, a_idx)] {
                adjacency[src].push(Edge {
                    to: dst,
                    line: LOUAGE_TAXI_EDGE.into(),
                    mode: "walk".into(),
                    wait_s: 0.0,
                    distance_m: d,
                    time_s: time,
                    straight_m: d,
                    geometry: Vec::new(),
                });
            }
        }
    }

    let mut offsets = Vec::with_capacity(stations.len() + 1);
    let mut edges = Vec::new();
    for list in &adjacency {
        offsets.push(edges.len());
        edges.extend(list.iter().cloned());
    }
    offsets.push(edges.len());

    Ok(Graph {
        stations,
        lines,
        id_to_index,
        offsets,
        edges,
        route_segments,
    })
}

/// Map a graph file with memmap2, returning its length (R1 scaffold helper).
pub fn mapped_len(path: &Path) -> std::io::Result<u64> {
    let file = std::fs::File::open(path)?;
    let mmap = unsafe { memmap2::Mmap::map(&file)? };
    Ok(mmap.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_python() {
        assert_eq!(WALK_EDGE, "__walk__");
        assert_eq!(MAX_WALK_EDGE_M, 900.0);
        assert_eq!(LOUAGE_TAXI_TRANSFER_RADIUS_M, 500.0);
        assert_eq!(LOUAGE_TAXI_SAME_LOCATION_M, 50.0);
    }
}

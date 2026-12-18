//! Real-road paths on the 153 MB OSM road graph.
//!
//! Port of Python `adapters/graphs/road_graph.py`. Endpoints snap to the nearest
//! usable road node and are joined by A* on travel time. Only the `car` and
//! `foot` profiles are loaded: the bike column is unused by the geometry layer.
//!
//! The graph is stored in a compact layout so the resident working set stays
//! small: coordinates are 1e-7-degree `i32`s, node and edge indices are 24-bit
//! values, both profiles share one CSR edge list with packed 4-bit speed codes,
//! component labels are `u16` with a singleton sentinel, and edge lengths are
//! recomputed on demand with the exact radius the data was built with.

use std::cmp::{Ordering, Reverse};
use std::collections::{BinaryHeap, HashMap};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};

use bledi_transit_domain::geo::{haversine_m, polyline_length};

use crate::npz::{read_npz_member_stream, stream_records};
use crate::packed::U24;
use crate::track_search::{simplify, M_PER_DEG, UNREACHABLE_COST_FACTOR};

const MODES: [&str; 2] = ["car", "foot"];
const MAX_SNAP_M: f64 = 250.0;
const SNAP_CANDIDATES: usize = 6;
const FALLBACK_ASTAR_TRIES: usize = 4;
const MAX_EXPAND_NODES: usize = 12_000_000;
const SIMPLIFY_TOL_M: f64 = 8.0;
const ROUTE_CACHE_CAPACITY: usize = 512;
const COORD_SCALE: f64 = 10_000_000.0;
const GRID_CELL_DEG: f64 = 0.02;
/// Radius the stored `elen` column was computed with (the data predates the
/// domain module's 6371000.0 constant). Recomputing with it reproduces every
/// stored edge length bit-for-bit without keeping the 105 MB column resident.
const EDGE_RADIUS_M: f64 = 6_371_008.8;
const SENTINEL_COMP: u16 = u16::MAX;
const CLOSED_BIT: u32 = 1 << 31;
const NO_PARENT: u32 = 0x7FFF_FFFF;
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
    /// `u16` component label per node; `SENTINEL_COMP` marks singleton
    /// components, whose equality is resolved by node id.
    comp: Vec<u16>,
    /// Bitset of nodes with at least one outgoing edge in this profile.
    active: Vec<u64>,
    /// Speed in m/s per packed 4-bit code; code 0 is unusable.
    speed_table: [f64; 16],
    max_speed: f64,
    min_speed: f64,
}

impl Profile {
    #[inline]
    fn same_comp(&self, a: u32, b: u32) -> bool {
        let ca = self.comp[a as usize];
        let cb = self.comp[b as usize];
        if ca == SENTINEL_COMP && cb == SENTINEL_COMP {
            a == b
        } else {
            ca == cb
        }
    }
}

#[derive(Debug)]
struct RoadGrid {
    cell: f64,
    lat0: f64,
    lon0: f64,
    n_lat: usize,
    n_lon: usize,
    /// `off[c]..off[c+1]` indexes `nodes` for flattened cell `c`.
    off: Vec<u32>,
    /// Ascending node id within each cell (stable counting sort).
    nodes: U24,
}

/// Sparse, reusable A* state table. Only nodes touched by the current search
/// allocate entries, so short routes no longer fault in 82 MB of dense scratch.
#[derive(Debug, Default)]
struct AStarScratch {
    entries: Vec<Entry>,
    table: Vec<u32>,
    touched: Vec<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    node: u32,
    /// Parent node with `CLOSED_BIT` once settled; `NO_PARENT` at the source.
    came: u32,
    dist: f64,
}

impl AStarScratch {
    #[inline]
    fn hash(node: u32) -> usize {
        let mut x = node;
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^= x >> 16;
        x as usize
    }

    fn reset(&mut self) {
        for &slot in &self.touched {
            self.table[slot as usize] = NO_EDGE;
        }
        self.touched.clear();
        self.entries.clear();
    }

    fn ensure_capacity(&mut self) {
        if self.table.is_empty() {
            self.table = vec![NO_EDGE; 1024];
        }
        if (self.entries.len() + 1) * 2 <= self.table.len() {
            return;
        }
        let cap = (self.table.len() * 2).max(1024);
        let mut table = vec![NO_EDGE; cap];
        let mut touched = Vec::with_capacity(self.entries.len());
        let mask = cap - 1;
        for (idx, entry) in self.entries.iter().enumerate() {
            let mut slot = Self::hash(entry.node) & mask;
            while table[slot] != NO_EDGE {
                slot = (slot + 1) & mask;
            }
            table[slot] = idx as u32;
            touched.push(slot as u32);
        }
        self.table = table;
        self.touched = touched;
    }

    fn find_or_insert(&mut self, node: u32) -> usize {
        self.ensure_capacity();
        let mask = self.table.len() - 1;
        let mut slot = Self::hash(node) & mask;
        loop {
            let idx = self.table[slot];
            if idx == NO_EDGE {
                let new_idx = self.entries.len();
                self.entries.push(Entry {
                    node,
                    came: NO_PARENT,
                    dist: f64::INFINITY,
                });
                self.table[slot] = new_idx as u32;
                self.touched.push(slot as u32);
                return new_idx;
            }
            if self.entries[idx as usize].node == node {
                return idx as usize;
            }
            slot = (slot + 1) & mask;
        }
    }

    fn find(&self, node: u32) -> Option<usize> {
        if self.table.is_empty() {
            return None;
        }
        let mask = self.table.len() - 1;
        let mut slot = Self::hash(node) & mask;
        loop {
            let idx = self.table[slot];
            if idx == NO_EDGE {
                return None;
            }
            if self.entries[idx as usize].node == node {
                return Some(idx as usize);
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Release oversized tables when a scratch returns to the pool so a few
    /// expensive searches cannot pin tens of megabytes of resident memory.
    fn trim(&mut self) {
        const MAX_IDLE_TABLE: usize = 1 << 17;
        if self.table.len() > MAX_IDLE_TABLE {
            self.table = vec![NO_EDGE; MAX_IDLE_TABLE];
            self.touched.clear();
            self.touched.shrink_to(MAX_IDLE_TABLE);
            self.entries.shrink_to(MAX_IDLE_TABLE);
        }
    }
}

/// A bounded pool of A* scratch tables. A single shared table serialised all
/// road geometry lookups when several strategy searches ran in parallel; a
/// small pool lets independent searches overlap without allocating one table
/// per request.
#[derive(Debug)]
struct ScratchPoolState {
    idle: Vec<Arc<Mutex<AStarScratch>>>,
    created: usize,
}

#[derive(Debug)]
struct ScratchPool {
    state: Mutex<ScratchPoolState>,
    available: Condvar,
    cap: usize,
}

impl ScratchPool {
    fn new() -> Self {
        let cap = std::env::var("BLEDI_ROAD_BUFFERS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(2)
            .max(1);
        Self {
            state: Mutex::new(ScratchPoolState {
                idle: Vec::new(),
                created: 0,
            }),
            available: Condvar::new(),
            cap,
        }
    }

    fn acquire(&self) -> ScratchHandle<'_> {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(inner) = state.idle.pop() {
                return ScratchHandle { inner, pool: self };
            }
            if state.created < self.cap {
                state.created += 1;
                drop(state);
                let inner = Arc::new(Mutex::new(AStarScratch::default()));
                return ScratchHandle { inner, pool: self };
            }
            state = self.available.wait(state).unwrap();
        }
    }
}

struct ScratchHandle<'a> {
    inner: Arc<Mutex<AStarScratch>>,
    pool: &'a ScratchPool,
}

impl Drop for ScratchHandle<'_> {
    fn drop(&mut self) {
        self.inner.lock().unwrap().trim();
        self.pool
            .state
            .lock()
            .unwrap()
            .idle
            .push(self.inner.clone());
        self.pool.available.notify_one();
    }
}

/// The road network and its two routed profiles.
#[derive(Debug)]
pub struct RoadGraph {
    /// Latitude and longitude scaled by 1e7, round-tripping to the source f64.
    lat: Vec<i32>,
    lon: Vec<i32>,
    /// Shared CSR over all directed edges usable by at least one profile.
    off: U24,
    dst: U24,
    /// Low nibble = car speed code, high nibble = foot speed code.
    codes: Vec<u8>,
    grid: RoadGrid,
    profiles: Vec<Profile>,
    cache: Mutex<RouteCache>,
    scratch: ScratchPool,
}

#[inline]
fn speed(tenths: u16) -> f64 {
    // Python casts uint16 / 10 (float64) to float32, then reads it back as float.
    ((tenths as f64 / 10.0) as f32) as f64
}

#[inline]
fn edge_haversine(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EDGE_RADIUS_M * a.min(1.0).sqrt().asin()
}

fn intern_speed(table: &mut Vec<u16>, tenths: u16) -> Result<u8, String> {
    if tenths == 0 {
        return Ok(0);
    }
    if let Some(pos) = table.iter().position(|&v| v == tenths) {
        return Ok(pos as u8);
    }
    if table.len() >= 16 {
        return Err("more than 15 distinct speeds in one road profile".into());
    }
    let pos = table.len();
    table.push(tenths);
    Ok(pos as u8)
}

fn read_coords(path: &Path, name: &str, expected: Option<usize>) -> Result<Vec<i32>, String> {
    let mut out = Vec::new();
    read_npz_member_stream(path, name, |_name, descr, shape, reader| {
        if !matches!(descr, "<f8" | "f8") {
            return Err(format!("{name}: expected f8, got {descr}"));
        }
        if shape.len() != 1 {
            return Err(format!("{name}: expected 1-D array, got {shape:?}"));
        }
        let n = shape[0];
        if let Some(want) = expected {
            if n != want {
                return Err(format!("{name}: length {n} != {want}"));
            }
        }
        out.reserve(n);
        stream_records::<8>(reader, n, |_i, bytes| {
            let v = f64::from_le_bytes(bytes);
            let scaled = (v * COORD_SCALE).round();
            if !scaled.is_finite() || scaled < i32::MIN as f64 || scaled > i32::MAX as f64 {
                return Err(format!("{name}: coordinate out of range: {v}"));
            }
            let iv = scaled as i32;
            if iv as f64 / COORD_SCALE != v {
                return Err(format!(
                    "{name}: coordinate {v} does not round-trip at 1e-7"
                ));
            }
            out.push(iv);
            Ok(())
        })
    })?;
    Ok(out)
}

fn read_comp(path: &Path, name: &str, n: usize) -> Result<Vec<u16>, String> {
    let mut counts: Vec<u32> = Vec::new();
    read_npz_member_stream(path, name, |_name, descr, shape, reader| {
        if !matches!(descr, "<i4" | "i4") {
            return Err(format!("{name}: expected i4, got {descr}"));
        }
        if shape != [n] {
            return Err(format!("{name}: shape {shape:?} != [{n}]"));
        }
        stream_records::<4>(reader, n, |_i, bytes| {
            let v = i32::from_le_bytes(bytes);
            if v < 0 {
                return Err(format!("{name}: negative component label {v}"));
            }
            let idx = v as usize;
            if idx >= counts.len() {
                counts.resize(idx + 1, 0);
            }
            counts[idx] = counts[idx]
                .checked_add(1)
                .ok_or_else(|| format!("{name}: component count overflow"))?;
            Ok(())
        })
    })?;
    let mut remap = vec![SENTINEL_COMP; counts.len()];
    let mut next: u32 = 1;
    for (label, &count) in counts.iter().enumerate() {
        if count > 1 {
            if next >= SENTINEL_COMP as u32 {
                return Err(format!("{name}: too many multi-node components"));
            }
            remap[label] = next as u16;
            next += 1;
        }
    }
    drop(counts);
    let mut out = Vec::with_capacity(n);
    read_npz_member_stream(path, name, |_name, descr, shape, reader| {
        if !matches!(descr, "<i4" | "i4") {
            return Err(format!("{name}: expected i4, got {descr}"));
        }
        if shape != [n] {
            return Err(format!("{name}: shape {shape:?} != [{n}]"));
        }
        stream_records::<4>(reader, n, |_i, bytes| {
            let v = i32::from_le_bytes(bytes);
            if v < 0 || v as usize >= remap.len() {
                return Err(format!("{name}: component label {v} out of range"));
            }
            out.push(remap[v as usize]);
            Ok(())
        })
    })?;
    Ok(out)
}

fn build_grid(lat: &[i32], lon: &[i32], active_a: &[u64], active_b: &[u64]) -> RoadGrid {
    let n = lat.len();
    let lat_min_i = lat.iter().copied().min().unwrap_or(0);
    let lat_max_i = lat.iter().copied().max().unwrap_or(0);
    let lon_min_i = lon.iter().copied().min().unwrap_or(0);
    let lon_max_i = lon.iter().copied().max().unwrap_or(0);
    let lat0 = lat_min_i as f64 / COORD_SCALE;
    let lat_max = lat_max_i as f64 / COORD_SCALE;
    let lon0 = lon_min_i as f64 / COORD_SCALE;
    let lon_max = lon_max_i as f64 / COORD_SCALE;
    let n_lat = ((lat_max - lat0) / GRID_CELL_DEG).floor() as usize + 1;
    let n_lon = ((lon_max - lon0) / GRID_CELL_DEG).floor() as usize + 1;
    let n_cells = n_lat * n_lon;
    let cell_of = |node: usize| -> usize {
        let la = lat[node] as f64 / COORD_SCALE;
        let lo = lon[node] as f64 / COORD_SCALE;
        let i = (((la - lat0) / GRID_CELL_DEG) as i64).clamp(0, n_lat as i64 - 1);
        let j = (((lo - lon0) / GRID_CELL_DEG) as i64).clamp(0, n_lon as i64 - 1);
        (i as usize) * n_lon + (j as usize)
    };
    let is_active = |node: usize| -> bool {
        let w = node >> 6;
        let bit = 1u64 << (node & 63);
        (active_a[w] | active_b[w]) & bit != 0
    };
    let mut counts = vec![0u32; n_cells];
    let mut total = 0u32;
    for node in 0..n {
        if is_active(node) {
            let flat = cell_of(node);
            counts[flat] += 1;
            total += 1;
        }
    }
    let mut off = vec![0u32; n_cells + 1];
    for i in 0..n_cells {
        off[i + 1] = off[i] + counts[i];
    }
    drop(counts);
    let mut nodes = U24::filled(total as usize, 0);
    let mut cursor = off[..n_cells].to_vec();
    for node in 0..n {
        if is_active(node) {
            let flat = cell_of(node);
            let pos = cursor[flat] as usize;
            cursor[flat] += 1;
            nodes.set(pos, node as u32);
        }
    }
    RoadGrid {
        cell: GRID_CELL_DEG,
        lat0,
        lon0,
        n_lat,
        n_lon,
        off,
        nodes,
    }
}

impl RoadGraph {
    /// Load and index the road graph. Returns `None` when the file is missing
    /// or unreadable; callers then fall back to cached geometry.
    pub fn load(path: &Path) -> Option<Self> {
        match Self::try_load(path) {
            Ok(graph) => Some(graph),
            Err(err) => {
                tracing::error!(%err, "road graph load failed");
                None
            }
        }
    }

    fn try_load(path: &Path) -> Result<Self, String> {
        let lat = read_coords(path, "lat", None)?;
        let n = lat.len();
        let lon = read_coords(path, "lon", Some(n))?;

        let mut eu: Vec<u32> = Vec::new();
        read_npz_member_stream(path, "eu", |_name, descr, shape, reader| {
            if !matches!(descr, "<i4" | "i4") {
                return Err(format!("eu: expected i4, got {descr}"));
            }
            if shape.len() != 1 || shape[0] == 0 || shape[0] % 2 != 0 {
                return Err(format!("eu: expected even 1-D edge array, got {shape:?}"));
            }
            let m = shape[0];
            eu.reserve(m);
            stream_records::<4>(reader, m, |_i, bytes| {
                let v = i32::from_le_bytes(bytes).max(0) as u32;
                if v as usize >= n {
                    return Err(format!("eu: node {v} out of range"));
                }
                eu.push(v);
                Ok(())
            })
        })?;
        let m = eu.len();

        // Every directed edge's twin is `eid ^ 1`: `ev[e] == eu[e ^ 1]`.
        read_npz_member_stream(path, "ev", |_name, descr, shape, reader| {
            if !matches!(descr, "<i4" | "i4") {
                return Err(format!("ev: expected i4, got {descr}"));
            }
            if shape != [m] {
                return Err(format!("ev: shape {shape:?} != [{m}]"));
            }
            stream_records::<4>(reader, m, |i, bytes| {
                let v = i32::from_le_bytes(bytes).max(0) as u32;
                if v != eu[i ^ 1] {
                    return Err(format!("ev[{i}] = {v} != eu[{}]", i ^ 1));
                }
                Ok(())
            })
        })?;

        let mut car_table = vec![0u16];
        let mut foot_table = vec![0u16];
        let mut edge_codes = Vec::with_capacity(m);
        read_npz_member_stream(path, "espec", |_name, descr, shape, reader| {
            if !matches!(descr, "<u2" | "u2") {
                return Err(format!("espec: expected u2, got {descr}"));
            }
            if shape != [m, 3] {
                return Err(format!("espec: shape {shape:?} != [{m}, 3]"));
            }
            stream_records::<6>(reader, m, |_i, bytes| {
                let car = u16::from_le_bytes([bytes[0], bytes[1]]);
                let foot = u16::from_le_bytes([bytes[2], bytes[3]]);
                let car_code = intern_speed(&mut car_table, car)?;
                let foot_code = intern_speed(&mut foot_table, foot)?;
                edge_codes.push(car_code | (foot_code << 4));
                Ok(())
            })
        })?;

        let mut counts = vec![0u32; n];
        for eid in 0..m {
            if edge_codes[eid] != 0 {
                let src = eu[eid] as usize;
                counts[src] = counts[src]
                    .checked_add(1)
                    .ok_or("road graph: degree overflow")?;
            }
        }
        let mut off = U24::filled(n + 1, 0);
        let mut total = 0u32;
        for (node, &count) in counts.iter().enumerate() {
            total = total
                .checked_add(count)
                .ok_or("road graph: edge count overflow")?;
            if total > 0x00FF_FFFF {
                return Err("road graph: too many edges for 24-bit index".into());
            }
            off.set(node + 1, total);
        }
        drop(counts);
        let total_usize = total as usize;
        let mut dst = U24::filled(total_usize, 0);
        let mut codes = vec![0u8; total_usize];
        let words = n.div_ceil(64);
        let mut active_car = vec![0u64; words];
        let mut active_foot = vec![0u64; words];
        let mut cursor = off.clone();
        for eid in 0..m {
            let code = edge_codes[eid];
            if code == 0 {
                continue;
            }
            let src = eu[eid] as usize;
            let pos = cursor.get(src) as usize;
            cursor.set(src, (pos + 1) as u32);
            dst.set(pos, eu[eid ^ 1]);
            codes[pos] = code;
            let bit = 1u64 << (src & 63);
            if code & 0x0F != 0 {
                active_car[src >> 6] |= bit;
            }
            if code & 0xF0 != 0 {
                active_foot[src >> 6] |= bit;
            }
        }
        drop(cursor);
        drop(eu);
        drop(edge_codes);

        let comp_car = read_comp(path, "comp_car", n)?;
        let comp_foot = read_comp(path, "comp_foot", n)?;

        let make_profile =
            |comp: Vec<u16>, active: Vec<u64>, table: &[u16]| -> Result<Profile, String> {
                let mut speed_table = [0.0f64; 16];
                let mut max_speed = 1.0f64;
                let mut min_speed = f64::INFINITY;
                for (code, &tenths) in table.iter().enumerate() {
                    if tenths == 0 {
                        continue;
                    }
                    let s = speed(tenths);
                    speed_table[code] = s;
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
                Ok(Profile {
                    comp,
                    active,
                    speed_table,
                    max_speed,
                    min_speed,
                })
            };
        let profiles = vec![
            make_profile(comp_car, active_car, &car_table)?,
            make_profile(comp_foot, active_foot, &foot_table)?,
        ];
        let grid = build_grid(&lat, &lon, &profiles[0].active, &profiles[1].active);
        for (mode_index, profile) in profiles.iter().enumerate() {
            let edges = off.get(n) as usize;
            let usable = (0..edges)
                .filter(|&pos| (codes[pos] >> (mode_index * 4)) & 0x0F != 0)
                .count();
            let _ = profile;
            tracing::info!(
                mode = MODES[mode_index],
                edges = usable,
                "indexed road profile"
            );
        }
        Ok(Self {
            lat,
            lon,
            off,
            dst,
            codes,
            grid,
            profiles,
            cache: Mutex::new(HashMap::new()),
            scratch: ScratchPool::new(),
        })
    }

    #[inline]
    fn lat_f(&self, node: usize) -> f64 {
        self.lat[node] as f64 / COORD_SCALE
    }

    #[inline]
    fn lon_f(&self, node: usize) -> f64 {
        self.lon[node] as f64 / COORD_SCALE
    }

    fn snap(
        &self,
        mode_index: usize,
        lat: f64,
        lon: f64,
        max_m: f64,
        want: usize,
    ) -> Vec<(u32, f64)> {
        let grid = &self.grid;
        let active = &self.profiles[mode_index].active;
        let ci = (((lat - grid.lat0) / grid.cell) as i64).clamp(0, grid.n_lat as i64 - 1) as usize;
        let cj = (((lon - grid.lon0) / grid.cell) as i64).clamp(0, grid.n_lon as i64 - 1) as usize;
        let max_ring = (max_m / M_PER_DEG / grid.cell) as i32 + 1;
        let mut seen: Vec<(u32, f64)> = Vec::new();

        for ring in 0..=max_ring {
            if let Some((_, best)) = seen.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
                if ring as f64 * grid.cell * M_PER_DEG > *best {
                    break;
                }
            }
            let mut candidates: Vec<u32> = Vec::new();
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
                    let start = grid.off[flat] as usize;
                    let end = grid.off[flat + 1] as usize;
                    for pos in start..end {
                        let node = grid.nodes.get(pos);
                        let n = node as usize;
                        if active[n >> 6] & (1u64 << (n & 63)) != 0 {
                            candidates.push(node);
                        }
                    }
                }
            }
            // Python `np.unique` visits candidates in ascending node order.
            candidates.sort_unstable();
            candidates.dedup();
            for node in candidates {
                let n = node as usize;
                let nlat = self.lat[n] as f64 / COORD_SCALE;
                let nlon = self.lon[n] as f64 / COORD_SCALE;
                let dist = haversine_m(lat, lon, nlat, nlon);
                if dist > max_m {
                    continue;
                }
                match seen.iter_mut().find(|(existing, _)| *existing == node) {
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
        let a_candidates = self.snap(1, a.0, a.1, MAX_SNAP_M, 3);
        let b_candidates = self.snap(1, b.0, b.1, MAX_SNAP_M, 3);
        let mut out = Vec::new();
        for (a_node, _) in a_candidates {
            for &(b_node, _) in &b_candidates {
                if a_node == b_node {
                    continue;
                }
                let a_pt = [self.lat_f(a_node as usize), self.lon_f(a_node as usize)];
                let b_pt = [self.lat_f(b_node as usize), self.lon_f(b_node as usize)];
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
        let (src, snap_from_m) = self
            .snap(mode_index, a.0, a.1, max_snap_m, 1)
            .into_iter()
            .next()?;
        let (dst, snap_to_m) = self
            .snap(mode_index, b.0, b.1, max_snap_m, 1)
            .into_iter()
            .next()?;
        let src = src as usize;
        let dst = dst as usize;

        if src == dst {
            let straight = haversine_m(a.0, a.1, b.0, b.1);
            return Some(RoadRoute {
                geometry: vec![[a.0, a.1], [b.0, b.1]],
                distance_m: straight,
                duration_s: straight / profile.max_speed,
                snapped_from: [self.lat_f(src), self.lon_f(src)],
                snapped_to: [self.lat_f(dst), self.lon_f(dst)],
                snap_from_m,
                snap_to_m,
            });
        }

        // Different undirected component labels prove there is no path, so
        // Python skips the search and goes straight to the fallback ladder.
        let found = if !profile.same_comp(src as u32, dst as u32) {
            None
        } else {
            self.astar(mode_index, src, dst)
        };
        let (node_path, seconds) = match found {
            Some(found) => found,
            None => {
                let mut ca = self.snap(mode_index, a.0, a.1, max_snap_m, SNAP_CANDIDATES);
                let mut cb = self.snap(mode_index, b.0, b.1, max_snap_m, SNAP_CANDIDATES);
                let dst_node = dst as u32;
                cb.sort_by_key(|(node, _)| !profile.same_comp(*node, dst_node));
                if let Some((first, _)) = cb.first().copied() {
                    ca.sort_by_key(|(node, _)| !profile.same_comp(*node, first));
                }
                let mut tried = 0;
                let mut found = None;
                'outer: for (node_a, dist_a) in ca {
                    for &(node_b, dist_b) in &cb {
                        if node_a == node_b || (node_a == src as u32 && node_b == dst_node) {
                            continue;
                        }
                        tried += 1;
                        if tried > FALLBACK_ASTAR_TRIES {
                            break 'outer;
                        }
                        if let Some(path) = self.astar(mode_index, node_a as usize, node_b as usize)
                        {
                            found = Some((path.0, path.1, node_a, node_b, dist_a, dist_b));
                            break 'outer;
                        }
                    }
                }
                let (nodes, secs, node_a, node_b, dist_a, dist_b) = found?;
                return Some(self.finish_route(
                    a,
                    b,
                    nodes,
                    secs,
                    node_a as usize,
                    node_b as usize,
                    dist_a,
                    dist_b,
                ));
            }
        };
        Some(self.finish_route(a, b, node_path, seconds, src, dst, snap_from_m, snap_to_m))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_route(
        &self,
        a: (f64, f64),
        b: (f64, f64),
        node_path: Vec<u32>,
        seconds: f64,
        src: usize,
        dst: usize,
        snap_from_m: f64,
        snap_to_m: f64,
    ) -> RoadRoute {
        let mut points = Vec::with_capacity(node_path.len() + 2);
        points.push([a.0, a.1]);
        for node in node_path {
            let n = node as usize;
            points.push([self.lat_f(n), self.lon_f(n)]);
        }
        points.push([b.0, b.1]);
        RoadRoute {
            geometry: simplify(&points, SIMPLIFY_TOL_M),
            distance_m: polyline_length(&points),
            duration_s: seconds,
            snapped_from: [self.lat_f(src), self.lon_f(src)],
            snapped_to: [self.lat_f(dst), self.lon_f(dst)],
            snap_from_m,
            snap_to_m,
        }
    }

    fn astar(&self, mode_index: usize, src: usize, dst: usize) -> Option<(Vec<u32>, f64)> {
        let profile = &self.profiles[mode_index];
        let dst_lat = self.lat_f(dst);
        let dst_lon = self.lon_f(dst);
        let lon_scale = M_PER_DEG * dst_lat.to_radians().cos().max(1e-6);
        let to_dst = |node: usize| -> f64 {
            let dx = (self.lat_f(node) - dst_lat) * M_PER_DEG;
            let dy = (self.lon_f(node) - dst_lon) * lon_scale;
            dx.hypot(dy)
        };
        let cost_cap = to_dst(src) / profile.min_speed * UNREACHABLE_COST_FACTOR;
        let shift = mode_index * 4;

        let scratch_handle = self.scratch.acquire();
        let mut scratch = scratch_handle.inner.lock().unwrap();
        scratch.reset();
        let mut heap = BinaryHeap::new();
        let src_idx = scratch.find_or_insert(src as u32);
        scratch.entries[src_idx].dist = 0.0;
        heap.push(Reverse(Item {
            f: 0.0,
            node: src as u32,
        }));
        let mut expanded = 0usize;

        while let Some(Reverse(item)) = heap.pop() {
            let node = item.node as usize;
            let Some(idx) = scratch.find(item.node) else {
                continue;
            };
            if scratch.entries[idx].came & CLOSED_BIT != 0 {
                continue;
            }
            scratch.entries[idx].came |= CLOSED_BIT;
            if node == dst {
                let seconds = scratch.entries[idx].dist;
                let mut nodes = Vec::new();
                let mut cur = item.node;
                while let Some(ci) = scratch.find(cur) {
                    let parent = scratch.entries[ci].came & !CLOSED_BIT;
                    if parent == NO_PARENT {
                        break;
                    }
                    nodes.push(cur);
                    cur = parent;
                }
                nodes.reverse();
                return Some((nodes, seconds));
            }
            expanded += 1;
            if expanded > MAX_EXPAND_NODES || item.f > cost_cap {
                return None;
            }
            let current = scratch.entries[idx].dist;
            let start = self.off.get(node) as usize;
            let end = self.off.get(node + 1) as usize;
            let lat1 = self.lat_f(node);
            let lon1 = self.lon_f(node);
            for pos in start..end {
                let code = (self.codes[pos] >> shift) & 0x0F;
                if code == 0 {
                    continue;
                }
                let next = self.dst.get(pos) as usize;
                let nidx = scratch.find_or_insert(next as u32);
                if scratch.entries[nidx].came & CLOSED_BIT != 0 {
                    continue;
                }
                let spd = profile.speed_table[code as usize];
                if spd <= 0.0 {
                    continue;
                }
                let len = edge_haversine(lat1, lon1, self.lat_f(next), self.lon_f(next));
                let cost = current + len / spd;
                if cost < scratch.entries[nidx].dist {
                    scratch.entries[nidx].dist = cost;
                    scratch.entries[nidx].came = node as u32;
                    heap.push(Reverse(Item {
                        f: cost + to_dst(next) / profile.max_speed,
                        node: next as u32,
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
    node: u32,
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

//! Raw catalog data from the data directory.
//!
//! Ported from Python `adapters/seed_files.py`. Unlike the routing graph, the
//! catalog echoes seed fields verbatim (operator, licence, stop arrays, line
//! schedules), so this layer keeps the original `serde_json::Value` objects
//! instead of a typed projection. The only transformation is the same
//! `_sanitize` pass Python applies at load time: drop unreferenced stations
//! with no coordinates and de-duplicate repeated stop ids inside a line.
//!
//! Optional files (louage seed, geometry caches, map overlays, links,
//! encyclopedia, Overpass export) are `None` when missing; the application
//! layer mirrors Python's per-endpoint 503/fallback for each of them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub const SEED_FILE: &str = "seed_all_tunisia_routes.tagged.json";
pub const OPEN_SEED_FILE: &str = "seed_open_source.json";
pub const LOUAGE_SEED_FILE: &str = "seed_routes_destination_tunis.json";
pub const ROUTE_GEOMETRY_FILE: &str = "route_geometry.json";
pub const MAP_RAIL_FILE: &str = "map_rail.geojson";
pub const MAP_ROADS_FILE: &str = "map_roads.geojson";
pub const LOUAGE_LINKS_FILE: &str = "louage_links.json";
pub const ENCYCLOPEDIA_FILE: &str = "transport_encyclopedia.json";
pub const OVERPASS_FILE: &str = "osm_overpass/taxi_louage_stations.json";

use crate::map_layer::MapLayer;

pub struct CatalogData {
    pub data_dir: PathBuf,
    /// Seed basename, reported by `/api/v1/health` exactly as Python does.
    pub seed_name: String,
    pub stations: Vec<Value>,
    pub lines: Vec<Value>,
    pub louage_stations: Vec<Value>,
    pub louage_routes: Vec<Value>,
    /// `None` when `route_geometry.json` was never built, as opposed to built
    /// empty (`Some({})`). Python distinguishes both in `/network`.
    pub segments: Option<Map<String, Value>>,
    pub rail_layer: Option<MapLayer>,
    pub roads_layer: Option<MapLayer>,
    pub louage_links: Option<Value>,
    pub encyclopedia: Option<Value>,
    pub overpass: Option<Value>,
}

impl CatalogData {
    /// Load every catalog file. Only the pinned seed is required; a missing or
    /// unreadable optional file degrades that endpoint, never the service.
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        Self::load_for_profile(data_dir, "legacy")
    }

    /// Load the seed named by `DATA_PROFILE`. The open profile uses
    /// `seed_open_source.json` and has no louage seed; any other profile is
    /// rejected so health can never advertise a dataset that was not loaded.
    pub fn load_for_profile(data_dir: &Path, profile: &str) -> Result<Self, String> {
        let seed_name = match profile {
            "legacy" => SEED_FILE,
            "open" => OPEN_SEED_FILE,
            other => {
                return Err(format!(
                    "unsupported DATA_PROFILE {other:?}; expected 'legacy' or 'open'"
                ))
            }
        };
        let seed_path = data_dir.join(seed_name);
        let seed_text = std::fs::read_to_string(&seed_path)
            .map_err(|e| format!("{}: {e}", seed_path.display()))?;
        let seed: Value = serde_json::from_str(&seed_text)
            .map_err(|e| format!("{}: {e}", seed_path.display()))?;

        let mut stations = array_field(&seed, "stations");
        let mut lines = array_field(&seed, "lines");
        sanitize(&mut stations, &mut lines);

        let louage = if profile == "legacy" {
            read_optional(data_dir, LOUAGE_SEED_FILE).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let louage_stations = array_field(&louage, "stations");
        let louage_routes = array_field(&louage, "routes");

        let segments = read_optional(data_dir, ROUTE_GEOMETRY_FILE)
            .and_then(|v| v.get("segments").and_then(Value::as_object).cloned());

        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            seed_name: seed_name.to_string(),
            stations,
            lines,
            louage_stations,
            louage_routes,
            segments,
            rail_layer: load_map_layer(data_dir, MAP_RAIL_FILE),
            roads_layer: load_map_layer(data_dir, MAP_ROADS_FILE),
            louage_links: read_optional(data_dir, LOUAGE_LINKS_FILE),
            encyclopedia: read_optional(data_dir, ENCYCLOPEDIA_FILE),
            overpass: read_optional(data_dir, OVERPASS_FILE),
        })
    }
}

fn load_map_layer(data_dir: &Path, name: &str) -> Option<MapLayer> {
    let path = data_dir.join(name);
    if !path.is_file() {
        return None;
    }
    MapLayer::load(&path)
}

fn read_optional(data_dir: &Path, name: &str) -> Option<Value> {
    let path = data_dir.join(name);
    if !path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

fn array_field(value: &Value, key: &str) -> Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Python `SeedFileNetwork._stop_id`: the stop itself when it is a string, else
/// its `id` coerced to text.
pub fn stop_id(stop: &Value) -> String {
    match stop {
        Value::String(s) => s.clone(),
        Value::Object(map) => match map.get("id") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Python `SeedFileNetwork._sanitize`: drop audit stations with no coordinates
/// that no line references, and de-duplicate repeated stop ids inside a line.
fn sanitize(stations: &mut Vec<Value>, lines: &mut [Value]) {
    let referenced: HashSet<String> = lines
        .iter()
        .flat_map(|ln| line_stops(ln).iter().map(stop_id))
        .filter(|id| !id.is_empty())
        .collect();

    stations.retain(|st| {
        let has_coords = truthy(st.get("lat")) && truthy(st.get("lon"));
        has_coords || referenced.contains(&stop_id(st))
    });

    for ln in lines.iter_mut() {
        let raw_stops = line_stops(ln).to_vec();
        let mut seen: HashSet<String> = HashSet::new();
        let mut stops: Vec<Value> = Vec::with_capacity(raw_stops.len());
        for stop in &raw_stops {
            let sid = stop_id(stop);
            if !sid.is_empty() && !seen.insert(sid) {
                continue;
            }
            stops.push(stop.clone());
        }
        if stops.len() != raw_stops.len() {
            // Python rebuilds `{**ln, "stations": stops, "stops": stops}`.
            if let Value::Object(map) = ln {
                map.insert("stations".into(), Value::Array(stops.clone()));
                map.insert("stops".into(), Value::Array(stops));
            }
        }
    }
}

/// Python `ln.get("stations") or ln.get("stops") or []`. An empty `stations`
/// list falls through to `stops`.
pub fn line_stops(line: &Value) -> &[Value] {
    for key in ["stations", "stops"] {
        if let Some(arr) = line.get(key).and_then(Value::as_array) {
            if !arr.is_empty() {
                return arr;
            }
        }
    }
    &[]
}

/// Python truthiness for JSON values (`null`, `false`, `0`, `""` are falsy).
pub fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

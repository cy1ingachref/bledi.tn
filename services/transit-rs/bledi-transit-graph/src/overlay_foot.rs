//! Pedestrian paths from `map_roads.geojson` when the full road graph is absent.
//!
//! Port of Python `adapters/graphs/overlay_foot.py` plus the `road_route`
//! helpers it uses. Only `foot` is served here: car/taxi and ride legs still
//! need the full road graph.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Mutex;

use bledi_transit_domain::fares::round_dec;
use bledi_transit_domain::geo::{haversine_m, polyline_length};
use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::track_search::{simplify, TrackGraph};

const NON_FOOT_HIGHWAYS: [&str; 4] = ["motorway", "motorway_link", "trunk", "trunk_link"];
/// Python stores this speed in a float32 array; reading it back as float64
/// yields this slightly different value, which affects A* duration bits.
const WALK_SPEED_MPS: f64 = 1.4f32 as f64;
const MAX_SNAP_M: f64 = 250.0;
const SNAP_CANDIDATES: usize = 6;
const FALLBACK_ASTAR_TRIES: usize = 4;
const MAX_EXPAND_NODES: usize = 12_000_000;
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

/// Undirected main-road centre lines indexed as a walk-only CSR graph.
#[derive(Debug)]
pub struct OverlayFootGraph {
    track: TrackGraph,
    /// Bounded memo of deterministic routes; no-route answers are cached too.
    cache: Mutex<RouteCache>,
}

fn quantize(value: f64) -> i64 {
    (round_dec(value, 5) * 100_000.0).round() as i64
}

struct Builder {
    nodes: HashMap<(i64, i64), usize>,
    lat: Vec<f64>,
    lon: Vec<f64>,
    eu: Vec<usize>,
    ev: Vec<usize>,
    lengths: Vec<f64>,
    features_seen: bool,
}

impl Builder {
    fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            lat: Vec::new(),
            lon: Vec::new(),
            eu: Vec::new(),
            ev: Vec::new(),
            lengths: Vec::new(),
            features_seen: false,
        }
    }

    fn node(&mut self, lat_v: f64, lon_v: f64) -> usize {
        let key = (quantize(lat_v), quantize(lon_v));
        if let Some(&idx) = self.nodes.get(&key) {
            return idx;
        }
        let idx = self.lat.len();
        self.nodes.insert(key, idx);
        self.lat.push(lat_v);
        self.lon.push(lon_v);
        idx
    }

    fn push_feature(&mut self, feature: &Value) {
        let highway = feature
            .get("properties")
            .and_then(|p| p.get("highway"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if NON_FOOT_HIGHWAYS.contains(&highway) {
            return;
        }
        let coords = feature
            .get("geometry")
            .and_then(|g| g.get("coordinates"))
            .and_then(Value::as_array);
        let Some(coords) = coords else { return };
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
            let a_idx = self.node(lat_a, lon_a);
            let b_idx = self.node(lat_b, lon_b);
            if a_idx == b_idx {
                continue;
            }
            let metres = haversine_m(lat_a, lon_a, lat_b, lon_b);
            self.eu.push(a_idx);
            self.ev.push(b_idx);
            self.eu.push(b_idx);
            self.ev.push(a_idx);
            self.lengths.push(metres);
            self.lengths.push(metres);
        }
    }

    fn finish(self) -> Option<TrackGraph> {
        if !self.features_seen || self.eu.is_empty() {
            return None;
        }
        let speed = vec![WALK_SPEED_MPS as f32; self.eu.len()];
        Some(TrackGraph::new(
            self.lat,
            self.lon,
            self.eu,
            self.ev,
            self.lengths,
            speed,
        ))
    }
}

/// Streams the FeatureCollection one feature at a time so the 28 MB GeoJSON
/// never expands into a full `Value` tree (which cost hundreds of megabytes).
struct RootSeed {
    builder: Builder,
}

impl<'de> DeserializeSeed<'de> for RootSeed {
    type Value = Option<Builder>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_map(RootVisitor {
            builder: self.builder,
        })
    }
}

struct RootVisitor {
    builder: Builder,
}

impl<'de> Visitor<'de> for RootVisitor {
    type Value = Option<Builder>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a GeoJSON FeatureCollection object")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Option<Builder>, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut builder = self.builder;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "features" => {
                    map.next_value_seed(FeaturesSeed {
                        builder: &mut builder,
                    })?;
                    builder.features_seen = true;
                }
                _ => {
                    let _: serde::de::IgnoredAny = map.next_value()?;
                }
            }
        }
        Ok(Some(builder))
    }
}

struct FeaturesSeed<'a> {
    builder: &'a mut Builder,
}

impl<'de> DeserializeSeed<'de> for FeaturesSeed<'_> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<(), D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_seq(FeaturesVisitor {
            builder: self.builder,
        })
    }
}

struct FeaturesVisitor<'a> {
    builder: &'a mut Builder,
}

impl<'de> Visitor<'de> for FeaturesVisitor<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a GeoJSON feature array")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<(), A::Error>
    where
        A: SeqAccess<'de>,
    {
        while let Some(feature) = seq.next_element::<Value>()? {
            self.builder.push_feature(&feature);
        }
        Ok(())
    }
}

impl OverlayFootGraph {
    /// Build the overlay graph from a GeoJSON FeatureCollection. Returns
    /// `None` when the file is missing, malformed or has no usable edges.
    pub fn load(path: &Path) -> Option<Self> {
        let file = File::open(path).ok()?;
        let mut de = serde_json::Deserializer::from_reader(BufReader::new(file));
        let seed = RootSeed {
            builder: Builder::new(),
        };
        let builder = seed.deserialize(&mut de).ok()??;
        de.end().ok()?;
        let track = builder.finish()?;
        Some(Self {
            track,
            cache: Mutex::new(HashMap::new()),
        })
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
        let track = &self.track;
        let sa = track
            .snap_candidates(a.0, a.1, MAX_SNAP_M, 1)
            .into_iter()
            .next()?;
        let sb = track
            .snap_candidates(b.0, b.1, MAX_SNAP_M, 1)
            .into_iter()
            .next()?;
        let (mut src, mut snap_a) = sa;
        let (mut dst, mut snap_b) = sb;

        if src == dst {
            let straight = haversine_m(a.0, a.1, b.0, b.1);
            return Some(OverlayRoute {
                geometry: vec![[a.0, a.1], [b.0, b.1]],
                distance_m: straight,
                duration_s: straight / WALK_SPEED_MPS.max(0.1),
                snapped_from: [track.lat[src], track.lon[src]],
                snapped_to: [track.lat[dst], track.lon[dst]],
                snap_from_m: snap_a,
                snap_to_m: snap_b,
            });
        }

        let (edge_path, seconds) = match track.astar(src, dst, MAX_EXPAND_NODES) {
            Some(found) => found,
            None => {
                let ca = track.snap_candidates(a.0, a.1, MAX_SNAP_M, SNAP_CANDIDATES);
                let cb = track.snap_candidates(b.0, b.1, MAX_SNAP_M, SNAP_CANDIDATES);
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
                        if let Some(got) = track.astar(node_a, *node_b, MAX_EXPAND_NODES) {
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
            let next = track.ev[eid];
            points.push([track.lat[next], track.lon[next]]);
        }
        points.push([b.0, b.1]);
        Some(OverlayRoute {
            geometry: simplify(&points, SIMPLIFY_TOL_M),
            distance_m: polyline_length(&points),
            duration_s: seconds,
            snapped_from: [track.lat[src], track.lon[src]],
            snapped_to: [track.lat[dst], track.lon[dst]],
            snap_from_m: snap_a,
            snap_to_m: snap_b,
        })
    }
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

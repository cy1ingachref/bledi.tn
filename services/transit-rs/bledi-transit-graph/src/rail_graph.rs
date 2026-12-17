//! Real-track geometry between two points on the rail network.
//!
//! Port of Python `adapters/graphs/rail_graph.py`. Both endpoints snap onto the
//! nearest rail, light-rail or tram track and are joined by A* along it. A pair
//! on different tracks gets `None`, never a line that does not exist.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use bledi_transit_domain::geo::{haversine_m, polyline_length};

use crate::npz::read_npz;
use crate::track_search::TrackGraph;

/// Generous on purpose: station polygons and stop pins disagree by up to
/// ~700 m in the south, and refusing to connect would bring the straight line back.
const RAIL_SNAP_M: f64 = 900.0;
const MAX_EXPAND_NODES: usize = 4_000_000;
const TRACK_CACHE_CAPACITY: usize = 4096;

/// One track between two points, matching Python's `RailTrack` fields used by
/// the geometry layer.
#[derive(Debug, Clone, PartialEq)]
pub struct RailTrack {
    pub geometry: Vec<[f64; 2]>,
    pub distance_m: f64,
    pub snapped_from: [f64; 2],
    pub snapped_to: [f64; 2],
    pub snap_from_m: f64,
    pub snap_to_m: f64,
}

type TrackKey = (i64, i64, i64, i64);
type TrackCache = HashMap<TrackKey, Option<RailTrack>>;

/// The rail network loaded from `rail_graph.npz`, with a bounded memo.
#[derive(Debug)]
pub struct RailGraph {
    track: TrackGraph,
    cache: Mutex<TrackCache>,
}

fn quantize(value: f64) -> i64 {
    (value * 100_000.0).round() as i64
}

impl RailGraph {
    /// Load the rail graph, or `None` when the file is missing or unreadable.
    /// A missing graph is not an error: rail legs fall back to cached geometry.
    pub fn load(path: &Path) -> Option<Self> {
        let npz = read_npz(path).ok()?;
        let lat = npz.get("lat")?.as_f64()?.to_vec();
        let lon = npz.get("lon")?.as_f64()?.to_vec();
        let eu: Vec<usize> = npz
            .get("eu")?
            .as_i32()?
            .iter()
            .map(|&v| v.max(0) as usize)
            .collect();
        let ev: Vec<usize> = npz
            .get("ev")?
            .as_i32()?
            .iter()
            .map(|&v| v.max(0) as usize)
            .collect();
        let len = npz.get("elen")?.as_f64()?.to_vec();
        let espec = npz.get("espec")?.as_u16()?;
        if espec.len() != eu.len() * 2 {
            return None;
        }
        // Python: (espec[:, 0] / 10.0).astype(float32); the mask is espec > 0.
        let (pairs, _) = espec.as_chunks::<2>();
        let speed: Vec<f32> = pairs.iter().map(|pair| pair[0] as f32 / 10.0).collect();
        Some(Self {
            track: TrackGraph::new(lat, lon, eu, ev, len, speed),
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// The real track polyline between two points, or `None` if none connects.
    pub fn track(&self, a: (f64, f64), b: (f64, f64)) -> Option<RailTrack> {
        let key = (quantize(a.0), quantize(a.1), quantize(b.0), quantize(b.1));
        if let Some(hit) = self.cache.lock().unwrap().get(&key).cloned() {
            return hit;
        }
        let result = self.track_uncached(a, b);
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= TRACK_CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(key, result.clone());
        result
    }

    fn track_uncached(&self, a: (f64, f64), b: (f64, f64)) -> Option<RailTrack> {
        let track = &self.track;
        let (src, snap_from_m) = track
            .snap_candidates(a.0, a.1, RAIL_SNAP_M, 1)
            .into_iter()
            .next()?;
        let (dst, snap_to_m) = track
            .snap_candidates(b.0, b.1, RAIL_SNAP_M, 1)
            .into_iter()
            .next()?;
        if src == dst {
            return Some(RailTrack {
                geometry: vec![[a.0, a.1], [b.0, b.1]],
                distance_m: haversine_m(a.0, a.1, b.0, b.1),
                snapped_from: [track.lat[src], track.lon[src]],
                snapped_to: [track.lat[dst], track.lon[dst]],
                snap_from_m,
                snap_to_m,
            });
        }
        let (edge_path, _seconds) = track.astar(src, dst, MAX_EXPAND_NODES)?;
        let mut points = vec![[a.0, a.1]];
        for eid in edge_path {
            let next = track.ev[eid];
            points.push([track.lat[next], track.lon[next]]);
        }
        points.push([b.0, b.1]);
        Some(RailTrack {
            distance_m: polyline_length(&points),
            geometry: points,
            snapped_from: [track.lat[src], track.lon[src]],
            snapped_to: [track.lat[dst], track.lon[dst]],
            snap_from_m,
            snap_to_m,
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

    #[test]
    fn rail_track_matches_python_fixture() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let graph =
            RailGraph::load(&manifest.join("../../../data/rail_graph.npz")).expect("rail graph");
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(manifest.join("../fixtures/rail_track.json")).unwrap(),
        )
        .unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let point = |key: &str| {
                let p = case[key].as_array().unwrap();
                (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())
            };
            let actual = graph.track(point("a"), point("b"));
            let expected = &case["track"];
            if expected.is_null() {
                assert!(actual.is_none(), "{} should have no rail track", case["id"]);
                continue;
            }
            let actual = actual.unwrap_or_else(|| panic!("{} has no rail track", case["id"]));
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
        }
    }
}

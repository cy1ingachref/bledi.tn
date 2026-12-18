//! Cached direct-taxi geometry, ported from Python
//! `application/routing/legs.py` (`taxi_key`, `road_geometry_for`) and the
//! `data/taxi_geometry.json` segments map. Used as the fallback when the live
//! road graph is absent or rejects the pair.

use std::collections::HashMap;
use std::path::Path;

use bledi_transit_domain::fares::round_dec;
use serde::Deserialize;

#[derive(Debug, Default)]
pub struct TaxiGeometry {
    segments: HashMap<String, Vec<[f64; 2]>>,
}

#[derive(Deserialize)]
struct RawFile {
    #[serde(default)]
    segments: HashMap<String, RawSegment>,
}

#[derive(Deserialize)]
struct RawSegment {
    #[serde(default)]
    geometry: Vec<[f64; 2]>,
}

/// Python `str(round(x, 5))`: shortest float repr, with a trailing `.0` for
/// integral values (Rust's `Display` omits it).
fn fmt_coord(value: f64) -> String {
    let mut s = format!("{}", round_dec(value, 5));
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

fn key_of(lo: (f64, f64), hi: (f64, f64)) -> String {
    format!(
        "{},{}|{},{}",
        fmt_coord(lo.0),
        fmt_coord(lo.1),
        fmt_coord(hi.0),
        fmt_coord(hi.1)
    )
}

impl TaxiGeometry {
    /// Load `taxi_geometry.json`. Returns `None` when the file is missing or
    /// unreadable; callers then fall back to a straight line.
    pub fn load(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let raw: RawFile = serde_json::from_str(&text).ok()?;
        let segments = raw
            .segments
            .into_iter()
            .filter(|(_, entry)| entry.geometry.len() >= 2)
            .map(|(key, entry)| (key, entry.geometry))
            .collect();
        Some(Self { segments })
    }

    /// Python `road_geometry_for`: cached real-road polyline between two
    /// arbitrary points, travel-ordered. Empty when the pair was never cached.
    pub fn road_geometry_for(
        &self,
        a_lat: f64,
        a_lon: f64,
        b_lat: f64,
        b_lon: f64,
    ) -> Vec<[f64; 2]> {
        let ka = (round_dec(a_lat, 5), round_dec(a_lon, 5));
        let kb = (round_dec(b_lat, 5), round_dec(b_lon, 5));
        let (lo, hi) = if ka <= kb { (ka, kb) } else { (kb, ka) };
        let Some(pts) = self.segments.get(&key_of(lo, hi)) else {
            return Vec::new();
        };
        if pts.len() < 2 {
            return Vec::new();
        }
        if ka == lo {
            pts.clone()
        } else {
            pts.iter().rev().copied().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_taxi_cache_round_trips() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data/taxi_geometry.json");
        let Some(taxi) = TaxiGeometry::load(&path) else {
            return;
        };
        let fwd = taxi.road_geometry_for(34.7406, 10.7603, 36.8065, 10.1815);
        assert_eq!(fwd.len(), 3539);
        let rev = taxi.road_geometry_for(36.8065, 10.1815, 34.7406, 10.7603);
        assert_eq!(rev.len(), fwd.len());
        assert_eq!(fwd.first(), rev.last());
        assert!(taxi.road_geometry_for(36.8, 10.18, 36.81, 10.19).is_empty());
    }
}

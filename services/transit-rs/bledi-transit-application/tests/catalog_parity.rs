//! R6 catalog parity: every query is compared with a body recorded from the
//! Python `Catalog` implementation in `scripts/gen_catalog_fixtures.py`.
//!
//! The fixtures are authoritative for the seed they were generated from;
//! regenerate them after a data change instead of editing expectations.

use std::path::PathBuf;

use bledi_transit_application::catalog::Catalog;
use bledi_transit_graph::catalog_data::CatalogData;
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture(name: &str) -> Value {
    let path = repo()
        .join("services/transit-rs/fixtures/catalog")
        .join(format!("{name}.json"));
    let raw =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

fn catalog() -> Catalog {
    let data = CatalogData::load(&repo().join("data")).expect("catalog data");
    Catalog::new(data)
}

/// First differing path, for a readable failure instead of two 3 MB dumps.
fn first_diff(expected: &Value, actual: &Value, path: &str) -> Option<String> {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, av) in a {
                match b.get(key) {
                    Some(bv) => {
                        if let Some(diff) = first_diff(av, bv, &format!("{path}.{key}")) {
                            return Some(diff);
                        }
                    }
                    None => return Some(format!("{path}.{key}: missing in Rust")),
                }
            }
            for key in b.keys() {
                if !a.contains_key(key) {
                    return Some(format!("{path}.{key}: unexpected in Rust"));
                }
            }
            None
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!(
                    "{path}: length {} (python) vs {} (rust)",
                    a.len(),
                    b.len()
                ));
            }
            for (i, (av, bv)) in a.iter().zip(b.iter()).enumerate() {
                if let Some(diff) = first_diff(av, bv, &format!("{path}[{i}]")) {
                    return Some(diff);
                }
            }
            None
        }
        _ if expected == actual => None,
        _ => Some(format!("{path}: {expected} (python) vs {actual} (rust)")),
    }
}

fn assert_same(name: &str, expected: &Value, actual: &Value) {
    if let Some(diff) = first_diff(expected, actual, name) {
        panic!("catalog fixture {name} differs: {diff}");
    }
}

#[test]
fn catalog_bodies_match_python() {
    let catalog = catalog();
    for name in [
        "stations",
        "network",
        "cities",
        "lines",
        "station_detail",
        "stations_near",
        "search",
        "louage_links",
        "stations_overpass_taxi_louage",
        "encyclopedia",
        "map_rail",
    ] {
        let recorded = fixture(name);
        let expected = &recorded["body"];
        let actual = match name {
            "stations" => catalog.stations(),
            "network" => catalog
                .track(None, None, 0.0)
                .expect("track")
                .expect("route geometry built"),
            "cities" => catalog.cities(),
            "lines" => catalog.lines(),
            "station_detail" => catalog
                .station_detail("terminus_tunis_marine_bus")
                .expect("station"),
            "stations_near" => catalog.near(36.8003, 10.1800, 10),
            "search" => catalog.search("Tunis", 8, None),
            "louage_links" => catalog.louage_links().expect("louage links"),
            "stations_overpass_taxi_louage" => catalog.overpass_taxi_louage(),
            "encyclopedia" => catalog.encyclopedia(),
            "map_rail" => catalog.map_layer("rail", "rail").expect("rail layer"),
            other => panic!("unhandled fixture {other}"),
        };
        assert_same(name, expected, &actual);
    }
}

#[test]
fn line_detail_matches_python_without_live_geometry() {
    // The fixture was recorded with `NoPathGeometry`, so a cache miss must be
    // reported as a gap rather than filled from a live road/rail graph.
    let catalog = catalog();
    let expected = fixture("line_detail");
    let actual = catalog.line_detail("train_1_sncft").expect("line");
    assert_same("line_detail", &expected["body"], &actual);
}

#[test]
fn large_map_layers_match_python_sample() {
    let catalog = catalog();

    let roads = catalog.map_layer("roads", "road").expect("roads layer");
    let roads_sample = fixture("map_roads");
    assert_eq!(
        roads["features"].as_array().map(Vec::len).unwrap_or(0),
        roads_sample["sample"]["count"].as_u64().unwrap_or(u64::MAX) as usize,
        "roads feature count"
    );

    let overlays = fixture("map_overlays");
    for (name, kind) in [("rail", "rail"), ("roads", "road")] {
        let layer = catalog.map_layer(name, kind).expect("overlay layer");
        let sample = &overlays["sample"][name];
        assert_eq!(
            layer["features"].as_array().map(Vec::len).unwrap_or(0),
            sample["count"].as_u64().unwrap_or(u64::MAX) as usize,
            "{name} feature count"
        );
        assert_same(
            &format!("layers[{name}].metadata"),
            &sample["metadata"],
            &layer["metadata"],
        );
        assert_same(
            &format!("layers[{name}].first"),
            &sample["first"],
            layer["features"].get(0).unwrap_or(&Value::Null),
        );
        assert_same(
            &format!("layers[{name}].last"),
            &sample["last"],
            layer["features"]
                .as_array()
                .and_then(|f| f.last())
                .unwrap_or(&Value::Null),
        );
    }
}
